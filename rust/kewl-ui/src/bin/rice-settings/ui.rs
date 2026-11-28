use crate::config::{
    self, CLOCK_FONTS, COMMAND_TIMEOUT, Page, Values, readable_on, run_command, theme_title,
    truthy,
};
use crate::worker::Worker;
use atk::prelude::*;
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use glib::{ControlFlow, Propagation, SignalHandlerId, SourceId};
use gtk::prelude::*;
use gtk_layer_shell::{KeyboardMode, Layer, LayerShell};
use kewl_gtk::rgba;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use theme_switch::{Palette as ThemePalette, contrast_ratio, mix_hex};

const KEYBIND_LABEL: &str = "SUPER + I";
const WINDOW_WIDTH_RATIO: f64 = 0.6;
const WINDOW_HEIGHT_RATIO: f64 = 0.66;
const WINDOW_MAX_WIDTH: i32 = 1180;
const WINDOW_MAX_HEIGHT: i32 = 760;
const SIDEBAR_WIDTH: i32 = 230;
const PAGE_FADE_MILLISECONDS: u32 = 120;
const MUTED_MIX: f64 = 0.45;
const PANEL_OPACITY: f64 = 0.96;
const GROUP_TINT: f64 = 0.07;
const SECONDARY_ALPHA: f64 = 0.68;
const TEXT_CONTRAST: f64 = 4.5;
const ICON_CONTRAST: f64 = 3.2;
const FADE_MILLISECONDS: i64 = 180;
const SLIDER_DEBOUNCE: Duration = Duration::from_millis(300);
const ENTRY_DEBOUNCE: Duration = Duration::from_millis(600);
const STATUS_DURATION: Duration = Duration::from_millis(2000);
pub const FALLBACK_COLORS: [(&str, &str); 7] = [
    ("background", "#2c0809"),
    ("foreground", "#f3e6e4"),
    ("surface", "#460f11"),
    ("primary", "#800020"),
    ("secondary", "#893f45"),
    ("accent", "#c06a73"),
    ("urgent", "#ffc857"),
];
const MAKO_ANCHORS: [(&str, &str); 4] = [
    ("top-left", "Top left"),
    ("top-center", "Top center"),
    ("top-right", "Top right"),
    ("bottom-right", "Bottom right"),
];
pub const NAV_ENTRIES: [(&str, &str, &str); 7] = [
    ("home", "Profile", "home"),
    ("waybar", "Waybar", "bars-3"),
    ("hyprland", "Hyprland", "computer-desktop"),
    ("rofi", "Rofi", "magnifying-glass"),
    ("theme", "Theme", "swatch"),
    ("notifications", "Notifications", "bell"),
    ("lock", "Idle & Lockscreen", "lock-closed"),
];
const SIDEBAR_GROUPS: [[&str; 3]; 2] = [["waybar", "hyprland", "rofi"], ["theme", "notifications", "lock"]];
const SIDEBAR_AVATAR_SIZE: i32 = 36;
const SLIDER_WIDTH: i32 = 220;
const TILE_ICON_SIZE: i32 = 14;
const BUTTON_ICON_SIZE: i32 = 16;
const ON_LIGHT_COLOR: &str = "#18181b";

type Palette = HashMap<&'static str, String>;
type Writer = Arc<dyn Fn(&Values) -> config::Result<()> + Send + Sync>;

pub struct Loaded {
    pub settings: Values,
    pub lock: Values,
    pub idle: Values,
    pub pages: HashMap<&'static str, Page>,
    pub distro: String,
    pub themes: Vec<(String, ThemePalette)>,
    pub current_theme: String,
    pub fonts: HashSet<String>,
    pub monitor: Option<(i32, i32, i32, i32)>,
    pub hypridle_installed: bool,
    pub errors: Vec<String>,
}

fn nav_title(key: &str) -> &'static str {
    NAV_ENTRIES
        .iter()
        .find(|(entry, _, _)| *entry == key)
        .map_or("", |(_, title, _)| title)
}

fn round2(value: f64) -> f64 {
    format!("{value:.2}").parse().unwrap_or(value)
}

fn ratio(first: &str, second: &str) -> f64 {
    contrast_ratio(first, second).unwrap_or(0.0)
}

fn mix(first: &str, second: &str, amount: f64) -> String {
    mix_hex(first, second, amount).unwrap_or_else(|_| first.to_owned())
}

fn color<'a>(palette: &'a Palette, key: &str) -> &'a str {
    palette.get(key).map_or("#000000", String::as_str)
}

fn worst_case_surface(palette: &Palette, tint: f64) -> String {
    let panel = mix(color(palette, "background"), "#ffffff", 1.0 - PANEL_OPACITY);
    mix(&panel, color(palette, "foreground"), tint)
}

fn link_color(palette: &Palette) -> String {
    let accent = color(palette, "accent");
    if ratio(accent, &worst_case_surface(palette, 0.0)) >= TEXT_CONTRAST {
        accent.to_owned()
    } else {
        color(palette, "foreground").to_owned()
    }
}

fn secondary_alpha(palette: &Palette) -> f64 {
    let surface = worst_case_surface(palette, GROUP_TINT);
    let foreground = color(palette, "foreground");
    let mut alpha = SECONDARY_ALPHA;
    while alpha < 1.0 && ratio(&mix(&surface, foreground, alpha), &surface) < TEXT_CONTRAST {
        alpha = round2(alpha + 0.02);
    }
    alpha.min(1.0)
}

fn muted_color(palette: &Palette) -> String {
    let surface = worst_case_surface(palette, GROUP_TINT);
    let foreground = color(palette, "foreground");
    let background = color(palette, "background");
    let mut amount = MUTED_MIX;
    let mut muted = mix(foreground, background, amount);
    while amount > 0.0 && ratio(&muted, &surface) < ICON_CONTRAST {
        amount = round2(amount - 0.05);
        muted = mix(foreground, background, amount.max(0.0));
    }
    muted
}

fn stylesheet(palette: &Palette) -> String {
    let foreground = color(palette, "foreground");
    let accent = color(palette, "accent");
    let background = color(palette, "background");
    let urgent = color(palette, "urgent");
    let link = link_color(palette);
    let on_accent = readable_on(accent);
    let on_urgent = readable_on(urgent);
    let secondary = rgba(foreground, secondary_alpha(palette));
    let fg = |alpha: f64| rgba(foreground, alpha);
    format!(
        r#"
    window {{ background-color: transparent; }}
    .panel {{
        background-color: {panel};
        border: 1px solid {fg12};
        border-radius: 14px;
    }}
    .panel label {{ color: {foreground}; }}
    .panel scrolledwindow, .panel viewport, .panel flowbox, .panel flowboxchild, .panel stack {{ background-color: transparent; border: none; }}
    .sidebar {{
        background-color: {fg035}; border-right: 1px solid {fg10};
        border-radius: 14px 0 0 14px; padding: 12px 8px;
    }}
    .sidebar-group {{ margin-top: 12px; }}
    .nav-row {{
        background-image: none; background-color: transparent; border: none; box-shadow: none; text-shadow: none;
        border-radius: 7px; padding: 3px 8px; min-height: 26px;
    }}
    .nav-row:hover {{ background-color: {fg06}; }}
    .nav-row.active {{ background-color: {fg13}; }}
    .profile-row {{ padding: 6px 8px; }}
    .profile-name {{ font-size: 1.05rem; font-weight: 700; }}
    .nav-label {{ font-size: 0.975rem; }}
    .nav-row.active .nav-label {{ font-weight: 600; }}
    .panel .nav-value {{ font-size: 0.9rem; color: {secondary}; }}
    .icon-tile {{ min-width: 22px; min-height: 22px; border-radius: 6px; }}
    .tile-primary {{ background-color: {primary}; }}
    .tile-secondary {{ background-color: {secondary_color}; }}
    .tile-accent {{ background-color: {accent}; }}
    .close-button {{
        background-image: none; background-color: transparent; border: none; box-shadow: none; text-shadow: none;
        border-radius: 999px; padding: 0; min-height: 28px; min-width: 28px; margin: 10px 10px 0 0;
    }}
    .close-button:hover {{ background-color: {fg08}; }}
    .content {{ padding: 18px 28px 28px 28px; }}
    .large-title {{ font-size: 1.5rem; font-weight: 700; margin: 0 2px 2px 2px; }}
    .page-description {{ font-size: 0.975rem; color: {secondary}; margin: 0 2px; }}
    .page-actions {{ margin: 10px 2px 0 2px; }}
    .group-header {{ font-size: 0.975rem; font-weight: 700; margin: 18px 4px 6px 4px; }}
    .group-footer {{ font-size: 0.863rem; color: {secondary}; margin: 5px 4px 0 4px; }}
    .group {{ background-color: {group}; border-radius: 9px; border: 1px solid {fg06}; }}
    .group-spaced {{ margin-top: 14px; }}
    .group separator {{ background-color: {fg10}; min-height: 1px; margin: 0 12px; }}
    .row-card {{ padding: 6px 12px; min-height: 24px; }}
    .row-title {{ font-size: 0.975rem; }}
    .row-subtitle {{ font-size: 0.863rem; color: {secondary}; }}
    .panel .row-value, .panel .value-label {{ font-size: 0.975rem; color: {secondary}; }}
    .value-label {{ min-width: 48px; }}
    .pill-primary, .pill-secondary {{
        background-image: none; border: none; box-shadow: none; text-shadow: none;
        border-radius: 7px; padding: 0 12px; min-height: 28px;
    }}
    .pill-primary {{ background-color: {accent}; }}
    .panel .pill-primary label {{ color: {on_accent}; font-weight: 600; font-size: 0.975rem; }}
    .pill-primary:hover {{ opacity: 0.88; }}
    .pill-secondary {{ background-color: {fg09}; }}
    .panel .pill-secondary label {{ color: {link}; font-weight: 600; font-size: 0.975rem; }}
    .pill-secondary:hover {{ background-color: {fg15}; }}
    .segmented {{ background-color: {fg10}; border-radius: 7px; padding: 2px; }}
    .segmented button {{
        background-image: none; border: none; box-shadow: none; text-shadow: none;
        background-color: transparent; border-radius: 5px; padding: 0 10px; min-height: 22px;
    }}
    .segmented button label {{ font-size: 0.9rem; font-weight: 500; }}
    .segmented button:hover {{ background-color: {fg08}; }}
    .segmented button.selected {{ background-color: {fg24}; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25); }}
    .segmented button.selected label {{ font-weight: 700; }}
    scale {{ padding: 0; min-height: 24px; }}
    scale trough {{ background-color: {fg22}; border-radius: 2px; min-height: 4px; border: none; }}
    scale trough highlight {{ background-image: none; background-color: {accent}; border-radius: 2px; border: none; }}
    scale slider {{
        background-image: none; background-color: #ffffff; border-radius: 999px;
        min-width: 20px; min-height: 20px; margin: -8px; border: none; box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    }}
    .keyboard-navigation scale:focus slider {{ box-shadow: 0 0 0 3px {accent}; }}
    .preview-card {{
        background-image: none; box-shadow: none; text-shadow: none;
        background-color: {group}; border-radius: 9px; padding: 8px 6px 6px 6px;
        border: 2px solid transparent;
    }}
    .preview-card:hover {{ background-color: {fg11}; }}
    .preview-card.selected {{ border-color: {accent}; }}
    .card-name {{ font-size: 0.9rem; font-weight: 600; }}
    .check-badge {{ background-color: #f4f4f5; border-radius: 999px; min-width: 18px; min-height: 18px; }}
    .keyboard-navigation .nav-row:focus, .keyboard-navigation .pill-primary:focus,
    .keyboard-navigation .pill-secondary:focus, .keyboard-navigation .segmented button:focus,
    .keyboard-navigation .preview-card:focus, .keyboard-navigation .close-button:focus {{
        box-shadow: inset 0 0 0 2px {accent};
    }}
    .keyboard-navigation entry:focus {{ box-shadow: inset 0 0 0 2px {accent}; }}
    switch {{
        background-image: none; background-color: {fg18}; border: none; box-shadow: none;
        border-radius: 999px; min-width: 0; min-height: 0; padding: 0 2px; margin: 0;
        transition: background-color 200ms ease-out;
    }}
    switch:checked {{ background-color: {accent}; }}
    switch slider {{
        background-image: none; background-color: #ffffff; border: none; border-radius: 999px;
        min-width: 18px; min-height: 18px; margin: 2px 0; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.3);
        transition: all 200ms ease-out;
    }}
    switch image {{ color: transparent; -gtk-icon-source: none; }}
    switch:disabled {{ opacity: 0.5; }}
    .keyboard-navigation switch:focus {{ box-shadow: 0 0 0 3px {accent60}; }}
    .panel label.toast {{
        background-color: {fg94}; color: {background}; border-radius: 999px;
        padding: 7px 16px; margin: 0 24px 16px 24px; font-size: 0.9rem; font-weight: 600;
    }}
    .panel label.toast.error {{ background-color: {urgent}; color: {on_urgent}; }}
    entry {{
        background-image: none; background-color: {fg08}; color: {foreground};
        border: 1px solid {fg10}; border-radius: 6px; padding: 0 8px; box-shadow: none;
        caret-color: {foreground}; min-height: 26px; font-size: 0.975rem;
    }}
    entry:focus {{ border-color: {accent}; box-shadow: inset 0 0 0 1px {accent}; }}
    .dimmed {{ opacity: 0.45; }}
    scrollbar {{ background-color: transparent; border: none; }}
    scrollbar slider {{ background-color: {fg18}; border-radius: 999px; min-width: 4px; border: none; }}
    "#,
        panel = rgba(background, PANEL_OPACITY),
        primary = color(palette, "primary"),
        secondary_color = color(palette, "secondary"),
        group = fg(GROUP_TINT),
        fg035 = fg(0.035),
        fg06 = fg(0.06),
        fg08 = fg(0.08),
        fg09 = fg(0.09),
        fg10 = fg(0.10),
        fg11 = fg(0.11),
        fg12 = fg(0.12),
        fg13 = fg(0.13),
        fg15 = fg(0.15),
        fg18 = fg(0.18),
        fg22 = fg(0.22),
        fg24 = fg(0.24),
        fg94 = fg(0.94),
        accent60 = rgba(accent, 0.6),
    )
}

fn add_class<W: IsA<gtk::Widget>>(widget: &W, names: &[&str]) {
    let context = widget.style_context();
    for name in names {
        context.add_class(name);
    }
}

fn set_class<W: IsA<gtk::Widget>>(widget: &W, name: &str, enabled: bool) {
    let context = widget.style_context();
    if enabled {
        context.add_class(name);
    } else {
        context.remove_class(name);
    }
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    add_class(&label, classes);
    label
}

fn set_accessible_name<W: IsA<gtk::Widget>>(widget: &W, name: &str) {
    if let Some(accessible) = widget.accessible() {
        accessible.set_name(name);
    }
}

fn rounded_rectangle(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    cr.new_sub_path();
    cr.arc(x + width - radius, y + radius, radius, -PI / 2.0, 0.0);
    cr.arc(x + width - radius, y + height - radius, radius, 0.0, PI / 2.0);
    cr.arc(x + radius, y + height - radius, radius, PI / 2.0, PI);
    cr.arc(x + radius, y + radius, radius, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn set_source_hex(cr: &cairo::Context, hex: &str) {
    let [red, green, blue] = kewl_gtk::hex_to_rgb(hex).unwrap_or([0.0, 0.0, 0.0]);
    cr.set_source_rgb(red, green, blue);
}

fn python_capitalize(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters.flat_map(char::to_lowercase)).collect()
    })
}

#[derive(Clone)]
struct PillSwitch {
    widget: gtk::Switch,
    handler: Rc<SignalHandlerId>,
}

impl PillSwitch {
    fn new(active: bool, on_toggled: impl Fn(bool) + 'static) -> Self {
        let widget = gtk::Switch::new();
        widget.set_valign(gtk::Align::Center);
        widget.set_active(active);
        let handler = widget.connect_active_notify(move |switch| on_toggled(switch.is_active()));
        PillSwitch {
            widget,
            handler: Rc::new(handler),
        }
    }

    fn set_active_quietly(&self, active: bool) {
        self.widget.block_signal(&self.handler);
        self.widget.set_active(active);
        self.widget.unblock_signal(&self.handler);
    }
}

struct Segmented {
    widget: gtk::Box,
    buttons: Vec<(String, gtk::Button)>,
    selected: RefCell<String>,
}

impl Segmented {
    fn new(options: &[(String, String)], selected: &str, on_changed: impl Fn(&str) + 'static) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        widget.set_homogeneous(true);
        add_class(&widget, &["segmented"]);
        widget.set_valign(gtk::Align::Center);
        let buttons: Vec<(String, gtk::Button)> = options
            .iter()
            .map(|(value, text)| {
                let button = gtk::Button::with_label(text);
                button.set_relief(gtk::ReliefStyle::None);
                widget.pack_start(&button, true, true, 0);
                (value.clone(), button)
            })
            .collect();
        let segmented = Rc::new(Segmented {
            widget,
            buttons,
            selected: RefCell::new(String::new()),
        });
        let on_changed = Rc::new(on_changed);
        for (value, button) in &segmented.buttons {
            let weak = Rc::downgrade(&segmented);
            let value = value.clone();
            let on_changed = Rc::clone(&on_changed);
            button.connect_clicked(move |_| {
                if let Some(segmented) = weak.upgrade()
                    && *segmented.selected.borrow() != value
                {
                    segmented.set_selected(&value);
                    on_changed(&value);
                }
            });
        }
        segmented.set_selected(selected);
        segmented
    }

    fn set_selected(&self, selected: &str) {
        *self.selected.borrow_mut() = selected.to_owned();
        for (value, button) in &self.buttons {
            set_class(button, "selected", value == selected);
        }
    }
}

#[derive(Clone)]
struct Slider {
    holder: gtk::Box,
    scale: gtk::Scale,
    value_label: gtk::Label,
}

impl Slider {
    fn new(
        value: f64,
        bounds: (f64, f64),
        step: f64,
        digits: i32,
        format_value: impl Fn(f64) -> String + 'static,
        on_changed: impl Fn(f64, &gtk::Label) + 'static,
    ) -> Self {
        let (minimum, maximum) = bounds;
        let holder = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let value_label = gtk::Label::new(Some(&format_value(value)));
        value_label.set_xalign(1.0);
        add_class(&value_label, &["value-label"]);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, minimum, maximum, step);
        scale.set_draw_value(false);
        scale.set_digits(digits);
        scale.set_value(value);
        scale.set_size_request(SLIDER_WIDTH, -1);
        scale.set_increments(step, step * 10.0);
        let label_for_change = value_label.clone();
        scale.connect_value_changed(move |widget| {
            let value = widget.value();
            if digits > 0 {
                on_changed(round2(value), &label_for_change);
                return;
            }
            let aligned = (((value - minimum) / step).round_ties_even() * step + minimum).trunc();
            if aligned != value {
                widget.set_value(aligned);
                return;
            }
            on_changed(aligned, &label_for_change);
        });
        holder.pack_start(&scale, true, true, 0);
        Slider {
            holder,
            scale,
            value_label,
        }
    }
}

#[derive(Clone)]
enum Control {
    Switch(PillSwitch),
    Segmented(Rc<Segmented>),
    Slider(Slider),
}

impl Control {
    fn set_value(&self, value: &Value) {
        match self {
            Control::Switch(switch) => switch.set_active_quietly(truthy(value)),
            Control::Segmented(segmented) => segmented.set_selected(value.as_str().unwrap_or_default()),
            Control::Slider(slider) => slider.scale.set_value(value.as_f64().unwrap_or(0.0)),
        }
    }

    fn row_control(&self) -> RowControl {
        match self {
            Control::Switch(switch) => RowControl::widget(switch.widget.clone().upcast()),
            Control::Segmented(segmented) => RowControl::widget(segmented.widget.clone().upcast()),
            Control::Slider(slider) => RowControl {
                widget: slider.holder.clone().upcast(),
                value_label: Some(slider.value_label.clone()),
                accessible: slider.scale.clone().upcast(),
            },
        }
    }
}

struct RowControl {
    widget: gtk::Widget,
    value_label: Option<gtk::Label>,
    accessible: gtk::Widget,
}

impl RowControl {
    fn widget(widget: gtk::Widget) -> Self {
        RowControl {
            accessible: widget.clone(),
            widget,
            value_label: None,
        }
    }
}

#[derive(Clone)]
struct Avatar {
    area: gtk::DrawingArea,
    pixbuf: Rc<RefCell<Option<Pixbuf>>>,
}

impl Avatar {
    fn new(pixbuf: Option<Pixbuf>, size: i32) -> Self {
        let area = gtk::DrawingArea::new();
        area.set_size_request(size, size);
        area.set_valign(gtk::Align::Center);
        let avatar = Avatar {
            area,
            pixbuf: Rc::new(RefCell::new(pixbuf)),
        };
        let pixbuf = Rc::clone(&avatar.pixbuf);
        avatar.area.connect_draw(move |_, cr| {
            let size = f64::from(size);
            cr.arc(size / 2.0, size / 2.0, size / 2.0, 0.0, 2.0 * PI);
            cr.clip();
            match pixbuf.borrow().as_ref() {
                Some(pixbuf) => {
                    let width = f64::from(pixbuf.width());
                    let height = f64::from(pixbuf.height());
                    let scale = size / width.min(height);
                    cr.scale(scale, scale);
                    cr.set_source_pixbuf(
                        pixbuf,
                        (size / scale - width) / 2.0,
                        (size / scale - height) / 2.0,
                    );
                    let _ = cr.paint();
                }
                None => {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.15);
                    let _ = cr.paint();
                }
            }
            Propagation::Proceed
        });
        avatar
    }

    fn set_pixbuf(&self, pixbuf: Option<Pixbuf>) {
        *self.pixbuf.borrow_mut() = pixbuf;
        self.area.queue_draw();
    }
}

fn theme_preview(palette: &ThemePalette) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(-1, 78);
    let value = |key: &str, fallback: &str| palette.get(key).cloned().unwrap_or_else(|| fallback.to_owned());
    let background = value("background", "#000000");
    let surface = value("surface", "#333333");
    let accent = value("accent", "#ffffff");
    let primary = value("primary", "#555555");
    let dots: Vec<String> = ["primary", "secondary", "accent", "foreground"]
        .iter()
        .map(|key| value(key, "#ffffff"))
        .collect();
    area.connect_draw(move |widget, cr| {
        let width = f64::from(widget.allocated_width());
        let height = f64::from(widget.allocated_height());
        let fill = |hex: &str| {
            set_source_hex(cr, hex);
            let _ = cr.fill();
        };
        rounded_rectangle(cr, 0.0, 0.0, width, height, 9.0);
        fill(&background);
        rounded_rectangle(cr, 8.0, 8.0, width - 16.0, 12.0, 6.0);
        fill(&surface);
        rounded_rectangle(cr, 12.0, 11.0, 22.0, 6.0, 3.0);
        fill(&accent);
        rounded_rectangle(cr, 8.0, 26.0, (width - 22.0) * 0.6, height - 34.0, 7.0);
        fill(&surface);
        rounded_rectangle(cr, 14.0 + (width - 22.0) * 0.6, 26.0, (width - 22.0) * 0.4, height - 34.0, 7.0);
        fill(&primary);
        for (index, dot) in dots.iter().enumerate() {
            cr.arc(18.0 + index as f64 * 14.0, height - 18.0, 5.0, 0.0, 2.0 * PI);
            fill(dot);
        }
        Propagation::Proceed
    });
    area
}

#[derive(Clone, Copy)]
enum IconColor {
    Foreground,
    OnLight,
    OnTile(&'static str),
    OnAccent,
    Link,
}

struct PageBox {
    container: gtk::Box,
    current_group: RefCell<Option<gtk::Box>>,
}

impl PageBox {
    fn new() -> Self {
        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_class(&container, &["content"]);
        PageBox {
            container,
            current_group: RefCell::new(None),
        }
    }

    fn pack<W: IsA<gtk::Widget>>(&self, widget: &W) {
        self.container.pack_start(widget, false, false, 0);
    }

    fn group(&self, spaced: bool) -> gtk::Box {
        let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_class(&group, &["group"]);
        if spaced {
            add_class(&group, &["group-spaced"]);
        }
        self.pack(&group);
        *self.current_group.borrow_mut() = Some(group.clone());
        group
    }

    fn current(&self) -> gtk::Box {
        let existing = self.current_group.borrow().clone();
        existing.unwrap_or_else(|| self.group(true))
    }

    fn add_to_group<W: IsA<gtk::Widget>>(&self, widget: &W) {
        let group = self.current();
        if !group.children().is_empty() {
            group.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 0);
        }
        group.pack_start(widget, false, false, 0);
    }

    fn prune_empty_groups(&self) {
        for child in self.container.children() {
            let empty = child
                .downcast_ref::<gtk::Box>()
                .is_some_and(|group| group.children().is_empty());
            if child.style_context().has_class("group") && empty {
                self.container.remove(&child);
            }
        }
    }
}

struct HeaderButton {
    label: &'static str,
    icon: &'static str,
    primary: bool,
    handler: Box<dyn Fn()>,
}

pub struct App {
    window: gtk::Window,
    panel: gtk::Box,
    stack: gtk::Stack,
    toast: gtk::Label,
    provider: gtk::CssProvider,
    gesture: RefCell<Option<gtk::GestureMultiPress>>,
    worker: Worker,
    initial_page: &'static str,
    current_page: Cell<&'static str>,
    palette: RefCell<Palette>,
    current_theme: RefCell<String>,
    themes: Vec<(String, ThemePalette)>,
    distro: String,
    monitor: Option<(i32, i32, i32, i32)>,
    hypridle_installed: bool,
    errors: Vec<String>,
    settings: RefCell<Values>,
    lock_values: RefCell<Values>,
    idle_values: RefCell<Values>,
    page_bases: HashMap<&'static str, Values>,
    page_overrides: RefCell<HashMap<&'static str, Values>>,
    debounce_sources: RefCell<HashMap<String, SourceId>>,
    debounce_actions: RefCell<HashMap<String, Box<dyn FnOnce()>>>,
    status_source: RefCell<Option<SourceId>>,
    fade_tick: RefCell<Option<gtk::TickCallbackId>>,
    closing: Cell<bool>,
    quit_requested: Cell<bool>,
    downloading_fonts: RefCell<HashSet<String>>,
    installed_fonts: RefCell<HashSet<String>>,
    lock_controls: RefCell<Vec<gtk::Widget>>,
    font_cards: RefCell<Vec<(&'static str, gtk::Button, gtk::Spinner)>>,
    theme_cards: RefCell<Vec<(String, gtk::Button, gtk::Box)>>,
    icon_images: RefCell<Vec<(gtk::Image, &'static str, i32, IconColor)>>,
    nav_buttons: RefCell<Vec<(&'static str, gtk::Button)>>,
    theme_value_label: RefCell<Option<gtk::Label>>,
    sidebar_name: RefCell<Option<gtk::Label>>,
    avatars: RefCell<Vec<Avatar>>,
    idle_controls: RefCell<Vec<(&'static str, Control)>>,
    lock_widgets: RefCell<Vec<(&'static str, Control)>>,
    theme_monitor: RefCell<Option<gio::FileMonitor>>,
    avatar_dialog: RefCell<Option<gtk::FileChooserNative>>,
}

impl App {
    pub fn new(state: Loaded, initial_page: &str) -> Rc<Self> {
        let palette = kewl_gtk::palette_hex(&FALLBACK_COLORS);
        let provider = gtk::CssProvider::new();
        let _ = provider.load_from_data(stylesheet(&palette).as_bytes());
        if let Some(screen) = gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let initial_page = NAV_ENTRIES
            .iter()
            .map(|(key, _, _)| *key)
            .find(|key| *key == initial_page)
            .unwrap_or("home");
        let avatar = config::load_avatar(96);
        let app = Rc::new(App {
            window: gtk::Window::new(gtk::WindowType::Toplevel),
            panel: gtk::Box::new(gtk::Orientation::Horizontal, 0),
            stack: gtk::Stack::new(),
            toast: gtk::Label::new(Some("")),
            provider,
            gesture: RefCell::new(None),
            worker: Worker::start(),
            initial_page,
            current_page: Cell::new("home"),
            palette: RefCell::new(palette),
            current_theme: RefCell::new(state.current_theme),
            themes: state.themes,
            distro: state.distro,
            monitor: state.monitor,
            hypridle_installed: state.hypridle_installed,
            errors: state.errors,
            settings: RefCell::new(state.settings),
            lock_values: RefCell::new(state.lock),
            idle_values: RefCell::new(state.idle),
            page_bases: state.pages.iter().map(|(key, (base, _))| (*key, base.clone())).collect(),
            page_overrides: RefCell::new(
                state.pages.into_iter().map(|(key, (_, overrides))| (key, overrides)).collect(),
            ),
            debounce_sources: RefCell::new(HashMap::new()),
            debounce_actions: RefCell::new(HashMap::new()),
            status_source: RefCell::new(None),
            fade_tick: RefCell::new(None),
            closing: Cell::new(false),
            quit_requested: Cell::new(false),
            downloading_fonts: RefCell::new(HashSet::new()),
            installed_fonts: RefCell::new(state.fonts),
            lock_controls: RefCell::new(Vec::new()),
            font_cards: RefCell::new(Vec::new()),
            theme_cards: RefCell::new(Vec::new()),
            icon_images: RefCell::new(Vec::new()),
            nav_buttons: RefCell::new(Vec::new()),
            theme_value_label: RefCell::new(None),
            sidebar_name: RefCell::new(None),
            avatars: RefCell::new(Vec::new()),
            idle_controls: RefCell::new(Vec::new()),
            lock_widgets: RefCell::new(Vec::new()),
            theme_monitor: RefCell::new(None),
            avatar_dialog: RefCell::new(None),
        });
        app.build(avatar);
        app
    }

    fn build(self: &Rc<Self>, avatar: Option<Pixbuf>) {
        let window = &self.window;
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("kewl-rice-settings");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        let (width, height) = self.window_size();
        kewl_gtk::use_rgba_visual(window);
        window.set_app_paintable(true);
        let app = Rc::clone(self);
        window.connect_key_press_event(move |_, event| app.on_key(event));
        let gesture = gtk::GestureMultiPress::new(window);
        gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
        let app = Rc::clone(self);
        gesture.connect_pressed(move |_, _, _, _| app.set_keyboard_navigation(false));
        *self.gesture.borrow_mut() = Some(gesture);
        let app = Rc::clone(self);
        window.connect_delete_event(move |_, _| {
            app.close();
            Propagation::Stop
        });
        add_class(&self.panel, &["panel"]);
        self.panel.set_size_request(width, height);
        self.panel.set_opacity(0.0);
        window.add(&self.panel);
        self.panel.pack_start(&self.build_sidebar(avatar.clone()), false, false, 0);
        self.stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        self.stack.set_transition_duration(PAGE_FADE_MILLISECONDS);
        let body = gtk::Overlay::new();
        body.add(&self.stack);
        let close_button = gtk::Button::new();
        add_class(&close_button, &["close-button"]);
        close_button.set_relief(gtk::ReliefStyle::None);
        close_button.add(&self.icon("x-mark", BUTTON_ICON_SIZE, IconColor::Foreground));
        close_button.set_tooltip_text(Some("Close"));
        set_accessible_name(&close_button, "Close");
        close_button.set_halign(gtk::Align::End);
        close_button.set_valign(gtk::Align::Start);
        let app = Rc::clone(self);
        close_button.connect_clicked(move |_| app.close());
        body.add_overlay(&close_button);
        add_class(&self.toast, &["toast"]);
        self.toast.set_halign(gtk::Align::Center);
        self.toast.set_valign(gtk::Align::End);
        self.toast.set_line_wrap(true);
        self.toast.set_max_width_chars(60);
        self.toast.set_justify(gtk::Justification::Center);
        self.toast.set_no_show_all(true);
        body.add_overlay(&self.toast);
        self.panel.pack_start(&body, true, true, 0);
        let pages: [(&str, PageBox); 7] = [
            ("home", self.build_home_page(avatar)),
            ("waybar", self.build_waybar_page()),
            ("hyprland", self.build_hyprland_page()),
            ("rofi", self.build_rofi_page()),
            ("theme", self.build_theme_page()),
            ("notifications", self.build_notifications_page()),
            ("lock", self.build_lock_page()),
        ];
        for (key, page) in pages {
            page.prune_empty_groups();
            self.stack.add_named(&scrolled(&page.container), key);
        }
        if let Some(error) = self.errors.first() {
            self.show_status(error, true);
        }
    }

    fn window_size(&self) -> (i32, i32) {
        let (monitor_width, monitor_height) = match self.monitor {
            Some((monitor_x, monitor_y, width, height)) => {
                if let Some(display) = gdk::Display::default() {
                    for index in 0..display.n_monitors() {
                        let Some(monitor) = display.monitor(index) else {
                            continue;
                        };
                        let rectangle = monitor.geometry();
                        if rectangle.x() == monitor_x && rectangle.y() == monitor_y {
                            self.window.set_monitor(&monitor);
                            break;
                        }
                    }
                }
                (width, height)
            }
            None => (1920, 1080),
        };
        (
            WINDOW_MAX_WIDTH.min((f64::from(monitor_width) * WINDOW_WIDTH_RATIO) as i32),
            WINDOW_MAX_HEIGHT.min((f64::from(monitor_height) * WINDOW_HEIGHT_RATIO) as i32),
        )
    }

    fn build_sidebar(self: &Rc<Self>, avatar: Option<Pixbuf>) -> gtk::Box {
        let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_class(&sidebar, &["sidebar"]);
        sidebar.set_size_request(SIDEBAR_WIDTH, -1);
        let profile = gtk::Button::new();
        add_class(&profile, &["nav-row", "profile-row"]);
        profile.set_relief(gtk::ReliefStyle::None);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let sidebar_avatar = Avatar::new(avatar, SIDEBAR_AVATAR_SIZE);
        line.pack_start(&sidebar_avatar.area, false, false, 0);
        self.avatars.borrow_mut().push(sidebar_avatar);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        texts.set_valign(gtk::Align::Center);
        let display_name = self.display_name();
        let name = label(&display_name, &["profile-name"]);
        name.set_ellipsize(pango::EllipsizeMode::End);
        texts.pack_start(&name, false, false, 0);
        *self.sidebar_name.borrow_mut() = Some(name);
        let distro = label(&self.distro, &["row-subtitle"]);
        distro.set_ellipsize(pango::EllipsizeMode::End);
        texts.pack_start(&distro, false, false, 0);
        line.pack_start(&texts, true, true, 0);
        profile.add(&line);
        set_accessible_name(&profile, &format!("{display_name}, {}", nav_title("home")));
        let app = Rc::clone(self);
        profile.connect_clicked(move |_| app.select_page("home"));
        self.nav_buttons.borrow_mut().push(("home", profile.clone()));
        sidebar.pack_start(&profile, false, false, 0);
        for keys in SIDEBAR_GROUPS {
            let group = gtk::Box::new(gtk::Orientation::Vertical, 1);
            add_class(&group, &["sidebar-group"]);
            for key in keys {
                group.pack_start(&self.nav_row(key), false, false, 0);
            }
            sidebar.pack_start(&group, false, false, 0);
        }
        sidebar
    }

    fn nav_row(self: &Rc<Self>, key: &'static str) -> gtk::Button {
        let (_, title, icon_name) = NAV_ENTRIES
            .iter()
            .copied()
            .find(|(entry, _, _)| *entry == key)
            .unwrap_or(("home", "Profile", "home"));
        let tile_key = match key {
            "waybar" | "notifications" => "primary",
            "hyprland" | "lock" => "secondary",
            _ => "accent",
        };
        let button = gtk::Button::new();
        add_class(&button, &["nav-row"]);
        button.set_relief(gtk::ReliefStyle::None);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 9);
        let tile = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        add_class(&tile, &["icon-tile", &format!("tile-{tile_key}")]);
        tile.set_valign(gtk::Align::Center);
        let image = self.icon(icon_name, TILE_ICON_SIZE, IconColor::OnTile(tile_key));
        image.set_halign(gtk::Align::Center);
        image.set_valign(gtk::Align::Center);
        tile.set_center_widget(Some(&image));
        line.pack_start(&tile, false, false, 0);
        line.pack_start(&label(title, &["nav-label"]), true, true, 0);
        if key == "theme" {
            let value = gtk::Label::new(Some(&theme_title(&self.current_theme.borrow())));
            add_class(&value, &["nav-value"]);
            value.set_ellipsize(pango::EllipsizeMode::End);
            line.pack_end(&value, false, false, 0);
            *self.theme_value_label.borrow_mut() = Some(value);
        }
        button.add(&line);
        set_accessible_name(&button, title);
        let app = Rc::clone(self);
        button.connect_clicked(move |_| app.select_page(key));
        self.nav_buttons.borrow_mut().push((key, button.clone()));
        button
    }

    fn display_name(&self) -> String {
        self.settings
            .borrow()
            .get("display_name")
            .map(|value| match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    }

    fn manage_lock_screen(&self) -> bool {
        self.settings.borrow().get("manage_lock_screen").is_some_and(truthy)
    }

    fn select_page(&self, key: &'static str) {
        let key = if self.stack.child_by_name(key).is_some() { key } else { "home" };
        self.stack.set_visible_child_name(key);
        self.current_page.set(key);
        for (page, button) in self.nav_buttons.borrow().iter() {
            set_class(button, "active", *page == key);
        }
    }

    fn scroll_pages_to_top(&self) {
        for page in self.stack.children() {
            if let Some(scrolled) = page.downcast_ref::<gtk::ScrolledWindow>() {
                scrolled.vadjustment().set_value(0.0);
            }
        }
    }

    fn icon_color(&self, color: IconColor) -> String {
        let palette = self.palette.borrow();
        match color {
            IconColor::Foreground => color_of(&palette, "foreground"),
            IconColor::OnLight => ON_LIGHT_COLOR.to_owned(),
            IconColor::OnTile(key) => readable_on(color_of(&palette, key).as_str()).to_owned(),
            IconColor::OnAccent => readable_on(color_of(&palette, "accent").as_str()).to_owned(),
            IconColor::Link => link_color(&palette),
        }
    }

    fn icon(&self, name: &'static str, size: i32, color: IconColor) -> gtk::Image {
        let image = gtk::Image::new();
        self.paint_icon(&image, name, size, color);
        self.icon_images.borrow_mut().push((image.clone(), name, size, color));
        image
    }

    fn paint_icon(&self, image: &gtk::Image, name: &str, size: i32, color: IconColor) {
        if let Some(pixbuf) = kewl_gtk::icon_pixbuf(name, size, &self.icon_color(color)) {
            image.set_from_pixbuf(Some(&pixbuf));
        }
    }

    fn repaint_icons(&self) {
        let images = self.icon_images.borrow().clone();
        for (image, name, size, color) in images {
            self.paint_icon(&image, name, size, color);
        }
    }

    fn page_header(self: &Rc<Self>, title: &str, text: &str, buttons: Vec<HeaderButton>) -> gtk::Box {
        let header = gtk::Box::new(gtk::Orientation::Vertical, 0);
        header.pack_start(&label(title, &["large-title"]), false, false, 0);
        let description = label(text, &["page-description"]);
        description.set_line_wrap(true);
        header.pack_start(&description, false, false, 0);
        if !buttons.is_empty() {
            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            add_class(&actions, &["page-actions"]);
            for button in buttons {
                actions.pack_start(
                    &self.pill_button(button.label, Some(button.icon), button.primary, button.handler),
                    false,
                    false,
                    0,
                );
            }
            header.pack_start(&actions, false, false, 0);
        }
        header
    }

    fn pill_button(
        &self,
        text: &str,
        icon_name: Option<&'static str>,
        primary: bool,
        handler: Box<dyn Fn()>,
    ) -> gtk::Button {
        let button = gtk::Button::new();
        add_class(&button, &[if primary { "pill-primary" } else { "pill-secondary" }]);
        button.set_relief(gtk::ReliefStyle::None);
        button.set_valign(gtk::Align::Center);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        if let Some(icon_name) = icon_name {
            let color = if primary { IconColor::OnAccent } else { IconColor::Link };
            inner.pack_start(&self.icon(icon_name, BUTTON_ICON_SIZE, color), false, false, 0);
        }
        inner.pack_start(&gtk::Label::new(Some(text)), false, false, 0);
        button.add(&inner);
        button.connect_clicked(move |_| handler());
        button
    }

    fn section(&self, page: &PageBox, title: &str, text: Option<&str>) {
        page.pack(&label(title, &["group-header"]));
        page.group(false);
        if let Some(text) = text {
            let footer = label(text, &["group-footer"]);
            footer.set_line_wrap(true);
            page.pack(&footer);
        }
    }

    fn row(&self, page: &PageBox, title: &str, subtitle: Option<&str>, control: Option<RowControl>) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        add_class(&card, &["row-card"]);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_valign(gtk::Align::Center);
        let title_label = label(title, &["row-title"]);
        title_label.set_line_wrap(true);
        texts.pack_start(&title_label, false, false, 0);
        let subtitle_label = label(subtitle.unwrap_or_default(), &["row-subtitle"]);
        subtitle_label.set_line_wrap(true);
        subtitle_label.set_no_show_all(subtitle.is_none_or(str::is_empty));
        texts.pack_start(&subtitle_label, false, false, 0);
        line.pack_start(&texts, true, true, 0);
        card.pack_start(&line, false, false, 0);
        if let Some(control) = control {
            control.widget.set_valign(gtk::Align::Center);
            line.pack_end(&control.widget, false, false, 0);
            if let Some(value_label) = &control.value_label {
                line.pack_end(value_label, false, false, 0);
            }
            if let Some(accessible) = control.accessible.accessible() {
                accessible.set_name(title);
                if let Some(subtitle) = subtitle.filter(|text| !text.is_empty()) {
                    accessible.set_description(subtitle);
                }
            }
        }
        page.add_to_group(&card);
        card
    }

    fn submit(self: &Rc<Self>, task: impl FnOnce() -> config::Result<()> + Send + 'static, message: &str) {
        self.submit_then(task, message, |_, _| {});
    }

    fn submit_then(
        self: &Rc<Self>,
        task: impl FnOnce() -> config::Result<()> + Send + 'static,
        message: &str,
        on_done: impl FnOnce(&Rc<App>, Option<String>) + 'static,
    ) {
        let app = Rc::clone(self);
        let message = message.to_owned();
        self.worker.submit(task, move |result: config::Result<()>| {
            let error = result.err();
            match &error {
                None => app.show_status(&message, false),
                Some(error) => app.show_status(error, true),
            }
            on_done(&app, error);
        });
    }

    fn debounce(self: &Rc<Self>, key: String, delay: Duration, action: Box<dyn FnOnce()>) {
        if let Some(source) = self.debounce_sources.borrow_mut().remove(&key) {
            source.remove();
        }
        self.debounce_actions.borrow_mut().insert(key.clone(), action);
        let app = Rc::clone(self);
        let fired_key = key.clone();
        let source = glib::timeout_add_local_once(delay, move || {
            app.debounce_sources.borrow_mut().remove(&fired_key);
            let pending = app.debounce_actions.borrow_mut().remove(&fired_key);
            if let Some(pending) = pending {
                pending();
            }
        });
        self.debounce_sources.borrow_mut().insert(key, source);
    }

    fn cancel_debounces(&self, matches: impl Fn(&str) -> bool) {
        let keys: Vec<String> = self
            .debounce_actions
            .borrow()
            .keys()
            .filter(|key| matches(key))
            .cloned()
            .collect();
        for key in keys {
            self.debounce_actions.borrow_mut().remove(&key);
            if let Some(source) = self.debounce_sources.borrow_mut().remove(&key) {
                source.remove();
            }
        }
    }

    fn flush_debounces(&self) {
        for (_, source) in self.debounce_sources.borrow_mut().drain() {
            source.remove();
        }
        let actions: Vec<Box<dyn FnOnce()>> =
            self.debounce_actions.borrow_mut().drain().map(|(_, action)| action).collect();
        for action in actions {
            action();
        }
    }

    fn show_status(self: &Rc<Self>, text: &str, error: bool) {
        if let Some(source) = self.status_source.borrow_mut().take() {
            source.remove();
        }
        self.toast.set_label(text);
        set_class(&self.toast, "error", error);
        self.toast.set_visible(!text.is_empty());
        if !error {
            let app = Rc::clone(self);
            let source = glib::timeout_add_local_once(STATUS_DURATION, move || {
                app.status_source.borrow_mut().take();
                app.toast.set_label("");
                app.toast.hide();
            });
            *self.status_source.borrow_mut() = Some(source);
        }
    }

    fn page_value(&self, page: &str, key: &str) -> Value {
        let overridden = self
            .page_overrides
            .borrow()
            .get(page)
            .and_then(|values| values.get(key))
            .cloned();
        overridden
            .or_else(|| self.page_bases.get(page).and_then(|values| values.get(key)).cloned())
            .unwrap_or(Value::Null)
    }

    fn set_override(&self, page: &'static str, key: &str, value: Value) -> Values {
        let mut overrides = self.page_overrides.borrow_mut();
        let values = overrides.entry(page).or_default();
        values.insert(key.to_owned(), value);
        values.clone()
    }

    #[allow(clippy::too_many_arguments)]
    fn config_slider(
        self: &Rc<Self>,
        page_box: &PageBox,
        page: &'static str,
        key: &'static str,
        title: &str,
        subtitle: &str,
        bounds: (f64, f64),
        unit: &'static str,
        writer: Writer,
        step: f64,
    ) -> Control {
        let app = Rc::clone(self);
        let format_value = move |value: f64| format!("{}{unit}", value as i64);
        let slider = Slider::new(
            self.page_value(page, key).as_f64().unwrap_or(0.0),
            bounds,
            step,
            0,
            format_value,
            move |value, value_label| {
                value_label.set_label(&format_value(value));
                let overrides = app.set_override(page, key, Value::from(value as i64));
                let writer = Arc::clone(&writer);
                let submitter = Rc::clone(&app);
                app.debounce(
                    format!("{page}:{key}"),
                    SLIDER_DEBOUNCE,
                    Box::new(move || submitter.submit(move || writer(&overrides), "Applied")),
                );
            },
        );
        let control = Control::Slider(slider);
        self.row(page_box, title, Some(subtitle), Some(control.row_control()));
        control
    }

    fn config_switch(
        self: &Rc<Self>,
        page_box: &PageBox,
        page: &'static str,
        key: &'static str,
        title: &str,
        subtitle: &str,
        writer: Writer,
    ) -> Control {
        let app = Rc::clone(self);
        let switch = PillSwitch::new(truthy(&self.page_value(page, key)), move |active| {
            let overrides = app.set_override(page, key, Value::Bool(active));
            let writer = Arc::clone(&writer);
            app.submit(move || writer(&overrides), "Applied");
        });
        let control = Control::Switch(switch);
        self.row(page_box, title, Some(subtitle), Some(control.row_control()));
        control
    }

    fn reset_page(self: &Rc<Self>, page: &'static str, writer: Writer, controls: &[(&'static str, Control)]) {
        self.page_overrides.borrow_mut().insert(page, Values::new());
        for (key, control) in controls {
            control.set_value(&self.page_value(page, key));
        }
        let prefix = format!("{page}:");
        self.cancel_debounces(|key| key.starts_with(&prefix));
        self.page_overrides.borrow_mut().insert(page, Values::new());
        self.submit(move || writer(&Values::new()), "Reset");
    }

    fn missing_page(&self, page_box: &PageBox, page: &str, path: PathBuf) -> bool {
        if self.page_bases.contains_key(page) {
            return false;
        }
        let subtitle = format!("{} could not be read", path.display());
        self.row(page_box, "Not available", Some(&subtitle), None);
        true
    }

    fn reset_button(
        self: &Rc<Self>,
        page: &'static str,
        writer: Writer,
        controls: &Rc<RefCell<Vec<(&'static str, Control)>>>,
    ) -> HeaderButton {
        let app = Rc::clone(self);
        let controls = Rc::clone(controls);
        HeaderButton {
            label: "Reset",
            icon: "arrow-path",
            primary: false,
            handler: Box::new(move || app.reset_page(page, Arc::clone(&writer), &controls.borrow())),
        }
    }

    fn build_home_page(self: &Rc<Self>, avatar: Option<Pixbuf>) -> PageBox {
        let page = PageBox::new();
        page.pack(&self.page_header(
            nav_title("home"),
            &format!(
                "Everything here applies right away. Press {KEYBIND_LABEL} or click the gear on the bar to open this panel."
            ),
            Vec::new(),
        ));
        self.section(&page, "Profile", Some("How you show up here and on the lock screen."));
        let avatar_control = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let home_avatar = Avatar::new(avatar, 56);
        avatar_control.pack_start(&home_avatar.area, false, false, 0);
        self.avatars.borrow_mut().push(home_avatar);
        let app = Rc::clone(self);
        avatar_control.pack_start(
            &self.pill_button("Choose picture", Some("photo"), false, Box::new(move || app.choose_avatar())),
            false,
            false,
            0,
        );
        self.row(
            &page,
            "Profile picture",
            Some("Shown in the sidebar and on the lock screen"),
            Some(RowControl::widget(avatar_control.upcast())),
        );
        let entry = gtk::Entry::new();
        entry.set_text(&self.display_name());
        entry.set_max_length(32);
        entry.set_width_chars(22);
        let app = Rc::clone(self);
        entry.connect_changed(move |entry| app.on_name_changed(entry));
        let app = Rc::clone(self);
        entry.connect_activate(move |_| app.flush_debounces());
        self.row(
            &page,
            "Display name",
            Some("Your name under the picture on the lock screen"),
            Some(RowControl::widget(entry.upcast())),
        );
        page
    }

    fn on_name_changed(self: &Rc<Self>, entry: &gtk::Entry) {
        let text = entry.text();
        let name = text.trim();
        if name.is_empty() {
            return;
        }
        self.settings.borrow_mut().insert("display_name".to_owned(), Value::from(name));
        if let Some(label) = self.sidebar_name.borrow().as_ref() {
            label.set_label(name);
        }
        let settings = self.settings.borrow().clone();
        let lock_values = self.lock_values.borrow().clone();
        let app = Rc::clone(self);
        self.debounce(
            "home:name".to_owned(),
            ENTRY_DEBOUNCE,
            Box::new(move || {
                app.submit(
                    move || {
                        config::write_settings(&settings)?;
                        if settings.get("manage_lock_screen").is_some_and(truthy) {
                            let name = settings.get("display_name").and_then(Value::as_str).unwrap_or_default();
                            config::write_lock(&lock_values, name)?;
                        }
                        Ok(())
                    },
                    "Applied",
                );
            }),
        );
    }

    fn choose_avatar(self: &Rc<Self>) {
        self.window.set_keyboard_mode(KeyboardMode::None);
        self.window.set_layer(Layer::Bottom);
        let dialog = gtk::FileChooserNative::new(
            Some("Choose a profile picture"),
            None::<&gtk::Window>,
            gtk::FileChooserAction::Open,
            Some("Choose"),
            Some("Cancel"),
        );
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Images"));
        filter.add_pixbuf_formats();
        dialog.add_filter(filter);
        let app = Rc::clone(self);
        dialog.connect_response(move |dialog, response| app.on_avatar_response(dialog, response));
        dialog.show();
        *self.avatar_dialog.borrow_mut() = Some(dialog);
    }

    fn on_avatar_response(self: &Rc<Self>, dialog: &gtk::FileChooserNative, response: gtk::ResponseType) {
        self.window.set_layer(Layer::Overlay);
        self.window.set_keyboard_mode(KeyboardMode::Exclusive);
        let path = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
        dialog.destroy();
        self.avatar_dialog.borrow_mut().take();
        let Some(path) = path else {
            return;
        };
        self.submit_then(
            move || config::save_avatar(&path),
            "Applied",
            |app, error| {
                if error.is_none()
                    && let Some(pixbuf) = config::load_avatar(96)
                {
                    for avatar in app.avatars.borrow().iter() {
                        avatar.set_pixbuf(Some(pixbuf.clone()));
                    }
                }
            },
        );
    }

    fn build_waybar_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let controls = Rc::new(RefCell::new(Vec::new()));
        let writer: Writer = Arc::new(config::write_waybar);
        page.pack(&self.page_header(
            "Waybar",
            "The bar along the top edge. It reloads the moment you change something.",
            vec![self.reset_button("waybar", Arc::clone(&writer), &controls)],
        ));
        self.section(&page, "Look", Some("Text size for every module on the bar."));
        if self.missing_page(&page, "waybar", config::waybar_style()) {
            return page;
        }
        let control = self.config_slider(
            &page,
            "waybar",
            "font_size",
            "Font size",
            "Clock, workspaces and status icons",
            (9.0, 20.0),
            " px",
            writer,
            1.0,
        );
        controls.borrow_mut().push(("font_size", control));
        page
    }

    fn build_hyprland_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let controls = Rc::new(RefCell::new(Vec::new()));
        let writer: Writer = Arc::new(config::write_hyprland);
        page.pack(&self.page_header(
            "Hyprland",
            "Gaps, borders, blur and animations for every window.",
            vec![self.reset_button("hyprland", Arc::clone(&writer), &controls)],
        ));
        if self.missing_page(&page, "hyprland", config::hyprland_config()) {
            return page;
        }
        self.section(&page, "Layout", Some("Space around and between your windows."));
        let sliders: [(&str, &str, &str, f64, f64); 4] = [
            ("gaps_in", "Inner gaps", "Space between windows", 0.0, 30.0),
            ("gaps_out", "Outer gaps", "Space between windows and the screen edge", 0.0, 60.0),
            ("border_size", "Border size", "Width of the colored window border", 0.0, 10.0),
            ("rounding", "Rounding", "Corner radius of every window", 0.0, 30.0),
        ];
        for (key, title, subtitle, minimum, maximum) in sliders {
            let control = self.config_slider(
                &page,
                "hyprland",
                key,
                title,
                subtitle,
                (minimum, maximum),
                " px",
                Arc::clone(&writer),
                1.0,
            );
            controls.borrow_mut().push((key, control));
        }
        self.section(&page, "Effects", Some("Glass and motion."));
        let blur = self.config_switch(
            &page,
            "hyprland",
            "blur_enabled",
            "Blur",
            "Frosted glass behind see-through windows and the bar",
            Arc::clone(&writer),
        );
        controls.borrow_mut().push(("blur_enabled", blur));
        for (key, title, subtitle, minimum, maximum) in [
            ("blur_size", "Blur size", "How far each pass spreads", 1.0, 20.0),
            ("blur_passes", "Blur passes", "More passes look smoother and cost more", 1.0, 6.0),
        ] {
            let control = self.config_slider(
                &page,
                "hyprland",
                key,
                title,
                subtitle,
                (minimum, maximum),
                "",
                Arc::clone(&writer),
                1.0,
            );
            controls.borrow_mut().push((key, control));
        }
        let animations = self.config_switch(
            &page,
            "hyprland",
            "animations",
            "Animations",
            "Open, close and workspace motion",
            writer,
        );
        controls.borrow_mut().push(("animations", animations));
        page
    }

    fn build_rofi_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let controls = Rc::new(RefCell::new(Vec::new()));
        let font_family = self
            .page_bases
            .get("rofi")
            .and_then(|base| base.get("font_family"))
            .and_then(Value::as_str)
            .unwrap_or("Noto Sans")
            .to_owned();
        let writer: Writer = {
            let font_family = font_family.clone();
            Arc::new(move |overrides: &Values| config::write_rofi(overrides, &font_family))
        };
        let app = Rc::clone(self);
        page.pack(&self.page_header(
            "Rofi",
            "The window list. Changes show up the next time it opens.",
            vec![
                HeaderButton {
                    label: "Open now",
                    icon: "arrow-top-right-on-square",
                    primary: true,
                    handler: Box::new(move || app.launch_after_close(&["setsid", "-f", "rofi", "-show", "window"])),
                },
                self.reset_button("rofi", Arc::clone(&writer), &controls),
            ],
        ));
        if self.missing_page(&page, "rofi", config::rofi_config()) {
            return page;
        }
        self.section(&page, "Look", Some("Size of the list window and its text."));
        let font_size = self.config_slider(
            &page,
            "rofi",
            "font_size",
            "Font size",
            &format!("{font_family} at this size"),
            (8.0, 18.0),
            " pt",
            Arc::clone(&writer),
            1.0,
        );
        controls.borrow_mut().push(("font_size", font_size));
        let width = self.config_slider(
            &page,
            "rofi",
            "width",
            "Width",
            "How wide the window is",
            (400.0, 1600.0),
            " px",
            writer,
            10.0,
        );
        controls.borrow_mut().push(("width", width));
        page
    }

    fn launch_after_close(self: &Rc<Self>, command: &[&str]) {
        self.close();
        let _ = Command::new(command[0])
            .args(&command[1..])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    fn build_theme_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let app = Rc::clone(self);
        page.pack(&self.page_header(
            "Theme",
            "Colors for the bar, borders, notifications and lock screen. SUPER + TAB opens the picker.",
            vec![HeaderButton {
                label: "Open picker",
                icon: "arrow-top-right-on-square",
                primary: true,
                handler: Box::new(move || {
                    let binary = config::theme_switch_binary().display().to_string();
                    app.launch_after_close(&["setsid", "-f", &binary, "--menu"]);
                }),
            }],
        ));
        self.section(&page, "Themes", Some("Pick one and everything recolors at once."));
        let flow = flow_box();
        flow.set_margin_top(4);
        for (name, palette) in &self.themes {
            let card = gtk::Button::new();
            add_class(&card, &["preview-card"]);
            card.set_relief(gtk::ReliefStyle::None);
            let overlay = gtk::Overlay::new();
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 8);
            inner.pack_start(&theme_preview(palette), false, false, 0);
            inner.pack_start(&label(&theme_title(name), &["card-name"]), false, false, 0);
            overlay.add(&inner);
            let badge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            add_class(&badge, &["check-badge"]);
            badge.add(&self.icon("check", 12, IconColor::OnLight));
            badge.set_halign(gtk::Align::End);
            badge.set_valign(gtk::Align::End);
            badge.set_no_show_all(true);
            overlay.add_overlay(&badge);
            card.add(&overlay);
            let app = Rc::clone(self);
            let theme = name.clone();
            card.connect_clicked(move |_| app.apply_theme(&theme));
            flow.add(&card);
            self.theme_cards.borrow_mut().push((name.clone(), card, badge));
        }
        if self.themes.is_empty() {
            let path = config::themes_dir().display().to_string();
            self.row(&page, "No themes found", Some(&path), None);
        }
        page.pack(&flow);
        let current = self.current_theme.borrow().clone();
        self.mark_theme(&current);
        page
    }

    fn mark_theme(&self, current: &str) {
        if let Some(label) = self.theme_value_label.borrow().as_ref() {
            label.set_label(&theme_title(current));
        }
        for (name, card, badge) in self.theme_cards.borrow().iter() {
            set_class(card, "selected", name == current);
            badge.set_visible(name == current);
        }
    }

    fn apply_theme(self: &Rc<Self>, name: &str) {
        let previous = self.current_theme.borrow().clone();
        self.mark_theme(name);
        self.show_status(&format!("Applying {name}…"), false);
        let theme = name.to_owned();
        let binary = config::theme_switch_binary().display().to_string();
        self.submit_then(
            move || run_command(&[&binary, &theme], Duration::from_secs(60)).map(|_| ()),
            &format!("Theme {name} applied"),
            move |app, error| {
                if error.is_some() {
                    app.mark_theme(&previous);
                }
            },
        );
    }

    fn watch_theme(self: &Rc<Self>) {
        let state_file = config::theme_state_file();
        let Some(directory) = state_file.parent() else {
            return;
        };
        let state_name = state_file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(monitor) = gio::File::for_path(directory)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>)
        else {
            return;
        };
        let app = Rc::clone(self);
        monitor.connect_changed(move |_, changed, other, _| {
            let touched = [Some(changed), other].into_iter().flatten().any(|file| {
                file.basename().is_some_and(|name| name.to_string_lossy() == state_name)
            });
            if touched {
                let reloader = Rc::clone(&app);
                app.debounce(
                    "theme:state".to_owned(),
                    SLIDER_DEBOUNCE,
                    Box::new(move || reloader.reload_theme_state()),
                );
            }
        });
        *self.theme_monitor.borrow_mut() = Some(monitor);
    }

    fn reload_theme_state(self: &Rc<Self>) {
        let app = Rc::clone(self);
        self.worker.submit(
            || Ok::<_, String>((config::current_theme_name(), kewl_gtk::palette_hex(&FALLBACK_COLORS))),
            move |result: config::Result<(String, Palette)>| {
                let Ok((current, palette)) = result else {
                    return;
                };
                app.mark_theme(&current);
                *app.current_theme.borrow_mut() = current;
                if palette != *app.palette.borrow() {
                    let _ = app.provider.load_from_data(stylesheet(&palette).as_bytes());
                    *app.palette.borrow_mut() = palette;
                    app.repaint_icons();
                    app.window.queue_draw();
                }
            },
        );
    }

    fn build_notifications_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let controls = Rc::new(RefCell::new(Vec::new()));
        let writer: Writer = Arc::new(config::write_mako);
        let app = Rc::clone(self);
        page.pack(&self.page_header(
            "Notifications",
            "Pop-ups from mako. Send a test to see your changes.",
            vec![
                HeaderButton {
                    label: "Send test",
                    icon: "paper-airplane",
                    primary: true,
                    handler: Box::new(move || {
                        app.submit(
                            || {
                                run_command(
                                    &["notify-send", "-a", "Rice Settings", "Rice Settings", "This is how notifications look now."],
                                    COMMAND_TIMEOUT,
                                )
                                .map(|_| ())
                            },
                            "Test sent",
                        );
                    }),
                },
                self.reset_button("mako", Arc::clone(&writer), &controls),
            ],
        ));
        if self.missing_page(&page, "mako", config::mako_config()) {
            return page;
        }
        self.section(
            &page,
            "Pop-ups",
            Some("Where they show up and how long they stay. Slide to 0 to keep them until clicked."),
        );
        let timeout_label = |value: f64| {
            if value == 0.0 { "Never".to_owned() } else { format!("{} s", value as i64) }
        };
        let app = Rc::clone(self);
        let timeout = Slider::new(
            self.page_value("mako", "timeout").as_f64().unwrap_or(0.0),
            (0.0, 30.0),
            1.0,
            0,
            timeout_label,
            move |value, value_label| {
                value_label.set_label(&timeout_label(value));
                let overrides = app.set_override("mako", "timeout", Value::from(value as i64));
                let submitter = Rc::clone(&app);
                app.debounce(
                    "mako:timeout".to_owned(),
                    SLIDER_DEBOUNCE,
                    Box::new(move || submitter.submit(move || config::write_mako(&overrides), "Applied")),
                );
            },
        );
        let timeout = Control::Slider(timeout);
        self.row(&page, "Hide after", Some("How long a pop-up stays on screen"), Some(timeout.row_control()));
        controls.borrow_mut().push(("timeout", timeout));
        let anchor = self.page_value("mako", "anchor").as_str().unwrap_or_default().to_owned();
        let mut options: Vec<(String, String)> = MAKO_ANCHORS
            .iter()
            .map(|(value, text)| ((*value).to_owned(), (*text).to_owned()))
            .collect();
        if !options.iter().any(|(value, _)| *value == anchor) {
            options.push((anchor.clone(), python_capitalize(&anchor.replace('-', " "))));
        }
        let app = Rc::clone(self);
        let segmented = Segmented::new(&options, &anchor, move |value| {
            let overrides = app.set_override("mako", "anchor", Value::from(value));
            app.submit(move || config::write_mako(&overrides), "Applied");
        });
        let anchor = Control::Segmented(segmented);
        self.row(&page, "Position", Some("Corner of the screen"), Some(anchor.row_control()));
        controls.borrow_mut().push(("anchor", anchor));
        let width = self.config_slider(
            &page,
            "mako",
            "width",
            "Width",
            "How wide each pop-up is",
            (200.0, 600.0),
            " px",
            writer,
            10.0,
        );
        controls.borrow_mut().push(("width", width));
        page
    }

    fn lock_value(&self, key: &str) -> Value {
        self.lock_values.borrow().get(key).cloned().unwrap_or(Value::Null)
    }

    fn build_lock_page(self: &Rc<Self>) -> PageBox {
        let page = PageBox::new();
        let lock_app = Rc::clone(self);
        let reset_app = Rc::clone(self);
        page.pack(&self.page_header(
            "Idle & Lockscreen",
            "Lock after a while away, or right now with SUPER + L.",
            vec![
                HeaderButton {
                    label: "Lock now",
                    icon: "lock-closed",
                    primary: true,
                    handler: Box::new(move || {
                        let script = config::lock_script().display().to_string();
                        lock_app.launch_after_close(&["setsid", "-f", &script]);
                    }),
                },
                HeaderButton {
                    label: "Reset",
                    icon: "arrow-path",
                    primary: false,
                    handler: Box::new(move || reset_app.reset_lock_page()),
                },
            ],
        ));
        self.section(&page, "Idle", Some("What happens when you leave the computer. Slide to 0 for Never."));
        if !self.hypridle_installed {
            self.row(
                &page,
                "hypridle is not installed",
                Some("Install it with: sudo pacman -S hypridle. Timers are saved and start working once it runs."),
                None,
            );
        }
        for (key, title, subtitle, maximum) in [
            ("lock_after", "Lock after", "Lock the screen when you have been away this long", 60.0),
            ("screen_off_after", "Turn screen off after", "Switch the display off when idle", 60.0),
            ("sleep_after", "Sleep after", "Suspend the computer when idle", 120.0),
        ] {
            let control = self.idle_slider(&page, key, title, subtitle, maximum);
            self.idle_controls.borrow_mut().push((key, control));
        }
        let app = Rc::clone(self);
        let lock_before_sleep = self.idle_values.borrow().get("lock_before_sleep").is_some_and(truthy);
        let switch = Control::Switch(PillSwitch::new(lock_before_sleep, move |active| {
            app.set_idle("lock_before_sleep", Value::Bool(active), false);
        }));
        self.row(
            &page,
            "Lock before sleep",
            Some("Always lock the screen before the computer sleeps"),
            Some(switch.row_control()),
        );
        self.idle_controls.borrow_mut().push(("lock_before_sleep", switch));
        self.section(&page, "Lock screen", Some("Changes show up the next time you lock."));
        let app = Rc::clone(self);
        let manage = PillSwitch::new(self.manage_lock_screen(), move |active| app.set_manage_lock(active));
        self.row(
            &page,
            "Manage lock screen",
            Some("Off keeps your own hyprlock.conf untouched"),
            Some(RowControl::widget(manage.widget.upcast())),
        );
        let clock_style = self.lock_segmented(
            "clock_style",
            &[("big", "Big"), ("stacked", "Stacked"), ("minimal", "Minimal")],
        );
        self.lock_row(&page, "clock_style", "Clock style", Some("Big, stacked hours over minutes, or small at the top"), clock_style);
        self.build_font_grid(&page);
        for (key, title, subtitle) in [
            ("clock_24h", "24-hour clock", None),
            ("accent_clock", "Accent clock", Some("Color the clock with your Theme")),
            ("show_date", "Date", None),
            ("greeting", "Greeting", Some("Good morning / evening with your name")),
            ("profile_picture", "Profile picture", Some("Your avatar from Home")),
        ] {
            let control = self.lock_switch(key);
            self.lock_row(&page, key, title, subtitle, control);
        }
        let password_field = self.lock_segmented("password_field", &[("pill", "Pill"), ("box", "Box"), ("line", "Line")]);
        self.lock_row(&page, "password_field", "Password field", None, password_field);
        let power_buttons = self.lock_switch("power_buttons");
        self.lock_row(
            &page,
            "power_buttons",
            "Power buttons",
            Some("Shut down, restart and suspend tiles in the session card"),
            power_buttons,
        );
        self.section(&page, "Background", None);
        let background_source = self.lock_segmented(
            "background_source",
            &[("screenshot", "Screenshot"), ("wallpaper", "Wallpaper"), ("color", "Color")],
        );
        self.lock_row(
            &page,
            "background_source",
            "Source",
            Some("Blurred screenshot, your wallpaper, or a plain color"),
            background_source,
        );
        let app = Rc::clone(self);
        let blur_format = |value: f64| (value as i64).to_string();
        let blur = Slider::new(
            self.lock_value("blur").as_f64().unwrap_or(0.0),
            (0.0, 4.0),
            1.0,
            0,
            blur_format,
            move |value, value_label| {
                app.set_lock_slider("blur", Value::from(value as i64), value_label, &blur_format(value));
            },
        );
        self.lock_row(&page, "blur", "Blur", None, Control::Slider(blur));
        let app = Rc::clone(self);
        let brightness_format = |value: f64| format!("{value:.2}");
        let brightness = Slider::new(
            self.lock_value("brightness").as_f64().unwrap_or(0.0),
            (0.1, 1.0),
            0.01,
            2,
            brightness_format,
            move |value, value_label| {
                app.set_lock_slider("brightness", Value::from(value), value_label, &brightness_format(value));
            },
        );
        self.lock_row(
            &page,
            "brightness",
            "Brightness",
            Some("Lower makes the background darker"),
            Control::Slider(brightness),
        );
        self.update_lock_sensitivity();
        page
    }

    fn lock_switch(self: &Rc<Self>, key: &'static str) -> Control {
        let app = Rc::clone(self);
        Control::Switch(PillSwitch::new(truthy(&self.lock_value(key)), move |active| {
            app.set_lock(key, Value::Bool(active));
        }))
    }

    fn lock_segmented(self: &Rc<Self>, key: &'static str, options: &[(&str, &str)]) -> Control {
        let options: Vec<(String, String)> = options
            .iter()
            .map(|(value, text)| ((*value).to_owned(), (*text).to_owned()))
            .collect();
        let app = Rc::clone(self);
        let selected = self.lock_value(key).as_str().unwrap_or_default().to_owned();
        Control::Segmented(Segmented::new(&options, &selected, move |value| {
            app.set_lock(key, Value::from(value));
        }))
    }

    fn idle_slider(self: &Rc<Self>, page: &PageBox, key: &'static str, title: &str, subtitle: &str, maximum: f64) -> Control {
        let current = |value: f64| {
            if value == 0.0 { "Never".to_owned() } else { format!("{} min", value as i64) }
        };
        let app = Rc::clone(self);
        let value = self.idle_values.borrow().get(key).and_then(Value::as_f64).unwrap_or(0.0);
        let slider = Slider::new(value, (0.0, maximum), 1.0, 0, current, move |value, value_label| {
            value_label.set_label(&current(value));
            app.set_idle(key, Value::from(value as i64), true);
        });
        let control = Control::Slider(slider);
        self.row(page, title, Some(subtitle), Some(control.row_control()));
        control
    }

    fn set_idle(self: &Rc<Self>, key: &str, value: Value, debounce: bool) {
        self.idle_values.borrow_mut().insert(key.to_owned(), value);
        let values = self.idle_values.borrow().clone();
        if debounce {
            let app = Rc::clone(self);
            self.debounce(
                format!("idle:{key}"),
                SLIDER_DEBOUNCE,
                Box::new(move || app.submit(move || config::write_idle(&values), "Applied")),
            );
        } else {
            self.submit(move || config::write_idle(&values), "Applied");
        }
    }

    fn lock_row(&self, page: &PageBox, key: &'static str, title: &str, subtitle: Option<&str>, control: Control) {
        let row = self.row(page, title, subtitle, Some(control.row_control()));
        self.lock_controls.borrow_mut().push(row.upcast());
        self.lock_widgets.borrow_mut().push((key, control));
    }

    fn update_lock_sensitivity(&self) {
        let managed = self.manage_lock_screen();
        for row in self.lock_controls.borrow().iter() {
            row.set_sensitive(managed);
            set_class(row, "dimmed", !managed);
        }
        for (_, card, _) in self.font_cards.borrow().iter() {
            card.set_sensitive(managed);
        }
    }

    fn set_manage_lock(self: &Rc<Self>, active: bool) {
        self.settings.borrow_mut().insert("manage_lock_screen".to_owned(), Value::Bool(active));
        self.update_lock_sensitivity();
        let settings = self.settings.borrow().clone();
        let lock_values = self.lock_values.borrow().clone();
        self.submit(
            move || {
                config::write_settings(&settings)?;
                if active {
                    let name = settings.get("display_name").and_then(Value::as_str).unwrap_or_default();
                    config::write_lock(&lock_values, name)?;
                }
                Ok(())
            },
            "Applied",
        );
    }

    fn queue_lock_write(self: &Rc<Self>, debounce: bool) {
        if !self.manage_lock_screen() {
            return;
        }
        let values = self.lock_values.borrow().clone();
        let name = self.display_name();
        if debounce {
            let app = Rc::clone(self);
            self.debounce(
                "lock:write".to_owned(),
                SLIDER_DEBOUNCE,
                Box::new(move || app.submit(move || config::write_lock(&values, &name), "Applied")),
            );
        } else {
            self.submit(move || config::write_lock(&values, &name), "Applied");
        }
    }

    fn set_lock(self: &Rc<Self>, key: &str, value: Value) {
        self.lock_values.borrow_mut().insert(key.to_owned(), value);
        self.queue_lock_write(false);
    }

    fn set_lock_slider(self: &Rc<Self>, key: &str, value: Value, value_label: &gtk::Label, text: &str) {
        value_label.set_label(text);
        self.lock_values.borrow_mut().insert(key.to_owned(), value);
        self.queue_lock_write(true);
    }

    fn build_font_grid(self: &Rc<Self>, page: &PageBox) {
        let card_row = gtk::Box::new(gtk::Orientation::Vertical, 8);
        add_class(&card_row, &["row-card"]);
        card_row.pack_start(&label("Clock font", &["row-title"]), false, false, 0);
        let subtitle = label(
            "The clock stays white and grey. Fonts that are not here yet download when you pick them.",
            &["row-subtitle"],
        );
        subtitle.set_line_wrap(true);
        card_row.pack_start(&subtitle, false, false, 0);
        let flow = flow_box();
        let (foreground, muted) = {
            let palette = self.palette.borrow();
            (color_of(&palette, "foreground"), muted_color(&palette))
        };
        for (font_label, family, _) in CLOCK_FONTS {
            let card = gtk::Button::new();
            add_class(&card, &["preview-card"]);
            card.set_relief(gtk::ReliefStyle::None);
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let preview = gtk::Label::new(None);
            preview.set_markup(&format!(
                "<span font_family=\"{family}\" weight=\"bold\" size=\"26000\"><span foreground=\"{foreground}\">18</span><span foreground=\"{muted}\">:36</span></span>"
            ));
            inner.pack_start(&preview, false, false, 0);
            let name_line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            name_line.set_halign(gtk::Align::Center);
            let spinner = gtk::Spinner::new();
            spinner.set_no_show_all(true);
            name_line.pack_start(&spinner, false, false, 0);
            let name = gtk::Label::new(Some(font_label));
            add_class(&name, &["card-name"]);
            name_line.pack_start(&name, false, false, 0);
            inner.pack_start(&name_line, false, false, 0);
            card.add(&inner);
            let app = Rc::clone(self);
            card.connect_clicked(move |_| app.pick_font(font_label));
            flow.add(&card);
            self.font_cards.borrow_mut().push((font_label, card, spinner));
        }
        card_row.pack_start(&flow, false, false, 0);
        page.add_to_group(&card_row);
        self.lock_controls.borrow_mut().push(card_row.upcast());
        let selected = self.lock_value("clock_font").as_str().unwrap_or_default().to_owned();
        self.mark_font(&selected);
    }

    fn mark_font(&self, selected: &str) {
        for (font_label, card, _) in self.font_cards.borrow().iter() {
            set_class(card, "selected", *font_label == selected);
        }
    }

    fn spinner(&self, font_label: &str) -> Option<gtk::Spinner> {
        self.font_cards
            .borrow()
            .iter()
            .find(|(candidate, _, _)| *candidate == font_label)
            .map(|(_, _, spinner)| spinner.clone())
    }

    fn pick_font(self: &Rc<Self>, font_label: &'static str) {
        let current = self.lock_value("clock_font").as_str().unwrap_or_default().to_owned();
        if self.downloading_fonts.borrow().contains(font_label) || font_label == current {
            return;
        }
        let Some((_, family, query)) = CLOCK_FONTS.iter().find(|(candidate, _, _)| *candidate == font_label) else {
            return;
        };
        self.mark_font(font_label);
        let Some(query) = query.filter(|_| !self.installed_fonts.borrow().contains(*family)) else {
            self.set_lock("clock_font", Value::from(font_label));
            return;
        };
        if let Some(spinner) = self.spinner(font_label) {
            spinner.show();
            spinner.start();
        }
        self.downloading_fonts.borrow_mut().insert(font_label.to_owned());
        self.show_status(&format!("Downloading {font_label}…"), false);
        let app = Rc::clone(self);
        let family = *family;
        crate::worker::spawn(
            move || config::download_font(font_label, family, query),
            move |result: config::Result<()>| app.font_ready(font_label, family, &current, result.err()),
        );
    }

    fn font_ready(self: &Rc<Self>, font_label: &'static str, family: &str, previous: &str, error: Option<String>) {
        self.downloading_fonts.borrow_mut().remove(font_label);
        if self.closing.get() {
            return;
        }
        if let Some(spinner) = self.spinner(font_label) {
            spinner.stop();
            spinner.hide();
        }
        if let Some(error) = error {
            let current = self.lock_value("clock_font").as_str().unwrap_or_default().to_owned();
            self.mark_font(if current != font_label { &current } else { previous });
            self.show_status(&error, true);
            return;
        }
        self.installed_fonts.borrow_mut().insert(family.to_owned());
        self.mark_font(font_label);
        self.set_lock("clock_font", Value::from(font_label));
    }

    fn reset_lock_page(self: &Rc<Self>) {
        *self.lock_values.borrow_mut() = config::lock_defaults();
        *self.idle_values.borrow_mut() = config::idle_defaults();
        let idle_controls = self.idle_controls.borrow().clone();
        for (key, control) in idle_controls {
            let value = self.idle_values.borrow().get(key).cloned().unwrap_or(Value::Null);
            control.set_value(&value);
        }
        let lock_widgets = self.lock_widgets.borrow().clone();
        for (key, control) in lock_widgets {
            control.set_value(&self.lock_value(key));
        }
        let font = self.lock_value("clock_font").as_str().unwrap_or_default().to_owned();
        self.mark_font(&font);
        self.cancel_debounces(|key| key.starts_with("idle:") || key.starts_with("lock:"));
        let idle_values = self.idle_values.borrow().clone();
        let lock_values = self.lock_values.borrow().clone();
        let managed = self.manage_lock_screen();
        let name = self.display_name();
        self.submit(
            move || {
                if managed {
                    config::write_lock(&lock_values, &name)?;
                }
                config::write_idle(&idle_values)
            },
            "Reset",
        );
    }

    fn on_key(self: &Rc<Self>, event: &gdk::EventKey) -> Propagation {
        use gdk::keys::constants as keys;
        let keyval = event.keyval();
        let control = event.state().contains(gdk::ModifierType::CONTROL_MASK);
        if keyval == keys::Escape {
            self.close();
            return Propagation::Stop;
        }
        if [keys::Tab, keys::ISO_Left_Tab, keys::Up, keys::Down, keys::Left, keys::Right].contains(&keyval) {
            self.set_keyboard_navigation(true);
        }
        if control && [keys::Tab, keys::Page_Down, keys::ISO_Left_Tab, keys::Page_Up].contains(&keyval) {
            let backwards = keyval == keys::ISO_Left_Tab
                || keyval == keys::Page_Up
                || event.state().contains(gdk::ModifierType::SHIFT_MASK);
            let keys: Vec<&'static str> = NAV_ENTRIES.iter().map(|(key, _, _)| *key).collect();
            let index = keys.iter().position(|key| *key == self.current_page.get()).unwrap_or(0) as i64;
            let next = (index + if backwards { -1 } else { 1 }).rem_euclid(keys.len() as i64) as usize;
            self.select_page(keys[next]);
            return Propagation::Stop;
        }
        if GtkWindowExt::focused_widget(&self.window).is_some_and(|focus| focus.is::<gtk::Entry>()) {
            return Propagation::Proceed;
        }
        let Some(adjustment) = self
            .stack
            .visible_child()
            .and_then(|child| child.downcast::<gtk::ScrolledWindow>().ok())
            .map(|scrolled| scrolled.vadjustment())
        else {
            return Propagation::Proceed;
        };
        let page_step = adjustment.page_size() * 0.85;
        let target = if keyval == keys::Page_Down {
            adjustment.value() + page_step
        } else if keyval == keys::Page_Up {
            adjustment.value() - page_step
        } else if keyval == keys::Home {
            adjustment.lower()
        } else if keyval == keys::End {
            adjustment.upper()
        } else {
            return Propagation::Proceed;
        };
        adjustment.set_value(adjustment.lower().max(target.min(adjustment.upper() - adjustment.page_size())));
        Propagation::Stop
    }

    fn set_keyboard_navigation(&self, enabled: bool) {
        set_class(&self.panel, "keyboard-navigation", enabled);
    }

    fn fade(self: &Rc<Self>, target: f64, on_finished: Option<Box<dyn Fn()>>) {
        if let Some(tick) = self.fade_tick.borrow_mut().take() {
            tick.remove();
        }
        if kewl_gtk::reduce_motion() {
            self.panel.set_opacity(target);
            if let Some(on_finished) = on_finished {
                on_finished();
            }
            return;
        }
        let origin = self.panel.opacity();
        let start = Cell::new(None::<i64>);
        let app = Rc::clone(self);
        let tick = self.panel.add_tick_callback(move |panel, clock| {
            let now = clock.frame_time();
            let started = *start.get().get_or_insert(now);
            start.set(Some(started));
            let progress = ((now - started) as f64 / (FADE_MILLISECONDS * 1000) as f64).min(1.0);
            let eased = 1.0 - (1.0 - progress).powi(3);
            panel.set_opacity(origin + (target - origin) * eased);
            if progress >= 1.0 {
                app.fade_tick.borrow_mut().take();
                if let Some(on_finished) = &on_finished {
                    on_finished();
                }
                return ControlFlow::Break;
            }
            ControlFlow::Continue
        });
        *self.fade_tick.borrow_mut() = Some(tick);
    }

    fn quit(&self) {
        if !self.quit_requested.replace(true) {
            gtk::main_quit();
        }
    }

    fn close(self: &Rc<Self>) {
        if self.closing.replace(true) {
            return;
        }
        self.flush_debounces();
        if let Some(source) = self.status_source.borrow_mut().take() {
            source.remove();
        }
        kewl_gtk::play("app-close.mp3");
        let app = Rc::clone(self);
        self.fade(0.0, Some(Box::new(move || app.quit())));
        let app = Rc::clone(self);
        glib::timeout_add_local_once(Duration::from_millis(FADE_MILLISECONDS as u64 + 120), move || app.quit());
    }

    pub fn run(self: &Rc<Self>) {
        self.window.show_all();
        self.window.set_focus(None::<&gtk::Widget>);
        self.select_page(self.initial_page);
        self.watch_theme();
        let app = Rc::clone(self);
        glib::idle_add_local_once(move || app.scroll_pages_to_top());
        kewl_gtk::play("app-open.mp3");
        self.fade(1.0, None);
        for signal in [15, 2] {
            let app = Rc::clone(self);
            glib::unix_signal_add_local(signal, move || {
                app.close();
                ControlFlow::Break
            });
        }
        gtk::main();
        self.quit_requested.set(true);
        if let Some(tick) = self.fade_tick.borrow_mut().take() {
            tick.remove();
        }
        self.theme_monitor.borrow_mut().take();
        unsafe { self.window.destroy() };
        self.worker.shutdown();
    }
}

fn color_of(palette: &Palette, key: &str) -> String {
    color(palette, key).to_owned()
}

fn scrolled(child: &gtk::Box) -> gtk::ScrolledWindow {
    let scrolled = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_kinetic_scrolling(true);
    scrolled.set_overlay_scrolling(true);
    scrolled.add(child);
    scrolled
}

fn flow_box() -> gtk::FlowBox {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(4);
    flow.set_max_children_per_line(4);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow
}
