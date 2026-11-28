pub mod mpris;
pub mod planet_view;
pub mod popups;
pub mod theme_picker;

use theme_picker::Entry;
use theme_switch::{Paths, ThemeError, available_themes, find_wallpaper, load_palette};

pub fn theme_entries(paths: &Paths) -> Result<Vec<Entry>, ThemeError> {
    let mut entries = Vec::new();
    for name in available_themes(paths) {
        match load_palette(paths, &name) {
            Ok((theme_dir, palette)) => {
                let wallpaper = find_wallpaper(paths, &theme_dir, &palette);
                entries.push(Entry::new(name, palette, wallpaper));
            }
            Err(error) => eprintln!("theme-switch: {error}"),
        }
    }
    if entries.is_empty() {
        return Err(ThemeError(format!(
            "no themes found in {}",
            paths.themes.display()
        )));
    }
    Ok(entries)
}

pub fn notify_theme_failure(message: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(["-a", "Theme switch", "Theme switch failed", message])
        .status();
}
