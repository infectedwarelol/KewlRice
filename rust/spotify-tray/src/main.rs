use appindicator3::prelude::*;
use appindicator3::{Indicator, IndicatorCategory, IndicatorStatus};
use gtk::prelude::*;
use kewl_hypr::{command_stdout, dispatch, request_json};
use serde_json::Value;
use std::env;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::rc::Rc;
use std::time::Duration;

const HIDDEN_WORKSPACE: &str = "special:hidden";
const SPOTIFY_CLASS: &str = "spotify";
const ICON_NAME: &str = "spotify-launcher";
const POLL_INTERVAL_SECONDS: u32 = 2;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn origin_file() -> PathBuf {
    runtime_dir().join("kewl-spotify-workspace")
}

fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn spotify_windows() -> Vec<Value> {
    match request_json("clients") {
        Ok(Value::Array(clients)) => clients
            .into_iter()
            .filter(|client| text(client, "/class").to_lowercase() == SPOTIFY_CLASS)
            .collect(),
        _ => Vec::new(),
    }
}

fn is_hidden(window: &Value) -> bool {
    text(window, "/workspace/name") == HIDDEN_WORKSPACE
}

fn origin_workspace() -> String {
    let name = fs::read_to_string(origin_file())
        .map(|name| name.trim().to_owned())
        .unwrap_or_default();
    if !name.is_empty() && !name.starts_with("special:") {
        return name;
    }
    let active = request_json("activeworkspace").unwrap_or(Value::Null);
    let active_name = text(&active, "/name");
    if active_name.is_empty() {
        "1".to_owned()
    } else {
        active_name.to_owned()
    }
}

fn move_window(window: &Value, workspace: &str) {
    let _ = dispatch(&format!(
        "hl.dsp.window.move({{ workspace = \"{workspace}\", window = \"address:{}\", follow = false }})",
        text(window, "/address")
    ));
}

fn focus_window(window: &Value) {
    let _ = dispatch(&format!(
        "hl.dsp.focus({{ window = \"address:{}\" }})",
        text(window, "/address")
    ));
}

fn hide_spotify() {
    let windows: Vec<Value> = spotify_windows()
        .into_iter()
        .filter(|window| !is_hidden(window))
        .collect();
    let Some(first) = windows.first() else {
        return;
    };
    if let Some(name) = first.pointer("/workspace/name").and_then(Value::as_str) {
        let _ = fs::write(origin_file(), name);
    }
    for window in &windows {
        move_window(window, HIDDEN_WORKSPACE);
    }
}

fn unhide_spotify() {
    let windows: Vec<Value> = spotify_windows().into_iter().filter(is_hidden).collect();
    let Some(first) = windows.first() else {
        return;
    };
    let target = origin_workspace();
    for window in &windows {
        move_window(window, &target);
    }
    focus_window(first);
    let _ = fs::remove_file(origin_file());
}

fn show_spotify() {
    let windows = spotify_windows();
    let Some(first) = windows.first() else {
        return;
    };
    if windows.iter().any(is_hidden) {
        unhide_spotify();
        return;
    }
    focus_window(first);
}

fn close_spotify() {
    for window in spotify_windows() {
        let _ = dispatch(&format!(
            "hl.dsp.window.close({{ window = \"address:{}\" }})",
            text(&window, "/address")
        ));
    }
}

struct SpotifyTray {
    indicator: Indicator,
    hide_item: gtk::MenuItem,
    unhide_item: gtk::MenuItem,
}

impl SpotifyTray {
    fn refresh(&self) {
        let windows = spotify_windows();
        let hidden = !windows.is_empty() && windows.iter().any(is_hidden);
        let playing = !windows.is_empty()
            && command_stdout(
                Command::new("playerctl").args(["-p", "spotify", "status"]),
                COMMAND_TIMEOUT,
            ) == "Playing";
        self.hide_item.set_visible(!windows.is_empty() && !hidden);
        self.unhide_item.set_visible(hidden);
        self.indicator.set_status(if hidden || playing {
            IndicatorStatus::Active
        } else {
            IndicatorStatus::Passive
        });
    }
}

fn add_item(menu: &gtk::Menu, label: &str) -> gtk::MenuItem {
    let item = gtk::MenuItem::with_label(label);
    menu.append(&item);
    item
}

fn connect(item: &gtk::MenuItem, tray: &Rc<SpotifyTray>, action: fn()) {
    let tray = Rc::clone(tray);
    item.connect_activate(move |_| {
        action();
        tray.refresh();
    });
}

fn main() -> ExitCode {
    let lock = match File::create(runtime_dir().join("kewl-spotify-tray.lock")) {
        Ok(lock) => lock,
        Err(_) => return ExitCode::SUCCESS,
    };
    if lock.try_lock().is_err() {
        return ExitCode::SUCCESS;
    }
    if gtk::init().is_err() {
        eprintln!("spotify-tray: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    let indicator = Indicator::new(
        "kewl-spotify",
        ICON_NAME,
        IndicatorCategory::ApplicationStatus,
    );
    indicator.set_title(Some("Spotify"));
    indicator.set_status(IndicatorStatus::Passive);
    let menu = gtk::Menu::new();
    let show_item = add_item(&menu, "Show Spotify");
    let hide_item = add_item(&menu, "Hide fully");
    let unhide_item = add_item(&menu, "Unhide");
    menu.append(&gtk::SeparatorMenuItem::new());
    let close_item = add_item(&menu, "Close");
    menu.show_all();
    indicator.set_menu(Some(&menu));
    indicator.set_secondary_activate_target(Some(&show_item));
    let tray = Rc::new(SpotifyTray {
        indicator,
        hide_item,
        unhide_item,
    });
    connect(&show_item, &tray, show_spotify);
    connect(&tray.hide_item, &tray, hide_spotify);
    connect(&tray.unhide_item, &tray, unhide_spotify);
    connect(&close_item, &tray, close_spotify);
    tray.refresh();
    {
        let tray = Rc::clone(&tray);
        glib::timeout_add_seconds_local(POLL_INTERVAL_SECONDS, move || {
            tray.refresh();
            glib::ControlFlow::Continue
        });
    }
    for signal in [15, 2] {
        glib::unix_signal_add_local(signal, || {
            gtk::main_quit();
            glib::ControlFlow::Break
        });
    }
    gtk::main();
    ExitCode::SUCCESS
}
