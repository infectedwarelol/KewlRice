mod config;
mod ui;
mod worker;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use ui::{App, Loaded};

fn pid_file() -> PathBuf {
    kewl_gtk::runtime_dir().join("kewl-rice-settings.pid")
}

fn is_rice_settings(pid: i32) -> bool {
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|command_line| {
        [&b"rice_settings.py"[..], b"rice-settings"].iter().any(|marker| {
            command_line
                .windows(marker.len())
                .any(|window| window == *marker)
        })
    })
}

fn close_running_panel() -> bool {
    let Some(pid) = fs::read_to_string(pid_file())
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
    else {
        return false;
    };
    if pid == std::process::id() as i32 || !is_rice_settings(pid) {
        let _ = fs::remove_file(pid_file());
        return false;
    }
    let delivered = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !delivered && !PathBuf::from(format!("/proc/{pid}")).exists() {
        let _ = fs::remove_file(pid_file());
    }
    delivered
}

fn requested_page(arguments: &[String]) -> &str {
    match arguments {
        [flag, page] if flag == "--page" => page,
        _ => "home",
    }
}

type Reader = fn() -> config::Result<config::Page>;

fn load_everything() -> Loaded {
    let settings = config::read_settings();
    let mut errors = Vec::new();
    let lock = match config::read_lock() {
        Ok((lock, _)) => lock,
        Err(error) => {
            errors.push(error);
            config::lock_defaults()
        }
    };
    let (themes, current_theme) = config::read_themes();
    let mut pages = HashMap::new();
    let readers: [(&'static str, Reader); 4] = [
        ("hyprland", config::read_hyprland),
        ("waybar", config::read_waybar),
        ("rofi", config::read_rofi),
        ("mako", config::read_mako),
    ];
    for (key, reader) in readers {
        match reader() {
            Ok(page) => {
                pages.insert(key, page);
            }
            Err(error) => errors.push(error),
        }
    }
    let idle = match config::read_idle() {
        Ok(idle) => idle,
        Err(error) => {
            errors.push(error);
            config::idle_defaults()
        }
    };
    Loaded {
        settings,
        lock,
        idle,
        pages,
        distro: config::read_distro(),
        themes,
        current_theme,
        fonts: config::installed_font_families(),
        monitor: config::focused_monitor_geometry(),
        hypridle_installed: config::which("hypridle"),
        errors,
    }
}

fn main() -> ExitCode {
    if close_running_panel() {
        return ExitCode::SUCCESS;
    }
    let own_pid = std::process::id().to_string();
    let _ = fs::write(pid_file(), &own_pid);
    let arguments: Vec<String> = env::args().skip(1).collect();
    let status = if gtk::init().is_err() {
        eprintln!("rice-settings: failed to initialize GTK");
        ExitCode::FAILURE
    } else {
        let state = load_everything();
        App::new(state, requested_page(&arguments)).run();
        ExitCode::SUCCESS
    };
    if fs::read_to_string(pid_file()).is_ok_and(|text| text.trim() == own_pid) {
        let _ = fs::remove_file(pid_file());
    }
    status
}
