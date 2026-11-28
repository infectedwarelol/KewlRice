use serde_json::Value;
use std::env;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const WEATHER_MAX_AGE: Duration = Duration::from_secs(1800);
const WEATHER_TIMEOUT_SECONDS: &str = "5";

pub struct WeatherIcon {
    codes: &'static [i64],
    glyph: &'static str,
    name: &'static str,
}

const WEATHER_ICONS: [WeatherIcon; 6] = [
    WeatherIcon {
        codes: &[113],
        glyph: "\u{e30d}",
        name: "sun",
    },
    WeatherIcon {
        codes: &[116],
        glyph: "\u{e302}",
        name: "cloud",
    },
    WeatherIcon {
        codes: &[119, 122],
        glyph: "\u{e312}",
        name: "cloud",
    },
    WeatherIcon {
        codes: &[143, 248, 260],
        glyph: "\u{e313}",
        name: "cloud",
    },
    WeatherIcon {
        codes: &[200, 386, 389, 392, 395],
        glyph: "\u{e31d}",
        name: "bolt",
    },
    WeatherIcon {
        codes: &[
            179, 182, 185, 227, 230, 281, 284, 311, 314, 317, 320, 323, 326, 329, 332, 335, 338,
            350, 362, 365, 368, 371, 374, 377,
        ],
        glyph: "\u{e31a}",
        name: "cloud",
    },
];
const RAIN_ICON: &str = "\u{e318}";
const RAIN_ICON_NAME: &str = "cloud";

pub fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn cache_dir() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("kewlrice")
}

fn weather_cache() -> PathBuf {
    cache_dir().join("weather.json")
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn fresh_weather() -> Option<Value> {
    let cache = weather_cache();
    let modified = fs::metadata(&cache).ok()?.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO);
    if age < WEATHER_MAX_AGE {
        read_json(&cache)
    } else {
        None
    }
}

pub fn cached_weather() -> Option<Value> {
    read_json(&weather_cache())
}

fn download_weather(location: &str) -> Option<Value> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", WEATHER_TIMEOUT_SECONDS])
        .arg(format!("https://wttr.in/{location}?format=j1"))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn store_weather(data: &Value) -> io::Result<()> {
    let cache = weather_cache();
    let temporary = cache.with_file_name(format!(".weather.json.{}", std::process::id()));
    fs::write(
        &temporary,
        serde_json::to_vec(data).map_err(io::Error::other)?,
    )?;
    fs::rename(&temporary, &cache)
}

pub fn weather_data() -> Option<Value> {
    if let Some(data) = fresh_weather() {
        return Some(data);
    }
    let directory = cache_dir();
    let lock =
        fs::create_dir_all(&directory).and_then(|()| File::create(directory.join("weather.lock")));
    let Ok(lock) = lock else {
        return cached_weather();
    };
    if lock.lock().is_err() {
        return cached_weather();
    }
    if let Some(data) = fresh_weather() {
        return Some(data);
    }
    let location: String = fs::read_to_string(home().join(".config/hypr/lock/weather-location"))
        .map(|text| text.split_whitespace().collect())
        .unwrap_or_default();
    match download_weather(&location) {
        Some(data) => {
            if store_weather(&data).is_err() {
                return cached_weather();
            }
            Some(data)
        }
        None => cached_weather(),
    }
}

pub fn weather_code(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(Value::String(text)) if !text.is_empty() => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn weather_entry(code: i64) -> Option<&'static WeatherIcon> {
    WEATHER_ICONS.iter().find(|icon| icon.codes.contains(&code))
}

pub fn weather_icon(code: i64) -> &'static str {
    weather_entry(code).map_or(RAIN_ICON, |icon| icon.glyph)
}

pub fn weather_icon_name(code: i64) -> &'static str {
    weather_entry(code).map_or(RAIN_ICON_NAME, |icon| icon.name)
}

pub fn text(value: Option<&Value>) -> Result<String, String> {
    match value {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(Value::Null) | None => Err("missing weather field".to_owned()),
        Some(other) => Ok(other.to_string()),
    }
}

pub fn field(value: &Value, path: &str) -> Result<String, String> {
    text(value.pointer(path)).map_err(|error| format!("{error}: {path}"))
}

pub fn current_condition(data: &Value) -> Result<&Value, String> {
    data.pointer("/current_condition/0")
        .ok_or_else(|| "missing current_condition".to_owned())
}

pub fn python_json(entries: &[(&str, &str)]) -> String {
    let fields: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("{}: {}", python_json_string(key), python_json_string(value)))
        .collect();
    format!("{{{}}}", fields.join(", "))
}

fn python_json_string(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            ' '..='~' => output.push(character),
            _ => {
                let mut units = [0u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    output.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_json_matches_python_escaping() {
        assert_eq!(
            python_json(&[("text", "2\u{b0}\n\"x\""), ("icon", "\u{f075a}")]),
            "{\"text\": \"2\\u00b0\\n\\\"x\\\"\", \"icon\": \"\\udb81\\udf5a\"}"
        );
    }

    #[test]
    fn weather_codes_resolve_like_python() {
        assert_eq!(weather_icon_name(113), "sun");
        assert_eq!(weather_icon_name(999), "cloud");
        assert_eq!(weather_icon(0), RAIN_ICON);
        assert_eq!(weather_code(Some(&Value::String("122".into()))), 122);
        assert_eq!(weather_code(None), 0);
    }
}
