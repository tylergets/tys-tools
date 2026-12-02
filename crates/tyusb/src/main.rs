mod device;
mod menu;
mod rules;
mod storage;
mod ui;

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use device::Usb;
use gtk::{gio, glib, prelude::*};
use std::{collections::HashMap, path::PathBuf};
use ty_common::tray::{self, MenuIcon};

const SERVICE: &str = "org.usbguard1";
const PATH: &str = "/org/usbguard1/Devices";
const INTERFACE: &str = "org.usbguard.Devices1";
const IMPLICIT_RULE: u32 = u32::MAX - 1;
type Device = (u32, String);
type Sender = tray::Sender<Action>;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// Watch USBGuard and manage removable storage from the tray.
    Run,
    /// Print the USB device tree and USBGuard IDs.
    Devices,
    /// Open the graphical USB device tree.
    Gui,
    /// List saved USBGuard policy rules, including disconnected devices.
    Rules,
    /// Remove a saved policy rule by rule ID (from `tyusb rules`).
    Forget { rule_id: u32 },
    /// Authorize a connected device by USBGuard ID.
    #[command(visible_alias = "allow")]
    Approve(DeviceArgs),
    /// Block a connected device by USBGuard ID.
    #[command(visible_alias = "block")]
    Deny(DeviceArgs),
    /// Mount, open, unmount or eject removable storage.
    Drives,
}
#[derive(clap::Args)]
struct DeviceArgs {
    id: u32,
    /// Save the decision for future connections.
    #[arg(short = 'p', long)]
    permanent: bool,
}
#[derive(serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    automount: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self { automount: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    Block,
    Once,
    Allow,
}
impl Choice {
    const ALL: [Self; 3] = [Self::Block, Self::Allow, Self::Once];
    fn label(self) -> &'static str {
        match self {
            Self::Block => "Always block",
            Self::Once => "Allow once",
            Self::Allow => "Always allow",
        }
    }
    fn menu_icon(self) -> MenuIcon {
        match self {
            Self::Block => MenuIcon::Block,
            Self::Once => MenuIcon::Timer,
            Self::Allow => MenuIcon::Allow,
        }
    }
    fn icon(self) -> &'static str {
        self.menu_icon().name()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    ShowTree,
    ShowDrives,
    ShowRules,
    ConfirmForget(String, Device),
    Forget(String, Device),
    Decision(String, u32, bool),
    Refresh,
    DrivesChanged,
    Loaded(
        String,
        Result<Vec<Device>, String>,
        Result<Vec<Device>, String>,
    ),
    Policy(String, Vec<Device>, Choice),
    Volume(u64, storage::Op),
}

fn call(
    bus: &gio::DBusConnection,
    owner: &str,
    method: &str,
    args: glib::Variant,
) -> Result<glib::Variant> {
    let (path, interface) = match method {
        "listRules" | "removeRule" => ("/org/usbguard1/Policy", "org.usbguard.Policy1"),
        _ => (PATH, INTERFACE),
    };
    Ok(bus.call_sync(
        Some(owner),
        path,
        interface,
        method,
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )?)
}
fn devices(bus: &gio::DBusConnection, owner: &str) -> Result<Vec<Device>> {
    let reply = call(bus, owner, "listDevices", ("match",).to_variant())?;
    Ok(reply
        .get::<(Vec<Device>,)>()
        .context("Invalid USBGuard device list")?
        .0)
}
fn apply(
    bus: &gio::DBusConnection,
    owner: &str,
    device: &Device,
    allow: bool,
    permanent: bool,
) -> Result<()> {
    ensure!(
        devices(bus, owner)?.contains(device),
        "Device disconnected or changed"
    );
    call(
        bus,
        owner,
        "applyDevicePolicy",
        (device.0, u32::from(!allow), permanent).to_variant(),
    )?;
    Ok(())
}
fn error_dialog(error: anyhow::Error) {
    let dialog = gtk::MessageDialog::builder()
        .title("tyusb")
        .message_type(gtk::MessageType::Error)
        .text("Device request failed")
        .secondary_text(format!("{error:#}"))
        .buttons(gtk::ButtonsType::Close)
        .build();
    dialog.connect_response(|d, _| d.close());
    dialog.show();
}

fn watch(bus: &gio::DBusConnection, proxy: &gio::DBusProxy, daemon: bool, tx: &Sender) {
    // A device can be removed or handled in the tray/CLI while its popup is open.
    let prompts = std::rc::Rc::new(std::cell::RefCell::new(HashMap::<
        device::PromptKey,
        ui::Popup,
    >::new()));
    let old_prompts = prompts.clone();
    let sender = tx.clone();
    proxy.connect_notify_local(Some("g-name-owner"), move |_, _| {
        let disconnected = std::mem::take(&mut *old_prompts.borrow_mut());
        for popup in disconnected.into_values() {
            popup.window.close();
        }
        let _ = sender.try_send(Action::Refresh);
    });
    let tx = tx.clone();
    bus.signal_subscribe(
        Some(SERVICE),
        Some(INTERFACE),
        None,
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, owner, _, _, signal, args| {
            let _ = tx.try_send(Action::Refresh);
            let (id, pending) = if signal == "DevicePolicyApplied" {
                type Event = (u32, u32, String, u32, HashMap<String, String>);
                let Some((id, target, rule, rule_id, mut attrs)) = args.get::<Event>() else {
                    return;
                };
                let pending = (target == 1 && rule_id == IMPLICIT_RULE).then(|| {
                    (
                        Usb::parse((id, rule)),
                        attrs.remove("with-interface").unwrap_or_default(),
                    )
                });
                (id, pending)
            } else if signal == "DevicePresenceChanged" && args.child_get::<u32>(1) == 3 {
                (args.child_get::<u32>(0), None)
            } else {
                return;
            };
            let _ = tx.try_send(Action::Decision(owner.into(), id, pending.is_some()));
            if !daemon {
                return;
            }
            let key = pending.as_ref().map(|(d, _)| d.prompt_key());
            let empty = prompts.borrow().iter().find_map(|(k, popup)| {
                (Some(*k) != key && popup.contains(id) && popup.remove(id)).then_some(*k)
            });
            if let Some(k) = empty {
                let old = prompts.borrow_mut().remove(&k).unwrap();
                old.window.close();
            }
            if let Some((device, interfaces)) = pending {
                let key = device.prompt_key();
                let mut open = prompts.borrow_mut();
                let popup = open.entry(key).or_insert_with(|| {
                    let popup = ui::Popup::new(owner.into(), &tx);
                    let weak = std::rc::Rc::downgrade(&prompts);
                    popup.window.connect_destroy(move |_| {
                        if let Some(prompts) = weak.upgrade() {
                            prompts.borrow_mut().remove(&key);
                        }
                    });
                    popup
                });
                popup.insert(device, &interfaces);
            }
        },
    );
}

fn main() -> Result<()> {
    glib::set_prgname(Some("tyusb"));
    let cli = Cli::parse();
    let config = ty_common::config::load::<Config>("tyusb", cli.config)?.config;
    let launch = match cli.command {
        None | Some(Command::Gui) => Some("gui"),
        Some(Command::Drives) => Some("drives"),
        _ => None,
    };
    if let Some(command) = launch {
        if ty_common::lock::request("tyusb", command).is_ok_and(|reply| reply == "ok") {
            return Ok(());
        }
    }
    let (tx, rx) = tray::channel();
    let removals = storage::Removals::new(&tx);
    if matches!(cli.command, Some(Command::Drives)) {
        gtk::init()?;
        ty_common::appearance::apply_gtk();
        let monitor = gio::VolumeMonitor::get();
        let view = storage::DriveWindow::new(&monitor, &removals);
        view.window.connect_destroy(|_| gtk::main_quit());
        view.window.show_all();
        storage::on_change(&monitor, move |_| {
            let _ = tx.try_send(Action::DrivesChanged);
        });
        tray::drain_actions(rx, move |_| {
            view.refresh(&monitor, &removals);
            glib::ControlFlow::Continue
        });
        gtk::main();
        return Ok(());
    }
    let daemon = matches!(cli.command, Some(Command::Run));
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)?;
    let proxy = gio::DBusProxy::new_sync(
        &bus,
        gio::DBusProxyFlags::NONE,
        None,
        Some(SERVICE),
        PATH,
        INTERFACE,
        gio::Cancellable::NONE,
    )?;
    if let Some(command @ (Command::Rules | Command::Forget { .. })) = &cli.command {
        let name = proxy
            .name_owner()
            .context("USBGuard D-Bus bridge is unavailable")?;
        let saved = rules::list(&bus, &name)?;
        if let Command::Forget { rule_id } = command {
            let rule = saved
                .iter()
                .find(|r| r.0 == *rule_id)
                .context("No such saved rule")?;
            rules::forget(&bus, &name, rule)?;
            let _ = ty_common::lock::request("tyusb", "refresh");
            println!("Forgot rule {rule_id}");
        } else {
            for (id, text) in saved {
                println!("{id}: {text}");
            }
        }
        return Ok(());
    }
    if let Some(command @ (Command::Devices | Command::Approve(_) | Command::Deny(_))) =
        &cli.command
    {
        let owner = proxy
            .name_owner()
            .context("USBGuard D-Bus bridge is unavailable")?;
        let rows = devices(&bus, &owner)?;
        match command {
            Command::Approve(args) | Command::Deny(args) => {
                let raw = rows
                    .into_iter()
                    .find(|d| d.0 == args.id)
                    .with_context(|| format!("No connected USB device with ID {}", args.id))?;
                let allow = matches!(command, Command::Approve(_));
                apply(&bus, &owner, &raw, allow, args.permanent)?;
                println!(
                    "{} {} ({})",
                    if allow { "Allowed" } else { "Blocked" },
                    Usb::parse(raw).name,
                    if args.permanent {
                        "permanent"
                    } else {
                        "this connection"
                    }
                );
            }
            _ => device::print_tree(&rows.into_iter().map(Usb::parse).collect::<Vec<_>>()),
        }
        return Ok(());
    }
    gtk::init()?;
    ty_common::appearance::apply_gtk();
    let monitor = gio::VolumeMonitor::get();
    let lock = daemon
        .then(|| ty_common::lock::InstanceLock::acquire("tyusb"))
        .transpose()?;
    let mut table = ui::Table::new(&tx);
    let saved = rules::View::new(&tx);
    saved.window.connect_delete_event(|w, _| {
        w.hide();
        glib::Propagation::Stop
    });
    let mut state = rules::State::default();
    let mut volumes = menu::Volumes::default();
    let mut drives = None;
    let mut applet = None;
    if let Some(lock) = &lock {
        let sender = tx.clone();
        ty_common::lock::serve(lock.listener(), move |command| {
            let action = match command {
                "gui" => Action::ShowTree,
                "refresh" => Action::Refresh,
                "drives" => Action::ShowDrives,
                _ => return "unknown command".into(),
            };
            if sender.try_send(action).is_ok() {
                "ok".into()
            } else {
                "unavailable".into()
            }
        })?;
        if config.automount {
            storage::automount(&monitor, &removals);
        }
        volumes.refresh(&monitor);
        let sender = tx.clone();
        storage::on_change(&monitor, move |_| {
            let _ = sender.try_send(Action::DrivesChanged);
        });
        applet = Some(tray::Applet::new(
            "tyusb",
            &ty_common::icons::Tool::Usb.tray_icons(),
            menu::spec("", &[], None, &volumes, &state, &removals),
            tx.clone(),
        )?);
        table.window.connect_delete_event(|w, _| {
            w.hide();
            glib::Propagation::Stop
        });
    } else {
        table.window.connect_destroy(|_| gtk::main_quit());
        table.window.show_all();
    }
    watch(&bus, &proxy, daemon, &tx);
    tx.try_send(Action::Refresh)?;
    let mut owner = String::new();
    let mut shown = Vec::new();
    let mut error = None;
    let mut loading = false;
    let mut dirty = false;
    tray::drain_actions(rx, move |action| {
        match action {
            Action::Refresh => {
                if loading {
                    dirty = true;
                } else if let Some(name) = proxy.name_owner() {
                    loading = true;
                    let (bus, name, sender) = (bus.clone(), name.to_string(), tx.clone());
                    tray::spawn_blocking(
                        move || {
                            let result = devices(&bus, &name).map_err(|e| format!("{e:#}"));
                            let rules = rules::list(&bus, &name).map_err(|e| format!("{e:#}"));
                            Action::Loaded(name, result, rules)
                        },
                        move |result| {
                            let _ = sender.try_send(result);
                        },
                    );
                } else {
                    owner.clear();
                    shown.clear();
                    error = Some("USBGuard is unavailable".into());
                    state = rules::State::default();
                    state.error = error.clone();
                    saved.update(&owner, &[], error.as_deref());
                    table.update(&owner, &shown, error.as_deref(), &state);
                }
            }
            Action::Loaded(name, result, policy) => {
                loading = false;
                if proxy.name_owner().as_deref() == Some(&name) {
                    owner = name;
                    state.reset_owner(&owner);
                    match policy {
                        Ok(rows) => {
                            state.rules = rows.into_iter().map(Usb::parse).collect();
                            state.error = None;
                        }
                        Err(e) => {
                            state.rules.clear();
                            state.error = Some(e);
                        }
                    }
                    saved.update(&owner, &state.rules, state.error.as_deref());
                    match result {
                        Ok(raw) => {
                            shown = raw.into_iter().map(Usb::parse).collect();
                            error = None;
                        }
                        Err(message) => {
                            shown.clear();
                            error = Some(message);
                        }
                    }
                    table.update(&owner, &shown, error.as_deref(), &state);
                }
                if std::mem::take(&mut dirty) {
                    let _ = tx.try_send(Action::Refresh);
                }
            }
            Action::Policy(name, batch, choice) => {
                let (bus, sender) = (bus.clone(), tx.clone());
                tray::spawn_blocking(
                    move || {
                        let mut errors = Vec::new();
                        for device in batch {
                            if let Err(error) = apply(
                                &bus,
                                &name,
                                &device,
                                choice != Choice::Block,
                                choice != Choice::Once,
                            ) {
                                errors.push(format!("Device {}: {error:#}", device.0));
                            }
                        }
                        ensure!(errors.is_empty(), "{}", errors.join("\n"));
                        Ok(())
                    },
                    move |result| {
                        if let Err(e) = result {
                            error_dialog(e);
                        }
                        let _ = sender.try_send(Action::Refresh);
                    },
                );
            }
            Action::Decision(name, id, pending) => state.record(name, id, pending),
            Action::Volume(key, op) => volumes.run(key, op, &monitor, &removals),
            Action::DrivesChanged => {
                volumes.refresh(&monitor);
                if let Some(view) = &drives {
                    storage::DriveWindow::refresh(view, &monitor, &removals);
                }
            }
            Action::ShowRules => {
                saved.window.show_all();
                saved.window.present();
                let _ = tx.try_send(Action::Refresh);
            }
            Action::ConfirmForget(name, rule) => {
                rules::confirm(&table.window, name, rule, tx.clone())
            }
            Action::Forget(name, rule) => {
                let (bus, sender) = (bus.clone(), tx.clone());
                tray::spawn_blocking(
                    move || rules::forget(&bus, &name, &rule),
                    move |result| {
                        if let Err(e) = result {
                            error_dialog(e);
                        }
                        let _ = sender.try_send(Action::Refresh);
                    },
                );
            }
            Action::ShowTree => {
                table.window.show_all();
                table.window.present();
                let _ = tx.try_send(Action::Refresh);
            }
            Action::ShowDrives => {
                let window = drives.get_or_insert_with(|| {
                    let w = storage::DriveWindow::new(&monitor, &removals);
                    w.window.connect_delete_event(|w, _| {
                        w.hide();
                        glib::Propagation::Stop
                    });
                    w
                });
                window.window.show_all();
                window.window.present();
            }
        }
        if let Some(applet) = &mut applet {
            applet.update(menu::spec(
                &owner,
                &shown,
                error.as_deref(),
                &volumes,
                &state,
                &removals,
            ));
        }
        glib::ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}
