use crate::capture::{Monitor, WindowRect};
use cairo::{Context, Format, ImageSurface};
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use kewl_gtk::{ThemedImage, hypr_dir};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::rc::Rc;

const BUTTON_ICON_SIZE: i32 = 16;
const MODES: [(&str, &str, &str); 4] = [
    ("rectangle", "Rectangular snip", "stop"),
    ("freeform", "Freeform snip", "pencil"),
    ("window", "Window snip", "window"),
    ("fullscreen", "Fullscreen snip", "arrows-pointing-out"),
];

type Point = (f64, f64);
pub type SnipCallback = Box<dyn FnOnce(Option<Pixbuf>)>;

pub struct SnipOverlay {
    window: gtk::Window,
    area: gtk::DrawingArea,
    screenshot: Pixbuf,
    screenshot_surface: cairo::Surface,
    dimmed_surface: cairo::Surface,
    windows: Vec<WindowRect>,
    factor: f64,
    mode: RefCell<&'static str>,
    start: Cell<Option<Point>>,
    current: Cell<Option<Point>>,
    points: RefCell<Vec<Point>>,
    hover: Cell<Option<WindowRect>>,
    finished: Cell<bool>,
    mode_buttons: RefCell<HashMap<&'static str, gtk::ToggleButton>>,
    on_done: RefCell<Option<SnipCallback>>,
}

fn dim(surface: &cairo::Surface, width: i32, height: i32) -> Option<cairo::Surface> {
    let dimmed = surface
        .create_similar(cairo::Content::ColorAlpha, width, height)
        .ok()?;
    let cr = Context::new(&dimmed).ok()?;
    cr.set_source_surface(surface, 0.0, 0.0).ok()?;
    cr.paint().ok()?;
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
    cr.paint().ok()?;
    Some(dimmed)
}

fn python_round(value: f64) -> i32 {
    value.round_ties_even() as i32
}

impl SnipOverlay {
    pub fn open(
        screenshot: Pixbuf,
        monitor: &Monitor,
        windows: Vec<WindowRect>,
        on_done: SnipCallback,
    ) -> Option<Rc<Self>> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title("Snipping overlay");
        window.style_context().add_class("snip-overlay");
        let factor = f64::from(screenshot.width()) / (monitor.width / monitor.scale);
        let screenshot_surface = screenshot.create_surface(1, None::<&gdk::Window>)?;
        let dimmed_surface = dim(&screenshot_surface, screenshot.width(), screenshot.height())?;
        let layers = gtk::Overlay::new();
        window.add(&layers);
        let area = gtk::DrawingArea::new();
        area.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        layers.add(&area);
        let overlay = Rc::new(SnipOverlay {
            window,
            area,
            screenshot,
            screenshot_surface,
            dimmed_surface,
            windows,
            factor,
            mode: RefCell::new("rectangle"),
            start: Cell::new(None),
            current: Cell::new(None),
            points: RefCell::new(Vec::new()),
            hover: Cell::new(None),
            finished: Cell::new(false),
            mode_buttons: RefCell::new(HashMap::new()),
            on_done: RefCell::new(Some(on_done)),
        });
        {
            let drawing = Rc::clone(&overlay);
            overlay.area.connect_draw(move |_, cr| {
                drawing.draw(cr);
                glib::Propagation::Proceed
            });
        }
        {
            let pressing = Rc::clone(&overlay);
            overlay
                .area
                .connect_button_press_event(move |_, event| pressing.on_press(event));
        }
        {
            let moving = Rc::clone(&overlay);
            overlay
                .area
                .connect_motion_notify_event(move |_, event| moving.on_motion(event));
        }
        {
            let releasing = Rc::clone(&overlay);
            overlay
                .area
                .connect_button_release_event(move |_, event| releasing.on_release(event));
        }
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.style_context().add_class("snip-toolbar");
        toolbar.set_halign(gtk::Align::Center);
        toolbar.set_valign(gtk::Align::Start);
        toolbar.set_margin_top(16);
        for (mode, tooltip, icon) in MODES {
            let button = gtk::ToggleButton::new();
            button.set_image(Some(&ThemedImage::new(icon, BUTTON_ICON_SIZE).image));
            button.set_tooltip_text(Some(tooltip));
            let toggling = Rc::clone(&overlay);
            button.connect_toggled(move |button| toggling.on_mode_toggled(button, mode));
            overlay
                .mode_buttons
                .borrow_mut()
                .insert(mode, button.clone());
            toolbar.pack_start(&button, false, false, 0);
        }
        toolbar.pack_start(
            &gtk::Separator::new(gtk::Orientation::Vertical),
            false,
            false,
            0,
        );
        let close = gtk::Button::new();
        close.set_image(Some(&ThemedImage::new("x-mark", BUTTON_ICON_SIZE).image));
        close.set_tooltip_text(Some("Close"));
        {
            let closing = Rc::clone(&overlay);
            close.connect_clicked(move |_| closing.finish(None));
        }
        toolbar.pack_start(&close, false, false, 0);
        layers.add_overlay(&toolbar);
        let rectangle = overlay.mode_buttons.borrow().get("rectangle").cloned();
        if let Some(rectangle) = rectangle {
            rectangle.set_active(true);
        }
        {
            let typing = Rc::clone(&overlay);
            overlay.window.connect_key_press_event(move |_, event| {
                if event.keyval() == gdk::keys::constants::Escape {
                    typing.finish(None);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        overlay.window.fullscreen();
        overlay.window.show_all();
        Some(overlay)
    }

    fn on_mode_toggled(&self, button: &gtk::ToggleButton, mode: &'static str) {
        if !button.is_active() {
            if *self.mode.borrow() == mode {
                button.set_active(true);
            }
            return;
        }
        if mode == "fullscreen" {
            self.finish(self.screenshot.copy());
            return;
        }
        *self.mode.borrow_mut() = mode;
        self.start.set(None);
        self.current.set(None);
        self.hover.set(None);
        self.points.borrow_mut().clear();
        let others: Vec<gtk::ToggleButton> = self
            .mode_buttons
            .borrow()
            .iter()
            .filter(|(other, button)| **other != mode && button.is_active())
            .map(|(_, button)| button.clone())
            .collect();
        for other in others {
            other.set_active(false);
        }
        self.area.queue_draw();
    }

    fn paint_screenshot(&self, cr: &Context, surface: &cairo::Surface) {
        let _ = cr.save();
        cr.scale(1.0 / self.factor, 1.0 / self.factor);
        let _ = cr.set_source_surface(surface, 0.0, 0.0);
        let _ = cr.paint();
        let _ = cr.restore();
    }

    fn rect_from_drag(&self) -> Option<(f64, f64, f64, f64)> {
        let ((x1, y1), (x2, y2)) = (self.start.get()?, self.current.get()?);
        Some((x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()))
    }

    fn selection_path(&self, cr: &Context) -> bool {
        let mode = *self.mode.borrow();
        if mode == "rectangle"
            && let Some((x, y, width, height)) = self.rect_from_drag()
        {
            cr.rectangle(x, y, width, height);
            return true;
        }
        let points = self.points.borrow();
        if mode == "freeform" && points.len() > 1 {
            cr.move_to(points[0].0, points[0].1);
            for point in &points[1..] {
                cr.line_to(point.0, point.1);
            }
            cr.close_path();
            return true;
        }
        if mode == "window"
            && let Some((x, y, width, height)) = self.hover.get()
        {
            cr.rectangle(x, y, width, height);
            return true;
        }
        false
    }

    fn draw(&self, cr: &Context) {
        self.paint_screenshot(cr, &self.dimmed_surface);
        let _ = cr.save();
        if self.selection_path(cr) {
            let path = cr.copy_path();
            cr.clip();
            self.paint_screenshot(cr, &self.screenshot_surface);
            let _ = cr.restore();
            cr.new_path();
            if let Ok(path) = path {
                cr.append_path(&path);
            }
            cr.set_source_rgba(0.9, 0.93, 0.95, 0.9);
            cr.set_line_width(1.5);
            let _ = cr.stroke();
        } else {
            let _ = cr.restore();
        }
    }

    fn window_at(&self, x: f64, y: f64) -> Option<WindowRect> {
        self.windows
            .iter()
            .find(|(wx, wy, width, height)| {
                *wx <= x && x <= wx + width && *wy <= y && y <= wy + height
            })
            .copied()
    }

    fn on_press(&self, event: &gdk::EventButton) -> glib::Propagation {
        if event.button() != 1 {
            return glib::Propagation::Proceed;
        }
        let (x, y) = event.position();
        if *self.mode.borrow() == "window" {
            if let Some((wx, wy, width, height)) = self.hover.get() {
                self.finish(self.crop_rect(wx, wy, width, height));
            }
            return glib::Propagation::Stop;
        }
        self.start.set(Some((x, y)));
        self.current.set(Some((x, y)));
        *self.points.borrow_mut() = vec![(x, y)];
        glib::Propagation::Stop
    }

    fn on_motion(&self, event: &gdk::EventMotion) -> glib::Propagation {
        let (x, y) = event.position();
        if *self.mode.borrow() == "window" {
            let hover = self.window_at(x, y);
            if hover == self.hover.get() {
                return glib::Propagation::Stop;
            }
            self.hover.set(hover);
        } else if self.start.get().is_some() {
            self.current.set(Some((x, y)));
            if *self.mode.borrow() == "freeform" {
                self.points.borrow_mut().push((x, y));
            }
        } else {
            return glib::Propagation::Stop;
        }
        self.area.queue_draw();
        glib::Propagation::Stop
    }

    fn on_release(&self, event: &gdk::EventButton) -> glib::Propagation {
        if event.button() != 1 || self.start.get().is_none() {
            return glib::Propagation::Proceed;
        }
        let mode = *self.mode.borrow();
        if mode == "rectangle" {
            if let Some((x, y, width, height)) = self.rect_from_drag()
                && width > 2.0
                && height > 2.0
            {
                self.finish(self.crop_rect(x, y, width, height));
                return glib::Propagation::Stop;
            }
        } else if mode == "freeform" && self.points.borrow().len() > 2 {
            let points = self.points.borrow().clone();
            self.finish(self.crop_freeform(&points));
            return glib::Propagation::Stop;
        }
        self.start.set(None);
        self.current.set(None);
        self.points.borrow_mut().clear();
        self.area.queue_draw();
        glib::Propagation::Stop
    }

    fn to_pixels(&self, x: f64, y: f64, width: f64, height: f64) -> (i32, i32, i32, i32) {
        let (image_width, image_height) = (self.screenshot.width(), self.screenshot.height());
        let px = python_round(x * self.factor).clamp(0, image_width - 1);
        let py = python_round(y * self.factor).clamp(0, image_height - 1);
        let pw = python_round(width * self.factor)
            .min(image_width - px)
            .max(1);
        let ph = python_round(height * self.factor)
            .min(image_height - py)
            .max(1);
        (px, py, pw, ph)
    }

    fn crop_rect(&self, x: f64, y: f64, width: f64, height: f64) -> Option<Pixbuf> {
        let (px, py, pw, ph) = self.to_pixels(x, y, width, height);
        self.screenshot.new_subpixbuf(px, py, pw, ph).copy()
    }

    fn crop_freeform(&self, points: &[Point]) -> Option<Pixbuf> {
        let min_x = points
            .iter()
            .map(|point| point.0)
            .fold(f64::INFINITY, f64::min);
        let max_x = points
            .iter()
            .map(|point| point.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = points
            .iter()
            .map(|point| point.1)
            .fold(f64::INFINITY, f64::min);
        let max_y = points
            .iter()
            .map(|point| point.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let (px, py, pw, ph) = self.to_pixels(min_x, min_y, max_x - min_x, max_y - min_y);
        let surface = ImageSurface::create(Format::ARgb32, pw, ph).ok()?;
        {
            let cr = Context::new(&surface).ok()?;
            let (first, rest) = points.split_first()?;
            cr.move_to(
                first.0 * self.factor - f64::from(px),
                first.1 * self.factor - f64::from(py),
            );
            for (x, y) in rest {
                cr.line_to(
                    x * self.factor - f64::from(px),
                    y * self.factor - f64::from(py),
                );
            }
            cr.close_path();
            cr.clip();
            cr.set_source_surface(&self.screenshot_surface, -f64::from(px), -f64::from(py))
                .ok()?;
            cr.paint().ok()?;
        }
        gdk::pixbuf_get_from_surface(&surface, 0, 0, pw, ph)
    }

    fn finish(&self, pixbuf: Option<Pixbuf>) {
        if self.finished.replace(true) {
            return;
        }
        if pixbuf.is_some() {
            let _ = Command::new("pw-play")
                .arg(hypr_dir().join("sounds/screenshot.mp3"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        unsafe { self.window.destroy() };
        if let Some(on_done) = self.on_done.borrow_mut().take() {
            on_done(pixbuf);
        }
    }
}
