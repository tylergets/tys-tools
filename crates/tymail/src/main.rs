use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use gtk::glib;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use ty_common::icons::Tool;
use ty_common::lock::{self, InstanceLock};
use ty_common::tray::{self, Applet, IconState, MenuEntry, MenuIcon, TraySpec};

const APP: &str = "tymail";

#[derive(Parser)]
#[command(version, about = "Multi-account IMAP inbox tray")]
struct Cli {
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Mode>,
}

#[derive(Subcommand)]
enum Mode {
    Run,
    /// Current unread count, or offline if no account is reachable.
    Status,
    /// Cached accounts and their newest unread messages as JSON.
    List,
    Refresh,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    accounts: BTreeMap<String, Account>,
    #[serde(default = "interval")]
    poll_seconds: u64,
}
fn interval() -> u64 {
    60
}
fn port() -> u16 {
    993
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Account {
    server: String,
    user: String,
    password_file: PathBuf,
    #[serde(default = "port")]
    port: u16,
    webmail_url: String,
    #[serde(default)]
    message_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Message {
    uid: u64,
    label: String,
    url: String,
    reply: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Snapshot {
    validity: u64,
    newest: u64,
    count: usize,
    messages: Vec<Message>,
}

#[derive(Default, Serialize)]
struct Inbox {
    snapshot: Option<Snapshot>,
    error: Option<String>,
    webmail: String,
    #[serde(skip)]
    watermark: Option<(u64, u64)>,
}

type Inboxes = BTreeMap<String, Inbox>;

#[derive(Clone, PartialEq)]
enum Event {
    Update(String, Result<Snapshot, String>),
    Open(String),
    Unsubscribe(String, u64, u64),
    ToggleMute,
    Refresh,
}

fn fetch<T: DeserializeOwned>(account: &Account, selection: &[u64]) -> Result<T> {
    let mut child = Command::new("python3")
        .args(["-I", "-c", include_str!("imap.py")])
        .args(selection.iter().map(u64::to_string))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    serde_json::to_writer(child.stdin.take().unwrap(), account)?;
    let output = child.wait_with_output()?;
    ensure!(output.status.success(), "Could not check inbox");
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn action(label: impl Into<String>, action: Event) -> MenuEntry<Event> {
    MenuEntry::Action {
        label: label.into(),
        icon: match &action {
            Event::Refresh => Some(MenuIcon::Refresh),
            Event::ToggleMute => Some(MenuIcon::Settings),
            _ => None,
        },
        enabled: true,
        action,
    }
}

fn count(inboxes: &Inboxes) -> Option<usize> {
    let mut online = inboxes
        .values()
        .filter(|i| i.error.is_none())
        .filter_map(|i| i.snapshot.as_ref())
        .peekable();
    online.peek()?;
    Some(online.map(|s| s.count).sum())
}

fn spec(inboxes: &Inboxes, muted: bool) -> TraySpec<Event> {
    let mut menu = Vec::new();
    for (name, inbox) in inboxes {
        let status = match (&inbox.error, &inbox.snapshot) {
            (Some(_), _) => "Offline".into(),
            (_, Some(s)) => format!("{} unread", s.count),
            _ => "Checking…".into(),
        };
        menu.push(action(
            format!("{name} · {status}"),
            Event::Open(inbox.webmail.clone()),
        ));
        if let Some(s) = &inbox.snapshot {
            for m in &s.messages {
                let mut entries = vec![action("Open in webmail", Event::Open(m.url.clone()))];
                if let Some(url) = &m.reply {
                    entries.push(action("Reply", Event::Open(url.clone())));
                }
                entries.push(action(
                    "Unsubscribe",
                    Event::Unsubscribe(name.clone(), s.validity, m.uid),
                ));
                menu.push(MenuEntry::Submenu {
                    label: m.label.clone(),
                    icon: None,
                    entries,
                });
            }
        }
        menu.push(MenuEntry::Separator);
    }
    menu.push(action("Check now", Event::Refresh));
    menu.push(action(
        if muted {
            "Unmute notifications"
        } else {
            "Mute notifications"
        },
        Event::ToggleMute,
    ));
    let count = count(inboxes);
    TraySpec {
        icon: if count.unwrap_or_default() > 0 {
            IconState::Attention
        } else {
            IconState::Normal
        },
        title: count.map_or_else(|| "Mail".into(), |n| format!("Mail · {n} unread")),
        menu,
        click_action: Some(Event::Refresh),
    }
}

fn update(inbox: &mut Inbox, name: &str, result: Result<Snapshot, String>, muted: bool) {
    match result {
        Err(error) => inbox.error = Some(error),
        Ok(s) => {
            let previous = inbox
                .watermark
                .filter(|(validity, _)| *validity == s.validity)
                .map(|(_, uid)| uid);
            if let Some(uid) = previous {
                if let Some(message) = s.messages.first().filter(|m| m.uid > uid && !muted) {
                    let body = glib::markup_escape_text(&message.label);
                    ty_common::notify::notify(
                        APP,
                        &format!("New mail · {name}"),
                        &body,
                        Duration::from_secs(8),
                    );
                }
            }
            inbox.watermark = Some((s.validity, s.newest.max(previous.unwrap_or_default())));
            inbox.snapshot = Some(s);
            inbox.error = None;
        }
    }
}

fn run(config: Config) -> Result<()> {
    ensure!(
        !config.accounts.is_empty(),
        "configure at least one account"
    );
    ensure!(
        config.poll_seconds >= 10,
        "poll_seconds must be at least 10"
    );
    let lock = InstanceLock::acquire(APP)?;
    tray::init_gtk()?;
    let state_dir = dirs::state_dir().context("no state directory")?.join(APP);
    fs::create_dir_all(&state_dir)?;
    let mute_file = state_dir.join("muted");
    let mut muted = mute_file.try_exists()?;
    let (tx, rx) = tray::channel();
    let mut workers = Vec::new();
    let mut inboxes = Inboxes::new();
    let mut accounts = BTreeMap::new();
    for (name, account) in config.accounts {
        let account = Arc::new(account);
        accounts.insert(name.clone(), account.clone());
        ensure!(
            account.webmail_url.starts_with("https://"),
            "{name}: webmailUrl must start with https://"
        );
        ensure!(
            account
                .message_url
                .as_ref()
                .is_none_or(|url| url.starts_with("https://")),
            "{name}: messageUrl must start with https://"
        );
        inboxes.insert(
            name.clone(),
            Inbox {
                webmail: account.webmail_url.clone(),
                ..Inbox::default()
            },
        );
        let (wake, wait) = mpsc::sync_channel(1);
        workers.push(wake);
        let tx = tx.clone();
        thread::spawn(move || loop {
            let result = fetch(&account, &[]).map_err(|e| {
                eprintln!("{name}: {e}");
                e.to_string()
            });
            if tx
                .send_blocking(Event::Update(name.clone(), result))
                .is_err()
                || matches!(
                    wait.recv_timeout(Duration::from_secs(config.poll_seconds)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                )
            {
                break;
            }
        });
    }
    let mut applet = Applet::new(
        APP,
        &Tool::Mail.tray_icons(),
        spec(&inboxes, muted),
        tx.clone(),
    )?;
    let shared = Arc::new(Mutex::new(inboxes));
    let state = shared.clone();
    lock::serve(lock.listener(), move |cmd| {
        let state = state.lock().unwrap();
        match cmd {
            "status" => count(&state).map_or_else(|| "offline".into(), |n| n.to_string()),
            "list" => serde_json::to_string(&*state).unwrap(),
            "refresh" => {
                let _ = tx.try_send(Event::Refresh);
                "ok".into()
            }
            _ => "unknown command".into(),
        }
    })?;
    tray::drain_actions(rx, move |event| {
        let mut inboxes = shared.lock().unwrap();
        match event {
            Event::Update(name, result) => {
                update(inboxes.get_mut(&name).unwrap(), &name, result, muted)
            }
            Event::Refresh => {
                for wake in &workers {
                    let _ = wake.try_send(());
                }
            }
            Event::Open(url) => {
                if let Err(e) = Command::new("xdg-open").arg(url).spawn() {
                    eprintln!("xdg-open: {e}");
                }
            }
            Event::Unsubscribe(name, validity, uid) => {
                let account = accounts[&name].clone();
                thread::spawn(move || {
                    let message = match fetch::<Option<String>>(&account, &[validity, uid]) {
                        Ok(Some(url)) => match Command::new("xdg-open").arg(url).status() {
                            Ok(status) if status.success() => return,
                            _ => "Could not open the unsubscribe link.",
                        },
                        Ok(None) => "No unsubscribe link found.",
                        Err(_) => "Could not retrieve the message.",
                    };
                    ty_common::notify::notify(APP, "Unsubscribe", message, Duration::from_secs(8));
                });
            }
            Event::ToggleMute => {
                let saved = if muted {
                    fs::remove_file(&mute_file)
                } else {
                    fs::write(&mute_file, "")
                };
                match saved {
                    Ok(()) => muted = !muted,
                    Err(e) => eprintln!("saving mute: {e}"),
                }
            }
        }
        let next = spec(&inboxes, muted);
        drop(inboxes);
        applet.update(next);
        glib::ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let command = match cli.command.unwrap_or(Mode::Run) {
        Mode::Run => return run(ty_common::config::load_required(APP, cli.config)?.config),
        Mode::List => "list",
        Mode::Status => "status",
        Mode::Refresh => "refresh",
    };
    println!("{}", lock::request(APP, command)?);
    Ok(())
}
