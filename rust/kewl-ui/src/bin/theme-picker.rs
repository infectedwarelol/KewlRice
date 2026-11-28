use kewl_ui::theme_picker::pick_theme;
use kewl_ui::{notify_theme_failure, theme_entries};
use std::process::{Command, ExitCode, Stdio};
use theme_switch::{Paths, current_theme};

fn main() -> ExitCode {
    let paths = Paths::from_environment();
    let entries = match theme_entries(&paths) {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("theme-switch: {error}");
            notify_theme_failure(&error.0);
            return ExitCode::FAILURE;
        }
    };
    if gtk::init().is_err() {
        eprintln!("theme-switch: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    let Some(name) = pick_theme(entries, current_theme(&paths)) else {
        return ExitCode::SUCCESS;
    };
    let switcher = paths.config.join("hypr/theme-switch/theme-switch");
    let output = Command::new(switcher)
        .arg(&name)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        notify_theme_failure("theme-switch could not be started");
        return ExitCode::FAILURE;
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    eprint!("{stderr}");
    print!("{}", String::from_utf8_lossy(&output.stdout));
    if output.status.success() {
        return ExitCode::SUCCESS;
    }
    let failures: Vec<&str> = stderr
        .lines()
        .map(|line| line.strip_prefix("theme-switch: ").unwrap_or(line))
        .filter(|line| !line.starts_with("low contrast:"))
        .collect();
    notify_theme_failure(&failures.join("\n"));
    ExitCode::FAILURE
}
