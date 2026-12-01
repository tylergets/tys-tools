use gtk::{gio, glib, prelude::*};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};
use ty_common::tray::MenuIcon;

/// Eject and power-off affect the entire drive, including its other volumes.
#[derive(Clone)]
pub struct Removals {
    active: Rc<RefCell<HashMap<gio::Drive, Op>>>,
    tx: super::Sender,
}
impl Removals {
    pub fn new(tx: &super::Sender) -> Self {
        Self {
            active: Default::default(),
            tx: tx.clone(),
        }
    }
    pub fn progress(&self, volume: &gio::Volume) -> Option<&'static str> {
        match self.active.borrow().get(&volume.drive()?)? {
            Op::Eject => Some("Ejecting…"),
            _ => Some("Powering off…"),
        }
    }
    fn start(&self, drive: gio::Drive, op: Op, operation: &gtk::MountOperation) {
        if self.active.borrow().contains_key(&drive) {
            return;
        }
        self.active.borrow_mut().insert(drive.clone(), op);
        let _ = self.tx.try_send(super::Action::DrivesChanged);
        let state = self.clone();
        let key = drive.clone();
        let done = move |result: Result<(), glib::Error>| {
            state.active.borrow_mut().remove(&key);
            let _ = state.tx.try_send(super::Action::DrivesChanged);
            if result.is_ok() {
                ty_common::notify::notify(
                    "tyusb",
                    "Safe to unplug",
                    &format!("Drive: {}", glib::markup_escape_text(&key.name())),
                    Duration::from_secs(5),
                );
            }
            finished(result);
        };
        if op == Op::Eject {
            drive.eject_with_operation(
                gio::MountUnmountFlags::NONE,
                Some(operation),
                gio::Cancellable::NONE,
                done,
            );
        } else {
            drive.stop(
                gio::MountUnmountFlags::NONE,
                Some(operation),
                gio::Cancellable::NONE,
                done,
            );
        }
    }
}

pub fn volumes(monitor: &gio::VolumeMonitor) -> Vec<gio::Volume> {
    monitor.volumes().into_iter().filter(removable).collect()
}

fn removable(volume: &gio::Volume) -> bool {
    volume
        .drive()
        .is_some_and(|drive| drive.is_removable() || drive.is_media_removable())
}

fn finished(result: Result<(), glib::Error>) {
    if let Err(error) = result {
        if !error.matches(gio::IOErrorEnum::Cancelled)
            && !error.matches(gio::IOErrorEnum::FailedHandled)
        {
            super::error_dialog(error.into());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Open,
    Mount,
    Unmount,
    Eject,
    PowerOff,
}

impl Op {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open folder",
            Self::Mount => "Mount",
            Self::Unmount => "Unmount",
            Self::Eject => "Eject drive",
            Self::PowerOff => "Power off drive",
        }
    }
    pub fn menu_icon(self) -> MenuIcon {
        match self {
            Self::Open => MenuIcon::Folder,
            Self::Mount => MenuIcon::Drive,
            Self::Unmount | Self::Eject => MenuIcon::Eject,
            Self::PowerOff => MenuIcon::Power,
        }
    }
    pub fn available(volume: &gio::Volume) -> Vec<Self> {
        let mut ops = Vec::new();
        if let Some(mount) = volume.get_mount() {
            ops.push(Self::Open);
            if mount.can_unmount() {
                ops.push(Self::Unmount);
            }
        } else if volume.can_mount() {
            ops.push(Self::Mount);
        }
        if let Some(drive) = volume.drive() {
            if drive.can_eject() {
                ops.push(Self::Eject);
            } else if drive.can_stop() {
                ops.push(Self::PowerOff);
            }
        }
        ops
    }
    pub fn run(self, volume: &gio::Volume, removals: &Removals) {
        if removals.progress(volume).is_some() || !Self::available(volume).contains(&self) {
            return;
        }
        let operation = gtk::MountOperation::new(None::<&gtk::Window>);
        let flags = gio::MountUnmountFlags::NONE;
        let cancel = gio::Cancellable::NONE;
        match self {
            Self::Open => {
                if let Some(m) = volume.get_mount() {
                    finished(gio::AppInfo::launch_default_for_uri(
                        &m.root().uri(),
                        gio::AppLaunchContext::NONE,
                    ));
                }
            }
            Self::Mount => volume.mount(
                gio::MountMountFlags::NONE,
                Some(&operation),
                cancel,
                finished,
            ),
            Self::Unmount => {
                if let Some(m) = volume.get_mount() {
                    m.unmount_with_operation(flags, Some(&operation), cancel, finished);
                }
            }
            Self::Eject | Self::PowerOff => {
                if let Some(d) = volume.drive() {
                    removals.start(d, self, &operation);
                }
            }
        }
    }
}

pub fn automount(monitor: &gio::VolumeMonitor, removals: &Removals) {
    let removals = removals.clone();
    let consider = move |volume: &gio::Volume| {
        if removable(volume) && volume.should_automount() && volume.get_mount().is_none() {
            Op::Mount.run(volume, &removals);
        }
    };
    for volume in monitor.volumes() {
        consider(&volume);
    }
    monitor.connect_volume_added(move |_, volume| consider(volume));
}

pub fn on_change(monitor: &gio::VolumeMonitor, callback: impl Fn(&gio::VolumeMonitor) + 'static) {
    let callback = std::rc::Rc::new(callback);
    for signal in [
        "volume-added",
        "volume-removed",
        "volume-changed",
        "mount-added",
        "mount-removed",
        "mount-changed",
        "drive-changed",
    ] {
        let callback = callback.clone();
        monitor.connect_local(signal, false, move |args| {
            callback(&args[0].get().expect("volume monitor signal"));
            None
        });
    }
}

pub struct DriveWindow {
    pub window: gtk::Window,
    rows: gtk::Box,
}
impl DriveWindow {
    pub fn new(monitor: &gio::VolumeMonitor, removals: &Removals) -> Self {
        let window = ty_common::overlay::managed_dialog("Removable drives");
        window.set_icon_name(Some("tyusb"));
        window.set_default_size(560, -1);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 14);
        rows.set_margin(18);
        window.add(&rows);
        let view = Self { window, rows };
        view.refresh(monitor, removals);
        view
    }
    pub fn refresh(&self, monitor: &gio::VolumeMonitor, removals: &Removals) {
        let rows = &self.rows;
        for child in rows.children() {
            rows.remove(&child);
        }
        let volumes = volumes(monitor);
        let (header, _) = super::ui::heading(
            "Removable drives",
            &format!("{} volumes", volumes.len()),
            "drive-removable-media-symbolic",
        );
        rows.add(&header);
        for volume in volumes {
            rows.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
            let location = volume
                .get_mount()
                .map(|m| m.root().parse_name().to_string())
                .unwrap_or_else(|| "Not mounted".into());
            let progress = removals.progress(&volume);
            let (heading, _) = super::ui::heading(
                &volume.name(),
                progress.unwrap_or(&location),
                "drive-harddisk-usb-symbolic",
            );
            rows.add(&heading);
            let buttons = ty_common::dialog::actions();
            buttons.set_sensitive(progress.is_none());
            buttons.set_halign(gtk::Align::End);
            for op in Op::available(&volume) {
                let button = super::ui::button(op.label(), op.menu_icon().name());
                let volume = volume.clone();
                let removals = removals.clone();
                button.connect_clicked(move |_| op.run(&volume, &removals));
                buttons.add(&button);
            }
            rows.add(&buttons);
        }
        rows.show_all();
    }
}
