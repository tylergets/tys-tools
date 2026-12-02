use super::{
    device::Usb,
    storage::{self, Op},
    Action, Choice,
};
use gtk::{gio, prelude::*};
use std::collections::BTreeMap;
use ty_common::tray::{IconState, MenuEntry, MenuIcon, TraySpec};

// Menu clicks may arrive after a hotplug refresh. Never reuse a key for a
// replacement volume, even if it has the same label, UUID or /dev path.
#[derive(Default)]
pub struct Volumes {
    next: u64,
    mounted: BTreeMap<u64, gio::Volume>,
}

impl Volumes {
    pub fn refresh(&mut self, monitor: &gio::VolumeMonitor) {
        let volumes = storage::volumes(monitor);
        self.mounted.retain(|_, v| volumes.contains(v));
        for volume in volumes {
            if !self.mounted.values().any(|v| v == &volume) {
                self.next += 1;
                self.mounted.insert(self.next, volume);
            }
        }
    }
    pub fn run(
        &self,
        key: u64,
        op: Op,
        monitor: &gio::VolumeMonitor,
        removals: &storage::Removals,
    ) {
        if let Some(volume) = self.mounted.get(&key) {
            if monitor.volumes().contains(volume) {
                op.run(volume, removals);
            }
        }
    }
}

fn item(label: &str, icon: MenuIcon, action: Action) -> MenuEntry<Action> {
    MenuEntry::Action {
        label: label.into(),
        icon: Some(icon),
        action,
        enabled: true,
    }
}

fn policy_menu(owner: &str, d: &Usb, state: &super::rules::State) -> MenuEntry<Action> {
    let mut entries = vec![
        MenuEntry::Label(format!("{}  ·  {}", d.product, d.port)),
        MenuEntry::Separator,
    ];
    for choice in Choice::ALL {
        entries.push(item(
            choice.label(),
            choice.menu_icon(),
            Action::Policy(owner.into(), vec![d.raw.clone()], choice),
        ));
    }
    if let Some(rule) = state.saved(d) {
        entries.push(MenuEntry::Separator);
        entries.push(item(
            "Forget and ask next time…",
            MenuIcon::Reset,
            Action::ConfirmForget(owner.into(), rule.raw.clone()),
        ));
    }
    MenuEntry::Submenu {
        label: d.name.clone(),
        icon: Some(if d.status == "Blocked" {
            MenuIcon::Block
        } else {
            MenuIcon::Drive
        }),
        entries,
    }
}

pub fn spec(
    owner: &str,
    devices: &[Usb],
    error: Option<&str>,
    volumes: &Volumes,
    state: &super::rules::State,
    removals: &storage::Removals,
) -> TraySpec<Action> {
    let mut menu = vec![MenuEntry::Label("Removable drives".into())];
    if volumes.mounted.is_empty() {
        menu.push(MenuEntry::Label("No removable volumes".into()));
    }
    for (key, volume) in &volumes.mounted {
        let location = volume
            .get_mount()
            .map(|m| m.root().parse_name().to_string())
            .unwrap_or_else(|| "Not mounted".into());
        let busy = removals.progress(volume);
        let mut entries = vec![MenuEntry::Label(busy.unwrap_or(&location).into())];
        if busy.is_none() {
            entries.extend(
                Op::available(volume)
                    .into_iter()
                    .map(|op| item(op.label(), op.menu_icon(), Action::Volume(*key, op))),
            );
        }
        menu.push(MenuEntry::Submenu {
            label: volume.name().to_string(),
            icon: Some(MenuIcon::Drive),
            entries,
        });
    }
    menu.push(MenuEntry::Separator);
    if error.is_some() {
        menu.push(MenuEntry::Label("USBGuard unavailable".into()));
    }
    let (pending, others): (Vec<_>, Vec<_>) =
        devices.iter().partition(|d| state.needs_decision(owner, d));
    if !pending.is_empty() {
        menu.push(MenuEntry::Label("Needs a decision".into()));
        menu.extend(pending.iter().map(|d| policy_menu(owner, d, state)));
    }
    let (blocked, allowed): (Vec<_>, Vec<_>) =
        others.into_iter().partition(|d| d.status == "Blocked");
    if !blocked.is_empty() {
        menu.push(MenuEntry::Label("Blocked devices".into()));
        menu.extend(blocked.iter().map(|d| policy_menu(owner, d, state)));
    }
    if !allowed.is_empty() {
        menu.push(MenuEntry::Submenu {
            label: format!("Other USB devices ({})", allowed.len()),
            icon: Some(MenuIcon::Drive),
            entries: allowed
                .into_iter()
                .map(|d| policy_menu(owner, d, state))
                .collect(),
        });
    }
    menu.push(MenuEntry::Separator);
    menu.push(item(
        "USB device tree…",
        MenuIcon::Settings,
        Action::ShowTree,
    ));
    menu.push(item(
        "Removable drives…",
        MenuIcon::Folder,
        Action::ShowDrives,
    ));
    menu.push(item("Saved rules…", MenuIcon::History, Action::ShowRules));
    TraySpec {
        icon: if pending.is_empty() {
            IconState::Normal
        } else {
            IconState::Attention
        },
        title: "tyusb".into(),
        menu,
        click_action: Some(Action::ShowTree),
    }
}
