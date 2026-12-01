mod storage;

use std::{collections::HashMap, path::PathBuf};

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use gtk::{gio, glib, prelude::*, ResponseType};

const SERVICE: &str = "org.usbguard1";
const PATH: &str = "/org/usbguard1/Devices";
const INTERFACE: &str = "org.usbguard.Devices1";
// USBGuard's Rule::ImplicitID: no configured rule matched.
const IMPLICIT_RULE: u32 = u32::MAX - 1;
const ALLOW: u32 = 0;
const BLOCK: u32 = 1;
type Device = (u32, String);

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
    /// Prompt when USBGuard blocks an unknown device.
    Run,
    /// Review connected devices.
    Devices,
    /// Mount, open, unmount or eject removable storage.
    Drives,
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
    let (devices,) = reply
        .get::<(Vec<Device>,)>()
        .context("Invalid USBGuard device list")?;
    Ok(devices)
}

fn apply(
    bus: &gio::DBusConnection,
    owner: &str,
    device: &Device,
    target: u32,
    permanent: bool,
) -> Result<()> {
    // A prompt can outlive a device or a policy change. Re-read from the same
    // bridge instance before acting on its numeric device ID.
    ensure!(
        devices(bus, owner)?.contains(device),
        "Device disconnected or changed"
    );
    call(
        bus,
        owner,
        "applyDevicePolicy",
        (device.0, target, permanent).to_variant(),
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
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.show();
}

fn policy_dialog(title: &str, detail: &str) -> gtk::MessageDialog {
    let dialog = gtk::MessageDialog::builder()
        .title("tyusb")
        .text(title)
        .secondary_text(detail)
        .build();
    dialog.add_button("Dismiss", ResponseType::Cancel);
    dialog.add_button("Always block", ResponseType::Other(1));
    dialog.add_button("Allow once", ResponseType::Other(2));
    dialog.add_button("Always allow", ResponseType::Other(3));
    dialog.set_default_response(ResponseType::Cancel);
    dialog
}

fn decision(response: ResponseType) -> Option<(u32, bool)> {
    match response {
        ResponseType::Other(1) => Some((BLOCK, true)),
        ResponseType::Other(2) => Some((ALLOW, false)),
        ResponseType::Other(3) => Some((ALLOW, true)),
        _ => None,
    }
}

fn prompt(bus: gio::DBusConnection, owner: String, device: Device, detail: &str) {
    let dialog = policy_dialog("USB device blocked", detail);
    dialog.connect_response(move |dialog, response| {
        dialog.close();
        if let Some((target, permanent)) = decision(response) {
            if let Err(error) = apply(&bus, &owner, &device, target, permanent) {
                error_dialog(error);
            }
        }
    });
    dialog.show();
}

fn watch(bus: &gio::DBusConnection) {
    bus.signal_subscribe(
        Some(SERVICE),
        Some(INTERFACE),
        Some("DevicePolicyApplied"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        |bus, sender, _, _, _, args| {
            type Event = (u32, u32, String, u32, HashMap<String, String>);
            let Some((id, BLOCK, rule, IMPLICIT_RULE, attributes)) = args.get::<Event>() else {
                return;
            };
            let detail = ["name", "id", "serial", "via-port", "with-interface"]
                .iter()
                .filter_map(|key| {
                    attributes
                        .get(*key)
                        .filter(|s| !s.is_empty())
                        .map(|value| format!("{key}: {value}"))
                })
                .collect::<Vec<_>>()
                .join("\n");
            prompt(bus.clone(), sender.to_owned(), (id, rule), &detail);
        },
    );
}

fn review(bus: &gio::DBusConnection, proxy: &gio::DBusProxy) -> Result<()> {
    let owner = proxy
        .name_owner()
        .context("USBGuard D-Bus bridge is not running")?;
    let dialog = gtk::Dialog::with_buttons(
        Some("USBGuard devices"),
        None::<&gtk::Window>,
        gtk::DialogFlags::empty(),
        &[
            ("Close", ResponseType::Close),
            ("Refresh", ResponseType::Other(1)),
            ("Review", ResponseType::Ok),
        ],
    );
    let list = gtk::ComboBoxText::new();
    list.set_margin_start(12);
    list.set_margin_end(12);
    dialog.content_area().add(&list);
    loop {
        let devices = devices(bus, &owner)?;
        list.remove_all();
        for (id, rule) in &devices {
            // The leading fields identify the device; show the complete rule on review.
            list.append_text(&format!(
                "{id}: {}",
                rule.split(" hash \"").next().unwrap_or(rule)
            ));
        }
        if devices.is_empty() {
            list.append_text("No connected USB devices");
        }
        list.set_active(Some(0));
        dialog.set_response_sensitive(ResponseType::Ok, !devices.is_empty());
        dialog.show_all();
        match dialog.run() {
            ResponseType::Other(1) => continue,
            ResponseType::Ok => {
                if let Some(device) = list.active().and_then(|i| devices.get(i as usize)) {
                    let policy = policy_dialog("USB device policy", &device.1);
                    policy.set_transient_for(Some(&dialog));
                    let response = policy.run();
                    policy.close();
                    if let Some((target, permanent)) = decision(response) {
                        if let Err(error) = apply(bus, &owner, device, target, permanent) {
                            let failure = gtk::MessageDialog::builder()
                                .transient_for(&dialog)
                                .text("Device request failed")
                                .secondary_text(format!("{error:#}"))
                                .buttons(gtk::ButtonsType::Close)
                                .build();
                            failure.run();
                            failure.close();
                        }
                    }
                }
            }
            _ => break,
        }
    }
    dialog.close();
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = ty_common::config::load::<Config>("tyusb", cli.config)?.config;
    gtk::init()?;
    ty_common::appearance::apply_gtk();
    let monitor = gio::VolumeMonitor::get();
    if matches!(cli.command, Some(Command::Drives)) {
        let window = storage::window(&monitor);
        window.connect_destroy(|_| gtk::main_quit());
        window.show_all();
        gtk::main();
        return Ok(());
    }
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
    match cli.command.unwrap_or(Command::Devices) {
        Command::Run => {
            let _lock = ty_common::lock::InstanceLock::acquire("tyusb")?;
            watch(&bus);
            if let Err(error) = devices(&bus, SERVICE) {
                eprintln!("Cannot read USBGuard devices: {error:#}");
            }
            if config.automount {
                storage::automount(&monitor);
            }
            let window = storage::window(&monitor);
            window.connect_delete_event(|window, _| {
                window.hide();
                glib::Propagation::Stop
            });
            use ty_common::tray::{self, MenuEntry, MenuIcon};
            let spec = tray::TraySpec {
                icon: tray::IconState::Normal,
                title: "tyusb".into(),
                menu: vec![
                    MenuEntry::Action {
                        label: "Removable drives".into(),
                        icon: Some(MenuIcon::Folder),
                        enabled: true,
                        action: "drives",
                    },
                    MenuEntry::Action {
                        label: "USBGuard devices".into(),
                        icon: Some(MenuIcon::Settings),
                        enabled: true,
                        action: "devices",
                    },
                ],
                click_action: Some("drives"),
            };
            let (tx, rx) = tray::channel();
            let _applet =
                tray::Applet::new("tyusb", &ty_common::icons::Tool::Usb.tray_icons(), spec, tx)?;
            tray::drain_actions(rx, move |action| {
                if action == "drives" {
                    window.show_all();
                    window.present();
                } else {
                    let (bus, proxy) = (bus.clone(), proxy.clone());
                    glib::idle_add_local_once(move || {
                        if let Err(error) = review(&bus, &proxy) {
                            error_dialog(error);
                        }
                    });
                }
                glib::ControlFlow::Continue
            });
            gtk::main();
        }
        Command::Devices => review(&bus, &proxy)?,
        Command::Drives => unreachable!(),
    }
    Ok(())
}
