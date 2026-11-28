use crate::mpris::{self, Player};
use atk::prelude::*;
use chrono::{Datelike, Duration as DateDuration, Local, NaiveDate};
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use gio::DBusConnection;
use gio::SignalSubscriptionId;
use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kewl_gtk::{icon_pixbuf, rgba_to_hex, use_rgba_visual};
use kewl_hypr::sha1::sha1_hex;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::{Rc, Weak};
use std::time::{Instant, SystemTime};

const ART_CACHE_LIMIT: usize = 100;
const BAR_OFFSET: i32 = 52;
const ART_SIZE: i32 = 168;
const CALENDAR_CELL: i32 = 34;
const POSITION_INTERVAL_MS: u64 = 500;
const REOPEN_GUARD_SECONDS: f64 = 0.35;
const BUTTON_ICON_SIZE: i32 = 16;
const ON_LIGHT_COLOR: &str = "#18181b";
const FALLBACK_COLORS: &str = "\n@define-color kewl_foreground #e6edf3;\n@define-color kewl_background #1a1626;\n@define-color kewl_surface #2b2440;\n@define-color kewl_primary #9b59ff;\n@define-color kewl_accent #d090ff;\n";
const STYLE: &str = r#"
.kewl-popup {
    background-color: alpha(@kewl_background, 0.94);
    border: 1px solid alpha(@kewl_foreground, 0.10);
    border-radius: 16px;
    padding: 16px 18px;
    color: @kewl_foreground;
    font-family: "JetBrainsMono Nerd Font", "Noto Sans", sans-serif;
}
.kewl-popup .weekday { font-size: 1.5rem; font-weight: bold; color: @kewl_accent; }
.kewl-popup .date { font-size: 0.9rem; color: alpha(@kewl_foreground, 0.7); margin-bottom: 8px; }
.kewl-popup .month { font-size: 1.05rem; font-weight: bold; }
.kewl-popup button.month-step { font-size: 0.9rem; min-width: 30px; min-height: 30px; color: @kewl_accent; }
.kewl-popup .day-name { font-size: 0.825rem; font-weight: bold; color: @kewl_accent; }
.kewl-popup .day { font-size: 0.975rem; border-radius: 999px; }
.kewl-popup .day.outside { color: alpha(@kewl_foreground, 0.55); }
.kewl-popup .day.today { background-color: @kewl_accent; color: @kewl_background; font-weight: bold; }
.kewl-popup .title { font-size: 1.2rem; font-weight: bold; }
.kewl-popup .artist { font-size: 0.975rem; color: @kewl_accent; }
.kewl-popup .album { font-size: 0.825rem; color: alpha(@kewl_foreground, 0.6); }
.kewl-popup .time { font-size: 0.75rem; color: alpha(@kewl_foreground, 0.65); }
.kewl-popup button {
    background: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    color: @kewl_foreground;
    font-size: 1.35rem;
    min-width: 40px;
    min-height: 36px;
    border-radius: 999px;
}
.kewl-popup button:hover { background-color: alpha(@kewl_accent, 0.22); }
.kewl-popup button.play { background-color: @kewl_accent; color: @kewl_background; }
.kewl-popup scale trough { background-color: alpha(@kewl_foreground, 0.15); min-height: 4px; border-radius: 999px; border: none; }
.kewl-popup scale highlight { background-color: @kewl_accent; border-radius: 999px; border: none; }
.kewl-popup scale slider { background-color: @kewl_foreground; min-width: 10px; min-height: 10px; border-radius: 999px; border: none; box-shadow: none; }
"#;

fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(name: &str, fallback: &str) -> PathBuf {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(fallback))
}

fn colors_css() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("waybar/colors.css")
}

fn art_cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join("kewlrice/album-art")
}

fn colors_signature() -> Option<i128> {
    fs::metadata(colors_css()).ok().map(|metadata| {
        i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec())
    })
}

fn install_style(previous: Option<&gtk::CssProvider>) -> gtk::CssProvider {
    let provider = gtk::CssProvider::new();
    let colors = fs::read_to_string(colors_css()).unwrap_or_else(|_| FALLBACK_COLORS.to_owned());
    if provider
        .load_from_data(format!("{colors}{STYLE}").as_bytes())
        .is_err()
    {
        let _ = provider.load_from_data(format!("{FALLBACK_COLORS}{STYLE}").as_bytes());
    }
    if let Some(screen) = gdk::Screen::default() {
        if let Some(previous) = previous {
            gtk::StyleContext::remove_provider_for_screen(&screen, previous);
        }
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
    provider
}

fn art_cache_path(url: &str) -> PathBuf {
    art_cache_dir().join(format!("{}.img", sha1_hex(url.as_bytes())))
}

pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(value) = text
                .get(index + 1..index + 3)
                .and_then(|digits| u8::from_str_radix(digits, 16).ok())
        {
            decoded.push(value);
            index += 3;
            continue;
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn local_art(url: &str) -> Option<PathBuf> {
    if url.is_empty() {
        return None;
    }
    if let Some(path) = url.strip_prefix("file://") {
        let path = PathBuf::from(percent_decode(path));
        return path.is_file().then_some(path);
    }
    let cached = art_cache_path(url);
    cached.is_file().then_some(cached)
}

fn prune_art_cache() {
    let Ok(entries) = fs::read_dir(art_cache_dir()) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|extension| extension.to_str()) == Some("img"))
        .map(|path| {
            let modified = fs::metadata(&path)
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (modified, path)
        })
        .collect();
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(ART_CACHE_LIMIT) {
        let _ = fs::remove_file(path);
    }
}

fn download_art(url: &str) -> Option<PathBuf> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let target = art_cache_path(url);
    if target.is_file() {
        return Some(target);
    }
    fs::create_dir_all(art_cache_dir()).ok()?;
    let name = target.file_name()?.to_string_lossy().into_owned();
    let temporary = target.with_file_name(format!(".{name}.{}", std::process::id()));
    let downloaded = Command::new("curl")
        .args(["-fsSL", "--max-time", "8", "-A", "Mozilla/5.0", "-o"])
        .arg(&temporary)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !downloaded || fs::rename(&temporary, &target).is_err() {
        let _ = fs::remove_file(&temporary);
        return None;
    }
    prune_art_cache();
    Some(target)
}

struct IconButton {
    button: gtk::Button,
    image: gtk::Image,
    icon_name: RefCell<String>,
}

impl IconButton {
    fn new(name: &str, text: &str) -> Rc<Self> {
        let button = gtk::Button::new();
        let image = gtk::Image::new();
        button.add(&image);
        button.set_tooltip_text(Some(text));
        if let Some(accessible) = button.accessible() {
            accessible.set_name(text);
        }
        let icon = Rc::new(IconButton {
            button,
            image,
            icon_name: RefCell::new(name.to_owned()),
        });
        let weak = Rc::downgrade(&icon);
        icon.button.connect_style_updated(move |_| {
            if let Some(icon) = weak.upgrade() {
                icon.paint();
            }
        });
        icon
    }

    fn paint(&self) {
        let context = self.button.style_context();
        let color = if context.has_class("play") {
            ON_LIGHT_COLOR.to_owned()
        } else {
            rgba_to_hex(&context.color(gtk::StateFlags::NORMAL))
        };
        if let Some(pixbuf) = icon_pixbuf(&self.icon_name.borrow(), BUTTON_ICON_SIZE, &color) {
            self.image.set_from_pixbuf(Some(&pixbuf));
        }
    }

    fn set_icon(&self, name: &str) {
        if *self.icon_name.borrow() == name {
            return;
        }
        *self.icon_name.borrow_mut() = name.to_owned();
        self.paint();
    }
}

fn format_time(microseconds: i64) -> String {
    let seconds = (microseconds / 1_000_000).max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn base_window(anchor_left: bool) -> (gtk::Window, gtk::Box) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace("kewl-popup");
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_anchor(Edge::Top, true);
    window.set_layer_shell_margin(Edge::Top, BAR_OFFSET);
    if anchor_left {
        window.set_anchor(Edge::Left, true);
        window.set_layer_shell_margin(Edge::Left, 10);
    }
    use_rgba_visual(&window);
    window.set_app_paintable(true);
    window.connect_draw(|_, cr| {
        cr.set_operator(cairo::Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        let _ = cr.paint();
        cr.set_operator(cairo::Operator::Over);
        glib::Propagation::Proceed
    });
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.style_context().add_class("kewl-popup");
    window.add(&container);
    (window, container)
}

pub trait Popup {
    fn window(&self) -> &gtk::Window;
    fn close(&self);
}

struct Shell {
    window: gtk::Window,
    closed: Cell<bool>,
    on_closed: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Shell {
    fn new(anchor_left: bool, on_closed: Box<dyn FnOnce()>) -> (Rc<Self>, gtk::Box) {
        let (window, container) = base_window(anchor_left);
        (
            Rc::new(Shell {
                window,
                closed: Cell::new(false),
                on_closed: RefCell::new(Some(on_closed)),
            }),
            container,
        )
    }

    fn close(&self, cleanup: impl FnOnce()) {
        if self.closed.replace(true) {
            return;
        }
        cleanup();
        unsafe { self.window.destroy() };
        if let Some(callback) = self.on_closed.borrow_mut().take() {
            callback();
        }
    }

    fn show(&self) {
        self.window.show_all();
        self.window.present();
    }
}

fn connect_escape<P: Popup + 'static>(popup: &Rc<P>) {
    let weak = Rc::downgrade(popup);
    popup.window().connect_key_press_event(move |_, event| {
        if event.keyval() == gdk::keys::constants::Escape {
            if let Some(popup) = weak.upgrade() {
                popup.close();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
}

pub struct CalendarPopup {
    shell: Rc<Shell>,
    today: NaiveDate,
    shown: Cell<NaiveDate>,
    month: gtk::Label,
    grid: gtk::Grid,
}

fn styled_label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.style_context().add_class(class);
    label
}

impl CalendarPopup {
    fn create(on_closed: Box<dyn FnOnce()>) -> Rc<Self> {
        let (shell, container) = Shell::new(false, on_closed);
        let today = Local::now().date_naive();
        let weekday = styled_label(&today.format("%A").to_string(), "weekday");
        let date = styled_label(&today.format("%B %d, %Y").to_string(), "date");
        let navigation = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        navigation.set_halign(gtk::Align::Center);
        let previous = IconButton::new("chevron-left", "Previous month");
        let following = IconButton::new("chevron-right", "Next month");
        let month = gtk::Label::new(None);
        month.style_context().add_class("month");
        month.set_size_request(170, -1);
        navigation.pack_start(&previous.button, false, false, 0);
        navigation.pack_start(&month, false, false, 0);
        navigation.pack_start(&following.button, false, false, 0);
        let grid = gtk::Grid::new();
        grid.set_column_spacing(4);
        grid.set_row_spacing(4);
        grid.set_halign(gtk::Align::Center);
        for widget in [
            weekday.upcast_ref::<gtk::Widget>(),
            date.upcast_ref(),
            navigation.upcast_ref(),
            grid.upcast_ref(),
        ] {
            container.pack_start(widget, false, false, 0);
        }
        let popup = Rc::new(CalendarPopup {
            shell,
            today,
            shown: Cell::new(today.with_day(1).unwrap_or(today)),
            month,
            grid,
        });
        for (button, step) in [(&previous, -1), (&following, 1)] {
            button.button.style_context().add_class("month-step");
            let weak = Rc::downgrade(&popup);
            let keep = Rc::clone(button);
            button.button.connect_clicked(move |_| {
                let _ = &keep;
                if let Some(popup) = weak.upgrade() {
                    popup.step(step);
                }
            });
        }
        connect_escape(&popup);
        popup.fill();
        popup.shell.show();
        popup
    }

    fn step(&self, step: i32) {
        let shown = self.shown.get();
        let month = shown.month0() as i32 + step;
        let year = shown.year() + month.div_euclid(12);
        if let Some(date) = NaiveDate::from_ymd_opt(year, month.rem_euclid(12) as u32 + 1, 1) {
            self.shown.set(date);
            self.fill();
        }
    }

    fn cell(text: &str, classes: &[&str]) -> gtk::Label {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(0.5);
        label.set_yalign(0.5);
        label.set_size_request(CALENDAR_CELL, CALENDAR_CELL);
        for class in classes {
            label.style_context().add_class(class);
        }
        label
    }

    fn fill(&self) {
        for child in self.grid.children() {
            self.grid.remove(&child);
        }
        let shown = self.shown.get();
        self.month.set_text(&shown.format("%B %Y").to_string());
        for (column, name) in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
            .iter()
            .enumerate()
        {
            self.grid
                .attach(&Self::cell(name, &["day-name"]), column as i32, 0, 1, 1);
        }
        let first_shown =
            shown - DateDuration::days(i64::from(shown.weekday().num_days_from_sunday()));
        let next_month = shown
            .checked_add_months(chrono::Months::new(1))
            .unwrap_or(shown);
        let last = next_month.pred_opt().unwrap_or(shown);
        let last_shown =
            last + DateDuration::days(i64::from(6 - last.weekday().num_days_from_sunday()));
        let mut day = first_shown;
        let mut index = 0;
        while day <= last_shown {
            let mut classes = vec!["day"];
            if day.month() != shown.month() {
                classes.push("outside");
            }
            if day == self.today {
                classes.push("today");
            }
            self.grid.attach(
                &Self::cell(&day.day().to_string(), &classes),
                index % 7,
                index / 7 + 1,
                1,
                1,
            );
            index += 1;
            day += DateDuration::days(1);
        }
        self.grid.show_all();
    }
}

impl Popup for CalendarPopup {
    fn window(&self) -> &gtk::Window {
        &self.shell.window
    }

    fn close(&self) {
        self.shell.close(|| {});
    }
}

pub struct PlayerPopup {
    shell: Rc<Shell>,
    connection: Option<DBusConnection>,
    player: RefCell<Option<Player>>,
    player_subscription: RefCell<Option<SignalSubscriptionId>>,
    names_subscription: RefCell<Option<SignalSubscriptionId>>,
    length: Cell<i64>,
    art_url: RefCell<Option<String>>,
    art: gtk::DrawingArea,
    art_pixbuf: RefCell<Option<Pixbuf>>,
    title: gtk::Label,
    artist: gtk::Label,
    album: gtk::Label,
    scale: gtk::Scale,
    elapsed: gtk::Label,
    total: gtk::Label,
    play_button: RefCell<Option<Rc<IconButton>>>,
    buttons: RefCell<Vec<Rc<IconButton>>>,
    timer: RefCell<Option<glib::SourceId>>,
}

type ControlAction = (
    &'static str,
    fn(&Player),
    Option<&'static str>,
    &'static str,
);

fn detail_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(30);
    label.style_context().add_class(class);
    label
}

impl PlayerPopup {
    fn create(on_closed: Box<dyn FnOnce()>) -> Rc<Self> {
        let (shell, container) = Shell::new(true, on_closed);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let art = gtk::DrawingArea::new();
        art.set_size_request(ART_SIZE, ART_SIZE);
        let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
        details.set_size_request(260, -1);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        scale.set_draw_value(false);
        let times = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let elapsed = detail_label("time");
        let total = detail_label("time");
        total.set_xalign(1.0);
        times.pack_start(&elapsed, true, true, 0);
        times.pack_end(&total, true, true, 0);
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        controls.set_halign(gtk::Align::Center);
        let popup = Rc::new(PlayerPopup {
            shell,
            connection: mpris::session(),
            player: RefCell::new(None),
            player_subscription: RefCell::new(None),
            names_subscription: RefCell::new(None),
            length: Cell::new(0),
            art_url: RefCell::new(None),
            art,
            art_pixbuf: RefCell::new(None),
            title: detail_label("title"),
            artist: detail_label("artist"),
            album: detail_label("album"),
            scale,
            elapsed,
            total,
            play_button: RefCell::new(None),
            buttons: RefCell::new(Vec::new()),
            timer: RefCell::new(None),
        });
        {
            let weak = Rc::downgrade(&popup);
            popup.art.connect_draw(move |_, cr| {
                if let Some(popup) = weak.upgrade() {
                    popup.draw_art(cr);
                }
                glib::Propagation::Proceed
            });
        }
        {
            let weak = Rc::downgrade(&popup);
            popup.scale.connect_change_value(move |_, _, value| {
                if let Some(popup) = weak.upgrade() {
                    popup.seek(value);
                }
                glib::Propagation::Proceed
            });
        }
        let actions: [ControlAction; 3] = [
            ("backward", Player::previous, None, "Previous track"),
            ("play", Player::play_pause, Some("play"), "Play or pause"),
            ("forward", Player::next, None, "Next track"),
        ];
        for (icon, action, class, text) in actions {
            let button = IconButton::new(icon, text);
            let weak = Rc::downgrade(&popup);
            button.button.connect_clicked(move |_| {
                if let Some(popup) = weak.upgrade()
                    && let Some(player) = popup.player.borrow().as_ref()
                {
                    action(player);
                }
            });
            if let Some(class) = class {
                button.button.style_context().add_class(class);
                *popup.play_button.borrow_mut() = Some(Rc::clone(&button));
            }
            controls.pack_start(&button.button, false, false, 0);
            popup.buttons.borrow_mut().push(button);
        }
        for widget in [&popup.title, &popup.artist, &popup.album] {
            details.pack_start(widget, false, false, 0);
        }
        details.pack_start(
            &gtk::Box::new(gtk::Orientation::Horizontal, 0),
            true,
            true,
            0,
        );
        details.pack_start(&popup.scale, false, false, 0);
        details.pack_start(&times, false, false, 0);
        details.pack_start(&controls, false, false, 4);
        row.pack_start(&popup.art, false, false, 0);
        row.pack_start(&details, true, true, 0);
        container.pack_start(&row, false, false, 0);
        if let Some(connection) = &popup.connection {
            let weak = Rc::downgrade(&popup);
            let subscription = mpris::watch_players(connection, move || {
                if let Some(popup) = weak.upgrade() {
                    popup.attach();
                }
            });
            *popup.names_subscription.borrow_mut() = Some(subscription);
        }
        popup.attach();
        {
            let weak = Rc::downgrade(&popup);
            let timer = glib::timeout_add_local(
                std::time::Duration::from_millis(POSITION_INTERVAL_MS),
                move || match weak.upgrade() {
                    Some(popup) if popup.update_position() => glib::ControlFlow::Continue,
                    _ => glib::ControlFlow::Break,
                },
            );
            *popup.timer.borrow_mut() = Some(timer);
        }
        connect_escape(&popup);
        popup.shell.show();
        popup
    }

    fn detach_player(&self) {
        if let (Some(player), Some(subscription)) = (
            self.player.borrow().as_ref(),
            self.player_subscription.borrow_mut().take(),
        ) {
            player.unwatch(subscription);
        }
        *self.player.borrow_mut() = None;
    }

    fn attach(self: &Rc<Self>) {
        self.detach_player();
        if let Some(connection) = &self.connection
            && let Some(name) = mpris::list_players(connection).first()
        {
            let player = Player::new(connection, name);
            let weak: Weak<Self> = Rc::downgrade(self);
            let subscription = player.watch(move |metadata, status| {
                if let Some(popup) = weak.upgrade() {
                    if metadata {
                        popup.update_metadata();
                    }
                    if status {
                        popup.update_status();
                    }
                }
            });
            *self.player.borrow_mut() = Some(player);
            *self.player_subscription.borrow_mut() = Some(subscription);
        }
        self.update_metadata();
        self.update_status();
    }

    fn metadata_value(&self, key: &str) -> String {
        self.player
            .borrow()
            .as_ref()
            .map(|player| player.metadata_value(key))
            .unwrap_or_default()
    }

    fn update_metadata(self: &Rc<Self>) {
        if self.player.borrow().is_none() {
            self.title.set_text("Nothing playing");
            self.artist.set_text("");
            self.album.set_text("");
            self.set_art(None);
            return;
        }
        let title = self.metadata_value("xesam:title");
        self.title.set_text(if title.is_empty() {
            "Unknown title"
        } else {
            &title
        });
        self.artist.set_text(&self.metadata_value("xesam:artist"));
        self.album.set_text(&self.metadata_value("xesam:album"));
        let length = self.metadata_value("mpris:length");
        let length = if !length.is_empty() && length.bytes().all(|byte| byte.is_ascii_digit()) {
            length.parse().unwrap_or(0)
        } else {
            0
        };
        self.length.set(length);
        self.scale.set_range(0.0, length.max(1) as f64);
        self.total.set_text(&format_time(length));
        let url = self.metadata_value("mpris:artUrl");
        if self.art_url.borrow().as_deref() != Some(url.as_str()) {
            *self.art_url.borrow_mut() = Some(url.clone());
            let path = local_art(&url);
            self.set_art(path.as_deref());
            if path.is_none() && !url.is_empty() {
                self.fetch_art(url);
            }
        }
        self.update_position();
    }

    fn fetch_art(self: &Rc<Self>, url: String) {
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let requested = url.clone();
            let Ok(Some(path)) = gio::spawn_blocking(move || download_art(&requested)).await else {
                return;
            };
            if let Some(popup) = weak.upgrade()
                && popup.art_url.borrow().as_deref() == Some(url.as_str())
                && !popup.shell.closed.get()
            {
                popup.set_art(Some(&path));
            }
        });
    }

    fn set_art(&self, path: Option<&Path>) {
        *self.art_pixbuf.borrow_mut() =
            path.and_then(|path| Pixbuf::from_file_at_scale(path, ART_SIZE, ART_SIZE, false).ok());
        self.art.queue_draw();
    }

    #[allow(clippy::approx_constant)]
    fn draw_art(&self, cr: &cairo::Context) {
        let radius = 14.0;
        let size = f64::from(ART_SIZE);
        cr.new_sub_path();
        cr.arc(size - radius, radius, radius, -1.5708, 0.0);
        cr.arc(size - radius, size - radius, radius, 0.0, 1.5708);
        cr.arc(radius, size - radius, radius, 1.5708, 3.1416);
        cr.arc(radius, radius, radius, 3.1416, 4.7124);
        cr.close_path();
        cr.clip();
        match self.art_pixbuf.borrow().as_ref() {
            Some(pixbuf) => cr.set_source_pixbuf(pixbuf, 0.0, 0.0),
            None => cr.set_source_rgba(1.0, 1.0, 1.0, 0.08),
        }
        let _ = cr.paint();
    }

    fn update_status(&self) {
        let playing = self
            .player
            .borrow()
            .as_ref()
            .is_some_and(Player::is_playing);
        if let Some(button) = self.play_button.borrow().as_ref() {
            button.set_icon(if playing { "pause" } else { "play" });
        }
    }

    fn update_position(&self) -> bool {
        if self.shell.closed.get() {
            return false;
        }
        if let Some(player) = self.player.borrow().as_ref() {
            let position = player.position();
            self.scale.set_value(position as f64);
            self.elapsed.set_text(&format_time(position));
        }
        true
    }

    fn seek(&self, value: f64) {
        if let Some(player) = self.player.borrow().as_ref() {
            player.set_position(value.min(self.length.get() as f64).max(0.0) as i64);
        }
    }
}

impl Popup for PlayerPopup {
    fn window(&self) -> &gtk::Window {
        &self.shell.window
    }

    fn close(&self) {
        self.shell.close(|| {
            if let Some(timer) = self.timer.borrow_mut().take() {
                timer.remove();
            }
            self.detach_player();
            if let (Some(connection), Some(subscription)) = (
                &self.connection,
                self.names_subscription.borrow_mut().take(),
            ) {
                #[allow(deprecated)]
                connection.signal_unsubscribe(subscription);
            }
        });
    }
}

#[derive(Default)]
pub struct PopupHost {
    open: RefCell<HashMap<String, Rc<dyn Popup>>>,
    closed_at: RefCell<HashMap<String, Instant>>,
    provider: RefCell<Option<gtk::CssProvider>>,
    style_signature: RefCell<Option<Option<i128>>>,
}

impl PopupHost {
    pub fn new() -> Rc<Self> {
        Rc::new(PopupHost::default())
    }

    fn closed(&self, name: &str, popup: &Weak<dyn Popup>) {
        let is_current = self.open.borrow().get(name).is_some_and(|open| {
            popup
                .upgrade()
                .is_some_and(|popup| Rc::ptr_eq(open, &popup))
        });
        if is_current {
            self.open.borrow_mut().remove(name);
        }
        self.closed_at
            .borrow_mut()
            .insert(name.to_owned(), Instant::now());
    }

    pub fn is_known(name: &str) -> bool {
        matches!(name, "calendar" | "player")
    }

    pub fn toggle(self: &Rc<Self>, name: &str) {
        if !Self::is_known(name) {
            return;
        }
        let signature = colors_signature();
        let stale =
            self.provider.borrow().is_none() || *self.style_signature.borrow() != Some(signature);
        if stale {
            let provider = install_style(self.provider.borrow().as_ref());
            *self.provider.borrow_mut() = Some(provider);
            *self.style_signature.borrow_mut() = Some(signature);
        }
        let current = self.open.borrow_mut().remove(name);
        if let Some(current) = current {
            current.close();
            return;
        }
        let recently_closed = self
            .closed_at
            .borrow()
            .get(name)
            .is_some_and(|closed| closed.elapsed().as_secs_f64() < REOPEN_GUARD_SECONDS);
        if recently_closed {
            return;
        }
        let slot: Rc<RefCell<Weak<dyn Popup>>> =
            Rc::new(RefCell::new(Weak::<CalendarPopup>::new()));
        let host = Rc::downgrade(self);
        let key = name.to_owned();
        let slot_for_close = Rc::clone(&slot);
        let on_closed: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(host) = host.upgrade() {
                host.closed(&key, &slot_for_close.borrow());
            }
        });
        let popup: Rc<dyn Popup> = if name == "calendar" {
            CalendarPopup::create(on_closed)
        } else {
            PlayerPopup::create(on_closed)
        };
        *slot.borrow_mut() = Rc::downgrade(&popup);
        self.open.borrow_mut().insert(name.to_owned(), popup);
    }

    pub fn window(&self, name: &str) -> Option<gtk::Window> {
        self.open
            .borrow()
            .get(name)
            .map(|popup| popup.window().clone())
    }
}
