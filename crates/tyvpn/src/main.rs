mod overview;
mod vpn;

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::mpsc, thread, time::Duration};

use anyhow::Result;
use clap::{Parser, ValueEnum};
use gtk::glib::{self, ControlFlow};
use ty_common::{
    config,
    icons::Tool,
    lock::InstanceLock,
    tray::{self, Applet, IconState, MenuEntry, TraySpec},
};
use vpn::{Action, Config, Entry};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(value_enum, default_value = "run")]
    command: Mode,
}

#[derive(Clone, ValueEnum)]
enum Mode {
    Run,
    Status,
}

fn spec(mut entries: Vec<Entry>, busy: bool) -> TraySpec<Action> {
    for entry in &mut entries {
        if let Entry::Submenu { label, entries, .. } = entry {
            if let Some(Entry::Label(first)) = entries.first() {
                *label = format!("{label}  ·  {}", overview::state(first).0);
            }
        }
    }
    entries.insert(0, MenuEntry::Separator);
    entries.insert(0, vpn::action("VPN overview", Action::Overview));
    entries.push(MenuEntry::Separator);
    entries.push(vpn::action("Refresh", Action::Refresh));
    entries.push(vpn::action("Quit", Action::Quit));
    TraySpec {
        icon: if busy {
            IconState::Busy
        } else {
            IconState::Normal
        },
        title: "tyvpn".into(),
        menu: entries,
        click_action: Some(Action::Refresh),
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = config::load::<Config>("tyvpn", cli.config)?.config;
    if matches!(cli.command, Mode::Status) {
        for entry in vpn::snapshot(&cfg, None, false) {
            if let Entry::Submenu { label, entries, .. } = entry {
                println!("{label}");
                for line in entries {
                    if let Entry::Label(text) = line {
                        println!("  {text}");
                    }
                }
            }
        }
        return Ok(());
    }
    let _lock = InstanceLock::acquire("tyvpn")?;
    tray::init_gtk()?;
    let (tx, rx) = tray::channel();
    let loading = || spec(vec![Entry::Label("Refreshing…".into())], true);
    let mut app = Applet::new("tyvpn", &Tool::Vpn.tray_icons(), loading(), tx.clone())?;
    let overview = Rc::new(overview::Overview::new(tx.clone())?);
    overview.update(&[Entry::Label("Refreshing…".into())]);
    let view = overview.clone();
    let (work, requests) = mpsc::channel::<Action>();
    let (done, menus) = tray::channel();
    thread::spawn(move || {
        for request in requests {
            let error = request.perform(&cfg).err();
            let mut menu = vpn::snapshot(&cfg, Some(&request), true);
            if let Some(error) = error {
                menu.insert(0, Entry::Label(format!("{error:#}")));
            }
            if done.send_blocking(menu).is_err() {
                break;
            }
        }
    });
    let pending = Rc::new(Cell::new(0usize));
    let remaining = pending.clone();
    let mut last = Vec::new();
    tray::drain_actions(menus, move |menu| {
        remaining.set(remaining.get() - 1);
        if menu != last {
            view.update(&menu);
            last.clone_from(&menu);
        }
        app.update(spec(menu, remaining.get() != 0));
        ControlFlow::Continue
    });
    tx.try_send(Action::Refresh)?;
    glib::timeout_add_local(Duration::from_secs(60), move || {
        let _ = tx.try_send(Action::Refresh);
        ControlFlow::Continue
    });
    tray::drain_actions(rx, move |request| {
        if let Action::CopyIp(ip) = &request {
            if let Err(e) = ty_common::clipboard::set_text(ip) {
                ty_common::notify::notify(
                    "tyvpn",
                    "Could not copy IP address",
                    &e.to_string(),
                    Duration::from_secs(4),
                );
            }
            return ControlFlow::Continue;
        }
        if request == Action::Overview {
            overview.show();
            return ControlFlow::Continue;
        }
        if request == Action::Quit {
            gtk::main_quit();
            return ControlFlow::Break;
        }
        if (request != Action::Refresh || pending.get() == 0) && work.send(request).is_ok() {
            pending.set(pending.get() + 1);
        }
        ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}
