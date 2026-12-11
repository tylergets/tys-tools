use anyhow::{bail, ensure, Context, Result};
use clap::{Parser, Subcommand};
use gtk::glib::{self, ControlFlow};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use ty_common::icons::Tool;
use ty_common::lock::{self, InstanceLock};
use ty_common::tray::{self, Applet, IconState, MenuEntry, MenuIcon, Sender, TraySpec};

const APP: &str = "tyradio";
const VOLUME_STEP: i64 = 5;
const RETRY_DELAY: Duration = Duration::from_secs(3);
/// Reconnects in a row after a stream that was playing drops.
const MAX_RETRIES: u32 = 5;

#[derive(Parser)]
#[command(version, about = "Internet radio player in the tray")]
struct Cli {
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Mode>,
}

#[derive(Subcommand)]
enum Mode {
    /// Run the tray player.
    Run,
    /// Play a station by name (or group/name), or resume the last one.
    Play { station: Option<String> },
    /// Stop playing.
    Stop,
    /// Stop if playing, otherwise resume the last station.
    Toggle,
    /// Print the station and song, or "stopped".
    Status,
    /// Set the volume: a percentage, or +N / -N.
    Volume {
        #[arg(allow_hyphen_values = true)]
        level: String,
    },
    /// List configured stations as group/name.
    List,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    groups: Vec<Group>,
    /// A radiotray-ng bookmarks.json (or the same list in YAML).
    bookmarks_file: Option<PathBuf>,
    notifications: bool,
    mpv_args: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            bookmarks_file: None,
            notifications: true,
            mpv_args: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct Group {
    group: String,
    stations: Vec<StationDef>,
}

#[derive(Deserialize)]
struct StationDef {
    name: String,
    url: String,
}

#[derive(Debug, Clone)]
struct Station {
    group: String,
    name: String,
    url: String,
}

fn stations(cfg: &Config) -> Result<Vec<Station>> {
    let mut groups = Vec::new();
    if let Some(path) = &cfg.bookmarks_file {
        let path = ty_common::config::expand_user(path);
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let file: Vec<Group> = serde_yaml_ng::from_str(&raw)
            .with_context(|| format!("failed to parse bookmarks {}", path.display()))?;
        groups.extend(file);
    }
    let mut list = Vec::new();
    for group in groups.iter().chain(&cfg.groups) {
        for station in &group.stations {
            list.push(Station {
                group: group.group.clone(),
                name: station.name.clone(),
                url: station.url.clone(),
            });
        }
    }
    Ok(list)
}

/// `group/name`, then a name, then a unique part of a name; all ignore case.
fn find_station(stations: &[Station], query: &str) -> Result<usize, String> {
    let query = query.trim().to_lowercase();
    let full = |s: &Station| format!("{}/{}", s.group, s.name).to_lowercase();
    if let Some(i) = stations.iter().position(|s| full(s) == query) {
        return Ok(i);
    }
    if let Some(i) = stations.iter().position(|s| s.name.to_lowercase() == query) {
        return Ok(i);
    }
    let matches: Vec<usize> = (0..stations.len())
        .filter(|&i| stations[i].name.to_lowercase().contains(&query))
        .collect();
    match matches[..] {
        [i] => Ok(i),
        [] => Err(format!("no station matches {query:?}")),
        _ => Err(format!(
            "{query:?} matches {}",
            matches
                .iter()
                .map(|&i| stations[i].name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    group: Option<String>,
    station: Option<String>,
    volume: Option<i64>,
    #[serde(default)]
    auto_mute: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VolumeChange {
    Set(i64),
    By(i64),
}

fn parse_volume(arg: &str) -> Result<VolumeChange, String> {
    let arg = arg.trim().trim_end_matches('%');
    let bad = || format!("invalid volume {arg:?}; use 0-100, +N or -N");
    match arg.chars().next() {
        Some('+' | '-') => arg.parse().map(VolumeChange::By).map_err(|_| bad()),
        _ => arg.parse().map(VolumeChange::Set).map_err(|_| bad()),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum MpvEvent {
    Idle(bool),
    Title(Option<String>),
    Started,
    Error(String),
    Exited,
}

#[derive(Debug, Clone, PartialEq)]
enum Event {
    Play(usize),
    Resume,
    Toggle,
    Stop,
    Volume(VolumeChange),
    ToggleAutoMute,
    OtherAudio(u64, bool),
    Resolved(u64, Result<String, String>),
    Retry(u64),
    Mpv(u64, MpvEvent),
}

/// The song from mpv's `metadata`: ICY title, else Vorbis/ID3 artist and title.
fn song(metadata: &Value) -> Option<String> {
    let map = metadata.as_object()?;
    let get = |key: &str| {
        map.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    if let Some(title) = get("icy-title") {
        return Some(title.to_string());
    }
    match (get("artist"), get("title")) {
        (Some(artist), Some(title)) => Some(format!("{artist} - {title}")),
        (None, Some(title)) => Some(title.to_string()),
        _ => None,
    }
}

fn parse_event(line: &str) -> Option<MpvEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["event"].as_str()? {
        "property-change" => match v["name"].as_str()? {
            "idle-active" => Some(MpvEvent::Idle(v["data"].as_bool().unwrap_or(false))),
            "metadata" => Some(MpvEvent::Title(song(&v["data"]))),
            _ => None,
        },
        "playback-restart" => Some(MpvEvent::Started),
        "end-file" if v["reason"] == "error" => Some(MpvEvent::Error(
            v["file_error"].as_str().unwrap_or("error").to_string(),
        )),
        _ => None,
    }
}

/// mpv can't read ASX playlists, so tyradio fetches them and plays the first entry.
fn is_asx(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.to_ascii_lowercase().ends_with(".asx")
}

fn asx_href(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let start = lower.find("<ref")?;
    let at = start + lower[start..].find("href")? + 4;
    let rest = body[at..].trim_start().strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    let url = &rest[..rest.find(quote)?];
    Some(url.trim().replace("&amp;", "&"))
}

fn resolve_asx(url: &str) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut body = String::new();
    agent
        .get(url)
        .call()?
        .body_mut()
        .as_reader()
        .take(1 << 20)
        .read_to_string(&mut body)?;
    asx_href(&body).context("no stream in the ASX playlist")
}

fn other_audio_playing(player_pid: u32) -> Result<bool> {
    let output = Command::new("pactl")
        .args(["--format=json", "list", "sink-inputs"])
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let streams: Vec<Value> = serde_json::from_slice(&output.stdout)?;
    let pid = player_pid.to_string();
    Ok(streams.iter().any(|stream| {
        let props = &stream["properties"];
        props["application.name"] != APP
            && props["application.process.id"].as_str() != Some(pid.as_str())
            && stream["corked"] == false
            && stream["mute"] == false
            && stream["volume"].as_object().is_some_and(|channels| {
                channels
                    .values()
                    .any(|ch| ch["value"].as_u64().unwrap_or(0) > 0)
            })
    }))
}

/// Dropping the sender stops the worker, including while it waits between samples.
fn monitor_audio(id: u64, pid: u32, events: Sender<Event>) -> mpsc::Sender<()> {
    let (stop, wait) = mpsc::channel();
    thread::spawn(move || {
        let mut previous = false;
        let mut failed = false;
        loop {
            let playing = match other_audio_playing(pid) {
                Ok(playing) => {
                    failed = false;
                    playing
                }
                Err(err) => {
                    if !failed {
                        eprintln!("auto-mute: {err:#}");
                    }
                    failed = true;
                    false
                }
            };
            if playing != previous
                && events
                    .send_blocking(Event::OtherAudio(id, playing))
                    .is_err()
            {
                break;
            }
            previous = playing;
            if wait.recv_timeout(Duration::from_millis(500)) != Err(mpsc::RecvTimeoutError::Timeout)
            {
                break;
            }
        }
    });
    stop
}

/// An idle mpv taking commands on its JSON IPC socket.
struct Mpv {
    id: u64,
    child: Child,
    socket: UnixStream,
    /// Whether mpv has left the idle state it starts in.
    active: bool,
}

impl Mpv {
    fn spawn(id: u64, volume: i64, extra: &[String], events: Sender<Event>) -> Result<Self> {
        let path =
            ty_common::runtime_dir().join(format!("{APP}-{}-mpv.sock", ty_common::user_hint()));
        let _ = fs::remove_file(&path);
        let mut command = Command::new("mpv");
        command
            .args([
                "--idle=yes",
                "--no-video",
                "--no-terminal",
                "--force-window=no",
            ])
            .arg(format!("--input-ipc-server={}", path.display()))
            .arg(format!("--volume={volume}"))
            .args(extra)
            .arg(format!("--audio-client-name={APP}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        // Don't outlive tyradio.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = command.spawn().context("failed to start mpv")?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let socket = loop {
            match UnixStream::connect(&path) {
                Ok(socket) => break socket,
                Err(err) => {
                    if let Some(status) = child.try_wait()? {
                        bail!("mpv exited ({status})");
                    }
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        bail!("mpv IPC socket did not appear: {err}");
                    }
                    thread::sleep(Duration::from_millis(30));
                }
            }
        };
        let reader = socket.try_clone()?;
        thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else { break };
                if let Some(event) = parse_event(&line) {
                    if events.send_blocking(Event::Mpv(id, event)).is_err() {
                        return;
                    }
                }
            }
            let _ = events.send_blocking(Event::Mpv(id, MpvEvent::Exited));
        });
        let mut mpv = Self {
            id,
            child,
            socket,
            active: false,
        };
        mpv.command(json!(["observe_property", 1, "idle-active"]))?;
        mpv.command(json!(["observe_property", 2, "metadata"]))?;
        Ok(mpv)
    }

    fn command(&mut self, args: Value) -> Result<()> {
        writeln!(self.socket, "{}", json!({ "command": args })).context("mpv IPC")
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Playback {
    Stopped,
    Connecting,
    Playing,
}

struct Player {
    stations: Vec<Station>,
    notifications: bool,
    mpv_args: Vec<String>,
    events: Sender<Event>,
    state_path: PathBuf,
    /// The station playing, or last played.
    current: Option<usize>,
    /// Its stream URL, after resolving ASX.
    url: Option<String>,
    playback: Playback,
    title: Option<String>,
    volume: i64,
    error: Option<String>,
    retries: u32,
    /// Bumped on every play and stop, so stale retries and lookups are dropped.
    generation: u64,
    mpv: Option<Mpv>,
    mpv_ids: u64,
    auto_mute: bool,
    other_audio: bool,
    monitor_id: u64,
    monitor: Option<mpsc::Sender<()>>,
}

impl Player {
    fn handle(&mut self, event: Event) {
        match event {
            Event::Play(i) => self.play(i),
            Event::Resume => {
                if let Some(i) = self.current {
                    self.play(i);
                }
            }
            Event::Toggle => match (self.playback, self.current) {
                (Playback::Stopped, Some(i)) => self.play(i),
                (Playback::Stopped, None) => {}
                _ => self.stop(),
            },
            Event::Stop => self.stop(),
            Event::Volume(change) => {
                self.volume = match change {
                    VolumeChange::Set(v) => v,
                    VolumeChange::By(d) => self.volume + d,
                }
                .clamp(0, 100);
                self.apply_volume();
                self.save();
            }
            Event::ToggleAutoMute => {
                self.auto_mute = !self.auto_mute;
                self.reset_monitor();
                self.save();
            }
            Event::OtherAudio(id, playing) if self.monitor_id == id => {
                self.other_audio = playing;
                self.apply_volume();
            }
            Event::Resolved(generation, result) if generation == self.generation => match result {
                Ok(url) => {
                    self.url = Some(url);
                    self.load();
                }
                Err(err) => self.fail(&err),
            },
            Event::Retry(generation)
                if generation == self.generation && self.playback == Playback::Connecting =>
            {
                self.load();
            }
            Event::Mpv(id, event) if self.mpv.as_ref().is_some_and(|m| m.id == id) => {
                self.mpv_event(event)
            }
            _ => {}
        }
    }

    fn mpv_event(&mut self, event: MpvEvent) {
        match event {
            MpvEvent::Idle(false) => {
                if let Some(mpv) = &mut self.mpv {
                    mpv.active = true;
                }
            }
            // The first idle report is mpv's initial state, not the end of a stream.
            MpvEvent::Idle(true) if !self.mpv.as_ref().is_some_and(|m| m.active) => {}
            MpvEvent::Idle(true) => match self.playback {
                Playback::Stopped => {}
                Playback::Connecting if self.retries == 0 => {
                    let reason = self.error.clone().unwrap_or_else(|| "no stream".into());
                    self.fail(&reason);
                }
                _ if self.retries >= MAX_RETRIES => self.fail("the stream keeps dropping"),
                // A stream that was playing dropped: reconnect.
                _ => {
                    self.retries += 1;
                    self.playback = Playback::Connecting;
                    self.title = None;
                    let (events, generation) = (self.events.clone(), self.generation);
                    glib::timeout_add_local_once(RETRY_DELAY, move || {
                        let _ = events.try_send(Event::Retry(generation));
                    });
                }
            },
            MpvEvent::Started => {
                if self.playback == Playback::Connecting {
                    let reconnect = self.retries > 0;
                    self.playback = Playback::Playing;
                    self.retries = 0;
                    self.error = None;
                    if !reconnect && self.title.is_none() {
                        self.notify_now_playing();
                    }
                }
            }
            MpvEvent::Title(title) => {
                if title != self.title {
                    self.title = title;
                    if self.title.is_some() && self.playback != Playback::Stopped {
                        self.notify_now_playing();
                    }
                }
            }
            MpvEvent::Error(err) => self.error = Some(err),
            MpvEvent::Exited => {
                self.mpv = None;
                if self.playback != Playback::Stopped {
                    self.fail("mpv exited");
                }
            }
        }
    }

    fn play(&mut self, i: usize) {
        self.generation += 1;
        self.current = Some(i);
        self.playback = Playback::Connecting;
        self.title = None;
        self.error = None;
        self.retries = 0;
        self.url = None;
        self.save();
        let url = self.stations[i].url.clone();
        if is_asx(&url) {
            let (events, generation) = (self.events.clone(), self.generation);
            thread::spawn(move || {
                let result = resolve_asx(&url).map_err(|err| format!("{err:#}"));
                let _ = events.send_blocking(Event::Resolved(generation, result));
            });
        } else {
            self.url = Some(url);
            self.load();
        }
    }

    fn load(&mut self) {
        let Some(url) = self.url.clone() else { return };
        if self.mpv.is_none() {
            self.mpv_ids += 1;
            match Mpv::spawn(
                self.mpv_ids,
                self.volume,
                &self.mpv_args,
                self.events.clone(),
            ) {
                Ok(mpv) => {
                    self.mpv = Some(mpv);
                    self.reset_monitor();
                }
                Err(err) => return self.fail(&format!("{err:#}")),
            }
        }
        let sent = self
            .mpv
            .as_mut()
            .map(|mpv| mpv.command(json!(["loadfile", url, "replace"])));
        if let Some(Err(err)) = sent {
            self.mpv = None;
            self.fail(&format!("{err:#}"));
        }
    }

    fn stop(&mut self) {
        self.generation += 1;
        self.playback = Playback::Stopped;
        self.title = None;
        self.mpv = None;
        self.reset_monitor();
    }

    fn apply_volume(&mut self) {
        if let Some(mpv) = &mut self.mpv {
            let volume = if self.other_audio { 0 } else { self.volume };
            let _ = mpv.command(json!(["set_property", "volume", volume]));
        }
    }

    fn reset_monitor(&mut self) {
        self.monitor_id += 1;
        self.monitor = None;
        if self.other_audio {
            self.other_audio = false;
            self.apply_volume();
        }
        if let Some(mpv) = self.mpv.as_ref().filter(|_| self.auto_mute) {
            self.monitor = Some(monitor_audio(
                self.monitor_id,
                mpv.child.id(),
                self.events.clone(),
            ));
        }
    }

    fn fail(&mut self, reason: &str) {
        let name = self.station().map(|s| s.name.clone()).unwrap_or_default();
        self.stop();
        self.notify(&format!("Couldn't play {name}"), reason, "critical");
    }

    fn station(&self) -> Option<&Station> {
        self.current.map(|i| &self.stations[i])
    }

    fn notify_now_playing(&self) {
        let Some(station) = self.station() else {
            return;
        };
        match &self.title {
            Some(title) => self.notify(title, &station.name, "low"),
            None => self.notify(&station.name, &station.group, "low"),
        }
    }

    fn notify(&self, summary: &str, body: &str, urgency: &str) {
        if !self.notifications && urgency != "critical" {
            return;
        }
        let result = Command::new("notify-send")
            .args(["-a", APP, "-i", APP, "-u", urgency])
            .args(["-h", "string:x-dunst-stack-tag:tyradio"])
            .args(["-h", "string:x-canonical-private-synchronous:tyradio"])
            .args([summary, body])
            .spawn();
        if let Err(err) = result {
            eprintln!("notify-send: {err}");
        }
    }

    fn save(&self) {
        let saved = Saved {
            group: self.station().map(|s| s.group.clone()),
            station: self.station().map(|s| s.name.clone()),
            volume: Some(self.volume),
            auto_mute: self.auto_mute,
        };
        let write = || -> Result<()> {
            if let Some(dir) = self.state_path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&self.state_path, serde_json::to_string(&saved)?)?;
            Ok(())
        };
        if let Err(err) = write() {
            eprintln!("saving {}: {err:#}", self.state_path.display());
        }
    }

    fn status(&self) -> String {
        let Some(station) = self
            .station()
            .filter(|_| self.playback != Playback::Stopped)
        else {
            return "stopped".into();
        };
        match (self.playback, &self.title) {
            (Playback::Connecting, _) => format!("{} (connecting)", station.name),
            (_, Some(title)) => format!("{} — {title}", station.name),
            _ => station.name.clone(),
        }
    }

    fn spec(&self) -> TraySpec<Event> {
        let playing = self.playback != Playback::Stopped;
        let mut menu = Vec::new();
        let now = match (self.station(), self.playback) {
            (Some(station), Playback::Connecting) => format!("Connecting to {}…", station.name),
            (Some(station), Playback::Playing) => station.name.clone(),
            _ => "Stopped".into(),
        };
        menu.push(MenuEntry::Label(now));
        if let Some(title) = self.title.as_ref().filter(|_| playing) {
            menu.push(MenuEntry::Label(truncate(title, 60)));
        }
        menu.push(MenuEntry::Action {
            label: match (playing, self.station()) {
                (true, _) => "Stop".into(),
                (false, Some(station)) => format!("Play {}", station.name),
                (false, None) => "Play".into(),
            },
            icon: Some(if playing {
                MenuIcon::Stop
            } else {
                MenuIcon::Resume
            }),
            enabled: playing || self.current.is_some(),
            action: Event::Toggle,
        });
        menu.push(MenuEntry::Separator);

        let mut groups: Vec<(&str, Vec<MenuEntry<Event>>)> = Vec::new();
        for (i, station) in self.stations.iter().enumerate() {
            let label = if playing && self.current == Some(i) {
                format!("▶ {}", station.name)
            } else {
                station.name.clone()
            };
            let entry = MenuEntry::Action {
                label,
                icon: None,
                enabled: true,
                action: Event::Play(i),
            };
            match groups.iter_mut().find(|(name, _)| *name == station.group) {
                Some((_, entries)) => entries.push(entry),
                None => groups.push((&station.group, vec![entry])),
            }
        }
        for (name, entries) in groups {
            menu.push(MenuEntry::Submenu {
                label: name.to_string(),
                icon: None,
                entries,
            });
        }

        menu.push(MenuEntry::Separator);
        menu.push(MenuEntry::Label(format!("Volume {}%", self.volume)));
        menu.push(MenuEntry::Action {
            label: "Volume up".into(),
            icon: Some(MenuIcon::VolumeUp),
            enabled: self.volume < 100,
            action: Event::Volume(VolumeChange::By(VOLUME_STEP)),
        });
        menu.push(MenuEntry::Action {
            label: "Volume down".into(),
            icon: Some(MenuIcon::VolumeDown),
            enabled: self.volume > 0,
            action: Event::Volume(VolumeChange::By(-VOLUME_STEP)),
        });

        menu.push(MenuEntry::Action {
            label: format!("Auto-mute: {}", if self.auto_mute { "on" } else { "off" }),
            icon: None,
            enabled: true,
            action: Event::ToggleAutoMute,
        });

        TraySpec {
            icon: match self.playback {
                Playback::Stopped => IconState::Normal,
                Playback::Connecting => IconState::Busy,
                Playback::Playing => IconState::Attention,
            },
            title: format!("{APP}: {}", self.status()),
            menu,
            click_action: Some(Event::Toggle),
        }
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    format!("{cut}…")
}

fn control(
    line: &str,
    stations: &[Station],
    status: &Mutex<String>,
    events: &Sender<Event>,
) -> String {
    let (command, arg) = line.split_once(' ').unwrap_or((line, ""));
    let event = match (command, arg.trim()) {
        ("status", _) => return status.lock().unwrap().clone(),
        ("play", "") => Event::Resume,
        ("play", query) => match find_station(stations, query) {
            Ok(i) => Event::Play(i),
            Err(err) => return format!("error: {err}"),
        },
        ("stop", _) => Event::Stop,
        ("toggle", _) => Event::Toggle,
        ("volume", level) => match parse_volume(level) {
            Ok(change) => Event::Volume(change),
            Err(err) => return format!("error: {err}"),
        },
        _ => return format!("error: unknown command {command:?}"),
    };
    let _ = events.try_send(event);
    "ok".into()
}

fn run(cfg: Config) -> Result<()> {
    let stations = stations(&cfg)?;
    ensure!(
        !stations.is_empty(),
        "no stations configured; set `groups` or `bookmarks_file`"
    );
    let lock = InstanceLock::acquire(APP)?;
    tray::init_gtk()?;
    let (tx, rx) = tray::channel::<Event>();

    let state_path = dirs::state_dir()
        .context("no state directory")?
        .join(APP)
        .join("state.json");
    let saved: Saved = fs::read_to_string(&state_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let current = stations.iter().position(|s| {
        Some(&s.name) == saved.station.as_ref() && Some(&s.group) == saved.group.as_ref()
    });

    let mut player = Player {
        stations: stations.clone(),
        notifications: cfg.notifications,
        mpv_args: cfg.mpv_args,
        events: tx.clone(),
        state_path,
        current,
        url: None,
        playback: Playback::Stopped,
        title: None,
        volume: saved.volume.unwrap_or(100).clamp(0, 100),
        error: None,
        retries: 0,
        generation: 0,
        mpv: None,
        mpv_ids: 0,
        auto_mute: saved.auto_mute,
        other_audio: false,
        monitor_id: 0,
        monitor: None,
    };
    let mut applet = Applet::new(APP, &Tool::Radio.tray_icons(), player.spec(), tx.clone())?;
    let status = Arc::new(Mutex::new(player.status()));
    let shared = status.clone();
    lock::serve(lock.listener(), move |line| {
        control(line, &stations, &shared, &tx)
    })?;
    tray::drain_actions(rx, move |event| {
        player.handle(event);
        applet.update(player.spec());
        *status.lock().unwrap() = player.status();
        ControlFlow::Continue
    });
    glib::unix_signal_add_local_once(libc::SIGTERM, gtk::main_quit);
    glib::unix_signal_add_local_once(libc::SIGINT, gtk::main_quit);
    gtk::main();
    Ok(())
}

fn load_config(path: Option<PathBuf>) -> Result<Config> {
    Ok(ty_common::config::load::<Config>(APP, path)?.config)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let line = match cli.command.unwrap_or(Mode::Run) {
        Mode::Run => return run(load_config(cli.config)?),
        Mode::List => {
            for station in stations(&load_config(cli.config)?)? {
                println!("{}/{}", station.group, station.name);
            }
            return Ok(());
        }
        Mode::Play { station: None } => "play".to_string(),
        Mode::Play {
            station: Some(name),
        } => format!("play {name}"),
        Mode::Stop => "stop".into(),
        Mode::Toggle => "toggle".into(),
        Mode::Status => "status".into(),
        Mode::Volume { level } => {
            parse_volume(&level).map_err(anyhow::Error::msg)?;
            format!("volume {level}")
        }
    };
    let reply = lock::request(APP, &line)?;
    if let Some(err) = reply.strip_prefix("error: ") {
        bail!("{err}");
    }
    if reply != "ok" {
        println!("{reply}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(group: &str, name: &str) -> Station {
        Station {
            group: group.into(),
            name: name.into(),
            url: String::new(),
        }
    }

    #[test]
    fn finds_stations_by_path_name_or_unique_part() {
        let list = [
            station("Chill", "Groove Salad"),
            station("Chill", "Secret Agent"),
            station("Ragtag", "MashupFM"),
            station("Ragtag", "MashupFM 2"),
        ];
        assert_eq!(find_station(&list, "groove salad"), Ok(0));
        assert_eq!(find_station(&list, "agent"), Ok(1));
        assert_eq!(find_station(&list, "ragtag/mashupfm"), Ok(2));
        assert_eq!(find_station(&list, "MashupFM"), Ok(2));
        assert!(find_station(&list, "mashup").is_err());
        assert!(find_station(&list, "jazz").is_err());
    }

    #[test]
    fn reads_asx_references() {
        let asx = r#"<ASX version="3.0"><Entry><Ref HREF = "http://example.com/live?a=1&amp;b=2" /></Entry></ASX>"#;
        assert_eq!(
            asx_href(asx).as_deref(),
            Some("http://example.com/live?a=1&b=2")
        );
        assert!(is_asx("http://example.com/tunein.php/x/playlist.asx"));
        assert!(is_asx("http://example.com/hitz.ASX?x=1"));
        assert!(!is_asx("http://somafm.com/covers.pls"));
    }

    #[test]
    fn song_prefers_icy_title() {
        assert_eq!(
            song(&json!({"icy-title": "A - B", "title": "x"})).as_deref(),
            Some("A - B")
        );
        assert_eq!(
            song(&json!({"ARTIST": "A", "TITLE": "B"})).as_deref(),
            Some("A - B")
        );
        assert_eq!(song(&json!({"icy-name": "Station"})), None);
    }

    #[test]
    fn parses_volume_changes() {
        assert_eq!(parse_volume("40"), Ok(VolumeChange::Set(40)));
        assert_eq!(parse_volume("+5"), Ok(VolumeChange::By(5)));
        assert_eq!(parse_volume("-10%"), Ok(VolumeChange::By(-10)));
        assert!(parse_volume("loud").is_err());
    }
}
