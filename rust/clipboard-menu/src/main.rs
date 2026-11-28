use gdk_pixbuf::prelude::*;
use gdk_pixbuf::{InterpType, PixbufLoader};
use kewl_hypr::desktop_icons::python_splitlines;
use kewl_hypr::request_json;
use serde_json::Value;
use std::collections::HashSet;
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output, Stdio};
use std::thread;
use std::time::Duration;

const MAX_ENTRIES: usize = 50;
const PREVIEW_LENGTH: usize = 90;
const THUMBNAIL_SIZE: f64 = 256.0;
const PASTE_DELAY: Duration = Duration::from_millis(150);
const TERMINAL_CLASSES: [&str; 6] = [
    "kitty",
    "org.kde.konsole",
    "alacritty",
    "foot",
    "com.mitchellh.ghostty",
    "wezterm",
];
const EXIT_SELECTED: i32 = 0;
const EXIT_DELETE: i32 = 10;
const EXIT_CLEAR: i32 = 11;

struct Entry {
    line: String,
    id: String,
    preview: String,
}

fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn thumbnail_dir() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("kewl-clipboard")
}

fn run_with_input(command: &mut Command, input: &[u8]) -> io::Result<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no stdin"))?;
    let input = input.to_vec();
    let writer = thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let output = child.wait_with_output()?;
    let _ = writer.join();
    Ok(output)
}

fn cliphist(arguments: &[&str], data: &[u8]) -> io::Result<Output> {
    let mut command = Command::new("cliphist");
    if let Some(database) = env::var_os("KEWL_CLIPBOARD_DB").filter(|value| !value.is_empty()) {
        command.arg("-db-path").arg(database);
    }
    command.args(arguments);
    run_with_input(&mut command, data)
}

fn load_entries() -> io::Result<Vec<Entry>> {
    let output = cliphist(&["list"], b"")?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(python_splitlines(&text)
        .into_iter()
        .take(MAX_ENTRIES)
        .filter_map(|line| {
            let (id, preview) = line.split_once('\t').unwrap_or((line, ""));
            (!id.is_empty()).then(|| Entry {
                line: line.to_owned(),
                id: id.to_owned(),
                preview: preview.to_owned(),
            })
        })
        .collect())
}

fn scaled_thumbnail(image: &[u8]) -> Vec<u8> {
    let attempt = || -> Option<Vec<u8>> {
        let loader = PixbufLoader::new();
        loader.write(image).ok()?;
        loader.close().ok()?;
        let mut pixbuf = loader.pixbuf()?;
        let (width, height) = (f64::from(pixbuf.width()), f64::from(pixbuf.height()));
        let scale = (THUMBNAIL_SIZE / width.max(height)).min(1.0);
        if scale < 1.0 {
            let scaled_width = ((width * scale).round_ties_even() as i32).max(1);
            let scaled_height = ((height * scale).round_ties_even() as i32).max(1);
            pixbuf = pixbuf.scale_simple(scaled_width, scaled_height, InterpType::Bilinear)?;
        }
        pixbuf.save_to_bufferv("png", &[]).ok()
    };
    attempt().unwrap_or_else(|| image.to_vec())
}

fn thumbnail_for(entry: &Entry) -> io::Result<Option<PathBuf>> {
    let directory = thumbnail_dir();
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("{}.thumb.png", entry.id));
    if !path.exists() {
        let image = cliphist(&["decode"], entry.line.as_bytes())?.stdout;
        if image.is_empty() {
            return Ok(None);
        }
        let temporary = PathBuf::from(format!("{}.{}", path.display(), std::process::id()));
        fs::write(&temporary, scaled_thumbnail(&image))?;
        fs::rename(&temporary, &path)?;
    }
    Ok(Some(path))
}

fn remove_stale_thumbnails(entries: &[Entry]) {
    let directory = thumbnail_dir();
    let Ok(listing) = fs::read_dir(&directory) else {
        return;
    };
    let kept: HashSet<String> = entries
        .iter()
        .map(|entry| format!("{}.thumb.png", entry.id))
        .collect();
    for item in listing.filter_map(Result::ok) {
        if !kept.contains(&*item.file_name().to_string_lossy()) {
            let _ = fs::remove_file(item.path());
        }
    }
}

fn is_python_whitespace(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

fn image_dimensions(preview: &str) -> Option<(&str, &str)> {
    let inner = preview
        .trim_matches(is_python_whitespace)
        .strip_prefix("[[ binary data ")?
        .strip_suffix(" ]]")?;
    let (head, dimensions) = inner.rsplit_once(' ')?;
    let (width, height) = dimensions.split_once('x')?;
    let numeric = |text: &str| !text.is_empty() && text.chars().all(char::is_numeric);
    if !numeric(width) || !numeric(height) {
        return None;
    }
    let (prefix, format) = head.rsplit_once(' ')?;
    let is_word = !format.is_empty()
        && format
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_');
    (is_word && !prefix.is_empty() && !prefix.contains('\n')).then_some((width, height))
}

fn menu_row(entry: &Entry) -> io::Result<(String, bool)> {
    if let Some((width, height)) = image_dimensions(&entry.preview) {
        let label = format!("Image  {width} x {height}");
        return Ok(match thumbnail_for(entry)? {
            Some(thumbnail) => (format!("{label}\0icon\x1f{}", thumbnail.display()), true),
            None => (label, true),
        });
    }
    let mut text = entry
        .preview
        .split(is_python_whitespace)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() > PREVIEW_LENGTH {
        let shortened: String = text.chars().take(PREVIEW_LENGTH - 1).collect();
        text = format!(
            "{}\u{2026}",
            shortened.trim_end_matches(is_python_whitespace)
        );
    }
    Ok((
        if text.is_empty() {
            "(blank)".to_owned()
        } else {
            text
        },
        false,
    ))
}

fn show_menu(
    entries: &[Entry],
    selected_row: usize,
    theme: &Path,
) -> io::Result<(i32, Option<usize>)> {
    let mut rows = Vec::with_capacity(entries.len().max(1));
    let mut has_images = false;
    for entry in entries {
        let (row, is_image) = menu_row(entry)?;
        rows.push(row);
        has_images |= is_image;
    }
    if rows.is_empty() {
        rows.push("Copy something and it shows up here\0nonselectable\x1ftrue".to_owned());
    }
    let message = if entries.is_empty() {
        "Nothing copied yet"
    } else {
        "Enter to paste    Del to remove    Shift+Del to clear all"
    };
    let mut command = Command::new("rofi");
    command
        .args(["-dmenu", "-i", "-no-custom", "-theme"])
        .arg(theme)
        .args(["-p", "", "-format", "i", "-selected-row"])
        .arg(selected_row.to_string())
        .args(["-kb-delete-entry", "", "-kb-remove-char-forward", ""])
        .args(["-kb-custom-1", "Delete", "-kb-custom-2", "shift+Delete"])
        .args(["-mesg", message]);
    if has_images {
        command.arg("-show-icons");
    }
    let output = run_with_input(&mut command, rows.join("\n").as_bytes())?;
    let choice = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let index = (!choice.is_empty() && choice.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| choice.parse().ok())
        .flatten();
    Ok((output.status.code().unwrap_or(-1), index))
}

fn paste_into_focused_window() -> io::Result<()> {
    thread::sleep(PASTE_DELAY);
    let window = request_json("activewindow").unwrap_or(Value::Null);
    if window
        .get("address")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Ok(());
    }
    let class = window
        .get("class")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    let keys: &[&str] = if TERMINAL_CLASSES.contains(&class.as_str()) {
        &[
            "-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl",
        ]
    } else {
        &["-M", "ctrl", "-k", "v", "-m", "ctrl"]
    };
    Command::new("wtype").args(keys).status().map(drop)
}

fn run() -> io::Result<()> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let lock = File::create(runtime.join("kewl-clipboard.lock"))?;
    if lock.try_lock().is_err() {
        Command::new("pkill").args(["-x", "rofi"]).status()?;
        return Ok(());
    }
    let theme = home().join(".config/rofi/clipboard.rasi");
    let paste = !env::args().skip(1).any(|argument| argument == "--no-paste");
    let mut selected_row = 0;
    loop {
        let entries = load_entries()?;
        remove_stale_thumbnails(&entries);
        let (exit_code, index) = show_menu(&entries, selected_row, &theme)?;
        let Some(index) = index.filter(|&index| index < entries.len()) else {
            return Ok(());
        };
        let entry = &entries[index];
        match exit_code {
            EXIT_SELECTED => {
                let content = cliphist(&["decode"], entry.line.as_bytes())?.stdout;
                run_with_input(&mut Command::new("wl-copy"), &content)?;
                if paste {
                    paste_into_focused_window()?;
                }
                return Ok(());
            }
            EXIT_DELETE => {
                cliphist(&["delete"], entry.line.as_bytes())?;
                selected_row = index.min(entries.len().saturating_sub(2));
            }
            EXIT_CLEAR => {
                cliphist(&["wipe"], b"")?;
                remove_stale_thumbnails(&[]);
                selected_row = 0;
            }
            _ => return Ok(()),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("clipboard-menu: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_previews_match_the_python_pattern() {
        assert_eq!(
            image_dimensions("[[ binary data 12 KiB png 640x480 ]]"),
            Some(("640", "480"))
        );
        assert_eq!(image_dimensions("[[ binary data png 640x480 ]]"), None);
        assert_eq!(image_dimensions("hello"), None);
    }

    #[test]
    fn long_text_is_shortened_like_python() {
        let entry = Entry {
            line: String::new(),
            id: "1".to_owned(),
            preview: format!("  {}   tail", "a".repeat(100)),
        };
        let (row, image) = menu_row(&entry).unwrap_or_default();
        assert!(!image);
        assert_eq!(row, format!("{}\u{2026}", "a".repeat(89)));
    }
}
