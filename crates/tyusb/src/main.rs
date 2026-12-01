mod device;
mod menu;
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
    Refresh,
    DrivesChanged,
    Loaded(String, Result<Vec<Device>, String>),
    Policy(String, Device, Choice),
    Volume(u64, storage::Op),
}

fn call(
    bus: &gio::DBusConnection,
    owner: &str,
    method: &str,
    args: glib::Variant,
) -> Result<glib::Variant> {
    Ok(bus.call_sync(
        Some(owner),
        PATH,
        INTERFACE,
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
    let prompts = std::rc::Rc::new(std::cell::RefCell::new(HashMap::<u32, gtk::Window>::new()));
    let old_prompts = prompts.clone();
    let sender = tx.clone();
    proxy.connect_notify_local(Some("g-name-owner"), move |_, _| {
        let disconnected = std::mem::take(&mut *old_prompts.borrow_mut());
        for window in disconnected.into_values() {
            window.close();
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
            if !daemon {
                return;
            }
            if signal == "DevicePolicyApplied" {
                type Event = (u32, u32, String, u32, HashMap<String, String>);
                if let Some((id, target, rule, rule_id, attrs)) = args.get::<Event>() {
                    let old = prompts.borrow_mut().remove(&id);
                    if let Some(window) = old {
                        window.close();
                    }
                    if target != 1 || rule_id != IMPLICIT_RULE {
                        return;
                    }
                    let window = ui::popup(
                        owner.into(),
                        Usb::parse((id, rule)),
                        attrs.get("with-interface").map_or("", String::as_str),
                        &tx,
                    );
                    let weak = std::rc::Rc::downgrade(&prompts);
                    window.connect_destroy(move |closed| {
                        if let Some(prompts) = weak.upgrade() {
                            let mut open = prompts.borrow_mut();
                            if open.get(&id) == Some(closed) {
                                open.remove(&id);
                            }
                        }
                    });
                    prompts.borrow_mut().insert(id, window);
                }
            } else if signal == "DevicePresenceChanged" && args.child_get::<u32>(1) == 3 {
                let old = prompts.borrow_mut().remove(&args.child_get::<u32>(0));
                if let Some(window) = old {
                    window.close();
                }
            }
        },
    );
}

fn main() -> Result<()> {
    glib::set_prgname(Some("tyusb"));
    let cli = Cli::parse();
    let config = ty_common::config::load::<Config>("tyusb", cli.config)?.config;
    if matches!(cli.command, Some(Command::Drives)) {
        gtk::init()?;
        ty_common::appearance::apply_gtk();
        let monitor = gio::VolumeMonitor::get();
        let window = storage::window(&monitor);
        window.connect_destroy(|_| gtk::main_quit());
        window.show_all();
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
    let _lock = daemon
        .then(|| ty_common::lock::InstanceLock::acquire("tyusb"))
        .transpose()?;
    let (tx, rx) = tray::channel();
    let mut table = ui::Table::new(&tx);
    let mut volumes = menu::Volumes::default();
    let mut drives = None;
    let mut applet = None;
    if daemon {
        if config.automount {
            storage::automount(&monitor);
        }
        volumes.refresh(&monitor);
        let sender = tx.clone();
        storage::on_change(&monitor, move |_| {
            let _ = sender.try_send(Action::DrivesChanged);
        });
        applet = Some(tray::Applet::new(
            "tyusb",
            &ty_common::icons::Tool::Usb.tray_icons(),
            menu::spec("", &[], None, &volumes),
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
                            Action::Loaded(name, result)
                        },
                        move |result| {
                            let _ = sender.try_send(result);
                        },
                    );
                } else {
                    owner.clear();
                    shown.clear();
                    error = Some("USBGuard is unavailable".into());
                    table.update(&owner, &shown, error.as_deref());
                }
            }
            Action::Loaded(name, result) => {
                loading = false;
                if proxy.name_owner().as_deref() == Some(&name) {
                    owner = name;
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
                    table.update(&owner, &shown, error.as_deref());
                }
                if std::mem::take(&mut dirty) {
                    let _ = tx.try_send(Action::Refresh);
                }
            }
            Action::Policy(name, device, choice) => {
                let (bus, sender) = (bus.clone(), tx.clone());
                tray::spawn_blocking(
                    move || {
                        apply(
                            &bus,
                            &name,
                            &device,
                            choice != Choice::Block,
                            choice != Choice::Once,
                        )
                    },
                    move |result| {
                        if let Err(e) = result {
                            error_dialog(e);
                        }
                        let _ = sender.try_send(Action::Refresh);
                    },
                );
            }
            Action::Volume(key, op) => volumes.run(key, op, &monitor),
            Action::DrivesChanged => volumes.refresh(&monitor),
            Action::ShowTree => {
                table.window.show_all();
                table.window.present();
            }
            Action::ShowDrives => {
                let window = drives.get_or_insert_with(|| {
                    let w = storage::window(&monitor);
                    w.connect_delete_event(|w, _| {
                        w.hide();
                        glib::Propagation::Stop
                    });
                    w
                });
                window.show_all();
                window.present();
            }
        }
        if let Some(applet) = &mut applet {
            applet.update(menu::spec(&owner, &shown, error.as_deref(), &volumes));
        }
        glib::ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}
