use super::{device::Usb, ui, Action, Device, Sender};
use anyhow::{ensure, Context, Result};
use gtk::{gio, prelude::*};

#[derive(Default)]
pub struct State {
    pub rules: Vec<Usb>,
    pub error: Option<String>,
    pending: std::collections::HashSet<(String, u32)>,
}
impl State {
    pub fn record(&mut self, owner: String, id: u32, pending: bool) {
        if pending {
            self.pending.insert((owner, id));
        } else {
            self.pending.remove(&(owner, id));
        }
    }
    pub fn reset_owner(&mut self, owner: &str) {
        self.pending.retain(|(name, _)| name == owner);
    }
    pub fn needs_decision(&self, owner: &str, d: &Usb) -> bool {
        d.status == "Blocked" && self.pending.contains(&(owner.to_owned(), d.raw.0))
    }
    pub fn saved(&self, d: &Usb) -> Option<&Usb> {
        self.rules.iter().find(|rule| rule.saved_for(d))
    }
}

pub fn list(bus: &gio::DBusConnection, owner: &str) -> Result<Vec<Device>> {
    let reply = super::call(bus, owner, "listRules", ("",).to_variant())?;
    Ok(reply
        .get::<(Vec<Device>,)>()
        .context("Invalid USBGuard rule list")?
        .0)
}

pub fn forget(bus: &gio::DBusConnection, owner: &str, rule: &Device) -> Result<()> {
    ensure!(
        list(bus, owner)?.contains(rule),
        "Saved rule changed; refresh and select it again"
    );
    super::call(bus, owner, "removeRule", (rule.0,).to_variant())?;
    Ok(())
}

pub fn confirm(parent: &gtk::Window, owner: String, rule: Device, tx: Sender) {
    let detail = format!("{}\n\nThe current connection stays as it is. USBGuard checks the remaining rules on the next connection.", rule.1);
    let dialog = gtk::MessageDialog::builder()
        .transient_for(parent)
        .destroy_with_parent(true)
        .modal(true)
        .title("Forget saved rule")
        .text("Forget this USBGuard rule?")
        .secondary_text(detail)
        .build();
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.add_button("Forget rule", gtk::ResponseType::Accept);
    dialog.set_default_response(gtk::ResponseType::Cancel);
    dialog.connect_response(move |d, r| {
        if r == gtk::ResponseType::Accept {
            let _ = tx.try_send(Action::Forget(owner.clone(), rule.clone()));
        }
        d.close();
    });
    dialog.show();
}

pub struct View {
    pub window: gtk::Window,
    store: gtk::ListStore,
    selection: gtk::TreeSelection,
    subtitle: gtk::Label,
    owner: std::rc::Rc<std::cell::RefCell<String>>,
}

impl View {
    pub fn new(tx: &Sender) -> Self {
        let window = ty_common::overlay::managed_dialog("Saved USB rules");
        window.set_default_size(720, 420);
        window.set_icon_name(Some("tyusb"));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin(18);
        let (header, subtitle) = ui::heading(
            "Saved rules",
            "Loading USBGuard policy…",
            "changes-prevent-symbolic",
        );
        let refresh =
            gtk::Button::from_icon_name(Some("view-refresh-symbolic"), gtk::IconSize::Button);
        refresh.set_tooltip_text(Some("Refresh rules"));
        let sender = tx.clone();
        refresh.connect_clicked(move |_| {
            let _ = sender.try_send(Action::Refresh);
        });
        header.pack_end(&refresh, false, false, 0);
        content.add(&header);
        let store = gtk::ListStore::new(&[
            u32::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
        ]);
        let view = gtk::TreeView::with_model(&store);
        for (index, title) in ["Rule ID", "Device", "Decision", "USB ID"]
            .iter()
            .enumerate()
        {
            let col = gtk::TreeViewColumn::new();
            col.set_title(title);
            col.set_expand(index == 1);
            let cell = gtk::CellRendererText::new();
            cell.set_padding(8, 6);
            CellLayoutExt::pack_start(&col, &cell, true);
            CellLayoutExt::add_attribute(&col, &cell, "text", index as i32);
            view.append_column(&col);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .shadow_type(gtk::ShadowType::In)
            .build();
        scroll.add(&view);
        content.pack_start(&scroll, true, true, 0);
        let detail = ty_common::dialog::wrapped_label("");
        detail.set_selectable(true);
        content.add(&detail);
        let button = ui::button("Forget and ask next time…", "edit-delete-symbolic");
        button.set_halign(gtk::Align::End);
        button.set_sensitive(false);
        content.add(&button);
        let selection = view.selection();
        let forget = button.clone();
        selection.connect_changed(move |s| {
            let selected = s.selected();
            forget.set_sensitive(selected.is_some());
            detail.set_text(
                &selected
                    .and_then(|(m, i)| m.value(&i, 4).get::<String>().ok())
                    .unwrap_or_default(),
            );
        });
        let owner = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let (name, sel, tx, parent) = (
            owner.clone(),
            selection.clone(),
            tx.clone(),
            window.downgrade(),
        );
        button.connect_clicked(move |_| {
            if let (Some(parent), Some((m, i))) = (parent.upgrade(), sel.selected()) {
                confirm(
                    &parent,
                    name.borrow().clone(),
                    (m.value(&i, 0).get().unwrap(), m.value(&i, 4).get().unwrap()),
                    tx.clone(),
                );
            }
        });
        window.add(&content);
        Self {
            window,
            store,
            selection,
            subtitle,
            owner,
        }
    }
    pub fn update(&self, owner: &str, rules: &[Usb], error: Option<&str>) {
        let selected = self
            .selection
            .selected()
            .filter(|_| self.owner.borrow().as_str() == owner)
            .and_then(|(m, i)| m.value(&i, 4).get::<String>().ok());
        self.owner.replace(owner.to_owned());
        self.store.clear();
        self.subtitle.set_text(
            &error
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} rules in policy order", rules.len())),
        );
        for rule in rules {
            let decision = rule.raw.1.split_whitespace().next().unwrap_or("");
            let iter = self.store.insert_with_values(
                None,
                &[
                    (0, &rule.raw.0),
                    (1, &rule.name),
                    (2, &decision),
                    (3, &rule.product),
                    (4, &rule.raw.1),
                ],
            );
            if selected.as_ref() == Some(&rule.raw.1) {
                self.selection.select_iter(&iter);
            }
        }
    }
}
