//! GTK layout shared by ty* decision prompts. Callers own actions, focus and
//! request lifetimes; the window placement, typography and spacing live here.
use gtk::{glib, pango, prelude::*};

pub fn wrapped_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .max_width_chars(44)
        .build()
}

pub fn dim_label(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    label.style_context().add_class("dim-label");
    label
}

pub struct Heading {
    pub row: gtk::Box,
    pub text: gtk::Box,
    pub message: gtk::Label,
}

impl Heading {
    pub fn new(icon: &gtk::Image, title: &str, message: &str) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        icon.set_valign(gtk::Align::Start);
        row.add(icon);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let headline = wrapped_label("");
        headline.set_markup(&format!(
            "<b><big>{}</big></b>",
            glib::markup_escape_text(title)
        ));
        text.add(&headline);
        let message = wrapped_label(message);
        text.add(&message);
        row.pack_start(&text, true, true, 0);
        Self { row, text, message }
    }
}

pub struct Prompt {
    pub window: gtk::Window,
    pub content: gtk::Box,
    pub heading: Heading,
}

impl Prompt {
    pub fn new(app: &str, title: &str, icon: &gtk::Image, headline: &str, message: &str) -> Self {
        let window = crate::overlay::dialog_window(app, title);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin(18);
        content.set_size_request(420, -1);
        let heading = Heading::new(icon, headline, message);
        content.add(&heading.row);
        window.add(&content);
        Self {
            window,
            content,
            heading,
        }
    }
}

pub fn details<'a>(rows: impl IntoIterator<Item = (&'a str, &'a str)>) -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .row_spacing(6)
        .column_spacing(14)
        .margin_top(6)
        .build();
    for (i, (key, value)) in rows.into_iter().enumerate() {
        let key = dim_label(key);
        key.set_valign(gtk::Align::Start);
        let value = wrapped_label(value);
        value.set_selectable(true);
        grid.attach(&key, 0, i as i32, 1, 1);
        grid.attach(&value, 1, i as i32, 1, 1);
    }
    grid
}

pub fn actions() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, 10)
}
