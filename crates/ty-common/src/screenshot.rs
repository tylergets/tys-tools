//! Frozen screenshots and the region/window selector shared by tyshot and tyocr.
use crate::{
    geometry::Rect,
    screen::{self, ScreenRect},
};
use anyhow::{Context, Result};
use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::{cairo, glib, prelude::*};

pub const MIN_DRAG: f64 = 3.0;

pub fn snapshot() -> Result<Pixbuf> {
    let shot = crate::screen::screenshot().context("failed to snapshot the screen")?;
    let image = Pixbuf::from_bytes(
        &glib::Bytes::from_owned(shot.rgb),
        Colorspace::Rgb,
        false,
        8,
        shot.width as i32,
        shot.height as i32,
        shot.width as i32 * 3,
    );
    Ok(image)
}

/// Visible windows (topmost first), for snapping. A convenience: without it, selection still
/// works by dragging.
pub fn visible_windows() -> Vec<ScreenRect> {
    match crate::wm::visible_windows() {
        Ok(windows) => windows.into_iter().map(|window| window.rect).collect(),
        Err(err) => {
            eprintln!("warning: could not list windows for snapping: {err:#}");
            Vec::new()
        }
    }
}

pub fn scale(snapshot: &Pixbuf, width: f64) -> f64 {
    (f64::from(snapshot.width()) / width).max(1.0)
}

pub fn surface(snapshot: &Pixbuf, scale: f64) -> Result<cairo::ImageSurface> {
    let surface =
        cairo::ImageSurface::create(cairo::Format::Rgb24, snapshot.width(), snapshot.height())
            .context("failed to create an image surface")?;
    {
        let cr = cairo::Context::new(&surface).context("failed to create a cairo context")?;
        cr.set_source_pixbuf(snapshot, 0.0, 0.0);
        cr.paint().context("failed to paint the snapshot")?;
    }
    surface.flush();
    // Device scale makes one surface unit one logical pixel.
    surface.set_device_scale(scale, scale);
    Ok(surface)
}

pub struct RegionSelector {
    width: f64,
    height: f64,
    windows: Vec<Rect>,
}

impl RegionSelector {
    pub fn new(windows: Vec<ScreenRect>, width: f64, height: f64) -> Self {
        let screen_scale = screen::logical_scale();
        let windows = windows
            .into_iter()
            .map(|window| {
                let logical = |value: i64| value as f64 / screen_scale;
                Rect::from_corners(
                    (logical(window.x.into()), logical(window.y.into())),
                    (
                        logical(i64::from(window.x) + i64::from(window.width)),
                        logical(i64::from(window.y) + i64::from(window.height)),
                    ),
                )
                .clamp_to(width, height)
            })
            .filter(|rect| rect.width() >= MIN_DRAG && rect.height() >= MIN_DRAG)
            .collect();
        Self {
            width,
            height,
            windows,
        }
    }
    /// The topmost window under `point`.
    pub fn window_at(&self, point: (f64, f64)) -> Option<Rect> {
        self.windows
            .iter()
            .find(|rect| rect.contains(point))
            .copied()
    }
    pub fn region(&self, anchor: (f64, f64), pointer: (f64, f64)) -> Rect {
        Rect::from_corners(anchor, pointer).clamp_to(self.width, self.height)
    }
    pub fn finish(&self, anchor: (f64, f64), region: Option<Rect>) -> Option<Rect> {
        region
            .filter(|r| r.width() >= MIN_DRAG && r.height() >= MIN_DRAG)
            .or_else(|| self.window_at(anchor))
    }
    pub fn shade(&self, cr: &cairo::Context, selection: Option<Rect>, dim: f64) {
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        cr.rectangle(0.0, 0.0, self.width, self.height);
        if let Some(rect) = selection {
            cr.rectangle(rect.x0, rect.y0, rect.width(), rect.height());
        }
        cr.set_source_rgba(0.0, 0.0, 0.0, dim);
        let _ = cr.fill();
        cr.set_fill_rule(cairo::FillRule::Winding);
    }
}

/// One-shot selector: release to accept the region, Escape or right-click to cancel.
/// Run on the initialized GTK thread, outside the main loop.
pub fn select_image(namespace: &str) -> Result<Option<Pixbuf>> {
    use crate::overlay::Overlay;
    use gtk::gdk;
    use std::{cell::Cell, rc::Rc};

    let snapshot = snapshot()?;
    let windows = visible_windows();
    let overlay = Overlay::new(namespace)?;
    let (width, height) = overlay.size();
    let scale = scale(&snapshot, width);
    let surface = surface(&snapshot, scale)?;
    let selector = Rc::new(RegionSelector::new(windows, width, height));
    let anchor = Rc::new(Cell::new(None));
    let preview = Rc::new(Cell::new(None));
    let selected = Rc::new(Cell::new(None));
    let close = |overlay: &Overlay| {
        overlay.close();
        gtk::main_quit();
    };
    overlay.connect_draw({
        let selector = selector.clone();
        let preview = preview.clone();
        move |cr| {
            let _ = cr.set_source_surface(&surface, 0.0, 0.0);
            let _ = cr.paint();
            selector.shade(cr, preview.get(), 0.5);
        }
    });
    overlay.connect_button_press({
        let anchor = anchor.clone();
        move |overlay, event, position| match event.button() {
            1 => anchor.set(Some(position)),
            3 => close(overlay),
            _ => (),
        }
    });
    overlay.connect_motion({
        let selector = selector.clone();
        let anchor = anchor.clone();
        move |overlay, position| {
            let rect = match anchor.get() {
                Some(start) => Some(selector.region(start, position)),
                None => selector.window_at(position),
            };
            if preview.replace(rect) != rect {
                overlay.queue_draw();
            }
        }
    });
    overlay.connect_button_release({
        let selected = selected.clone();
        move |overlay, event, position| {
            if event.button() == 1 {
                if let Some(start) = anchor.take() {
                    if let Some(rect) =
                        selector.finish(start, Some(selector.region(start, position)))
                    {
                        selected.set(Some(rect));
                        close(overlay);
                    }
                }
            }
        }
    });
    overlay.connect_key_press(move |overlay, key| {
        if key.keyval() == gdk::keys::constants::Escape {
            close(overlay);
        }
    });
    let failed = Rc::new(Cell::new(false));
    overlay.show(gdk::CursorType::Crosshair, {
        let overlay = overlay.clone();
        let failed = failed.clone();
        move || {
            failed.set(true);
            close(&overlay);
        }
    });
    gtk::main();
    anyhow::ensure!(
        !failed.get(),
        "could not grab input for screenshot selection"
    );
    Ok(selected
        .get()
        .and_then(|r| r.to_pixels(scale, snapshot.width() as u32, snapshot.height() as u32))
        .map(|r| snapshot.new_subpixbuf(r.x as i32, r.y as i32, r.width as i32, r.height as i32)))
}
