use gtk::{gio, prelude::*};

fn removable(volume: &gio::Volume) -> bool {
    volume
        .drive()
        .is_some_and(|drive| drive.is_removable() || drive.is_media_removable())
}

fn finished(result: Result<(), gtk::glib::Error>) {
    if let Err(error) = result {
        if !error.matches(gio::IOErrorEnum::Cancelled)
            && !error.matches(gio::IOErrorEnum::FailedHandled)
        {
            super::error_dialog(error.into());
        }
    }
}

fn operation() -> gtk::MountOperation {
    gtk::MountOperation::new(None::<&gtk::Window>)
}

fn mount(volume: &gio::Volume) {
    volume.mount(
        gio::MountMountFlags::NONE,
        Some(&operation()),
        gio::Cancellable::NONE,
        finished,
    );
}

pub fn automount(monitor: &gio::VolumeMonitor) {
    fn consider(volume: &gio::Volume) {
        if removable(volume)
            && volume.should_automount()
            && volume.can_mount()
            && volume.get_mount().is_none()
        {
            mount(volume);
        }
    }
    monitor.connect_volume_added(|_, volume| consider(volume));
    for volume in monitor.volumes() {
        consider(&volume);
    }
}

fn button(row: &gtk::Box, label: &str, action: impl Fn() + 'static) {
    let button = gtk::Button::with_label(label);
    button.connect_clicked(move |_| action());
    row.add(&button);
}

fn refresh(rows: &gtk::Box, monitor: &gio::VolumeMonitor) {
    for child in rows.children() {
        rows.remove(&child);
    }
    for volume in monitor.volumes().into_iter().filter(removable) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let label = gtk::Label::new(Some(&volume.name()));
        label.set_xalign(0.0);
        row.pack_start(&label, true, true, 0);
        if let Some(mounted) = volume.get_mount() {
            let uri = mounted.root().uri();
            button(&row, "Open", move || {
                finished(gio::AppInfo::launch_default_for_uri(
                    &uri,
                    gio::AppLaunchContext::NONE,
                ))
            });
            if mounted.can_unmount() {
                button(&row, "Unmount", move || {
                    mounted.unmount_with_operation(
                        gio::MountUnmountFlags::NONE,
                        Some(&operation()),
                        gio::Cancellable::NONE,
                        finished,
                    )
                });
            }
        } else if volume.can_mount() {
            let volume = volume.clone();
            button(&row, "Mount", move || mount(&volume));
        }
        if let Some(drive) = volume.drive() {
            if drive.can_eject() {
                button(&row, "Eject drive", move || {
                    drive.eject_with_operation(
                        gio::MountUnmountFlags::NONE,
                        Some(&operation()),
                        gio::Cancellable::NONE,
                        finished,
                    )
                });
            } else if drive.can_stop() {
                button(&row, "Power off drive", move || {
                    drive.stop(
                        gio::MountUnmountFlags::NONE,
                        Some(&operation()),
                        gio::Cancellable::NONE,
                        finished,
                    )
                });
            }
        }
        rows.add(&row);
    }
    if rows.children().is_empty() {
        rows.add(&gtk::Label::new(Some("No removable volumes")));
    }
    rows.show_all();
}

pub fn window(monitor: &gio::VolumeMonitor) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("Removable drives")
        .default_width(420)
        .border_width(12)
        .build();
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 8);
    window.add(&rows);
    refresh(&rows, monitor);
    for signal in [
        "volume-added",
        "volume-removed",
        "volume-changed",
        "mount-added",
        "mount-removed",
        "mount-changed",
    ] {
        let rows = rows.clone();
        monitor.connect_local(signal, false, move |args| {
            let monitor = args[0]
                .get::<gio::VolumeMonitor>()
                .expect("volume monitor signal");
            refresh(&rows, &monitor);
            None
        });
    }
    window
}
