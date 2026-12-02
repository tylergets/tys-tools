use super::{device::Usb, Action, Choice, Sender};
use gtk::prelude::*;
use std::collections::HashSet;
use ty_common::dialog;

pub fn icon(name: &str, size: i32) -> gtk::Image {
    let image = gtk::Image::from_icon_name(Some(name), gtk::IconSize::Button);
    image.set_pixel_size(size);
    image
}

pub fn button(text: &str, glyph: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.set_image(Some(&icon(glyph, 16)));
    button.set_always_show_image(true);
    button
}

pub fn heading(title: &str, subtitle: &str, glyph: &str) -> (gtk::Box, gtk::Label) {
    let heading = dialog::Heading::new(&icon(glyph, 36), title, subtitle);
    heading.message.style_context().add_class("dim-label");
    (heading.row, heading.message)
}

pub struct Popup {
    pub window: gtk::Window,
    rows: gtk::Box,
    members: std::rc::Rc<std::cell::RefCell<Vec<Usb>>>,
}

impl Popup {
    pub fn new(owner: String, tx: &Sender) -> Self {
        let dialog::Prompt {
            window,
            content,
            heading,
        } = dialog::Prompt::new(
            "tyusb",
            "USB device blocked",
            &icon("drive-removable-media-symbolic", 36),
            "Blocked USB devices",
            "",
        );
        heading.message.set_no_show_all(true);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let scroll = gtk::ScrolledWindow::builder()
            .propagate_natural_height(true)
            .max_content_height(360)
            .build();
        scroll.add(&rows);
        content.add(&scroll);
        let members = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Usb>::new()));
        content.add(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let actions = dialog::actions();
        let dismiss = gtk::Button::with_label("Dismiss");
        dismiss.set_relief(gtk::ReliefStyle::None);
        let weak = window.downgrade();
        dismiss.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
        });
        actions.pack_start(&dismiss, true, true, 0);
        for choice in Choice::ALL {
            let b = button(choice.label(), choice.icon());
            if choice == Choice::Once {
                b.style_context().add_class("suggested-action");
            }
            let (owner, members) = (owner.clone(), members.clone());
            let (tx, weak) = (tx.clone(), window.downgrade());
            b.connect_clicked(move |_| {
                let mut devices = members.borrow().clone();
                // Blocking a hub can disconnect its children immediately.
                devices.sort_by_key(|d| std::cmp::Reverse(d.route().map_or(0, |r| r.len())));
                let batch = devices.into_iter().map(|d| d.raw).collect();
                let _ = tx.try_send(Action::Policy(owner.clone(), batch, choice));
                if let Some(w) = weak.upgrade() {
                    w.close();
                }
            });
            actions.add(&b);
        }
        content.add(&actions);
        GtkWindowExt::set_focus(&window, Some(&dismiss));
        Self {
            window,
            rows,
            members,
        }
    }
    pub fn contains(&self, id: u32) -> bool {
        self.members.borrow().iter().any(|d| d.raw.0 == id)
    }
    pub fn remove(&self, id: u32) -> bool {
        let mut members = self.members.borrow_mut();
        if let Some(index) = members.iter().position(|d| d.raw.0 == id) {
            self.rows.remove(&self.rows.children()[index]);
            members.remove(index);
        }
        members.is_empty()
    }
    pub fn insert(&self, device: Usb, interfaces: &str) {
        self.remove(device.raw.0);
        let grid = dialog::details(
            [
                ("Device", device.name.as_str()),
                ("USB ID", &device.product),
                ("Port", &device.port),
                ("Serial", &device.serial),
                ("Interfaces", interfaces),
            ]
            .into_iter()
            .filter(|(_, v)| !v.is_empty()),
        );
        self.rows.add(&grid);
        self.members.borrow_mut().push(device);
        self.window.show_all();
    }
}

pub struct Table {
    pub window: gtk::Window,
    subtitle: gtk::Label,
    view: gtk::TreeView,
    store: gtk::TreeStore,
    history: Vec<Usb>,
    owner: std::rc::Rc<std::cell::RefCell<String>>,
}

const NAME: u32 = 0;
const STATUS: u32 = 1;
const PRODUCT: u32 = 2;
const PORT: u32 = 3;
const ICON: u32 = 4;
const ID: u32 = 5;
const RULE: u32 = 6;
const REMOVED: u32 = 7;
const SAVED: u32 = 8;
const CHANGED: u32 = 9;

fn text(model: &gtk::TreeModel, iter: &gtk::TreeIter, column: u32) -> String {
    model.value(iter, column as i32).get().unwrap_or_default()
}

fn device_id(model: &gtk::TreeModel, iter: &gtk::TreeIter) -> u32 {
    model
        .value(iter, ID as i32)
        .get()
        .expect("device ID column")
}

impl Table {
    pub fn new(tx: &Sender) -> Self {
        let window = ty_common::overlay::managed_dialog("USB devices");
        window.set_icon_name(Some("tyusb"));
        window.set_default_size(1000, 480);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin(18);
        let (header, subtitle) = heading(
            "USB devices",
            "Connecting to USBGuard…",
            "drive-removable-media-symbolic",
        );
        let refresh =
            gtk::Button::from_icon_name(Some("view-refresh-symbolic"), gtk::IconSize::Button);
        refresh.set_tooltip_text(Some("Refresh devices"));
        let sender = tx.clone();
        refresh.connect_clicked(move |_| {
            let _ = sender.try_send(Action::Refresh);
        });
        header.pack_end(&refresh, false, false, 0);
        let rules = button("Saved rules", "document-properties-symbolic");
        let sender = tx.clone();
        rules.connect_clicked(move |_| {
            let _ = sender.try_send(Action::ShowRules);
        });
        header.pack_end(&rules, false, false, 0);
        content.add(&header);
        let mut types = vec![String::static_type(); 10];
        types[ID as usize] = u32::static_type();
        types[REMOVED as usize] = bool::static_type();
        let store = gtk::TreeStore::new(&types);
        let view = gtk::TreeView::with_model(&store);
        view.set_enable_tree_lines(true);
        view.set_search_column(NAME as i32);
        for (index, title) in [
            (NAME, "Device"),
            (STATUS, "Status"),
            (SAVED, "Saved rule"),
            (PRODUCT, "USB ID"),
            (PORT, "Port"),
            (CHANGED, "Last changed"),
        ] {
            let col = gtk::TreeViewColumn::new();
            col.set_title(title);
            col.set_resizable(true);
            col.set_expand(index == 0);
            if index == 0 {
                let glyph = gtk::CellRendererPixbuf::new();
                CellLayoutExt::pack_start(&col, &glyph, false);
                CellLayoutExt::add_attribute(&col, &glyph, "icon-name", ICON as i32);
            }
            let cell = gtk::CellRendererText::new();
            cell.set_padding(8, 7);
            if index == 0 {
                cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            CellLayoutExt::pack_start(&col, &cell, true);
            CellLayoutExt::add_attribute(&col, &cell, "text", index as i32);
            cell.set_foreground(Some(ty_common::icons::ATTENTION_COLOR));
            CellLayoutExt::add_attribute(&col, &cell, "foreground-set", REMOVED as i32);
            if !matches!(index, STATUS | CHANGED) {
                CellLayoutExt::add_attribute(&col, &cell, "strikethrough", REMOVED as i32);
            }
            view.append_column(&col);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .shadow_type(gtk::ShadowType::In)
            .vexpand(true)
            .build();
        scroll.add(&view);
        content.pack_start(&scroll, true, true, 0);
        let buttons = dialog::actions();
        buttons.set_halign(gtk::Align::End);
        buttons.set_sensitive(false);
        let selection = view.selection();
        let owner = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        for choice in Choice::ALL {
            let b = button(choice.label(), choice.icon());
            let (tx, selection, owner) = (tx.clone(), selection.clone(), owner.clone());
            b.connect_clicked(move |_| {
                if let Some((model, iter)) = selection.selected() {
                    let rule = text(&model, &iter, RULE);
                    if !rule.is_empty() {
                        let _ = tx.try_send(Action::Policy(
                            owner.borrow().clone(),
                            vec![(device_id(&model, &iter), rule)],
                            choice,
                        ));
                    }
                }
            });
            buttons.add(&b);
        }
        content.add(&buttons);
        selection.connect_changed(move |s| {
            buttons.set_sensitive(
                s.selected()
                    .is_some_and(|(m, i)| !text(&m, &i, RULE).is_empty()),
            );
        });
        window.add(&content);
        Self {
            window,
            subtitle,
            view,
            store,
            history: Vec::new(),
            owner,
        }
    }

    pub fn update(
        &mut self,
        owner: &str,
        devices: &[Usb],
        error: Option<&str>,
        state: &super::rules::State,
    ) {
        // Keep collapsed hubs and selection across hotplug, but not a bridge restart.
        let mut collapsed = HashSet::new();
        let selected = if *self.owner.borrow() == owner {
            self.store.foreach(|m, path, i| {
                if m.iter_has_child(i) && !self.view.row_expanded(path) {
                    collapsed.insert(text(m, i, PORT));
                }
                false
            });
            self.view
                .selection()
                .selected()
                .map(|(m, i)| device_id(&m, &i))
        } else {
            self.history.clear();
            None
        };
        self.owner.replace(owner.to_owned());
        self.store.clear();
        self.subtitle
            .set_text(&error.map(str::to_owned).unwrap_or_else(|| {
                let blocked = devices.iter().filter(|d| d.status == "Blocked").count();
                format!("{} connected  ·  {blocked} blocked", devices.len())
            }));
        let mut iters = Vec::new();
        let mut select = None;
        // A failed list request isn't an unplug event. Keep history for recovery
        // but don't present stale devices as actionable while USBGuard is down.
        if error.is_some() {
            return;
        }
        super::device::remember_snapshot(&mut self.history, devices);
        for row in super::device::tree(&self.history) {
            let d = row.device;
            let removed = d.is_some_and(|d| d.status == "Removed");
            let iter = self.store.insert_with_values(
                row.parent.map(|p| &iters[p]),
                None,
                &[
                    (NAME, &row.name),
                    (
                        STATUS,
                        &d.map_or("", |d| {
                            if state.needs_decision(owner, d) {
                                "Needs decision"
                            } else {
                                d.status
                            }
                        }),
                    ),
                    (
                        SAVED,
                        &d.map_or("", |d| {
                            if state.error.is_some() {
                                "Unavailable"
                            } else {
                                state.saved(d).map_or("—", |r| {
                                    r.raw.1.split_whitespace().next().unwrap_or("")
                                })
                            }
                        }),
                    ),
                    (CHANGED, &d.map_or("", |d| d.changed.as_str())),
                    (PRODUCT, &d.map_or("", |d| d.product.as_str())),
                    (PORT, &row.port),
                    (ICON, &d.map_or("network-wired-symbolic", |d| d.icon)),
                    (ID, &d.map_or(0, |d| d.raw.0)),
                    (
                        RULE,
                        &d.filter(|_| !removed).map_or("", |d| d.raw.1.as_str()),
                    ),
                    (REMOVED, &removed),
                ],
            );
            iters.push(iter);
            if d.is_some_and(|d| selected == Some(d.raw.0)) {
                select = Some(iter);
            }
        }
        self.view.expand_all();
        self.store.foreach(|m, path, i| {
            if collapsed.contains(&text(m, i, PORT)) {
                self.view.collapse_row(path);
            }
            false
        });
        if let Some(iter) = select {
            self.view.selection().select_iter(&iter);
        }
    }
}
