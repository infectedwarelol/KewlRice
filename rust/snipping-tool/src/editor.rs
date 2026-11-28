use crate::capture::copy_image;
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin};
use gdk::prelude::*;
use gdk_pixbuf::{InterpType, Pixbuf};

use gtk::prelude::*;
use kewl_gtk::{ThemedImage, hex_to_rgb};
use kewl_hypr::{dispatch, request_json};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

const PEN_COLORS: [&str; 8] = [
    "#000000", "#ffffff", "#e81123", "#ffb900", "#16c60c", "#0078d7", "#e3008c", "#886ce4",
];
const HIGHLIGHTER_COLORS: [&str; 6] = [
    "#fff100", "#16c60c", "#00b7c3", "#e3008c", "#ff8c00", "#886ce4",
];
const ERASER_RADIUS: f64 = 10.0;
const BUTTON_ICON_SIZE: i32 = 16;
const BLUR_STRENGTH: i32 = 14;
const TITLE: &str = "Snip & Sketch";

struct InkTool {
    name: &'static str,
    label: &'static str,
    icon: &'static str,
    colors: &'static [&'static str],
}

const INK_TOOLS: [InkTool; 3] = [
    InkTool {
        name: "pen",
        label: "Ballpoint pen",
        icon: "pencil",
        colors: &PEN_COLORS,
    },
    InkTool {
        name: "pencil",
        label: "Pencil",
        icon: "pencil-square",
        colors: &PEN_COLORS,
    },
    InkTool {
        name: "highlighter",
        label: "Highlighter",
        icon: "paint-brush",
        colors: &HIGHLIGHTER_COLORS,
    },
];

#[derive(Clone)]
struct ToolSettings {
    color: String,
    size: i32,
    alpha: f64,
}

fn default_settings() -> HashMap<&'static str, ToolSettings> {
    HashMap::from([
        (
            "pen",
            ToolSettings {
                color: "#e81123".into(),
                size: 4,
                alpha: 1.0,
            },
        ),
        (
            "pencil",
            ToolSettings {
                color: "#000000".into(),
                size: 2,
                alpha: 0.75,
            },
        ),
        (
            "highlighter",
            ToolSettings {
                color: "#fff100".into(),
                size: 18,
                alpha: 0.4,
            },
        ),
    ])
}

type Rect = (f64, f64, f64, f64);
type BlurCache = (Pixbuf, Rect, Option<(cairo::Surface, i32, i32)>);

enum Item {
    Stroke {
        tool: &'static str,
        color: String,
        size: i32,
        alpha: f64,
        points: Vec<(f64, f64)>,
    },
    Blur {
        rect: Rect,
        cache: RefCell<Option<BlurCache>>,
    },
}

impl Item {
    fn blur(rect: Rect) -> Self {
        Item::Blur {
            rect,
            cache: RefCell::new(None),
        }
    }
}

fn draw_stroke(
    cr: &Context,
    tool: &str,
    color: &str,
    size: i32,
    alpha: f64,
    points: &[(f64, f64)],
) {
    let Some(first) = points.first() else {
        return;
    };
    let [red, green, blue] = hex_to_rgb(color).unwrap_or([0.0; 3]);
    cr.set_source_rgba(red, green, blue, alpha);
    cr.set_line_width(f64::from(size));
    cr.set_line_join(LineJoin::Round);
    cr.set_line_cap(if tool == "highlighter" {
        LineCap::Square
    } else {
        LineCap::Round
    });
    cr.move_to(first.0, first.1);
    if points.len() == 1 {
        cr.line_to(first.0 + 0.01, first.1);
    }
    for point in &points[1..] {
        cr.line_to(point.0, point.1);
    }
    let _ = cr.stroke();
}

fn blurred_region(image: &Pixbuf, rect: Rect) -> Option<(Pixbuf, i32, i32)> {
    let round = |value: f64| value.round_ties_even() as i32;
    let (x, y) = (round(rect.0).max(0), round(rect.1).max(0));
    let width = round(rect.2).min(image.width() - x);
    let height = round(rect.3).min(image.height() - y);
    if width < 2 || height < 2 {
        return None;
    }
    let region = image.new_subpixbuf(x, y, width, height);
    let small = region.scale_simple(
        (width / BLUR_STRENGTH).max(1),
        (height / BLUR_STRENGTH).max(1),
        InterpType::Hyper,
    )?;
    Some((
        small.scale_simple(width, height, InterpType::Bilinear)?,
        x,
        y,
    ))
}

fn blurred_surface(
    rect: Rect,
    cache: &RefCell<Option<BlurCache>>,
    image: &Pixbuf,
) -> Option<(cairo::Surface, i32, i32)> {
    if let Some((cached_image, cached_rect, surface)) = cache.borrow().as_ref()
        && cached_image.as_ptr() == image.as_ptr()
        && *cached_rect == rect
    {
        return surface.clone();
    }
    let surface = blurred_region(image, rect)
        .and_then(|(blurred, x, y)| Some((blurred.create_surface(1, None::<&gdk::Window>)?, x, y)));
    *cache.borrow_mut() = Some((image.clone(), rect, surface.clone()));
    surface
}

fn draw_item(cr: &Context, item: &Item, image: &Pixbuf) {
    match item {
        Item::Stroke {
            tool,
            color,
            size,
            alpha,
            points,
        } => draw_stroke(cr, tool, color, *size, *alpha, points),
        Item::Blur { rect, cache } => {
            if let Some((surface, x, y)) = blurred_surface(*rect, cache, image) {
                let (width, height) = cairo::ImageSurface::try_from(surface.clone())
                    .map_or((0, 0), |image| (image.width(), image.height()));
                let _ = cr.set_source_surface(&surface, f64::from(x), f64::from(y));
                cr.rectangle(
                    f64::from(x),
                    f64::from(y),
                    f64::from(width),
                    f64::from(height),
                );
                let _ = cr.fill();
            }
        }
    }
}

fn normalized(x1: f64, y1: f64, x2: f64, y2: f64) -> Rect {
    (x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs())
}

fn compose(image: &Pixbuf, items: &[Rc<Item>]) -> Option<Pixbuf> {
    let (width, height) = (image.width(), image.height());
    let surface = ImageSurface::create(Format::ARgb32, width, height).ok()?;
    {
        let cr = Context::new(&surface).ok()?;
        cr.set_source_pixbuf(image, 0.0, 0.0);
        cr.paint().ok()?;
        for item in items {
            draw_item(&cr, item, image);
        }
    }
    gdk::pixbuf_get_from_surface(&surface, 0, 0, width, height)
}

fn icon_button<B: IsA<gtk::Button> + IsA<gtk::Widget>>(
    button: B,
    icon: &str,
    tooltip: &str,
) -> (B, ThemedImage) {
    let image = ThemedImage::new(icon, BUTTON_ICON_SIZE);
    button.set_image(Some(&image.image));
    button.set_always_show_image(true);
    button
        .upcast_ref::<gtk::Widget>()
        .set_tooltip_text(Some(tooltip));
    (button, image)
}

type ButtonAction<'a> = (&'a gtk::Button, fn(&SnipEditor));

struct Drawing {
    item: Item,
    blur_start: Option<(f64, f64)>,
}

pub struct SnipEditor {
    pub window: gtk::Window,
    on_new: Box<dyn Fn(f64)>,
    image: RefCell<Option<Pixbuf>>,
    cached_surface: RefCell<Option<(Pixbuf, cairo::Surface)>>,
    strokes: RefCell<Vec<Rc<Item>>>,
    history: RefCell<Vec<(Pixbuf, Vec<Rc<Item>>)>>,
    future: RefCell<Vec<(Pixbuf, Vec<Rc<Item>>)>>,
    tool: RefCell<&'static str>,
    settings: RefCell<HashMap<&'static str, ToolSettings>>,
    drawing: RefCell<Option<Drawing>>,
    erasing: Cell<bool>,
    erase_saved: Cell<bool>,
    crop_rect: Cell<Option<Rect>>,
    crop_start: Cell<Option<(f64, f64)>>,
    zoom: Cell<f64>,
    tool_buttons: RefCell<Vec<(&'static str, gtk::ToggleButton)>>,
    updating_tools: Cell<bool>,
    updating_swatches: Cell<bool>,
    stack: gtk::Stack,
    scroller: gtk::ScrolledWindow,
    canvas: gtk::DrawingArea,
    toast: gtk::Revealer,
    toast_label: gtk::Label,
    toast_timer: Rc<RefCell<Option<glib::SourceId>>>,
    context_menu: gtk::Menu,
    is_fullscreen: Cell<bool>,
    widgets: RefCell<Option<Toolbar>>,
}

struct Toolbar {
    crop_button: gtk::ToggleButton,
    crop_apply: gtk::Button,
    crop_cancel: gtk::Button,
    undo_button: gtk::Button,
    redo_button: gtk::Button,
    copy_button: gtk::Button,
    save_button: gtk::Button,
    fullscreen_button: gtk::Button,
    fullscreen_icon: ThemedImage,
}

impl SnipEditor {
    pub fn new(on_new: Box<dyn Fn(f64)>) -> Rc<Self> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(TITLE);
        window.style_context().add_class("snip-editor");
        kewl_gtk::use_rgba_visual(&window);
        window.set_app_paintable(true);
        window.set_default_size(1100, 720);
        let toast_label = gtk::Label::new(None);
        toast_label.style_context().add_class("snip-toast");
        let toast = gtk::Revealer::new();
        toast.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        toast.set_halign(gtk::Align::Center);
        toast.set_valign(gtk::Align::End);
        toast.add(&toast_label);
        let editor = Rc::new(SnipEditor {
            window,
            on_new,
            image: RefCell::new(None),
            cached_surface: RefCell::new(None),
            strokes: RefCell::new(Vec::new()),
            history: RefCell::new(Vec::new()),
            future: RefCell::new(Vec::new()),
            tool: RefCell::new("pen"),
            settings: RefCell::new(default_settings()),
            drawing: RefCell::new(None),
            erasing: Cell::new(false),
            erase_saved: Cell::new(false),
            crop_rect: Cell::new(None),
            crop_start: Cell::new(None),
            zoom: Cell::new(1.0),
            tool_buttons: RefCell::new(Vec::new()),
            updating_tools: Cell::new(false),
            updating_swatches: Cell::new(false),
            stack: gtk::Stack::new(),
            scroller: gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>),
            canvas: gtk::DrawingArea::new(),
            toast,
            toast_label,
            toast_timer: Rc::new(RefCell::new(None)),
            context_menu: gtk::Menu::new(),
            is_fullscreen: Cell::new(false),
            widgets: RefCell::new(None),
        });
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        editor.window.add(&root);
        let toolbar = editor.build_toolbar();
        root.pack_start(&editor.drag_handle(&toolbar), false, false, 0);
        let layers = gtk::Overlay::new();
        root.pack_start(&layers, true, true, 0);
        layers.add(&editor.stack);
        editor
            .stack
            .add_named(&editor.drag_handle(&Self::build_empty_page()), "empty");
        editor.build_canvas();
        editor.stack.add_named(&editor.scroller, "canvas");
        layers.add_overlay(&editor.toast);
        for (label, copy) in [("Copy", true), ("Save as", false)] {
            let item = gtk::MenuItem::with_label(label);
            let weak = Rc::downgrade(&editor);
            item.connect_activate(move |_| {
                if let Some(editor) = weak.upgrade() {
                    if copy {
                        editor.copy();
                    } else {
                        editor.save_as();
                    }
                }
            });
            editor.context_menu.append(&item);
        }
        editor.context_menu.show_all();
        {
            let weak = Rc::downgrade(&editor);
            editor.window.connect_window_state_event(move |_, event| {
                if let Some(editor) = weak.upgrade() {
                    editor.on_window_state(event);
                }
                glib::Propagation::Proceed
            });
        }
        {
            let weak = Rc::downgrade(&editor);
            editor
                .window
                .connect_key_press_event(move |_, event| match weak.upgrade() {
                    Some(editor) if editor.on_key(event) => glib::Propagation::Stop,
                    _ => glib::Propagation::Proceed,
                });
        }
        editor.window.show_all();
        editor.set_crop_controls(false);
        editor.update_buttons();
        editor
    }

    fn with_toolbar<T>(&self, action: impl FnOnce(&Toolbar) -> T) -> Option<T> {
        self.widgets.borrow().as_ref().map(action)
    }

    fn crop_active(&self) -> bool {
        self.with_toolbar(|toolbar| toolbar.crop_button.is_active())
            .unwrap_or(false)
    }

    fn set_crop_active(&self, active: bool) {
        let button = self.with_toolbar(|toolbar| toolbar.crop_button.clone());
        if let Some(button) = button {
            button.set_active(active);
        }
    }

    fn drag_handle(self: &Rc<Self>, child: &impl IsA<gtk::Widget>) -> gtk::EventBox {
        let handle = gtk::EventBox::new();
        handle.set_above_child(false);
        handle.add(child);
        let weak = Rc::downgrade(self);
        handle.connect_button_press_event(move |_, event| {
            if event.button() != 1 || event.event_type() != gdk::EventType::ButtonPress {
                return glib::Propagation::Proceed;
            }
            if let Some(editor) = weak.upgrade() {
                let (x, y) = event.root();
                editor.window.begin_move_drag(
                    event.button() as i32,
                    x as i32,
                    y as i32,
                    event.time(),
                );
            }
            glib::Propagation::Stop
        });
        handle
    }

    fn toggle_fullscreen(&self) {
        if self.is_fullscreen.get() {
            self.window.unfullscreen();
        } else {
            self.window.fullscreen();
        }
    }

    fn on_window_state(&self, event: &gdk::EventWindowState) {
        let fullscreen = event
            .new_window_state()
            .contains(gdk::WindowState::FULLSCREEN);
        self.is_fullscreen.set(fullscreen);
        self.with_toolbar(|toolbar| {
            toolbar.fullscreen_icon.set_icon(if fullscreen {
                "arrows-pointing-in"
            } else {
                "arrows-pointing-out"
            });
            toolbar
                .fullscreen_button
                .set_tooltip_text(Some(if fullscreen {
                    "Exit full screen"
                } else {
                    "Full screen"
                }));
        });
    }

    fn minimize(&self) {
        let Ok(Value::Array(clients)) = request_json("clients") else {
            return;
        };
        let own_pid = i64::from(std::process::id());
        let mine = clients.iter().find(|client| {
            client.get("pid").and_then(Value::as_i64) == Some(own_pid)
                && client.get("title").and_then(Value::as_str) == Some(TITLE)
        });
        if let Some(address) = mine
            .and_then(|client| client.get("address"))
            .and_then(Value::as_str)
        {
            let _ = dispatch(&format!(
                "hl.dsp.window.move({{ workspace = \"special:minimized\", window = \"address:{address}\", follow = false }})"
            ));
        }
    }

    fn build_toolbar(self: &Rc<Self>) -> gtk::Box {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        bar.style_context().add_class("snip-toolbar");
        let new_menu = gtk::MenuButton::new();
        let new_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        new_box.pack_start(
            &ThemedImage::new("plus", BUTTON_ICON_SIZE).image,
            false,
            false,
            0,
        );
        new_box.pack_start(&gtk::Label::new(Some("New")), false, false, 0);
        new_box.pack_start(
            &ThemedImage::new("chevron-down", BUTTON_ICON_SIZE).image,
            false,
            false,
            0,
        );
        new_menu.add(&new_box);
        let popover = gtk::Popover::new(None::<&gtk::Widget>);
        let options = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for side in 0..4 {
            match side {
                0 => options.set_margin_top(6),
                1 => options.set_margin_bottom(6),
                2 => options.set_margin_start(6),
                _ => options.set_margin_end(6),
            }
        }
        for (label, delay) in [
            ("Snip now", Some(0.0)),
            ("Snip in 3 seconds", Some(3.0)),
            ("Snip in 10 seconds", Some(10.0)),
            ("Open file", None),
        ] {
            let item = gtk::Button::with_label(label);
            if let Some(child) = item.child() {
                child.set_halign(gtk::Align::Start);
            }
            let weak = Rc::downgrade(self);
            let pop = popover.clone();
            item.connect_clicked(move |_| {
                pop.popdown();
                if let Some(editor) = weak.upgrade() {
                    match delay {
                        Some(delay) => (editor.on_new)(delay),
                        None => editor.open_file(),
                    }
                }
            });
            options.pack_start(&item, false, false, 0);
        }
        options.show_all();
        popover.add(&options);
        new_menu.set_popover(Some(&popover));
        new_menu.set_tooltip_text(Some("New snip (Ctrl+N)"));
        bar.pack_start(&new_menu, false, false, 0);
        let center = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        for tool in &INK_TOOLS {
            let (button, _) = icon_button(gtk::ToggleButton::new(), tool.icon, tool.label);
            self.connect_tool(&button, tool.name);
            let weak = Rc::downgrade(self);
            let name = tool.name;
            button.connect_button_press_event(move |button, event| match weak.upgrade() {
                Some(editor)
                    if event.button() == 1
                        && button.is_active()
                        && *editor.tool.borrow() == name =>
                {
                    editor.show_tool_options(button, name);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
            center.pack_start(&button, false, false, 0);
        }
        for (name, icon, label) in [
            ("eraser", "backspace", "Eraser"),
            ("blur", "eye-slash", "Blur"),
        ] {
            let (button, _) = icon_button(gtk::ToggleButton::new(), icon, label);
            self.connect_tool(&button, name);
            center.pack_start(&button, false, false, 0);
        }
        center.pack_start(
            &gtk::Separator::new(gtk::Orientation::Vertical),
            false,
            false,
            0,
        );
        let (crop_button, _) = icon_button(gtk::ToggleButton::new(), "scissors", "Image crop");
        {
            let weak = Rc::downgrade(self);
            crop_button.connect_toggled(move |button| {
                if let Some(editor) = weak.upgrade() {
                    editor.on_crop_toggled(button.is_active());
                }
            });
        }
        center.pack_start(&crop_button, false, false, 0);
        let (crop_apply, _) = icon_button(gtk::Button::new(), "check", "Apply crop (Enter)");
        let (crop_cancel, _) = icon_button(gtk::Button::new(), "x-mark", "Cancel crop (Esc)");
        center.pack_start(&crop_apply, false, false, 0);
        center.pack_start(&crop_cancel, false, false, 0);
        center.pack_start(
            &gtk::Separator::new(gtk::Orientation::Vertical),
            false,
            false,
            0,
        );
        let (undo_button, _) = icon_button(gtk::Button::new(), "arrow-uturn-left", "Undo (Ctrl+Z)");
        let (redo_button, _) =
            icon_button(gtk::Button::new(), "arrow-uturn-right", "Redo (Ctrl+Y)");
        center.pack_start(&undo_button, false, false, 0);
        center.pack_start(&redo_button, false, false, 0);
        bar.set_center_widget(Some(&center));
        let (close, _) = icon_button(gtk::Button::new(), "x-mark", "Close");
        close.style_context().add_class("window-close-button");
        bar.pack_end(&close, false, false, 0);
        let (fullscreen_button, fullscreen_icon) =
            icon_button(gtk::Button::new(), "arrows-pointing-out", "Full screen");
        bar.pack_end(&fullscreen_button, false, false, 0);
        let (minimize, _) = icon_button(
            gtk::Button::new(),
            "minus",
            "Minimize (bring it back with Super + Shift + N or Alt + Tab)",
        );
        bar.pack_end(&minimize, false, false, 0);
        bar.pack_end(
            &gtk::Separator::new(gtk::Orientation::Vertical),
            false,
            false,
            0,
        );
        let (save_button, _) =
            icon_button(gtk::Button::new(), "arrow-down-tray", "Save as (Ctrl+S)");
        bar.pack_end(&save_button, false, false, 0);
        let (copy_button, _) =
            icon_button(gtk::Button::new(), "document-duplicate", "Copy (Ctrl+C)");
        bar.pack_end(&copy_button, false, false, 0);
        let actions: [ButtonAction; 7] = [
            (&crop_apply, SnipEditor::apply_crop),
            (&crop_cancel, |editor| editor.set_crop_active(false)),
            (&undo_button, SnipEditor::undo),
            (&redo_button, SnipEditor::redo),
            (&close, |editor| editor.window.close()),
            (&fullscreen_button, SnipEditor::toggle_fullscreen),
            (&minimize, SnipEditor::minimize),
        ];
        for (button, action) in actions {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(editor) = weak.upgrade() {
                    action(&editor);
                }
            });
        }
        for (button, copy) in [(&save_button, false), (&copy_button, true)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(editor) = weak.upgrade() {
                    if copy {
                        editor.copy();
                    } else {
                        editor.save_as();
                    }
                }
            });
        }
        *self.widgets.borrow_mut() = Some(Toolbar {
            crop_button,
            crop_apply,
            crop_cancel,
            undo_button,
            redo_button,
            copy_button,
            save_button,
            fullscreen_button,
            fullscreen_icon,
        });
        let pen = self
            .tool_buttons
            .borrow()
            .iter()
            .find(|(name, _)| *name == "pen")
            .map(|(_, button)| button.clone());
        if let Some(pen) = pen {
            pen.set_active(true);
        }
        bar
    }

    fn connect_tool(self: &Rc<Self>, button: &gtk::ToggleButton, name: &'static str) {
        let weak = Rc::downgrade(self);
        button.connect_toggled(move |button| {
            if let Some(editor) = weak.upgrade() {
                editor.on_tool_toggled(button, name);
            }
        });
        self.tool_buttons.borrow_mut().push((name, button.clone()));
    }

    fn build_empty_page() -> gtk::Box {
        let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
        page.set_valign(gtk::Align::Center);
        let title = gtk::Label::new(Some(TITLE));
        title.style_context().add_class("snip-empty-title");
        let hint = gtk::Label::new(Some(
            "Take a snip with the New button or Super + Shift + S,\nthen draw on it, crop it and copy it.",
        ));
        hint.set_justify(gtk::Justification::Center);
        hint.style_context().add_class("snip-empty-hint");
        page.pack_start(&title, false, false, 0);
        page.pack_start(&hint, false, false, 0);
        page
    }

    fn build_canvas(self: &Rc<Self>) {
        {
            let weak = Rc::downgrade(self);
            self.scroller.connect_size_allocate(move |_, _| {
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(editor) = weak.upgrade() {
                        editor.fit_zoom();
                    }
                });
            });
        }
        let holder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        holder.style_context().add_class("snip-canvas-holder");
        holder.set_halign(gtk::Align::Center);
        holder.set_valign(gtk::Align::Center);
        self.canvas.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        {
            let weak = Rc::downgrade(self);
            self.canvas.connect_draw(move |_, cr| {
                if let Some(editor) = weak.upgrade() {
                    editor.draw(cr);
                }
                glib::Propagation::Proceed
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.canvas
                .connect_button_press_event(move |_, event| match weak.upgrade() {
                    Some(editor) if editor.on_press(event) => glib::Propagation::Stop,
                    _ => glib::Propagation::Proceed,
                });
        }
        {
            let weak = Rc::downgrade(self);
            self.canvas
                .connect_motion_notify_event(move |_, event| match weak.upgrade() {
                    Some(editor) if editor.on_motion(event.position()) => glib::Propagation::Stop,
                    _ => glib::Propagation::Proceed,
                });
        }
        {
            let weak = Rc::downgrade(self);
            self.canvas
                .connect_button_release_event(move |_, event| match weak.upgrade() {
                    Some(editor) if editor.on_release(event.button()) => glib::Propagation::Stop,
                    _ => glib::Propagation::Proceed,
                });
        }
        holder.pack_start(&self.canvas, false, false, 0);
        self.scroller.add(&holder);
    }

    pub fn load(&self, pixbuf: Pixbuf) {
        *self.image.borrow_mut() = Some(pixbuf);
        self.strokes.borrow_mut().clear();
        self.history.borrow_mut().clear();
        self.future.borrow_mut().clear();
        self.set_crop_active(false);
        self.stack.set_visible_child_name("canvas");
        self.fit_zoom();
        self.update_buttons();
    }

    fn fit_zoom(&self) {
        let Some(image) = self.image.borrow().clone() else {
            return;
        };
        let allocation = self.scroller.allocation();
        let available_width = if allocation.width() > 1 {
            f64::from((allocation.width() - 40).max(200))
        } else {
            1040.0
        };
        let available_height = if allocation.height() > 1 {
            f64::from((allocation.height() - 40).max(200))
        } else {
            620.0
        };
        let zoom = 1.0_f64
            .min(available_width / f64::from(image.width()))
            .min(available_height / f64::from(image.height()));
        self.zoom.set(zoom);
        self.canvas.set_size_request(
            (f64::from(image.width()) * zoom) as i32,
            (f64::from(image.height()) * zoom) as i32,
        );
        self.canvas.queue_draw();
    }

    fn to_image(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x / self.zoom.get(), y / self.zoom.get())
    }

    fn image_surface(&self, image: &Pixbuf) -> Option<cairo::Surface> {
        let stale = self
            .cached_surface
            .borrow()
            .as_ref()
            .is_none_or(|(cached, _)| cached.as_ptr() != image.as_ptr());
        if stale {
            let surface = image.create_surface(1, None::<&gdk::Window>)?;
            *self.cached_surface.borrow_mut() = Some((image.clone(), surface));
        }
        self.cached_surface
            .borrow()
            .as_ref()
            .map(|(_, surface)| surface.clone())
    }

    fn draw(&self, cr: &Context) {
        let Some(image) = self.image.borrow().clone() else {
            return;
        };
        let zoom = self.zoom.get();
        cr.scale(zoom, zoom);
        if let Some(surface) = self.image_surface(&image) {
            let _ = cr.set_source_surface(&surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        for item in self.strokes.borrow().iter() {
            draw_item(cr, item, &image);
        }
        if let Some(drawing) = self.drawing.borrow().as_ref() {
            draw_item(cr, &drawing.item, &image);
            if let Item::Blur { rect, .. } = &drawing.item {
                cr.rectangle(rect.0, rect.1, rect.2, rect.3);
                cr.set_source_rgba(0.9, 0.93, 0.95, 0.9);
                cr.set_line_width(1.5 / zoom);
                let _ = cr.stroke();
            }
        }
        if self.crop_active()
            && let Some((x, y, width, height)) = self.crop_rect.get()
        {
            cr.rectangle(
                0.0,
                0.0,
                f64::from(image.width()),
                f64::from(image.height()),
            );
            cr.rectangle(x, y + height, width, -height);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
            let _ = cr.fill();
            cr.rectangle(x, y, width, height);
            cr.set_source_rgba(0.9, 0.93, 0.95, 0.95);
            cr.set_line_width(2.0 / zoom);
            let _ = cr.stroke();
        }
    }

    fn on_tool_toggled(&self, button: &gtk::ToggleButton, name: &'static str) {
        if self.updating_tools.replace(true) {
            return;
        }
        if button.is_active() {
            *self.tool.borrow_mut() = name;
            self.set_crop_active(false);
            let others: Vec<gtk::ToggleButton> = self
                .tool_buttons
                .borrow()
                .iter()
                .filter(|(other, _)| *other != name)
                .map(|(_, button)| button.clone())
                .collect();
            for other in others {
                other.set_active(false);
            }
        } else if *self.tool.borrow() == name {
            button.set_active(true);
        }
        self.updating_tools.set(false);
    }

    fn show_tool_options(self: &Rc<Self>, button: &gtk::ToggleButton, name: &'static str) {
        let Some(tool) = INK_TOOLS.iter().find(|tool| tool.name == name) else {
            return;
        };
        let settings = self.settings.borrow().get(name).cloned();
        let Some(settings) = settings else {
            return;
        };
        let popover = gtk::Popover::new(Some(button));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.set_margin_top(10);
        content.set_margin_bottom(10);
        content.set_margin_start(10);
        content.set_margin_end(10);
        let grid = gtk::FlowBox::new();
        grid.set_max_children_per_line(4);
        grid.set_selection_mode(gtk::SelectionMode::None);
        let swatches: Rc<RefCell<Vec<gtk::ToggleButton>>> = Rc::new(RefCell::new(Vec::new()));
        for color in tool.colors {
            let swatch = gtk::ToggleButton::new();
            swatch.style_context().add_class("color-swatch");
            let dot = gtk::DrawingArea::new();
            dot.set_size_request(22, 22);
            dot.connect_draw(move |widget, cr| {
                let (width, height) = (
                    f64::from(widget.allocated_width()),
                    f64::from(widget.allocated_height()),
                );
                cr.arc(
                    width / 2.0,
                    height / 2.0,
                    width.min(height) / 2.0 - 1.0,
                    0.0,
                    2.0 * PI,
                );
                let [red, green, blue] = hex_to_rgb(color).unwrap_or([0.0; 3]);
                cr.set_source_rgb(red, green, blue);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                glib::Propagation::Proceed
            });
            swatch.add(&dot);
            swatch.set_active(*color == settings.color);
            let weak = Rc::downgrade(self);
            let all = Rc::clone(&swatches);
            swatch.connect_clicked(move |button| {
                if let Some(editor) = weak.upgrade() {
                    editor.pick_color(button, name, color, &all.borrow());
                }
            });
            swatches.borrow_mut().push(swatch.clone());
            grid.add(&swatch);
        }
        content.pack_start(&grid, false, false, 0);
        let size_label = gtk::Label::new(Some("Size"));
        size_label.set_halign(gtk::Align::Start);
        content.pack_start(&size_label, false, false, 0);
        let size = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 40.0, 1.0);
        size.set_value(f64::from(settings.size));
        size.set_draw_value(false);
        size.set_size_request(180, -1);
        let weak = Rc::downgrade(self);
        size.connect_value_changed(move |scale| {
            if let Some(editor) = weak.upgrade()
                && let Some(settings) = editor.settings.borrow_mut().get_mut(name)
            {
                settings.size = scale.value() as i32;
            }
        });
        content.pack_start(&size, false, false, 0);
        content.show_all();
        popover.add(&content);
        popover.popup();
    }

    fn pick_color(
        &self,
        button: &gtk::ToggleButton,
        name: &str,
        color: &str,
        swatches: &[gtk::ToggleButton],
    ) {
        if self.updating_swatches.replace(true) {
            return;
        }
        if let Some(settings) = self.settings.borrow_mut().get_mut(name) {
            settings.color = color.to_owned();
        }
        for swatch in swatches {
            swatch.set_active(swatch == button);
        }
        self.updating_swatches.set(false);
    }

    fn on_crop_toggled(&self, active: bool) {
        self.set_crop_controls(active);
        let image = self.image.borrow().clone();
        self.crop_rect.set(match (active, image) {
            (true, Some(image)) => Some((
                0.0,
                0.0,
                f64::from(image.width()),
                f64::from(image.height()),
            )),
            _ => None,
        });
        self.canvas.queue_draw();
    }

    fn set_crop_controls(&self, active: bool) {
        self.with_toolbar(|toolbar| {
            toolbar.crop_apply.set_visible(active);
            toolbar.crop_cancel.set_visible(active);
        });
    }

    fn remember(&self) {
        if let Some(image) = self.image.borrow().clone() {
            self.history
                .borrow_mut()
                .push((image, self.strokes.borrow().clone()));
        }
        self.future.borrow_mut().clear();
    }

    fn undo(&self) {
        let Some((image, strokes)) = self.history.borrow_mut().pop() else {
            return;
        };
        if let Some(current) = self.image.borrow().clone() {
            self.future
                .borrow_mut()
                .push((current, self.strokes.borrow().clone()));
        }
        *self.image.borrow_mut() = Some(image);
        *self.strokes.borrow_mut() = strokes;
        self.after_change();
    }

    fn redo(&self) {
        let Some((image, strokes)) = self.future.borrow_mut().pop() else {
            return;
        };
        if let Some(current) = self.image.borrow().clone() {
            self.history
                .borrow_mut()
                .push((current, self.strokes.borrow().clone()));
        }
        *self.image.borrow_mut() = Some(image);
        *self.strokes.borrow_mut() = strokes;
        self.after_change();
    }

    fn after_change(&self) {
        self.set_crop_active(false);
        self.fit_zoom();
        self.update_buttons();
    }

    fn update_buttons(&self) {
        let has_image = self.image.borrow().is_some();
        let (has_history, has_future) = (
            !self.history.borrow().is_empty(),
            !self.future.borrow().is_empty(),
        );
        self.with_toolbar(|toolbar| {
            toolbar.copy_button.set_sensitive(has_image);
            toolbar.save_button.set_sensitive(has_image);
            toolbar.crop_button.set_sensitive(has_image);
            toolbar.undo_button.set_sensitive(has_history);
            toolbar.redo_button.set_sensitive(has_future);
        });
    }

    fn on_press(&self, event: &gdk::EventButton) -> bool {
        if self.image.borrow().is_none() {
            return false;
        }
        if event.button() == 3 {
            let trigger: &gdk::Event = event;
            self.context_menu.popup_at_pointer(Some(trigger));
            return true;
        }
        if event.button() != 1 {
            return false;
        }
        let point = self.to_image(event.position());
        let tool = *self.tool.borrow();
        if self.crop_active() {
            self.crop_start.set(Some(point));
            self.crop_rect.set(Some((point.0, point.1, 0.0, 0.0)));
        } else if tool == "eraser" {
            self.erasing.set(true);
            self.erase_at(point);
        } else if tool == "blur" {
            *self.drawing.borrow_mut() = Some(Drawing {
                item: Item::blur((point.0, point.1, 0.0, 0.0)),
                blur_start: Some(point),
            });
        } else if let Some(settings) = self.settings.borrow().get(tool).cloned() {
            *self.drawing.borrow_mut() = Some(Drawing {
                item: Item::Stroke {
                    tool,
                    color: settings.color,
                    size: settings.size,
                    alpha: settings.alpha,
                    points: vec![point],
                },
                blur_start: None,
            });
        }
        self.canvas.queue_draw();
        true
    }

    fn on_motion(&self, position: (f64, f64)) -> bool {
        let Some(image) = self.image.borrow().clone() else {
            return false;
        };
        let point = self.to_image(position);
        let (width, height) = (f64::from(image.width()), f64::from(image.height()));
        if self.crop_active()
            && let Some((x1, y1)) = self.crop_start.get()
        {
            let x2 = point.0.clamp(0.0, width);
            let y2 = point.1.clamp(0.0, height);
            self.crop_rect.set(Some(normalized(x1, y1, x2, y2)));
        } else if self.erasing.get() {
            self.erase_at(point);
        } else {
            let mut drawing = self.drawing.borrow_mut();
            match drawing.as_mut() {
                Some(Drawing {
                    item: Item::Blur { rect, cache },
                    blur_start: Some(start),
                }) => {
                    *rect = normalized(
                        start.0,
                        start.1,
                        point.0.clamp(0.0, width),
                        point.1.clamp(0.0, height),
                    );
                    *cache.borrow_mut() = None;
                }
                Some(Drawing {
                    item: Item::Stroke { points, .. },
                    ..
                }) => points.push(point),
                _ => return false,
            }
        }
        self.canvas.queue_draw();
        true
    }

    fn on_release(&self, button: u32) -> bool {
        if button != 1 {
            return false;
        }
        let finished = self.drawing.borrow_mut().take();
        if let Some(drawing) = finished {
            let item = match drawing.item {
                Item::Blur { rect, .. } => Item::blur(rect),
                stroke => stroke,
            };
            let keep = match &item {
                Item::Blur { rect, .. } => rect.2.min(rect.3) >= 2.0,
                Item::Stroke { .. } => true,
            };
            if keep {
                self.remember();
                self.strokes.borrow_mut().push(Rc::new(item));
            }
            self.update_buttons();
        }
        self.erasing.set(false);
        self.erase_saved.set(false);
        self.crop_start.set(None);
        self.canvas.queue_draw();
        true
    }

    fn touches(item: &Item, point: (f64, f64), reach: f64) -> bool {
        match item {
            Item::Blur {
                rect: (x, y, width, height),
                ..
            } => {
                x - reach <= point.0
                    && point.0 <= x + width + reach
                    && y - reach <= point.1
                    && point.1 <= y + height + reach
            }
            Item::Stroke { size, points, .. } => points.iter().any(|(px, py)| {
                (px - point.0).hypot(py - point.1) <= reach + f64::from(*size) / 2.0
            }),
        }
    }

    fn erase_at(&self, point: (f64, f64)) {
        let reach = ERASER_RADIUS / self.zoom.get();
        let keep: Vec<Rc<Item>> = self
            .strokes
            .borrow()
            .iter()
            .filter(|item| !Self::touches(item, point, reach))
            .cloned()
            .collect();
        if keep.len() != self.strokes.borrow().len() {
            if !self.erase_saved.replace(true) {
                self.remember();
            }
            *self.strokes.borrow_mut() = keep;
            self.update_buttons();
        }
    }

    fn apply_crop(&self) {
        let (Some(image), Some(rect)) = (self.image.borrow().clone(), self.crop_rect.get()) else {
            return;
        };
        let round = |value: f64| value.round_ties_even() as i32;
        let (x, y, width, height) = (round(rect.0), round(rect.1), round(rect.2), round(rect.3));
        if width < 2 || height < 2 {
            return;
        }
        self.remember();
        let Some(cropped) = image.new_subpixbuf(x, y, width, height).copy() else {
            return;
        };
        *self.image.borrow_mut() = Some(cropped);
        let (dx, dy) = (f64::from(x), f64::from(y));
        let moved: Vec<Rc<Item>> = self
            .strokes
            .borrow()
            .iter()
            .map(|item| {
                Rc::new(match item.as_ref() {
                    Item::Blur { rect, .. } => {
                        Item::blur((rect.0 - dx, rect.1 - dy, rect.2, rect.3))
                    }
                    Item::Stroke {
                        tool,
                        color,
                        size,
                        alpha,
                        points,
                    } => Item::Stroke {
                        tool,
                        color: color.clone(),
                        size: *size,
                        alpha: *alpha,
                        points: points.iter().map(|(px, py)| (px - dx, py - dy)).collect(),
                    },
                })
            })
            .collect();
        *self.strokes.borrow_mut() = moved;
        self.after_change();
    }

    fn rendered(&self) -> Option<Pixbuf> {
        let image = self.image.borrow().clone()?;
        compose(&image, &self.strokes.borrow())
    }

    fn copy(&self) {
        let Some(rendered) = self.rendered() else {
            return;
        };
        copy_image(&rendered);
        self.show_toast("Copied to clipboard");
    }

    fn save_as(&self) {
        if self.image.borrow().is_none() {
            return;
        }
        let dialog = gtk::FileChooserDialog::new(
            Some("Save as"),
            Some(&self.window),
            gtk::FileChooserAction::Save,
        );
        dialog.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Save", gtk::ResponseType::Accept),
        ]);
        dialog.set_do_overwrite_confirmation(true);
        let pictures =
            glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(glib::home_dir);
        if pictures.is_dir() {
            dialog.set_current_folder(&pictures);
        }
        dialog.set_current_name(
            &chrono::Local::now()
                .format("Snip %Y-%m-%d %H%M%S.png")
                .to_string(),
        );
        if dialog.run() == gtk::ResponseType::Accept
            && let Some(mut path) = dialog.filename()
        {
            let lower = path.to_string_lossy().to_lowercase();
            let kind = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                "jpeg"
            } else {
                "png"
            };
            if kind == "png" && !lower.ends_with(".png") {
                path = format!("{}.png", path.display()).into();
            }
            if let Some(rendered) = self.rendered()
                && rendered.savev(&path, kind, &[]).is_ok()
            {
                self.show_toast("Saved");
            }
        }
        unsafe { dialog.destroy() };
    }

    fn open_file(&self) {
        let dialog = gtk::FileChooserDialog::new(
            Some("Open file"),
            Some(&self.window),
            gtk::FileChooserAction::Open,
        );
        dialog.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Open", gtk::ResponseType::Accept),
        ]);
        let images = gtk::FileFilter::new();
        images.set_name(Some("Images"));
        images.add_pixbuf_formats();
        dialog.add_filter(images);
        if dialog.run() == gtk::ResponseType::Accept
            && let Some(path) = dialog.filename()
            && let Ok(pixbuf) = Pixbuf::from_file(path)
        {
            self.load(pixbuf);
        }
        unsafe { dialog.destroy() };
    }

    fn show_toast(&self, text: &str) {
        self.toast_label.set_text(text);
        self.toast.set_reveal_child(true);
        if let Some(timer) = self.toast_timer.borrow_mut().take() {
            timer.remove();
        }
        let toast = self.toast.clone();
        let slot = Rc::clone(&self.toast_timer);
        let timer = glib::timeout_add_local_once(Duration::from_millis(1800), move || {
            toast.set_reveal_child(false);
            slot.borrow_mut().take();
        });
        *self.toast_timer.borrow_mut() = Some(timer);
    }

    fn on_key(&self, event: &gdk::EventKey) -> bool {
        use gdk::keys::constants as keys;
        let control = event.state().contains(gdk::ModifierType::CONTROL_MASK);
        let key = event.keyval().to_lower();
        if control && key == keys::z {
            self.undo();
        } else if control && key == keys::y {
            self.redo();
        } else if control && key == keys::c {
            self.copy();
        } else if control && key == keys::s {
            self.save_as();
        } else if control && key == keys::n {
            (self.on_new)(0.0);
        } else if control && key == keys::o {
            self.open_file();
        } else if (key == keys::Return || key == keys::KP_Enter) && self.crop_active() {
            self.apply_crop();
        } else if key == keys::Escape && self.crop_active() {
            self.set_crop_active(false);
        } else {
            return false;
        }
        true
    }
}
