use std::collections::HashMap;
use std::env;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const DEFAULT_THEME: &str = "default";
pub const PROMPT_DARKEN: f64 = 0.18;
const WALLPAPER_NAMES: [&str; 4] = [
    "wallpaper.png",
    "wallpaper.jpg",
    "wallpaper.jpeg",
    "wallpaper.webp",
];
const STYLE_NAMES: [&str; 14] = [
    "plain",
    "ornate",
    "neon",
    "gothic",
    "frost",
    "hud",
    "vine",
    "constellation",
    "celtic",
    "flame",
    "deco",
    "synth",
    "retro",
    "ribbon",
];
const STYLE_DEFAULTS: [(&str, &str); 4] = [
    ("style", "plain"),
    ("terminal_padding", "0"),
    ("blur", "on"),
    ("opacity", "0.8"),
];
const BASE_REQUIRED_KEYS: [&str; 9] = [
    "background",
    "foreground",
    "surface",
    "primary",
    "secondary",
    "accent",
    "urgent",
    "border_active",
    "border_inactive",
];

pub type Palette = HashMap<String, String>;

#[derive(Debug)]
pub struct ThemeError(pub String);

impl fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<io::Error> for ThemeError {
    fn from(error: io::Error) -> Self {
        ThemeError(error.to_string())
    }
}

pub struct Paths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub themes: PathBuf,
    pub templates: PathBuf,
    pub default_sounds: PathBuf,
    pub sounds: PathBuf,
    pub icons: PathBuf,
    pub state: PathBuf,
    pub state_file: PathBuf,
    pub backup_root: PathBuf,
    pub lock_file: PathBuf,
    pub window_frame: PathBuf,
    pub theme_transition: PathBuf,
    pub theme_switch_script: PathBuf,
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

impl Paths {
    pub fn from_environment() -> Self {
        let home = non_empty_env("HOME").unwrap_or_else(|| PathBuf::from("/"));
        let config = non_empty_env("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let kewlrice = non_empty_env("KEWLRICE_DIR").unwrap_or_else(|| config.join("kewlrice"));
        let state = non_empty_env("XDG_STATE_HOME")
            .unwrap_or_else(|| home.join(".local").join("state"))
            .join("kewlrice");
        let runtime = non_empty_env("XDG_RUNTIME_DIR").unwrap_or_else(|| PathBuf::from("/tmp"));
        Paths {
            themes: kewlrice.join("themes"),
            templates: kewlrice.join("templates"),
            default_sounds: kewlrice.join("sounds"),
            sounds: config.join("hypr").join("sounds"),
            icons: config.join("hypr").join("icons"),
            state_file: state.join("current-theme"),
            state,
            backup_root: config.join("kewlrice-backup"),
            lock_file: runtime.join("kewl-theme-switch.lock"),
            window_frame: config.join("hypr/window-frame/window_frame.py"),
            theme_transition: config.join("hypr/theme-switch/theme_transition.py"),
            theme_switch_script: config.join("hypr/theme-switch/theme_switch.py"),
            config,
            home,
        }
    }
}

pub fn python_repr(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut output = String::with_capacity(text.len() + 2);
    output.push(quote);
    for character in text.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character == quote => {
                output.push('\\');
                output.push(character);
            }
            character if (character as u32) < 0x20 || character as u32 == 0x7f => {
                output.push_str(&format!("\\x{:02x}", character as u32));
            }
            character => output.push(character),
        }
    }
    output.push(quote);
    output
}

pub fn is_theme_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_valid_opacity(value: &str) -> bool {
    let bytes = value.as_bytes();
    match bytes {
        [b'0', b'.', rest @ ..] => {
            (1..=2).contains(&rest.len()) && rest.iter().all(u8::is_ascii_digit)
        }
        [b'1'] => true,
        [b'1', b'.', rest @ ..] => {
            (1..=2).contains(&rest.len()) && rest.iter().all(|&byte| byte == b'0')
        }
        _ => false,
    }
}

fn style_value_is_valid(key: &str, value: &str) -> Option<bool> {
    match key {
        "style" => Some(STYLE_NAMES.contains(&value)),
        "terminal_padding" => {
            Some((1..=2).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit()))
        }
        "blur" => Some(value == "on" || value == "off"),
        "opacity" => Some(is_valid_opacity(value)),
        _ => None,
    }
}

pub fn available_themes(paths: &Paths) -> Vec<String> {
    let Ok(entries) = fs::read_dir(&paths.themes) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir() && entry.path().join("palette").is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_theme_name(name))
        .collect();
    names.sort();
    names
}

pub fn current_theme(paths: &Paths) -> Option<String> {
    let name = fs::read_to_string(&paths.state_file).ok()?;
    let name = name.trim();
    is_theme_name(name).then(|| name.to_owned())
}

pub fn load_palette(paths: &Paths, name: &str) -> Result<(PathBuf, Palette), ThemeError> {
    if !is_theme_name(name) {
        return Err(ThemeError(format!(
            "invalid theme name {}",
            python_repr(name)
        )));
    }
    let theme_dir = paths.themes.join(name);
    let palette_file = theme_dir.join("palette");
    if !palette_file.is_file() {
        let themes = available_themes(paths).join(", ");
        let themes = if themes.is_empty() {
            "none".to_owned()
        } else {
            themes
        };
        return Err(ThemeError(format!(
            "theme {} not found in {} (available: {themes})",
            python_repr(name),
            paths.themes.display()
        )));
    }
    let text = fs::read_to_string(&palette_file)?;
    let location = palette_file.display();
    let mut palette = Palette::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (key, value, has_separator) = match line.split_once('=') {
            Some((key, value)) => (key.trim(), value.trim(), true),
            None => (line, "", false),
        };
        if !has_separator || key.is_empty() {
            return Err(ThemeError(format!(
                "{location}:{line_number}: expected key=value"
            )));
        }
        match style_value_is_valid(key, value) {
            Some(false) => {
                return Err(ThemeError(format!(
                    "{location}:{line_number}: {key} has an invalid value {}",
                    python_repr(value)
                )));
            }
            Some(true) => {}
            None if key != "wallpaper" && !is_hex_color(value) => {
                return Err(ThemeError(format!(
                    "{location}:{line_number}: {key} must be #rrggbb, got {}",
                    python_repr(value)
                )));
            }
            None => {}
        }
        let stored = if key == "wallpaper" {
            value.to_owned()
        } else {
            value.to_lowercase()
        };
        palette.insert(key.to_owned(), stored);
    }
    for (key, value) in STYLE_DEFAULTS {
        palette
            .entry(key.to_owned())
            .or_insert_with(|| value.to_owned());
    }
    let required = BASE_REQUIRED_KEYS
        .iter()
        .map(|key| (*key).to_owned())
        .chain((0..16).map(|index| format!("color{index}")));
    let missing: Vec<String> = required.filter(|key| !palette.contains_key(key)).collect();
    if !missing.is_empty() {
        return Err(ThemeError(format!(
            "{location}: missing keys: {}",
            missing.join(", ")
        )));
    }
    Ok((theme_dir, palette))
}

fn expand_variables(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('$') {
        output.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        let (name, consumed) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                None => ("", 0),
            }
        } else {
            let end = after
                .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
                .unwrap_or(after.len());
            (&after[..end], end)
        };
        match (consumed, env::var(name)) {
            (consumed, Ok(value)) if consumed > 0 && !name.is_empty() => {
                output.push_str(&value);
                rest = &after[consumed..];
            }
            _ => {
                output.push('$');
                rest = after;
            }
        }
    }
    output.push_str(rest);
    output
}

fn expand_user(text: &str, home: &Path) -> PathBuf {
    if text == "~" {
        return home.to_path_buf();
    }
    match text.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(text),
    }
}

pub fn find_wallpaper(paths: &Paths, theme_dir: &Path, palette: &Palette) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(configured) = palette.get("wallpaper").filter(|value| !value.is_empty()) {
        let configured = expand_variables(&expand_user(configured, &paths.home).to_string_lossy());
        let configured = PathBuf::from(configured);
        candidates.push(if configured.is_absolute() {
            configured
        } else {
            theme_dir.join(configured)
        });
    }
    candidates.extend(WALLPAPER_NAMES.iter().map(|name| theme_dir.join(name)));
    candidates.into_iter().find(|candidate| candidate.is_file())
}

pub fn rgb(color: &str) -> Result<[u8; 3], ThemeError> {
    let channel = |start: usize| {
        color
            .get(start..start + 2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .ok_or_else(|| ThemeError(format!("invalid color {}", python_repr(color))))
    };
    Ok([channel(1)?, channel(3)?, channel(5)?])
}

fn format_color(color: &str, style: Option<&str>) -> Result<String, ThemeError> {
    Ok(match style {
        Some("hex") => color.chars().skip(1).collect(),
        Some("rgb") => rgb(color)?.map(|channel| channel.to_string()).join(", "),
        Some("ansi") => rgb(color)?.map(|channel| channel.to_string()).join(";"),
        _ => color.to_owned(),
    })
}

struct Placeholder<'a> {
    whole: &'a str,
    keys: &'a str,
    style: Option<&'a str>,
}

fn skip_whitespace(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

fn key_run(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'_')
        .count()
}

fn match_placeholder(text: &str) -> Option<Placeholder<'_>> {
    let mut position = 2;
    position += skip_whitespace(&text[position..]);
    let keys_start = position;
    let first = key_run(&text[position..]);
    if first == 0 {
        return None;
    }
    position += first;
    while text[position..].starts_with('|') {
        let next = key_run(&text[position + 1..]);
        if next == 0 {
            break;
        }
        position += 1 + next;
    }
    let keys = &text[keys_start..position];
    let mut style = None;
    for candidate in ["hex", "rgb", "ansi"] {
        if text[position..].starts_with('.') && text[position + 1..].starts_with(candidate) {
            style = Some(candidate);
            position += 1 + candidate.len();
            break;
        }
    }
    position += skip_whitespace(&text[position..]);
    if !text[position..].starts_with("}}") {
        return None;
    }
    position += 2;
    Some(Placeholder {
        whole: &text[..position],
        keys,
        style,
    })
}

pub fn render(
    text: &str,
    palette: &Palette,
    source: &Path,
    wallpaper: &str,
) -> Result<String, ThemeError> {
    let mut output = String::with_capacity(text.len());
    let mut position = 0;
    while position < text.len() {
        let rest = &text[position..];
        if rest.starts_with("{{")
            && let Some(placeholder) = match_placeholder(rest)
        {
            let mut replacement = None;
            for key in placeholder.keys.split('|') {
                if key == "wallpaper" {
                    replacement = Some(wallpaper.to_owned());
                    break;
                }
                if let Some(color) = palette.get(key) {
                    replacement = Some(format_color(color, placeholder.style)?);
                    break;
                }
            }
            let Some(replacement) = replacement else {
                return Err(ThemeError(format!(
                    "{}: no palette value for {}",
                    source.display(),
                    placeholder.whole
                )));
            };
            output.push_str(&replacement);
            position += placeholder.whole.len();
            continue;
        }
        let character = rest.chars().next().unwrap_or_default();
        output.push(character);
        position += character.len_utf8().max(1);
    }
    Ok(output)
}

fn template_files(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            template_files(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

pub fn render_templates(
    paths: &Paths,
    palette: &Palette,
    wallpaper: &str,
) -> Result<Vec<(PathBuf, String)>, ThemeError> {
    if !paths.templates.is_dir() {
        return Err(ThemeError(format!(
            "templates folder {} is missing, run the install steps again",
            paths.templates.display()
        )));
    }
    let mut files = Vec::new();
    template_files(&paths.templates, &mut files)?;
    files.sort_by(|first, second| first.components().cmp(second.components()));
    let mut outputs = Vec::with_capacity(files.len());
    for template in files {
        let relative = template
            .strip_prefix(&paths.templates)
            .map_err(|error| ThemeError(error.to_string()))?;
        let text = fs::read_to_string(&template)?;
        outputs.push((
            paths.config.join(relative),
            render(&text, palette, &template, wallpaper)?,
        ));
    }
    if outputs.is_empty() {
        return Err(ThemeError(format!(
            "no templates found in {}",
            paths.templates.display()
        )));
    }
    Ok(outputs)
}

pub fn relative_luminance(color: &str) -> Result<f64, ThemeError> {
    let linear = |channel: u8| {
        let channel = f64::from(channel) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let [red, green, blue] = rgb(color)?;
    Ok(0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue))
}

pub fn contrast_ratio(first: &str, second: &str) -> Result<f64, ThemeError> {
    let (first, second) = (relative_luminance(first)?, relative_luminance(second)?);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    Ok((lighter + 0.05) / (darker + 0.05))
}

pub fn mix_hex(first: &str, second: &str, amount: f64) -> Result<String, ThemeError> {
    let (first, second) = (rgb(first)?, rgb(second)?);
    let mut output = String::from("#");
    for (a, b) in first.iter().zip(second.iter()) {
        let (a, b) = (f64::from(*a), f64::from(*b));
        output.push_str(&format!(
            "{:02x}",
            (a + (b - a) * amount).round_ties_even() as i64
        ));
    }
    Ok(output)
}

pub fn with_alpha(color: &str, alpha: f64) -> String {
    format!("{color}{:02x}", (alpha * 255.0).round_ties_even() as i64)
}

fn png_is_dark(wallpaper: &Path) -> Option<bool> {
    let mut file = File::open(wallpaper).ok()?;
    let mut surface = cairo::ImageSurface::create_from_png(&mut file).ok()?;
    let (width, height, stride) = (
        surface.width().max(0) as usize,
        surface.height().max(0) as usize,
        surface.stride().max(0) as usize,
    );
    let data = surface.data().ok()?;
    let (mut total, mut count) = (0.0f64, 0u64);
    for row in (0..height).step_by((height / 36).max(1)) {
        for column in (0..width).step_by((width / 64).max(1)) {
            let offset = row * stride + column * 4;
            let pixel = data.get(offset..offset + 3)?;
            let (blue, green, red) = (
                f64::from(pixel[0]),
                f64::from(pixel[1]),
                f64::from(pixel[2]),
            );
            total += 0.2126 * red + 0.7152 * green + 0.0722 * blue;
            count += 1;
        }
    }
    (count > 0).then(|| total / count as f64 / 255.0 < 0.42)
}

pub fn wallpaper_is_dark(wallpaper: &Path, background: &str) -> Result<bool, ThemeError> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<bool>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cached = cache
        .lock()
        .ok()
        .and_then(|entries| entries.get(wallpaper).copied());
    let dark = match cached {
        Some(dark) => dark,
        None => {
            let dark = png_is_dark(wallpaper);
            if let Ok(mut entries) = cache.lock() {
                entries.insert(wallpaper.to_path_buf(), dark);
            }
            dark
        }
    };
    match dark {
        Some(dark) => Ok(dark),
        None => Ok(relative_luminance(background)? < 0.2),
    }
}

fn palette_value<'a>(palette: &'a Palette, key: &str) -> Result<&'a str, ThemeError> {
    palette
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| ThemeError(format!("missing palette key {}", python_repr(key))))
}

pub fn login_colors(
    palette: &Palette,
    wallpaper: Option<&Path>,
) -> Result<Vec<(&'static str, String)>, ThemeError> {
    let background = palette_value(palette, "background")?;
    let foreground = palette_value(palette, "foreground")?;
    let dark = match wallpaper {
        Some(wallpaper) => wallpaper_is_dark(wallpaper, background)?,
        None => false,
    };
    if dark {
        let text = mix_hex(foreground, "#ffffff", 0.2)?;
        let base = mix_hex(background, "#000000", 0.25)?;
        return Ok(vec![
            ("login_muted", mix_hex(&text, background, 0.35)?),
            ("login_text", text),
            ("login_card", with_alpha(&base, 0.68)),
            ("login_frame", with_alpha(&base, 0.3)),
            ("login_frame_border", with_alpha("#ffffff", 0.18)),
            ("login_card_border", with_alpha("#ffffff", 0.14)),
            (
                "login_glass",
                with_alpha(&mix_hex(&base, foreground, 0.12)?, 0.7),
            ),
            ("login_field", with_alpha(&base, 0.75)),
        ]);
    }
    let text = mix_hex(background, "#000000", 0.45)?;
    Ok(vec![
        ("login_muted", mix_hex(&text, foreground, 0.3)?),
        ("login_text", text),
        (
            "login_card",
            with_alpha(&mix_hex(foreground, "#ffffff", 0.6)?, 0.62),
        ),
        ("login_frame", with_alpha("#ffffff", 0.16)),
        ("login_frame_border", with_alpha("#ffffff", 0.4)),
        ("login_card_border", with_alpha("#ffffff", 0.45)),
        ("login_glass", with_alpha("#ffffff", 0.45)),
        ("login_field", with_alpha("#ffffff", 0.6)),
    ])
}

pub fn full_palette(palette: &Palette, wallpaper: Option<&Path>) -> Result<Palette, ThemeError> {
    let mut full = palette.clone();
    full.insert(
        "prompt".to_owned(),
        mix_hex(palette_value(palette, "accent")?, "#000000", PROMPT_DARKEN)?,
    );
    for (key, value) in login_colors(palette, wallpaper)? {
        full.insert(key.to_owned(), value);
    }
    Ok(full)
}

pub fn active_palette(paths: &Paths) -> Result<Palette, ThemeError> {
    let name = current_theme(paths).unwrap_or_else(|| DEFAULT_THEME.to_owned());
    load_palette(paths, &name).map(|(_, palette)| palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(entries: &[(&str, &str)]) -> Palette {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn placeholders_render_like_the_python_regex() {
        let colors = palette(&[("accent", "#d090ff"), ("style", "neon")]);
        let source = Path::new("t");
        let render_text = |text: &str| render(text, &colors, source, "/w.png");
        assert_eq!(
            render_text("a {{accent}} b").ok().as_deref(),
            Some("a #d090ff b")
        );
        assert_eq!(
            render_text("{{ accent.hex }}").ok().as_deref(),
            Some("d090ff")
        );
        assert_eq!(
            render_text("{{accent.rgb}}").ok().as_deref(),
            Some("208, 144, 255")
        );
        assert_eq!(
            render_text("{{accent.ansi}}").ok().as_deref(),
            Some("208;144;255")
        );
        assert_eq!(
            render_text("{{missing|accent}}").ok().as_deref(),
            Some("#d090ff")
        );
        assert_eq!(
            render_text("{{wallpaper.hex}}").ok().as_deref(),
            Some("/w.png")
        );
        assert_eq!(
            render_text("{{{accent}}}").ok().as_deref(),
            Some("{#d090ff}")
        );
        assert_eq!(
            render_text("{{accent.foo}}").ok().as_deref(),
            Some("{{accent.foo}}")
        );
        assert_eq!(
            render_text("{{Accent}}").ok().as_deref(),
            Some("{{Accent}}")
        );
        assert_eq!(render_text("{{style.hex}}").ok().as_deref(), Some("eon"));
        assert!(render_text("{{nothing}}").is_err());
    }

    #[test]
    fn colors_match_python_rounding() {
        assert_eq!(
            mix_hex("#d090ff", "#000000", 0.18).ok().as_deref(),
            Some("#ab76d1")
        );
        assert_eq!(with_alpha("#ffffff", 0.5), "#ffffff80");
        assert_eq!(with_alpha("#ffffff", 0.18), "#ffffff2e");
    }

    #[test]
    fn validation_matches_python_patterns() {
        assert!(is_valid_opacity("0.8"));
        assert!(is_valid_opacity("1.00"));
        assert!(!is_valid_opacity("1.5"));
        assert!(!is_valid_opacity("0."));
        assert!(is_theme_name("dusk-2.v_1"));
        assert!(!is_theme_name(".hidden"));
        assert_eq!(python_repr("it's"), "\"it's\"");
        assert_eq!(python_repr("x"), "'x'");
    }
}
