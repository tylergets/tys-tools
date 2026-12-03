use gtk::{glib, prelude::*, Align, Orientation};
use ty_common::tray::Sender;

use crate::vpn::{Action, Entry};

const STYLE: &[u8] = br#"
#vpn-overview .card {
  border-radius: 12px; border: 1px solid alpha(@theme_fg_color,.16);
  background: @theme_base_color; padding: 13px 16px;
}
#vpn-overview .provider { font-size: 1.2em; font-weight: bold; }
#vpn-overview .glyph { padding: 6px; border-radius: 9px; }
#vpn-overview .tailscale { background: alpha(#8ca4de,.24); }
#vpn-overview .personal { background: alpha(#b38bd3,.24); }
#vpn-overview .mullvad { background: alpha(#51bca7,.24); }
#vpn-overview .key { color: alpha(@theme_fg_color,.72); }
#vpn-overview .badge { padding: 3px 10px; border-radius: 14px;
  background: alpha(@theme_fg_color,.08); font-size: .9em; }
#vpn-overview .connected { background: alpha(#33b28b,.22); }
#vpn-overview .locked { background: alpha(#d79b32,.22); }
#vpn-overview .card button { padding: 3px 10px; border-radius: 6px; }
"#;

pub fn state(first: &str) -> (&str, &str) {
    match first.split_whitespace().next().unwrap_or("") {
        "Running" | "Connected" => ("Connected", "connected"),
        "Stopped" | "Disconnected" => ("Disconnected", ""),
        "Socket" if first.starts_with("Socket requires") => ("Locked", "locked"),
        "NeedsLogin" => ("Sign-in required", "locked"),
        "Starting" | "Connecting" => ("Connecting", ""),
        "Disconnecting" => ("Disconnecting", ""),
        _ => ("Unavailable", ""),
    }
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.);
    label.set_line_wrap(true);
    label.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

pub struct Overview {
    window: gtk::Window,
    cards: gtk::Box,
    tx: Sender<Action>,
}

impl Overview {
    pub fn new(tx: Sender<Action>) -> anyhow::Result<Self> {
        let css = gtk::CssProvider::new();
        css.load_from_data(STYLE)?;
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_widget_name("vpn-overview");
        gtk::StyleContext::add_provider_for_screen(
            &gtk::prelude::GtkWindowExt::screen(&window).unwrap(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        window.set_default_size(550, 560);
        window.set_title("VPN connections");
        window.set_icon_name(Some("tyvpn"));
        let header = gtk::HeaderBar::new();
        header.set_title(Some("VPN connections"));
        header.set_show_close_button(true);
        let refresh =
            gtk::Button::from_icon_name(Some("view-refresh-symbolic"), gtk::IconSize::Button);
        refresh.set_tooltip_text(Some("Refresh connections"));
        let refresh_tx = tx.clone();
        refresh.connect_clicked(move |_| {
            let _ = refresh_tx.try_send(Action::Refresh);
        });
        header.pack_start(&refresh);
        window.set_titlebar(Some(&header));
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        let cards = gtk::Box::new(Orientation::Vertical, 10);
        cards.set_border_width(14);
        scroll.add(&cards);
        window.add(&scroll);
        window.connect_delete_event(|window, _| {
            window.hide();
            glib::Propagation::Stop
        });
        Ok(Self { window, cards, tx })
    }

    pub fn show(&self) {
        self.window.show_all();
        self.window.present();
    }

    pub fn update(&self, entries: &[Entry]) {
        for child in self.cards.children() {
            self.cards.remove(&child);
        }
        for entry in entries {
            match entry {
                Entry::Label(text) => self.cards.pack_start(&label(text), false, false, 0),
                Entry::Submenu {
                    label: name,
                    entries,
                    ..
                } => self.card(name, entries),
                _ => {}
            }
        }
        self.cards.show_all();
    }

    fn card(&self, name: &str, entries: &[Entry]) {
        let body = gtk::Box::new(Orientation::Vertical, 7);
        body.style_context().add_class("card");
        let heading = gtk::Box::new(Orientation::Horizontal, 8);
        let (glyph, accent) = match name {
            "Mullvad" => ("network-vpn-symbolic", "mullvad"),
            "ragtag0" => ("network-wired-symbolic", "personal"),
            _ => ("network-workgroup-symbolic", "tailscale"),
        };
        let icon = gtk::Image::from_icon_name(Some(glyph), gtk::IconSize::Button);
        icon.style_context().add_class("glyph");
        icon.style_context().add_class(accent);
        heading.pack_start(&icon, false, false, 0);
        let title = label(name);
        title.style_context().add_class("provider");
        heading.pack_start(&title, true, true, 0);
        let first = match entries.first() {
            Some(Entry::Label(text)) => text.as_str(),
            _ => "",
        };
        let (status, class) = state(first);
        let badge = label(status);
        badge.set_valign(Align::Center);
        badge.style_context().add_class("badge");
        if !class.is_empty() {
            badge.style_context().add_class(class);
        }
        heading.pack_end(&badge, false, false, 0);
        body.pack_start(&heading, false, false, 0);
        let details = gtk::Grid::new();
        details.set_column_spacing(16);
        details.set_row_spacing(4);
        body.pack_start(&details, false, false, 0);
        let controls = gtk::FlowBox::new();
        controls.set_selection_mode(gtk::SelectionMode::None);
        controls.set_column_spacing(4);
        controls.set_min_children_per_line(1);
        for (index, entry) in entries.iter().enumerate() {
            match entry {
                Entry::Label(text) => {
                    if index != 0
                        || !matches!(
                            text.as_str(),
                            "Running"
                                | "Connected"
                                | "Disconnected"
                                | "Stopped"
                                | "Starting"
                                | "Connecting"
                                | "Disconnecting"
                                | "NeedsLogin"
                        )
                    {
                        if let Some((key, value)) = text.split_once(": ") {
                            let key = label(key);
                            key.style_context().add_class("key");
                            details.attach(&key, 0, index as i32, 1, 1);
                            details.attach(&label(value.trim()), 1, index as i32, 1, 1);
                        } else {
                            details.attach(&label(text), 0, index as i32, 2, 1);
                        }
                    }
                }
                Entry::Action {
                    label,
                    action,
                    enabled,
                    ..
                } => {
                    let button = gtk::Button::with_label(label);
                    button.set_sensitive(*enabled);
                    let (tx, action) = (self.tx.clone(), action.clone());
                    button.connect_clicked(move |_| {
                        let _ = tx.try_send(action.clone());
                    });
                    controls.insert(&button, -1);
                }
                Entry::Submenu { label, entries, .. } => {
                    let button = gtk::Button::with_label(&format!("{label}…"));
                    let (title, choices, window, tx) = (
                        label.clone(),
                        entries.clone(),
                        self.window.clone(),
                        self.tx.clone(),
                    );
                    button.connect_clicked(move |_| picker(&window, &title, &choices, &tx));
                    controls.insert(&button, -1);
                }
                Entry::Separator => {}
            }
        }
        if !controls.children().is_empty() {
            body.pack_start(&controls, false, false, 0);
        }
        self.cards.pack_start(&body, false, false, 0);
    }
}

fn choices(entries: &[Entry], path: &str, items: &mut Vec<(String, Action)>) {
    for entry in entries {
        match entry {
            Entry::Submenu { label, entries, .. } => {
                choices(entries, &format!("{path}{label} › "), items)
            }
            Entry::Action {
                label,
                action,
                enabled: true,
                ..
            } => items.push((format!("{path}{label}"), action.clone())),
            _ => {}
        }
    }
}

fn picker(window: &gtk::Window, title: &str, entries: &[Entry], tx: &Sender<Action>) {
    let dialog = gtk::Dialog::with_buttons(
        Some(title),
        Some(window),
        gtk::DialogFlags::MODAL,
        &[("Cancel", gtk::ResponseType::Cancel)],
    );
    dialog.set_default_size(465, 440);
    let area = dialog.content_area();
    area.set_border_width(12);
    area.set_spacing(8);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search"));
    area.pack_start(&search, false, false, 0);
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    let list = gtk::ListBox::new();
    let mut items = Vec::new();
    choices(entries, "", &mut items);
    for (name, _) in &items {
        let text = label(name);
        text.set_margin_start(8);
        text.set_margin_top(5);
        text.set_margin_bottom(5);
        list.add(&text);
    }
    list.set_placeholder(Some(&label("No matches")));
    let filter_list = list.clone();
    let names: std::rc::Rc<Vec<_>> =
        std::rc::Rc::new(items.iter().map(|(name, _)| name.to_lowercase()).collect());
    search.connect_search_changed(move |search| {
        let query = search.text().to_lowercase();
        let names = names.clone();
        filter_list.set_filter_func(Some(Box::new(move |row| {
            names[row.index() as usize].contains(&query)
        })));
    });
    let tx = tx.clone();
    let close = dialog.downgrade();
    list.connect_row_activated(move |_, row| {
        let _ = tx.try_send(items[row.index() as usize].1.clone());
        if let Some(dialog) = close.upgrade() {
            dialog.close();
        }
    });
    scroll.add(&list);
    area.pack_start(&scroll, true, true, 0);
    dialog.connect_response(|dialog, response| {
        if response != gtk::ResponseType::DeleteEvent {
            dialog.close();
        }
    });
    dialog.show_all();
    search.grab_focus();
}
