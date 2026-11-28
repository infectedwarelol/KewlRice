use atk::prelude::*;
use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kewl_gtk::{hypr_dir, icon_pixbuf, reduce_motion, runtime_dir, use_rgba_visual};
use kewl_hypr::command_stdout;
use kewl_hypr::sha1::sha1_hex;
use kewl_ui::popups::percent_decode;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::time::{Duration, SystemTime};
use theme_switch::{Paths, active_palette};

const FALLBACK_COLORS: [(&str, &str); 7] = [
    ("background", "#2c0809"),
    ("foreground", "#f3e6e4"),
    ("surface", "#460f11"),
    ("primary", "#800020"),
    ("secondary", "#893f45"),
    ("accent", "#c06a73"),
    ("urgent", "#ffc857"),
];
const PANEL_WIDTH: i32 = 380;
const ART_SIZE: i32 = 72;
const ART_CACHE_LIMIT: usize = 100;
const REFRESH_INTERVAL: Duration = Duration::from_millis(1000);
const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
const BUTTON_ICON_SIZE: i32 = 16;
const TILE_ICON_SIZE: i32 = 20;
const ART_ICON_SIZE: i32 = 32;
const ON_LIGHT_COLOR: &str = "#18181b";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

type Palette = HashMap<&'static str, String>;

fn load_palette() -> Palette {
    let fallback = || {
        FALLBACK_COLORS
            .iter()
            .map(|(key, value)| (*key, (*value).to_owned()))
            .collect()
    };
    match active_palette(&Paths::from_environment()) {
        Ok(palette) => FALLBACK_COLORS
            .iter()
            .map(|(key, value)| {
                (
                    *key,
                    palette
                        .get(*key)
                        .cloned()
                        .unwrap_or_else(|| (*value).to_owned()),
                )
            })
            .collect(),
        Err(_) => fallback(),
    }
}

fn rgba(color: &str, alpha: f64) -> String {
    let color = color.trim_start_matches('#');
    let channel = |start: usize| {
        color
            .get(start..start + 2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .unwrap_or(0)
    };
    format!(
        "rgba({}, {}, {}, {alpha})",
        channel(0),
        channel(2),
        channel(4)
    )
}

fn stylesheet(palette: &Palette) -> String {
    let color = |key: &str| palette.get(key).map_or("#000000", String::as_str);
    let (background, foreground, surface, accent) = (
        color("background"),
        color("foreground"),
        color("surface"),
        color("accent"),
    );
    format!(
        r#"
    window {{ background-color: transparent; }}
    .panel {{
        background-color: {panel};
        border: 1px solid {panel_border};
        border-radius: 20px;
        padding: 16px;
    }}
    .panel label {{ color: {foreground}; font-family: "Noto Sans"; }}
    .title {{ font-size: 1.2rem; font-weight: bold; }}
    .muted {{ color: {muted}; font-size: 0.825rem; }}
    .section {{
        background-color: {section};
        border-radius: 14px;
        padding: 10px 12px;
    }}
    .icon-button, .tile, .media-button, .footer-button {{
        background-image: none;
        background-color: {button};
        border: 1px solid {button_border};
        border-radius: 12px;
        color: {foreground};
        box-shadow: none;
        text-shadow: none;
        -gtk-icon-shadow: none;
    }}
    .icon-button {{ min-width: 36px; min-height: 36px; padding: 0; }}
    .icon-button:hover, .tile:hover, .media-button:hover, .footer-button:hover {{
        background-color: {hover};
    }}
    .active, .active:hover {{
        background-color: {active};
        color: {background};
    }}
    .active label {{ color: {background}; }}
    .tile {{ padding: 10px 12px; min-height: 52px; }}
    .tile-icon {{ min-width: 24px; }}
    .tile-name {{ font-size: 0.9rem; font-weight: bold; }}
    .tile-state {{ font-size: 0.75rem; }}
    .media-button {{ min-width: 38px; min-height: 34px; padding: 0; }}
    .footer-button {{ padding: 8px 12px; }}
    scale trough {{
        background-color: {trough};
        border-radius: 6px;
        min-height: 8px;
        border: none;
    }}
    scale trough highlight, scale highlight {{
        background-color: {accent};
        background-image: none;
        border-radius: 6px;
        border: none;
    }}
    scale slider {{
        background-color: {foreground};
        border-radius: 10px;
        min-width: 20px;
        min-height: 20px;
        border: none;
        box-shadow: none;
    }}
    .song {{ font-size: 0.975rem; font-weight: bold; }}
    .art {{ border-radius: 10px; }}
    "#,
        panel = rgba(background, 0.94),
        panel_border = rgba(accent, 0.35),
        muted = rgba(foreground, 0.6),
        section = rgba(surface, 0.85),
        button = rgba(surface, 0.9),
        button_border = rgba(foreground, 0.08),
        hover = rgba(accent, 0.25),
        active = rgba(accent, 0.85),
        trough = rgba(foreground, 0.12),
    )
}

fn run(arguments: &[&str]) -> String {
    let Some((program, rest)) = arguments.split_first() else {
        return String::new();
    };
    command_stdout(Command::new(program).args(rest), COMMAND_TIMEOUT)
}

fn read_volume(target: &str) -> Option<(i64, bool)> {
    let output = run(&["wpctl", "get-volume", target]);
    let after = &output[output.find("Volume:")? + "Volume:".len()..];
    let number: String = after
        .trim_start()
        .chars()
        .take_while(|character| character.is_ascii_digit() || *character == '.')
        .collect();
    let volume: f64 = number.parse().ok()?;
    Some((
        (volume * 100.0).round_ties_even() as i64,
        output.contains("MUTED"),
    ))
}

fn title_case(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut previous_is_letter = false;
    for character in text.chars() {
        if previous_is_letter {
            output.extend(character.to_lowercase());
        } else {
            output.extend(character.to_uppercase());
        }
        previous_is_letter = character.is_alphabetic();
    }
    output
}

fn network_status() -> (String, String) {
    for line in run(&["nmcli", "-t", "-f", "TYPE,STATE,CONNECTION", "device"]).lines() {
        let (kind, rest) = line.split_once(':').unwrap_or((line, ""));
        let (state, connection) = rest.split_once(':').unwrap_or((rest, ""));
        if state == "connected" && (kind == "ethernet" || kind == "wifi") {
            let icon = if kind == "ethernet" {
                "globe-alt"
            } else {
                "wifi"
            };
            let name = if connection.is_empty() {
                title_case(kind)
            } else {
                connection.to_owned()
            };
            return (icon.to_owned(), name);
        }
    }
    ("signal-slash".to_owned(), "Offline".to_owned())
}

fn dnd_enabled() -> bool {
    run(&["makoctl", "mode"])
        .split_whitespace()
        .any(|mode| mode == "do-not-disturb")
}

struct PlayerState {
    status: String,
    title: String,
    artist: String,
    art: String,
}

fn player_state() -> Option<PlayerState> {
    let status = run(&["playerctl", "status"]);
    if status != "Playing" && status != "Paused" {
        return None;
    }
    let metadata = run(&[
        "playerctl",
        "metadata",
        "--format",
        "{{title}}\t{{artist}}\t{{mpris:artUrl}}",
    ]);
    let mut fields = metadata.split('\t').map(str::to_owned);
    Some(PlayerState {
        status,
        title: fields.next().unwrap_or_default(),
        artist: fields.next().unwrap_or_default(),
        art: fields.next().unwrap_or_default(),
    })
}

struct Snapshot {
    volumes: [Option<(i64, bool)>; 2],
    network: (String, String),
    dnd: bool,
    player: Option<PlayerState>,
}

fn collect_state() -> Snapshot {
    Snapshot {
        volumes: [read_volume(SINK), read_volume(SOURCE)],
        network: network_status(),
        dnd: dnd_enabled(),
        player: player_state(),
    }
}

fn art_cache() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| kewl_gtk::home().join(".cache"))
        .join("kewlrice/album-art")
}

fn prune_art_cache(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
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

fn cached_art(url: &str) -> Option<PathBuf> {
    if url.is_empty() {
        return None;
    }
    if let Some(path) = url.strip_prefix("file://") {
        let path = PathBuf::from(percent_decode(path));
        return path.is_file().then_some(path);
    }
    let directory = art_cache();
    let digest = sha1_hex(url.as_bytes());
    let target = directory.join(format!("{digest}.img"));
    if target.is_file() {
        if let Ok(file) = fs::File::options().write(true).open(&target) {
            let _ = file.set_modified(SystemTime::now());
        }
        return Some(target);
    }
    if !url.starts_with("https://") {
        return None;
    }
    fs::create_dir_all(&directory).ok()?;
    let temporary = directory.join(format!("{digest}.{}.tmp", std::process::id()));
    let downloaded = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "5",
            "--max-filesize",
            "5000000",
            "-o",
        ])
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
    prune_art_cache(&directory);
    Some(target)
}

fn label_control(widget: &impl IsA<gtk::Widget>, text: &str) {
    widget.set_tooltip_text(Some(text));
    if let Some(accessible) = widget.accessible() {
        accessible.set_name(text);
    }
}

struct IconSlot {
    image: gtk::Image,
    state: RefCell<Option<(String, i32, bool)>>,
}

impl IconSlot {
    fn new() -> Rc<Self> {
        Rc::new(IconSlot {
            image: gtk::Image::new(),
            state: RefCell::new(None),
        })
    }
}

struct Tile {
    button: gtk::Button,
    icon: Rc<IconSlot>,
    icon_name: RefCell<String>,
    value: gtk::Label,
}

struct ControlCenter {
    palette: Palette,
    window: gtk::Window,
    revealer: gtk::Revealer,
    updating: Cell<bool>,
    refreshing: Cell<bool>,
    refresh_pending: Cell<bool>,
    closing: Cell<bool>,
    art_url: RefCell<Option<String>>,
    sliders: RefCell<Vec<(gtk::Button, Rc<IconSlot>, gtk::Scale)>>,
    network_tile: RefCell<Option<Tile>>,
    dnd_tile: RefCell<Option<Tile>>,
    media_tile: RefCell<Option<Tile>>,
    media_box: gtk::Box,
    art: Rc<IconSlot>,
    song: gtk::Label,
    artist: gtk::Label,
    play_icon: RefCell<Option<Rc<IconSlot>>>,
}

impl ControlCenter {
    fn paint_icon(&self, slot: &IconSlot, name: &str, size: i32, active: bool) {
        let state = (name.to_owned(), size, active);
        if slot.state.borrow().as_ref() == Some(&state) {
            return;
        }
        let color = if active {
            ON_LIGHT_COLOR
        } else {
            self.palette
                .get("foreground")
                .map_or("#ffffff", String::as_str)
        };
        if let Some(pixbuf) = icon_pixbuf(name, size, color) {
            slot.image.set_from_pixbuf(Some(&pixbuf));
            *slot.state.borrow_mut() = Some(state);
        }
    }

    fn icon_image(&self, name: &str, size: i32) -> Rc<IconSlot> {
        let slot = IconSlot::new();
        self.paint_icon(&slot, name, size, false);
        slot
    }

    fn set_active(&self, widget: &gtk::Button, active: bool) {
        let context = widget.style_context();
        if active {
            context.add_class("active");
        } else {
            context.remove_class("active");
        }
    }

    fn set_tile_active(&self, tile: &Tile, active: bool) {
        self.set_active(&tile.button, active);
        self.paint_icon(&tile.icon, &tile.icon_name.borrow(), TILE_ICON_SIZE, active);
    }

    fn tile(&self, icon_name: &str, name: &str) -> Tile {
        let button = gtk::Button::new();
        button.style_context().add_class("tile");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let icon = self.icon_image(icon_name, TILE_ICON_SIZE);
        icon.image.style_context().add_class("tile-icon");
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let title = gtk::Label::new(Some(name));
        title.set_xalign(0.0);
        title.style_context().add_class("tile-name");
        let value = gtk::Label::new(Some(""));
        value.set_xalign(0.0);
        value.set_ellipsize(pango::EllipsizeMode::End);
        value.style_context().add_class("tile-state");
        texts.pack_start(&title, false, false, 0);
        texts.pack_start(&value, false, false, 0);
        content.pack_start(&icon.image, false, false, 0);
        content.pack_start(&texts, true, true, 0);
        button.add(&content);
        Tile {
            button,
            icon,
            icon_name: RefCell::new(icon_name.to_owned()),
            value,
        }
    }

    fn refresh(self: &Rc<Self>) {
        if self.refreshing.get() {
            self.refresh_pending.set(true);
            return;
        }
        self.refreshing.set(true);
        let center = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let snapshot = gio::spawn_blocking(collect_state).await.ok();
            center.apply_state(snapshot);
        });
    }

    fn refresh_after(self: &Rc<Self>, delay: Duration) {
        let center = Rc::clone(self);
        glib::timeout_add_local_once(delay, move || center.refresh());
    }

    fn apply_state(self: &Rc<Self>, snapshot: Option<Snapshot>) {
        self.refreshing.set(false);
        let Some(snapshot) = snapshot else {
            return;
        };
        self.updating.set(true);
        let icon_names = [
            ("speaker-wave", "speaker-x-mark"),
            ("microphone", "microphone-slash"),
        ];
        for (index, (button, icon, scale)) in self.sliders.borrow().iter().enumerate() {
            let Some((volume, muted)) = snapshot.volumes[index] else {
                if let Some(parent) = button.parent() {
                    parent.hide();
                }
                continue;
            };
            if !scale.has_grab() {
                scale.set_value(volume.min(100) as f64);
            }
            self.set_active(button, muted);
            let (normal, silenced) = icon_names[index];
            self.paint_icon(
                icon,
                if muted { silenced } else { normal },
                BUTTON_ICON_SIZE,
                muted,
            );
        }
        self.updating.set(false);
        if let Some(tile) = self.network_tile.borrow().as_ref() {
            let (icon_name, name) = &snapshot.network;
            *tile.icon_name.borrow_mut() = icon_name.clone();
            let active = tile.button.style_context().has_class("active");
            self.paint_icon(&tile.icon, icon_name, TILE_ICON_SIZE, active);
            tile.value.set_label(name);
        }
        if let Some(tile) = self.dnd_tile.borrow().as_ref() {
            tile.value
                .set_label(if snapshot.dnd { "On" } else { "Off" });
            self.set_tile_active(tile, snapshot.dnd);
        }
        match &snapshot.player {
            Some(state) => {
                self.media_box.show();
                self.song.set_label(if state.title.is_empty() {
                    "Unknown title"
                } else {
                    &state.title
                });
                self.artist.set_label(&state.artist);
                if let Some(play) = self.play_icon.borrow().as_ref() {
                    let name = if state.status == "Playing" {
                        "pause"
                    } else {
                        "play"
                    };
                    self.paint_icon(play, name, BUTTON_ICON_SIZE, false);
                }
                if let Some(tile) = self.media_tile.borrow().as_ref() {
                    tile.value.set_label(&state.status);
                    self.set_tile_active(tile, state.status == "Playing");
                }
                if self.art_url.borrow().as_deref() != Some(state.art.as_str()) {
                    *self.art_url.borrow_mut() = Some(state.art.clone());
                    self.load_art(state.art.clone());
                }
            }
            None => {
                self.media_box.hide();
                if let Some(tile) = self.media_tile.borrow().as_ref() {
                    tile.value.set_label("Nothing playing");
                    self.set_tile_active(tile, false);
                }
            }
        }
        if self.refresh_pending.replace(false) {
            self.refresh();
        }
    }

    fn load_art(self: &Rc<Self>, url: String) {
        let center = Rc::clone(self);
        glib::MainContext::default().spawn_local(async move {
            let requested = url.clone();
            let path = gio::spawn_blocking(move || cached_art(&requested))
                .await
                .ok()
                .flatten();
            center.show_art(&url, path.as_deref());
        });
    }

    fn show_art(&self, url: &str, path: Option<&Path>) {
        if self.art_url.borrow().as_deref() != Some(url) {
            return;
        }
        let pixbuf = path.and_then(|path| {
            gdk_pixbuf::Pixbuf::from_file_at_scale(path, ART_SIZE, ART_SIZE, true).ok()
        });
        match pixbuf {
            Some(pixbuf) => self.art.image.set_from_pixbuf(Some(&pixbuf)),
            None => {
                *self.art.state.borrow_mut() = None;
                self.paint_icon(&self.art, "musical-note", ART_ICON_SIZE, false);
            }
        }
    }

    fn close(&self) {
        if self.closing.replace(true) {
            return;
        }
        if !self.revealer.reveals_child() {
            gtk::main_quit();
            return;
        }
        self.revealer.set_reveal_child(false);
        let delay = if reduce_motion() { 0 } else { 190 };
        glib::timeout_add_local_once(Duration::from_millis(delay), gtk::main_quit);
    }
}

fn detached(command: &mut Command) {
    let _ = command.process_group(0).spawn();
}

fn build() -> Rc<ControlCenter> {
    let palette = load_palette();
    let provider = gtk::CssProvider::new();
    let _ = provider.load_from_data(stylesheet(&palette).as_bytes());
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace("kewl-control");
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::Exclusive);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
    use_rgba_visual(&window);
    window.set_app_paintable(true);
    let backdrop = gtk::EventBox::new();
    backdrop.set_visible_window(false);
    window.add(&backdrop);
    let revealer = gtk::Revealer::new();
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    revealer.set_transition_duration(180);
    revealer.set_halign(gtk::Align::End);
    revealer.set_valign(gtk::Align::Start);
    revealer.set_margin_top(44);
    revealer.set_margin_end(12);
    backdrop.add(&revealer);
    let panel_events = gtk::EventBox::new();
    panel_events.connect_button_press_event(|_, _| glib::Propagation::Stop);
    revealer.add(&panel_events);
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    panel.style_context().add_class("panel");
    panel.set_size_request(PANEL_WIDTH, -1);
    panel_events.add(&panel);
    let media_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let song = gtk::Label::new(None);
    let artist = gtk::Label::new(None);
    let center = Rc::new(ControlCenter {
        palette,
        window,
        revealer,
        updating: Cell::new(false),
        refreshing: Cell::new(false),
        refresh_pending: Cell::new(false),
        closing: Cell::new(false),
        art_url: RefCell::new(None),
        sliders: RefCell::new(Vec::new()),
        network_tile: RefCell::new(None),
        dnd_tile: RefCell::new(None),
        media_tile: RefCell::new(None),
        media_box,
        art: IconSlot::new(),
        song,
        artist,
        play_icon: RefCell::new(None),
    });
    {
        let closing = Rc::clone(&center);
        backdrop.connect_button_press_event(move |_, _| {
            closing.close();
            glib::Propagation::Proceed
        });
    }
    {
        let closing = Rc::clone(&center);
        center.window.connect_key_press_event(move |_, event| {
            if event.keyval() == gdk::keys::constants::Escape {
                closing.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    let title = gtk::Label::new(Some("Control center"));
    title.set_xalign(0.0);
    title.style_context().add_class("title");
    panel.pack_start(&title, false, false, 0);
    for (target, icon_name, text, accessible) in [
        (
            SINK,
            "speaker-wave",
            "Mute or unmute output",
            "Output volume",
        ),
        (
            SOURCE,
            "microphone",
            "Mute or unmute microphone",
            "Microphone volume",
        ),
    ] {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.style_context().add_class("section");
        let button = gtk::Button::new();
        let icon = center.icon_image(icon_name, BUTTON_ICON_SIZE);
        button.add(&icon.image);
        label_control(&button, text);
        button.style_context().add_class("icon-button");
        {
            let refreshing = Rc::clone(&center);
            button.connect_clicked(move |_| {
                run(&["wpctl", "set-mute", target, "toggle"]);
                refreshing.refresh();
            });
        }
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        if let Some(object) = scale.accessible() {
            object.set_name(accessible);
        }
        {
            let setting = Rc::clone(&center);
            scale.connect_value_changed(move |scale| {
                if !setting.updating.get() {
                    run(&[
                        "wpctl",
                        "set-volume",
                        target,
                        &format!("{}%", scale.value() as i64),
                    ]);
                }
            });
        }
        row.pack_start(&button, false, false, 0);
        row.pack_start(&scale, true, true, 0);
        panel.pack_start(&row, false, false, 0);
        center.sliders.borrow_mut().push((button, icon, scale));
    }
    let tiles = gtk::Grid::new();
    tiles.set_column_spacing(10);
    tiles.set_row_spacing(10);
    tiles.set_column_homogeneous(true);
    panel.pack_start(&tiles, false, false, 0);
    let network_tile = center.tile("globe-alt", "Network");
    let dnd_tile = center.tile("bell-slash", "Do not disturb");
    let media_tile = center.tile("musical-note", "Media");
    {
        let refreshing = Rc::clone(&center);
        dnd_tile.button.connect_clicked(move |_| {
            run(&["makoctl", "mode", "-t", "do-not-disturb"]);
            refreshing.refresh();
        });
    }
    {
        let refreshing = Rc::clone(&center);
        media_tile.button.connect_clicked(move |_| {
            run(&["playerctl", "play-pause"]);
            refreshing.refresh();
        });
    }
    tiles.attach(&network_tile.button, 0, 0, 1, 1);
    tiles.attach(&dnd_tile.button, 1, 0, 1, 1);
    tiles.attach(&media_tile.button, 0, 1, 2, 1);
    *center.network_tile.borrow_mut() = Some(network_tile);
    *center.dnd_tile.borrow_mut() = Some(dnd_tile);
    *center.media_tile.borrow_mut() = Some(media_tile);
    center.media_box.style_context().add_class("section");
    center.art.image.set_size_request(ART_SIZE, ART_SIZE);
    center
        .media_box
        .pack_start(&center.art.image, false, false, 0);
    let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for (label, class) in [(&center.song, "song"), (&center.artist, "muted")] {
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.style_context().add_class(class);
    }
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for (icon_name, action, text) in [
        ("backward", "previous", "Previous track"),
        ("play", "play-pause", "Play or pause"),
        ("forward", "next", "Next track"),
    ] {
        let button = gtk::Button::new();
        let icon = center.icon_image(icon_name, BUTTON_ICON_SIZE);
        button.add(&icon.image);
        label_control(&button, text);
        button.style_context().add_class("media-button");
        {
            let refreshing = Rc::clone(&center);
            button.connect_clicked(move |_| {
                run(&["playerctl", action]);
                refreshing.refresh_after(Duration::from_millis(250));
            });
        }
        controls.pack_start(&button, false, false, 0);
        if action == "play-pause" {
            *center.play_icon.borrow_mut() = Some(icon);
        }
    }
    details.pack_start(&center.song, false, false, 0);
    details.pack_start(&center.artist, false, false, 0);
    details.pack_end(&controls, false, false, 0);
    center.media_box.pack_start(&details, true, true, 0);
    panel.pack_start(&center.media_box, false, false, 0);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    footer.set_homogeneous(true);
    for (icon_name, label, is_lock) in [("lock-closed", "Lock", true), ("power", "Power", false)] {
        let button = gtk::Button::new();
        button.style_context().add_class("footer-button");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.set_halign(gtk::Align::Center);
        let icon = center.icon_image(icon_name, BUTTON_ICON_SIZE);
        content.pack_start(&icon.image, false, false, 0);
        let text = gtk::Label::new(Some(label));
        text.set_widget_name("footer-label");
        content.pack_start(&text, false, false, 0);
        button.add(&content);
        let closing = Rc::clone(&center);
        button.connect_clicked(move |_| {
            closing.close();
            let target = if is_lock {
                hypr_dir().join("lock/lock.sh")
            } else {
                hypr_dir().join("power-menu/power-menu")
            };
            detached(&mut Command::new(target));
        });
        footer.pack_start(&button, true, true, 0);
    }
    panel.pack_start(&footer, false, false, 0);
    center
}

fn pid_file() -> PathBuf {
    runtime_dir().join("kewl-control-center.pid")
}

fn is_control_center(pid: i32) -> bool {
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|command_line| {
        command_line
            .windows(b"control-center".len())
            .any(|window| window == b"control-center")
    })
}

fn close_running_panel() -> bool {
    let Some(pid) = fs::read_to_string(pid_file())
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
    else {
        return false;
    };
    if pid == std::process::id() as i32 || !is_control_center(pid) {
        let _ = fs::remove_file(pid_file());
        return false;
    }
    let delivered = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !delivered && !Path::new(&format!("/proc/{pid}")).exists() {
        let _ = fs::remove_file(pid_file());
    }
    delivered
}

fn main() -> ExitCode {
    if close_running_panel() {
        return ExitCode::SUCCESS;
    }
    let own_pid = std::process::id().to_string();
    let _ = fs::write(pid_file(), &own_pid);
    if gtk::init().is_err() {
        eprintln!("control-center: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    let center = build();
    center.window.show_all();
    center.apply_state(Some(collect_state()));
    {
        let revealing = Rc::clone(&center);
        glib::idle_add_local_once(move || revealing.revealer.set_reveal_child(true));
    }
    {
        let refreshing = Rc::clone(&center);
        glib::timeout_add_local(REFRESH_INTERVAL, move || {
            refreshing.refresh();
            glib::ControlFlow::Continue
        });
    }
    {
        let closing = Rc::clone(&center);
        glib::unix_signal_add_local(15, move || {
            closing.close();
            glib::ControlFlow::Break
        });
    }
    gtk::main();
    if fs::read_to_string(pid_file()).is_ok_and(|text| text.trim() == own_pid) {
        let _ = fs::remove_file(pid_file());
    }
    ExitCode::SUCCESS
}
