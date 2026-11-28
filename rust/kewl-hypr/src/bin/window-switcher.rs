use kewl_hypr::alttab::{
    STALE_PRESS_SECONDS, alt_released, clear_presses, lock_file, python_float, record_press,
    runtime_dir, tabs_pressed,
};
use kewl_hypr::{list_windows, switch_to_window};
use serde_json::Value;
use std::env;
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAEMON_TIMEOUT: Duration = Duration::from_millis(300);

fn send_to_daemon(message: &str) -> bool {
    let attempt = || -> io::Result<()> {
        let mut connection = UnixStream::connect(runtime_dir().join("kewl-ui.sock"))?;
        connection.set_write_timeout(Some(DAEMON_TIMEOUT))?;
        connection.write_all(message.as_bytes())
    };
    attempt().is_ok()
}

fn text_field(window: &Value, key: &str) -> String {
    match window.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn print_window_order() -> io::Result<()> {
    let mut output = io::stdout().lock();
    for window in list_windows()? {
        let workspace = window
            .pointer("/workspace/name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        writeln!(
            output,
            "{} {} | {} | {}",
            text_field(&window, "focusHistoryID"),
            text_field(&window, "class"),
            text_field(&window, "title"),
            workspace
        )?;
    }
    Ok(())
}

fn launch_planet_view(pressed_at: &str) -> io::Error {
    let daemon = env::current_exe()
        .ok()
        .and_then(|executable| {
            executable
                .parent()
                .map(|directory| directory.join("ui-daemon"))
        })
        .unwrap_or_else(|| PathBuf::from("ui-daemon"));
    Command::new(daemon).args(["alttab", pressed_at]).exec()
}

fn run_switcher(pressed_at: f64, pressed_text: &str) -> io::Result<()> {
    let since = pressed_at - STALE_PRESS_SECONDS;
    let windows = list_windows()?;
    if windows.len() < 2 {
        return Ok(());
    }
    if alt_released(since) {
        return switch_to_window(&windows[tabs_pressed(since) % windows.len()]);
    }
    Err(launch_planet_view(pressed_text))
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

fn run(arguments: &[String]) -> io::Result<()> {
    if arguments.iter().any(|argument| argument == "--list") {
        return print_window_order();
    }
    let pressed_at = match arguments.first() {
        Some(value) => value.trim().parse::<f64>().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid timestamp {value:?}"),
            )
        })?,
        None => now(),
    };
    let pressed_text = python_float(pressed_at);
    record_press(pressed_at)?;
    if send_to_daemon(&format!("alttab {pressed_text}")) {
        return Ok(());
    }
    let lock = File::create(lock_file())?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let result = run_switcher(pressed_at, &pressed_text);
    clear_presses();
    result
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("window-switcher: {error}");
            ExitCode::FAILURE
        }
    }
}
