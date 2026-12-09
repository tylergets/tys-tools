use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{ensure, Context, Result};
use clap::Parser;
use gtk::{gdk, glib, prelude::*};
use serde::Deserialize;
use ty_common::{appearance, config, overlay, session, wm};

#[derive(Parser)]
#[command(version, about = "Show keyboard shortcuts for the focused i3 window")]
struct Args {
    #[arg(long)]
    config: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    apps: BTreeMap<String, BTreeMap<String, String>>,
}

fn builtins(class: &str) -> &'static [(&'static str, &'static str)] {
    match class {
        "firefox" | "navigator" | "chromium" | "google-chrome" => &[
            ("Ctrl+L", "Focus address bar"),
            ("Ctrl+T", "New tab"),
            ("Ctrl+W", "Close tab"),
            ("Ctrl+Shift+T", "Reopen closed tab"),
            ("Ctrl+F", "Find on page"),
            ("Ctrl+J", "Downloads"),
        ],
        "code" | "vscodium" => &[
            ("Ctrl+P", "Open file"),
            ("Ctrl+Shift+P", "Command palette"),
            ("Ctrl+Shift+F", "Search across files"),
            ("Ctrl+`", "Toggle terminal"),
        ],
        "kitty" => &[
            ("Ctrl+Shift+C", "Copy selection"),
            ("Ctrl+Shift+V", "Paste"),
            ("Ctrl+Shift+Enter", "New window"),
            ("Ctrl+Shift+T", "New tab"),
        ],
        _ => &[],
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let cfg = config::load::<Config>("tycut", args.config)?.config;
    ensure!(
        session::require("tycut")? == session::Session::X11,
        "tycut requires i3 on X11"
    );
    let active = wm::active_window().context("no focused application window in i3")?;
    let parent = active.xid.context("focused container has no X window")?;
    let class = active
        .app_id
        .context("focused window has no application class")?;
    if class.eq_ignore_ascii_case("tycut") {
        return Ok(());
    }
    let entries: Vec<_> = match cfg
        .apps
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(&class))
    {
        Some((_, sheet)) => sheet
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect(),
        None => builtins(&class.to_ascii_lowercase()).to_vec(),
    };

    gtk::init()?;
    appearance::apply_gtk();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(&format!("{class} shortcuts"));
    window.set_type_hint(gdk::WindowTypeHint::Dialog);
    window.set_skip_taskbar_hint(true);
    window.set_skip_pager_hint(true);
    overlay::attach_x11_dialog(&window, parent)?;
    let rect = wm::window_rect(&wm::WindowId::X11(parent))?;
    let scale = window.scale_factor().max(1);
    let width = (rect.width as i32 / scale).min(420);
    let height = (rect.height as i32 / scale).min(320);
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(height);
    window.set_default_size(width, -1);
    let grid = gtk::Grid::builder()
        .border_width(16)
        .row_spacing(8)
        .column_spacing(20)
        .build();
    if entries.is_empty() {
        let message = gtk::Label::new(Some(&format!("No shortcuts configured for {class}.")));
        message.set_line_wrap(true);
        grid.attach(&message, 0, 0, 2, 1);
    }
    for (row, (keys, action)) in entries.into_iter().enumerate() {
        for (column, text) in [keys, action].into_iter().enumerate() {
            let label = gtk::Label::new(Some(text));
            label.set_xalign(0.0);
            grid.attach(&label, column as i32, row as i32, 1, 1);
        }
    }
    scroll.add(&grid);
    window.add(&scroll);
    window.connect_key_press_event(|window, event| {
        if event.keyval() == gdk::keys::constants::Escape {
            window.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.connect_focus_out_event(|window, _| {
        window.close();
        glib::Propagation::Proceed
    });
    window.connect_destroy(|_| gtk::main_quit());
    window.show_all();
    gtk::main();
    Ok(())
}
