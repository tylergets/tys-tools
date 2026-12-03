use std::{io::ErrorKind, process::Command};

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use ty_common::tray::MenuEntry;

pub type Entry = MenuEntry<Action>;

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    ragtag_socket: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ragtag_socket: "/run/tailscale-personal/tailscaled.sock".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Instance {
    Primary,
    Ragtag,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Overview,
    Refresh,
    Quit,
    LoadProfiles,
    LoadDevices,
    CopyIp(String),
    Tailscale(Instance, bool, Vec<String>),
    Mullvad(Vec<String>),
}

impl Action {
    pub fn perform(&self, cfg: &Config) -> Result<()> {
        match self {
            Self::Tailscale(instance, elevated, args) => {
                tailscale(cfg, *instance, *elevated, args.iter().map(String::as_str))?;
            }
            Self::Mullvad(args) => {
                run("mullvad", args.iter().map(String::as_str))?;
            }
            _ => {}
        }
        Ok(())
    }
}

fn run<'a>(program: &str, args: impl IntoIterator<Item = &'a str>) -> Result<String> {
    let out = Command::new("timeout")
        .args([
            "-k",
            "2",
            if program == "pkexec" { "90" } else { "12" },
            program,
        ])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .with_context(|| format!("starting {program}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!(
            "{program}: {}",
            err.lines()
                .find(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| out.status.to_string())
        );
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}

fn tailscale<'a>(
    cfg: &Config,
    instance: Instance,
    elevated: bool,
    args: impl IntoIterator<Item = &'a str>,
) -> Result<String> {
    let socket = format!("--socket={}", cfg.ragtag_socket);
    let mut prefix = Vec::new();
    if elevated {
        // Never pass a user-PATH-resolved executable to pkexec.
        let binary = ["/run/current-system/sw/bin/tailscale", "/usr/bin/tailscale"]
            .into_iter()
            .find(|p| std::path::Path::new(p).is_file())
            .context("No system tailscale executable")?;
        prefix.push(binary);
    }
    if instance == Instance::Ragtag {
        prefix.push(&socket);
    }
    for arg in args {
        prefix.push(arg);
    }
    run(if elevated { "pkexec" } else { "tailscale" }, prefix)
}

pub fn action(label: &str, action: Action) -> Entry {
    use ty_common::tray::MenuIcon;
    let icon = match action {
        Action::Overview => Some(MenuIcon::Screen),
        Action::Refresh => Some(MenuIcon::Refresh),
        Action::Quit => Some(MenuIcon::Quit),
        Action::CopyIp(_) => Some(MenuIcon::Copy),
        _ => None,
    };
    Entry::Action {
        label: label.into(),
        icon,
        enabled: true,
        action,
    }
}

fn submenu(label: &str, entries: Vec<Entry>) -> Entry {
    Entry::Submenu {
        label: label.into(),
        icon: None,
        entries,
    }
}

#[derive(Deserialize)]
struct Profile {
    id: String,
    nickname: String,
    tailnet: String,
    account: String,
    selected: bool,
}

fn devices(status: &serde_json::Value) -> Entry {
    let peers = status["Peer"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.values());
    let mut rows = Vec::new();
    for (local, peer) in std::iter::once((true, &status["Self"])).chain(peers.map(|p| (false, p))) {
        let ips = peer["TailscaleIPs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str()?.parse::<std::net::IpAddr>().ok());
        let address = ips.min_by_key(|ip| !ip.is_ipv4());
        let name = peer["HostName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                peer["DNSName"]
                    .as_str()
                    .map(|s| s.trim_end_matches('.'))
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_owned)
            .or_else(|| address.map(|ip| ip.to_string()));
        let Some(name) = name else { continue };
        let online = peer["Online"].as_bool().unwrap_or(false);
        let state = if local {
            "This device"
        } else if online {
            "Online"
        } else {
            "Offline"
        };
        let text = format!("{name}  ·  {state}");
        let entry = match address {
            Some(ip) => action(&format!("{text}  ·  {ip}"), Action::CopyIp(ip.to_string())),
            None => Entry::Label(text),
        };
        rows.push(((!local, !online, name.to_lowercase(), address), entry));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    if rows.is_empty() {
        return Entry::Label("No devices reported".into());
    }
    submenu(
        &format!("Devices ({})", rows.len()),
        rows.into_iter().map(|(_, e)| e).collect(),
    )
}

fn tail_menu(
    cfg: &Config,
    instance: Instance,
    request: Option<&Action>,
    interactive: bool,
) -> Entry {
    let label = match instance {
        Instance::Primary => "Tailscale",
        Instance::Ragtag => "ragtag0",
    };
    let restricted = instance == Instance::Ragtag
        && std::fs::metadata(&cfg.ragtag_socket)
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied);
    let tail_action = |label: &str, args: &[&str]| {
        action(
            label,
            Action::Tailscale(
                instance,
                restricted,
                args.iter().map(|s| s.to_string()).collect(),
            ),
        )
    };
    let mut entries = Vec::new();
    if restricted {
        entries.push(Entry::Label("Socket requires administrator access".into()));
        if interactive {
            entries.push(tail_action("Connect…", &["up", "--timeout=10s"]));
            entries.push(tail_action("Disconnect…", &["down"]));
            entries.push(action("Load profiles…", Action::LoadProfiles));
            if request == Some(&Action::LoadDevices) {
                let list = tailscale(cfg, instance, true, ["status", "--json"])
                    .and_then(|s| Ok(devices(&serde_json::from_str(&s)?)));
                entries.push(list.unwrap_or_else(|e| Entry::Label(format!("Devices: {e}"))));
            } else {
                entries.push(action("Load devices…", Action::LoadDevices));
            }
        }
    } else {
        let status = tailscale(cfg, instance, false, ["status", "--json"]).and_then(|s| {
            let json: serde_json::Value = serde_json::from_str(&s)?;
            let state = json["BackendState"]
                .as_str()
                .context("Missing BackendState")?
                .to_owned();
            Ok((state, json))
        });
        match status {
            Ok((state, json)) => {
                entries.push(Entry::Label(state.clone()));
                if interactive && state == "Running" {
                    entries.push(devices(&json));
                }
                if state == "Running" || state == "Starting" {
                    entries.push(tail_action("Disconnect", &["down"]));
                } else {
                    entries.push(tail_action("Connect", &["up", "--timeout=10s"]));
                }
                if let Some(peers) = json["Peer"].as_object() {
                    let mut nodes = Vec::new();
                    let mut selected = json["ExitNodeStatus"].is_object();
                    for peer in peers
                        .values()
                        .filter(|p| p["ExitNodeOption"] == true || p["ExitNode"] == true)
                    {
                        let Some(ip) = peer["TailscaleIPs"].get(0).and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let name = peer["HostName"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(ip);
                        if peer["ExitNode"] == true {
                            entries.push(Entry::Label(format!("Exit node: {name}")));
                            selected = true;
                        } else if peer["Online"] == true {
                            nodes.push((name, ip));
                        }
                    }
                    nodes.sort_unstable();
                    let mut choices = Vec::new();
                    if selected {
                        choices.push(tail_action(
                            "Use direct connection",
                            &["set", "--exit-node="],
                        ));
                    }
                    for (name, ip) in nodes {
                        choices.push(tail_action(name, &["set", &format!("--exit-node={ip}")]));
                    }
                    if !choices.is_empty() {
                        entries.push(submenu("Exit node", choices));
                    }
                }
            }
            Err(e) => return submenu(label, vec![Entry::Label(e.to_string())]),
        }
    }
    if !restricted || request == Some(&Action::LoadProfiles) {
        let profiles = tailscale(cfg, instance, restricted, ["switch", "--list", "--json"])
            .and_then(|s| Ok(serde_json::from_str::<Vec<Profile>>(&s)?));
        match profiles {
            Ok(profiles) => {
                let mut choices = Vec::new();
                for p in profiles {
                    let name = if p.nickname.is_empty() {
                        format!("{} ({})", p.account, p.tailnet)
                    } else {
                        p.nickname
                    };
                    if p.selected {
                        entries.push(Entry::Label(format!("Profile: {name}")));
                    } else {
                        choices.push(tail_action(&name, &["switch", &p.id]));
                    }
                }
                if !choices.is_empty() {
                    entries.push(submenu("Switch profile", choices));
                }
            }
            Err(e) => entries.push(Entry::Label(format!("Profiles: {e}"))),
        }
    }
    submenu(label, entries)
}

fn mullvad_action(label: &str, args: &[&str]) -> Entry {
    action(
        label,
        Action::Mullvad(args.iter().map(|s| s.to_string()).collect()),
    )
}

fn locations(text: &str) -> Vec<Entry> {
    let select = |name: &str, args: &[&str]| {
        let mut command = vec!["relay", "set", "location"];
        command.extend_from_slice(args);
        mullvad_action(name, &command)
    };
    let mut entries = vec![select("Any location", &["any"])];
    let mut country = "";
    let mut city = "";
    for line in text.lines() {
        let Some((name, rest)) = line.trim().split_once(" (") else {
            continue;
        };
        let Some((code, _)) = rest.split_once(')') else {
            continue;
        };
        if !line.starts_with(char::is_whitespace) {
            country = code;
            city = "";
            entries.push(submenu(name, vec![select("Any city", &[country])]));
        } else if code.len() == 3 && code.bytes().all(|b| b.is_ascii_lowercase()) {
            city = code;
            if let Some(Entry::Submenu { entries, .. }) = entries.last_mut() {
                entries.push(submenu(name, vec![select("Any server", &[country, city])]));
            }
        } else if !city.is_empty() && name.starts_with(&format!("{country}-{city}-")) {
            if let Some(Entry::Submenu {
                entries: cities, ..
            }) = entries.last_mut()
            {
                if let Some(Entry::Submenu {
                    entries: servers, ..
                }) = cities.last_mut()
                {
                    servers.push(select(name, &[country, city, name]));
                }
            }
        }
    }
    entries
}

fn credit(text: &str) -> String {
    if text.contains("Not logged in") {
        return "Not logged in".into();
    }
    let Some(expiry) = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Expires at:"))
    else {
        return "Account expiry unavailable".into();
    };
    let expiry = expiry.trim();
    match DateTime::parse_from_str(expiry, "%Y-%m-%d %H:%M:%S%.f %:z") {
        Ok(date) => {
            let left = date.signed_duration_since(Utc::now());
            if left.num_seconds() <= 0 {
                "Account expired".into()
            } else {
                format!(
                    "Time left: {}d {}h {}m",
                    left.num_days(),
                    left.num_hours() % 24,
                    left.num_minutes() % 60
                )
            }
        }
        Err(_) => format!("Expires: {expiry}"),
    }
}

fn mullvad_menu(interactive: bool) -> Entry {
    let mut entries = Vec::new();
    let status = match run("mullvad", ["status"]) {
        Ok(status) => status,
        Err(e) => return submenu("Mullvad", vec![Entry::Label(e.to_string())]),
    };
    for line in status.lines() {
        entries.push(Entry::Label(line.trim().into()));
    }
    if status.starts_with("Disconnected") {
        entries.push(mullvad_action("Connect", &["connect"]));
    } else {
        entries.push(mullvad_action("Disconnect", &["disconnect"]));
        entries.push(mullvad_action("Reconnect", &["reconnect"]));
    }
    entries.push(Entry::Label(match run("mullvad", ["account", "get"]) {
        Ok(s) => credit(&s),
        Err(_) => "Account time unavailable".into(),
    }));
    if let Ok(settings) = run("mullvad", ["relay", "get"]) {
        if let Some(location) = settings
            .lines()
            .find_map(|s| s.trim().strip_prefix("Location:"))
        {
            entries.push(Entry::Label(format!("Preference: {}", location.trim())));
        }
    }
    if interactive {
        entries.push(match run("mullvad", ["relay", "list"]) {
            Ok(s) => submenu("Change location", locations(&s)),
            Err(e) => Entry::Label(format!("Locations: {e}")),
        });
    }
    submenu("Mullvad", entries)
}

pub fn snapshot(cfg: &Config, request: Option<&Action>, interactive: bool) -> Vec<Entry> {
    vec![
        tail_menu(cfg, Instance::Primary, None, interactive),
        tail_menu(cfg, Instance::Ragtag, request, interactive),
        mullvad_menu(interactive),
    ]
}
