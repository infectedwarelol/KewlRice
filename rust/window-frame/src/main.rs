mod styles;

use cairo::{Context, LineCap, LineJoin, Operator};
use gtk::prelude::*;
use gtk_layer_shell::{Edge as LayerEdge, KeyboardMode, Layer, LayerShell};
use kewl_gtk::{Rgb, hex_to_rgb, runtime_dir, use_rgba_visual};
use kewl_hypr::{hyprland_socket, request_json};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::env;
use std::f64::consts::PI;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use styles::Edge;

const FULLSCREEN_MODE: i64 = 2;
const FALLBACK_COLORS: [(&str, &str); 6] = [
    ("background", "#261f30"),
    ("foreground", "#fbeef3"),
    ("primary", "#e27aa0"),
    ("secondary", "#559cbe"),
    ("accent", "#f5a9c4"),
    ("urgent", "#ffcc66"),
];
const TERMINAL_CLASSES: [&str; 8] = [
    "kitty",
    "foot",
    "footclient",
    "alacritty",
    "org.wezfurlong.wezterm",
    "com.mitchellh.ghostty",
    "konsole",
    "org.kde.konsole",
];
const REFRESH_EVENTS: [&str; 18] = [
    "openwindow",
    "closewindow",
    "movewindow",
    "movewindowv2",
    "workspace",
    "workspacev2",
    "focusedmon",
    "focusedmonv2",
    "activewindowv2",
    "changefloatingmode",
    "fullscreen",
    "activespecial",
    "activespecialv2",
    "moveworkspace",
    "moveworkspacev2",
    "pin",
    "togglegroup",
    "minimized",
];
const RESTART_EVENTS: [&str; 4] = [
    "monitoradded",
    "monitoraddedv2",
    "monitorremoved",
    "monitorremovedv2",
];
const EVENT_DELAY: Duration = Duration::from_millis(30);
const SETTLE_DELAY: Duration = Duration::from_millis(320);
const POLL_INTERVAL: Duration = Duration::from_millis(400);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(2000);
const INSET: f64 = 5.0;
const CORNER: f64 = 28.0;
const CENTER_GAP: f64 = 34.0;
const SIDE_EMBLEM_HEIGHT: f64 = 320.0;

#[derive(Clone)]
struct Colors {
    style: String,
    accent: Rgb,
    primary: Rgb,
}

fn colors_file() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| kewl_gtk::home().join(".config"))
        .join("hypr/window-frame/colors.json")
}

fn load_colors() -> Colors {
    let loaded: Value = fs::read(colors_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null);
    let color = |key: &str| {
        let fallback = FALLBACK_COLORS
            .iter()
            .find(|(name, _)| *name == key)
            .map_or("#ffffff", |(_, value)| *value);
        let chosen = loaded.get(key).and_then(Value::as_str).unwrap_or(fallback);
        hex_to_rgb(chosen)
            .or_else(|| hex_to_rgb(fallback))
            .unwrap_or([1.0; 3])
    };
    Colors {
        style: loaded
            .get("style")
            .and_then(Value::as_str)
            .unwrap_or("ornate")
            .to_owned(),
        accent: color("accent"),
        primary: color("primary"),
    }
}

fn modified(path: &PathBuf) -> Option<i128> {
    fs::metadata(path).ok().map(|metadata| {
        i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec())
    })
}

fn executable() -> PathBuf {
    env::current_exe().unwrap_or_else(|_| PathBuf::from("window-frame"))
}

fn workspace_key(workspace: Option<&Value>) -> Option<String> {
    let workspace = workspace?;
    let key = match workspace.get("id") {
        Some(id) => id,
        None => workspace.get("name")?,
    };
    match key {
        Value::Number(number) if number.as_f64() == Some(0.0) => None,
        Value::String(text) if text.is_empty() => None,
        Value::Bool(false) | Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn is_special(workspace: Option<&Value>) -> bool {
    let Some(workspace) = workspace else {
        return false;
    };
    workspace.get("type").and_then(Value::as_str) == Some("special")
        || workspace
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.starts_with("special:"))
        || workspace
            .get("id")
            .and_then(Value::as_i64)
            .is_some_and(|id| id < 0)
}

fn visible_workspaces(monitor: &Value) -> HashSet<String> {
    [
        monitor.get("activeWorkspace"),
        monitor.get("specialWorkspace"),
    ]
    .into_iter()
    .filter_map(workspace_key)
    .collect()
}

fn is_fullscreen(window: &Value) -> bool {
    match window.get("fullscreen") {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0) >= FULLSCREEN_MODE,
        _ => false,
    }
}

fn is_floating(window: &Value) -> bool {
    window
        .get("floating")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn stacking_order(windows: Vec<&Value>) -> Vec<&Value> {
    let tiled = windows
        .iter()
        .filter(|window| !is_floating(window) && !is_fullscreen(window));
    let mut floating: Vec<&&Value> = windows
        .iter()
        .filter(|window| is_floating(window) && !is_fullscreen(window))
        .collect();
    floating.sort_by_key(|window| {
        -window
            .get("focusHistoryID")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    });
    let fullscreen = windows.iter().filter(|window| is_fullscreen(window));
    tiled.chain(floating).chain(fullscreen).copied().collect()
}

fn class_of(window: &Value) -> String {
    window
        .get("class")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn is_terminal(class: &str) -> bool {
    TERMINAL_CLASSES.contains(&class.to_lowercase().as_str())
}

#[derive(Clone, PartialEq)]
struct FrameWindow {
    address: String,
    at: (f64, f64),
    size: (f64, f64),
    class: String,
    workspace: Option<String>,
}

fn pair(value: Option<&Value>) -> (f64, f64) {
    let items = value.and_then(Value::as_array);
    let get = |index: usize| {
        items
            .and_then(|items| items.get(index))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    (get(0), get(1))
}

type FrameState = (f64, f64, Vec<FrameWindow>, Option<String>);

struct FrameOverlay {
    gdk_monitor: gdk::Monitor,
    colors: RefCell<Colors>,
    origin: Cell<Option<(f64, f64)>>,
    windows: RefCell<Vec<FrameWindow>>,
    active_address: RefCell<Option<String>>,
    state: RefCell<Option<FrameState>>,
    fullscreen: Cell<bool>,
    window: gtk::Window,
}

impl FrameOverlay {
    fn create(gdk_monitor: gdk::Monitor, colors: Colors) -> Rc<Self> {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.init_layer_shell();
        window.set_layer(Layer::Top);
        window.set_namespace("kewl-window-frame");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_monitor(&gdk_monitor);
        for edge in [
            LayerEdge::Top,
            LayerEdge::Bottom,
            LayerEdge::Left,
            LayerEdge::Right,
        ] {
            window.set_anchor(edge, true);
        }
        use_rgba_visual(&window);
        window.set_app_paintable(true);
        let overlay = Rc::new(FrameOverlay {
            gdk_monitor,
            colors: RefCell::new(colors),
            origin: Cell::new(None),
            windows: RefCell::new(Vec::new()),
            active_address: RefCell::new(None),
            state: RefCell::new(None),
            fullscreen: Cell::new(false),
            window,
        });
        {
            let drawing = Rc::clone(&overlay);
            overlay.window.connect_draw(move |_, cr| {
                drawing.draw(cr);
                glib::Propagation::Proceed
            });
        }
        overlay.window.connect_realize(|window| {
            window.input_shape_combine_region(Some(&cairo::Region::create()));
        });
        overlay.window.show_all();
        overlay
    }

    fn matches(&self, monitor: &Value) -> bool {
        let geometry = self.gdk_monitor.geometry();
        let number = |key: &str| monitor.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        let scale = monitor
            .get("scale")
            .and_then(Value::as_f64)
            .filter(|scale| *scale != 0.0)
            .unwrap_or(1.0);
        f64::from(geometry.x()) == number("x")
            && f64::from(geometry.y()) == number("y")
            && (f64::from(geometry.width()) - number("width") / scale).abs() < 2.0
            && (f64::from(geometry.height()) - number("height") / scale).abs() < 2.0
    }

    fn update(&self, monitor: &Value, windows: &[Value], active_address: Option<String>) {
        let visible = visible_workspaces(monitor);
        let mut mine: Vec<&Value> = windows
            .iter()
            .filter(|window| {
                window
                    .get("mapped")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            })
            .filter(|window| {
                !window
                    .get("hidden")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
            .filter(|window| {
                workspace_key(window.get("workspace")).is_some_and(|key| visible.contains(&key))
            })
            .collect();
        mine.sort_by_key(|window| is_special(window.get("workspace")));
        let mut workspaces: Vec<Option<String>> = Vec::new();
        for window in &mine {
            let key = workspace_key(window.get("workspace"));
            if !workspaces.contains(&key) {
                workspaces.push(key);
            }
        }
        let mut ordered: Vec<&Value> = Vec::with_capacity(mine.len());
        for workspace in &workspaces {
            let group: Vec<&Value> = mine
                .iter()
                .filter(|window| &workspace_key(window.get("workspace")) == workspace)
                .copied()
                .collect();
            ordered.extend(stacking_order(group));
        }
        let snapshot: Vec<FrameWindow> = ordered
            .iter()
            .map(|window| FrameWindow {
                address: window
                    .get("address")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                at: pair(window.get("at")),
                size: pair(window.get("size")),
                class: class_of(window),
                workspace: workspace_key(window.get("workspace")),
            })
            .collect();
        let fullscreen = ordered
            .iter()
            .any(|window| is_fullscreen(window) && is_terminal(&class_of(window)));
        if fullscreen != self.fullscreen.get() {
            self.fullscreen.set(fullscreen);
            self.window.set_layer(if fullscreen {
                Layer::Overlay
            } else {
                Layer::Top
            });
        }
        let origin = (
            monitor.get("x").and_then(Value::as_f64).unwrap_or(0.0),
            monitor.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        );
        let state = (origin.0, origin.1, snapshot.clone(), active_address.clone());
        if self.state.borrow().as_ref() == Some(&state) {
            return;
        }
        *self.state.borrow_mut() = Some(state);
        self.origin.set(Some(origin));
        *self.windows.borrow_mut() = snapshot;
        *self.active_address.borrow_mut() = active_address;
        self.window.queue_draw();
    }

    fn forget(&self, address: &str) {
        let before = self.windows.borrow().len();
        self.windows
            .borrow_mut()
            .retain(|window| window.address != address);
        if self.windows.borrow().len() == before {
            return;
        }
        *self.state.borrow_mut() = None;
        self.window.queue_draw();
    }

    fn draw(&self, cr: &Context) {
        cr.set_operator(Operator::Clear);
        let _ = cr.paint();
        let Some((origin_x, origin_y)) = self.origin.get() else {
            return;
        };
        let active = self.active_address.borrow().clone();
        for window in self.windows.borrow().iter() {
            let (x, y) = (window.at.0 - origin_x, window.at.1 - origin_y);
            let (width, height) = window.size;
            cr.set_operator(Operator::Clear);
            cr.rectangle(x, y, width, height);
            let _ = cr.fill();
            if !is_terminal(&window.class) || width < 6.0 * CORNER || height < 5.0 * CORNER {
                continue;
            }
            cr.set_operator(Operator::Over);
            self.draw_frame(
                cr,
                x,
                y,
                width,
                height,
                Some(&window.address) == active.as_ref(),
            );
        }
    }

    fn draw_frame(&self, cr: &Context, x: f64, y: f64, width: f64, height: f64, focused: bool) {
        let colors = self.colors.borrow();
        let (accent, primary) = (colors.accent, colors.primary);
        let (corner, edge, center) = styles::style(&colors.style);
        let alpha = if focused { 1.0 } else { 0.55 };
        let (left, top) = (x + INSET, y + INSET);
        let (right, bottom) = (x + width - INSET, y + height - INSET);
        let span = CORNER * 1.9;
        let (middle_x, middle_y) = ((left + right) / 2.0, (top + bottom) / 2.0);
        let sides = height >= SIDE_EMBLEM_HEIGHT;
        let _ = cr.save();
        cr.set_line_cap(LineCap::Round);
        cr.set_line_join(LineJoin::Round);
        let mut edges = vec![
            ((left + span, top), (middle_x - CENTER_GAP, top)),
            ((middle_x + CENTER_GAP, top), (right - span, top)),
            ((left + span, bottom), (middle_x - CENTER_GAP, bottom)),
            ((middle_x + CENTER_GAP, bottom), (right - span, bottom)),
        ];
        if sides {
            edges.extend([
                ((left, top + span), (left, middle_y - CENTER_GAP)),
                ((left, middle_y + CENTER_GAP), (left, bottom - span)),
                ((right, top + span), (right, middle_y - CENTER_GAP)),
                ((right, middle_y + CENTER_GAP), (right, bottom - span)),
            ]);
        } else {
            edges.extend([
                ((left, top + span), (left, bottom - span)),
                ((right, top + span), (right, bottom - span)),
            ]);
        }
        let inset = 4.5;
        cr.set_line_width(1.0);
        cr.set_source_rgba(
            primary[0],
            primary[1],
            primary[2],
            if edge == Edge::Offset { 0.85 } else { 0.5 } * alpha,
        );
        cr.rectangle(
            left + inset,
            top + inset,
            right - left - 2.0 * inset,
            bottom - top - 2.0 * inset,
        );
        let _ = cr.stroke();
        match edge {
            Edge::Dashed => cr.set_dash(&[10.0, 6.0], 0.0),
            Edge::Dotted => cr.set_dash(&[0.1, 7.0], 0.0),
            _ => {}
        }
        cr.set_line_width(match edge {
            Edge::Dotted => 2.4,
            Edge::Glow => 1.6,
            _ => 1.2,
        });
        cr.set_source_rgba(accent[0], accent[1], accent[2], 0.85 * alpha);
        for (start, end) in &edges {
            cr.move_to(start.0, start.1);
            cr.line_to(end.0, end.1);
        }
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        for (start, end) in &edges {
            for point in [start, end] {
                cr.arc(point.0, point.1, 1.8, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        cr.set_line_width(1.6);
        cr.set_source_rgba(accent[0], accent[1], accent[2], alpha);
        for (corner_x, corner_y, scale_x, scale_y) in [
            (left, top, 1.0, 1.0),
            (right, top, -1.0, 1.0),
            (left, bottom, 1.0, -1.0),
            (right, bottom, -1.0, -1.0),
        ] {
            let _ = cr.save();
            cr.translate(corner_x, corner_y);
            cr.scale(scale_x, scale_y);
            corner(cr, CORNER);
            let _ = cr.restore();
        }
        let mut emblems = vec![(middle_x, top, 0.0), (middle_x, bottom, PI)];
        if sides {
            emblems.extend([(left, middle_y, -PI / 2.0), (right, middle_y, PI / 2.0)]);
        }
        for (emblem_x, emblem_y, angle) in emblems {
            let _ = cr.save();
            cr.translate(emblem_x, emblem_y);
            cr.rotate(angle);
            center(cr, CORNER);
            let _ = cr.restore();
        }
        let _ = cr.restore();
    }
}

struct Schedule {
    refresh_due: Option<Instant>,
    settle_due: Option<Instant>,
    last_fetch: Option<Instant>,
    fast: bool,
    wake: bool,
}

struct Shared {
    schedule: Mutex<Schedule>,
    signal: Condvar,
}

impl Shared {
    fn request_refresh(&self, settle: bool) {
        let now = Instant::now();
        if let Ok(mut schedule) = self.schedule.lock() {
            let due = now + EVENT_DELAY;
            schedule.refresh_due =
                Some(schedule.refresh_due.map_or(due, |current| current.min(due)));
            if settle {
                schedule.settle_due = Some(now + SETTLE_DELAY);
            }
            schedule.wake = true;
        }
        self.signal.notify_all();
    }
}

struct Snapshot {
    monitors: Vec<Value>,
    windows: Vec<Value>,
    active: Option<String>,
    colors_modified: Option<i128>,
    colors: Option<Colors>,
    source_modified: Option<i128>,
}

fn log_error(message: &str) {
    if let Ok(mut log) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(runtime_dir().join("kewl-window-frame.log"))
    {
        let _ = writeln!(
            log,
            "{} {message}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
    }
}

fn as_array(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

fn fetch(shared: &Shared, known_colors: Option<i128>) -> std::io::Result<Snapshot> {
    let monitors = as_array(request_json("monitors")?);
    let windows = as_array(request_json("clients")?);
    let active = request_json("activewindow")?;
    let visible: HashSet<String> = monitors.iter().flat_map(visible_workspaces).collect();
    let fast = windows.iter().any(|window| {
        workspace_key(window.get("workspace")).is_some_and(|key| visible.contains(&key))
            && is_terminal(&class_of(window))
    });
    if let Ok(mut schedule) = shared.schedule.lock() {
        schedule.fast = fast;
    }
    let colors_modified = modified(&colors_file());
    Ok(Snapshot {
        monitors,
        windows,
        active: active
            .get("address")
            .and_then(Value::as_str)
            .map(str::to_owned),
        colors: (colors_modified != known_colors).then(load_colors),
        colors_modified,
        source_modified: modified(&executable()),
    })
}

fn worker(shared: Arc<Shared>, known_colors: Arc<Mutex<Option<i128>>>) {
    loop {
        {
            let Ok(mut schedule) = shared.schedule.lock() else {
                return;
            };
            schedule.wake = false;
            let interval = if schedule.fast {
                POLL_INTERVAL
            } else {
                IDLE_POLL_INTERVAL
            };
            let poll_due = schedule
                .last_fetch
                .map_or_else(Instant::now, |last| last + interval);
            let next = [schedule.refresh_due, schedule.settle_due, Some(poll_due)]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or_else(Instant::now);
            let now = Instant::now();
            if next > now {
                let delay = next - now;
                let _ = shared
                    .signal
                    .wait_timeout_while(schedule, delay, |schedule| !schedule.wake);
                continue;
            }
            if schedule.refresh_due.is_some_and(|due| due <= now) {
                schedule.refresh_due = None;
            }
            if schedule.settle_due.is_some_and(|due| due <= now) {
                schedule.settle_due = None;
            }
            schedule.last_fetch = Some(now);
        }
        let known = known_colors.lock().ok().and_then(|known| *known);
        match fetch(&shared, known) {
            Ok(snapshot) => {
                glib::idle_add_once(move || {
                    FRAMES.with(|frames| {
                        if let Some(frames) = frames.borrow().as_ref() {
                            frames.apply(snapshot);
                        }
                    })
                });
            }
            Err(error) => log_error(&error.to_string()),
        }
    }
}

thread_local! {
    static FRAMES: RefCell<Option<Rc<WindowFrames>>> = const { RefCell::new(None) };
}

struct WindowFrames {
    overlays: Vec<Rc<FrameOverlay>>,
    colors_modified: Arc<Mutex<Option<i128>>>,
    source_modified: Option<i128>,
    shared: Arc<Shared>,
    buffer: RefCell<Vec<u8>>,
}

fn restart() {
    let error = Command::new(executable()).exec();
    log_error(&error.to_string());
    std::process::exit(1);
}

impl WindowFrames {
    fn apply(&self, snapshot: Snapshot) {
        if snapshot.source_modified != self.source_modified {
            restart();
        }
        if let Some(colors) = snapshot.colors {
            if let Ok(mut known) = self.colors_modified.lock() {
                *known = snapshot.colors_modified;
            }
            for overlay in &self.overlays {
                *overlay.colors.borrow_mut() = colors.clone();
                *overlay.state.borrow_mut() = None;
            }
        }
        for overlay in &self.overlays {
            if let Some(monitor) = snapshot
                .monitors
                .iter()
                .find(|monitor| overlay.matches(monitor))
            {
                overlay.update(monitor, &snapshot.windows, snapshot.active.clone());
            }
        }
    }

    fn forget_window(&self, address: &str) {
        let mut address = address.trim().to_lowercase();
        if address.is_empty() {
            return;
        }
        if !address.starts_with("0x") {
            address = format!("0x{address}");
        }
        for overlay in &self.overlays {
            overlay.forget(&address);
        }
    }

    fn on_events(&self, stream: &mut UnixStream) -> bool {
        let mut chunk = [0u8; 65536];
        let received = match stream.read(&mut chunk) {
            Ok(0) => return false,
            Ok(received) => received,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return true,
            Err(_) => return false,
        };
        let mut buffer = self.buffer.borrow_mut();
        buffer.extend_from_slice(&chunk[..received]);
        let Some(last_newline) = buffer.iter().rposition(|&byte| byte == b'\n') else {
            return true;
        };
        let complete: Vec<u8> = buffer.drain(..=last_newline).collect();
        drop(buffer);
        let text = String::from_utf8_lossy(&complete);
        let mut names = HashSet::new();
        for line in text.split('\n').filter(|line| !line.is_empty()) {
            let (name, data) = line.split_once(">>").unwrap_or((line, ""));
            if name == "closewindow" {
                self.forget_window(data);
            }
            names.insert(name.to_owned());
        }
        if RESTART_EVENTS.iter().any(|event| names.contains(*event)) {
            restart();
        }
        if REFRESH_EVENTS.iter().any(|event| names.contains(*event)) {
            self.shared.request_refresh(true);
        }
        true
    }
}

fn main() -> ExitCode {
    let Ok(lock) = File::create(runtime_dir().join("kewl-window-frame.lock")) else {
        return ExitCode::FAILURE;
    };
    if lock.try_lock().is_err() {
        return ExitCode::SUCCESS;
    }
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none_or(|value| value.is_empty()) {
        return ExitCode::FAILURE;
    }
    if gtk::init().is_err() {
        return ExitCode::FAILURE;
    }
    let Some(display) = gdk::Display::default() else {
        return ExitCode::FAILURE;
    };
    let colors = load_colors();
    let overlays: Vec<Rc<FrameOverlay>> = (0..display.n_monitors())
        .filter_map(|index| display.monitor(index))
        .map(|monitor| FrameOverlay::create(monitor, colors.clone()))
        .collect();
    let Ok(socket_path) = hyprland_socket().map(|path| path.with_file_name(".socket2.sock")) else {
        return ExitCode::FAILURE;
    };
    let Ok(mut events) = UnixStream::connect(socket_path) else {
        return ExitCode::FAILURE;
    };
    if events.set_nonblocking(true).is_err() {
        return ExitCode::FAILURE;
    }
    let shared = Arc::new(Shared {
        schedule: Mutex::new(Schedule {
            refresh_due: Some(Instant::now()),
            settle_due: None,
            last_fetch: None,
            fast: false,
            wake: false,
        }),
        signal: Condvar::new(),
    });
    let known_colors = Arc::new(Mutex::new(modified(&colors_file())));
    let frames = Rc::new(WindowFrames {
        overlays,
        colors_modified: Arc::clone(&known_colors),
        source_modified: modified(&executable()),
        shared: Arc::clone(&shared),
        buffer: RefCell::new(Vec::new()),
    });
    FRAMES.with(|slot| *slot.borrow_mut() = Some(Rc::clone(&frames)));
    {
        let frames = Rc::clone(&frames);
        let descriptor = std::os::fd::AsRawFd::as_raw_fd(&events);
        glib::source::unix_fd_add_local(
            descriptor,
            glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
            move |_, condition| {
                if condition.intersects(glib::IOCondition::HUP | glib::IOCondition::ERR)
                    || !frames.on_events(&mut events)
                {
                    gtk::main_quit();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            },
        );
    }
    {
        let shared = Arc::clone(&shared);
        glib::unix_signal_add_local(10, move || {
            shared.request_refresh(false);
            glib::ControlFlow::Continue
        });
    }
    {
        let shared = Arc::clone(&shared);
        thread::spawn(move || worker(shared, known_colors));
    }
    gtk::main();
    drop(lock);
    ExitCode::SUCCESS
}
