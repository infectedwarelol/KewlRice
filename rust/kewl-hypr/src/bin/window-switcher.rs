use kewl_hypr::{list_windows, switch_to_window};
use serde_json::Value;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STALE_PRESS_SECONDS: f64 = 2.0;
const DAEMON_TIMEOUT: Duration = Duration::from_millis(300);

fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn presses_file() -> PathBuf {
    runtime_dir().join("alttab-presses")
}

fn python_float(value: f64) -> String {
    let text = value.to_string();
    if text.contains(['.', 'e', 'E', 'n', 'i']) {
        text
    } else {
        format!("{text}.0")
    }
}

fn record_press(pressed_at: f64) -> io::Result<()> {
    let mut presses = OpenOptions::new()
        .create(true)
        .append(true)
        .open(presses_file())?;
    writeln!(presses, "{}", python_float(pressed_at))
}

fn clear_presses() {
    let _ = File::create(presses_file());
}

fn presses_since(since: f64) -> Vec<f64> {
    let Ok(text) = fs::read_to_string(presses_file()) else {
        return Vec::new();
    };
    let parsed: Result<Vec<f64>, _> = text.split_whitespace().map(str::parse).collect();
    parsed
        .unwrap_or_default()
        .into_iter()
        .filter(|&moment| moment > since)
        .collect()
}

fn alt_released_after(moment: f64) -> bool {
    fs::metadata(runtime_dir().join("alttab-released"))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|modified| modified.as_secs_f64() > moment)
}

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
                .map(|directory| directory.join("ui_daemon.py"))
        })
        .unwrap_or_else(|| PathBuf::from("ui_daemon.py"));
    Command::new("python3")
        .arg(daemon)
        .args(["alttab", pressed_at])
        .exec()
}

fn run_switcher(pressed_at: f64, pressed_text: &str) -> io::Result<()> {
    let since = pressed_at - STALE_PRESS_SECONDS;
    let windows = list_windows()?;
    if windows.len() < 2 {
        return Ok(());
    }
    let presses = presses_since(since);
    let latest = presses.iter().copied().fold(since, f64::max);
    if alt_released_after(latest) {
        let tabs = presses.len().max(1);
        return switch_to_window(&windows[tabs % windows.len()]);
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
    let lock = File::create(runtime_dir().join("alttab.lock"))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_print_like_python_repr() {
        assert_eq!(
            python_float("1795899728.123456789".parse().unwrap_or_default()),
            "1795899728.1234567"
        );
        assert_eq!(python_float(5.0), "5.0");
    }
}
