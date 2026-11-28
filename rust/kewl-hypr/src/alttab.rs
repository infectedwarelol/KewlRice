use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

pub const STALE_PRESS_SECONDS: f64 = 2.0;

pub fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn lock_file() -> PathBuf {
    runtime_dir().join("alttab.lock")
}

fn presses_file() -> PathBuf {
    runtime_dir().join("alttab-presses")
}

pub fn python_float(value: f64) -> String {
    let text = value.to_string();
    if text.contains(['.', 'e', 'E', 'n', 'i']) {
        text
    } else {
        format!("{text}.0")
    }
}

pub fn record_press(pressed_at: f64) -> io::Result<()> {
    let mut presses = OpenOptions::new()
        .create(true)
        .append(true)
        .open(presses_file())?;
    writeln!(presses, "{}", python_float(pressed_at))
}

pub fn clear_presses() {
    let _ = File::create(presses_file());
}

pub fn presses_since(since: f64) -> Vec<f64> {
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

pub fn alt_released_after(moment: f64) -> bool {
    fs::metadata(runtime_dir().join("alttab-released"))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|modified| modified.as_secs_f64() > moment)
}

pub fn tabs_pressed(since: f64) -> usize {
    presses_since(since).len().max(1)
}

pub fn alt_released(since: f64) -> bool {
    let latest = presses_since(since).into_iter().fold(since, f64::max);
    alt_released_after(latest)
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
