use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn application_dirs() -> [String; 3] {
    [
        home()
            .join(".local/share/applications")
            .display()
            .to_string(),
        "/usr/share/applications".to_owned(),
        "/var/lib/flatpak/exports/share/applications".to_owned(),
    ]
}

fn cache_file() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("kewlrice")
        .join("desktop-icons.json")
}

fn directories_signature(directories: &[String]) -> Value {
    Value::Array(
        directories
            .iter()
            .map(|directory| {
                let modified = fs::metadata(directory).ok().map(|metadata| {
                    metadata.mtime() as i128 * 1_000_000_000 + i128::from(metadata.mtime_nsec())
                });
                json!([directory, modified.map(|value| value as i64)])
            })
            .collect(),
    )
}

pub fn decode_ignoring_errors(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
    }
    text
}

pub fn python_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        let is_break = matches!(
            character,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        lines.push(&text[start..index]);
        let mut end = index + character.len_utf8();
        if character == '\r'
            && let Some((next_index, '\n')) = characters.peek().copied()
        {
            characters.next();
            end = next_index + 1;
        }
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn scan_desktop_files(directories: &[String]) -> Map<String, Value> {
    let mut icons = Map::new();
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !name.ends_with(".desktop") {
                continue;
            }
            let Ok(bytes) = fs::read(entry.path()) else {
                continue;
            };
            let text = decode_ignoring_errors(&bytes);
            let lines = python_splitlines(&text);
            let Some(icon) = lines
                .iter()
                .find_map(|line| line.strip_prefix("Icon="))
                .map(str::trim)
                .filter(|icon| !icon.is_empty())
            else {
                continue;
            };
            let stem = &name[..name.len() - ".desktop".len()];
            icons
                .entry(stem.to_lowercase())
                .or_insert_with(|| Value::String(icon.to_owned()));
            for class in lines
                .iter()
                .filter_map(|line| line.strip_prefix("StartupWMClass="))
            {
                icons
                    .entry(class.trim().to_lowercase())
                    .or_insert_with(|| Value::String(icon.to_owned()));
            }
        }
    }
    icons
}

fn into_strings(icons: Map<String, Value>) -> HashMap<String, String> {
    icons
        .into_iter()
        .filter_map(|(class, icon)| match icon {
            Value::String(icon) => Some((class, icon)),
            _ => None,
        })
        .collect()
}

pub fn icon_names_by_window_class() -> HashMap<String, String> {
    let directories = application_dirs();
    let signature = directories_signature(&directories);
    let cache = cache_file();
    let cached: Option<Value> = fs::read(&cache)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if let Some(Value::Object(mut cached)) = cached
        && cached.get("signature") == Some(&signature)
        && let Some(Value::Object(icons)) = cached.remove("icons")
    {
        return into_strings(icons);
    }
    let icons = scan_desktop_files(&directories);
    if let Some(parent) = cache.parent()
        && fs::create_dir_all(parent).is_ok()
    {
        let temporary = PathBuf::from(format!("{}.{}", cache.display(), std::process::id()));
        let content = json!({"signature": signature, "icons": icons}).to_string();
        if fs::write(&temporary, content).is_ok() {
            let _ = fs::rename(&temporary, &cache);
        }
    }
    into_strings(icons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(
            python_splitlines("a\nb\r\nc\rd\u{85}e\n"),
            ["a", "b", "c", "d", "e"]
        );
        assert_eq!(python_splitlines(""), Vec::<&str>::new());
        assert_eq!(python_splitlines("x\n\ny"), ["x", "", "y"]);
    }

    #[test]
    fn invalid_utf8_is_dropped() {
        assert_eq!(decode_ignoring_errors(b"Ic\xffon=a"), "Icon=a");
    }
}
