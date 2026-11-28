use chrono::Local;
use gdk_pixbuf::Pixbuf;
use kewl_hypr::python_dumps;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use theme_switch::{
    DEFAULT_THEME, PROMPT_DARKEN, Palette, Paths, available_themes, contrast_ratio, current_theme,
    find_wallpaper, load_palette, login_colors, mix_hex, render,
};

pub type Values = Map<String, Value>;
pub type Result<T> = std::result::Result<T, String>;

pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const AVATAR_SAVE_SIZE: i32 = 512;
const HASH_MARKERS: (&str, &str) = ("# >>> rice-settings >>>", "# <<< rice-settings <<<");
const LUA_MARKERS: (&str, &str) = ("-- >>> rice-settings >>>", "-- <<< rice-settings <<<");
const CSS_MARKERS: (&str, &str) = ("/* >>> rice-settings >>> */", "/* <<< rice-settings <<< */");
const STATE_PREFIX: &str = "rice-settings-state ";
const SESSION_BEGIN: &str = "# rice-settings-session-begin";
const SESSION_END: &str = "# rice-settings-session-end";
const SESSION_CARD_ANCHOR: &str = "shape {\n    monitor =\n    size = 484, 299\n";
const GREETING_ANCHOR: &str =
    "label {\n    monitor =\n    text = cmd[update:60000] $HOME/.config/hypr/lock/lock-info greeting\n";
const INPUT_FIELD_ANCHOR: &str = "\ninput-field {\n";
const SCREEN_POWER_FUNCTIONS: &str = concat!(
    "function RiceSettingsScreenOff() hl.dispatch(hl.dsp.dpms({ action = \"off\" })) end\n",
    "function RiceSettingsScreenOn() hl.dispatch(hl.dsp.dpms({ action = \"on\" })) end\n",
    "hl.layer_rule({ name = \"rice-settings-glass\", match = { namespace = \"^kewl-rice-settings$\" }, blur = true, ignore_alpha = 0.2, animation = \"popin 94%\" })\n",
);

pub const CLOCK_FONTS: [(&str, &str, Option<&str>); 7] = [
    ("Default", "Noto Sans", None),
    ("Bebas Neue", "Bebas Neue", Some("Bebas Neue")),
    ("Orbitron", "Orbitron", Some("Orbitron:wght@700")),
    ("Outfit", "Outfit", Some("Outfit:wght@700")),
    ("Space Grotesk", "Space Grotesk", Some("Space Grotesk:wght@700")),
    ("Unbounded", "Unbounded", Some("Unbounded:wght@700")),
    ("Big Shoulders", "Big Shoulders", Some("Big Shoulders:wght@700")),
];

pub fn lock_defaults() -> Values {
    as_values(json!({
        "clock_style": "big", "clock_font": "Default", "clock_24h": true, "accent_clock": false,
        "show_date": true, "greeting": true, "profile_picture": true, "password_field": "pill",
        "power_buttons": true, "background_source": "wallpaper", "blur": 0, "brightness": 0.82,
    }))
}

pub fn idle_defaults() -> Values {
    as_values(json!({"lock_after": 5, "screen_off_after": 0, "sleep_after": 15, "lock_before_sleep": true}))
}

fn idle_unset() -> Values {
    as_values(json!({"lock_after": 0, "screen_off_after": 0, "sleep_after": 0, "lock_before_sleep": true}))
}

fn as_values(value: Value) -> Values {
    match value {
        Value::Object(map) => map,
        _ => Values::new(),
    }
}

pub struct Locations {
    pub config: PathBuf,
    pub hypr: PathBuf,
}

pub fn locations() -> &'static Locations {
    static LOCATIONS: OnceLock<Locations> = OnceLock::new();
    LOCATIONS.get_or_init(|| {
        let config = env::var_os("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| kewl_gtk::home().join(".config"));
        Locations {
            hypr: config.join("hypr"),
            config,
        }
    })
}

pub fn settings_file() -> PathBuf {
    locations().hypr.join("rice-settings/settings.json")
}

pub fn theme_switch_binary() -> PathBuf {
    locations().hypr.join("theme-switch/theme-switch")
}

pub fn lock_script() -> PathBuf {
    locations().hypr.join("lock/lock.sh")
}

pub fn avatar_file() -> PathBuf {
    locations().hypr.join("lock/avatar.png")
}

pub fn hyprland_config() -> PathBuf {
    locations().hypr.join("hyprland.lua")
}

fn hyprland_colors() -> PathBuf {
    locations().hypr.join("colors.lua")
}

fn hypridle_config() -> PathBuf {
    locations().hypr.join("hypridle.conf")
}

fn hyprlock_template() -> PathBuf {
    locations().config.join("kewlrice/templates/hypr/hyprlock.conf")
}

fn hyprlock_config() -> PathBuf {
    locations().hypr.join("hyprlock.conf")
}

pub fn waybar_style() -> PathBuf {
    locations().config.join("waybar/style.css")
}

pub fn mako_config() -> PathBuf {
    locations().config.join("mako/config")
}

pub fn rofi_config() -> PathBuf {
    locations().config.join("rofi/config.rasi")
}

pub fn themes_dir() -> PathBuf {
    locations().config.join("kewlrice/themes")
}

fn font_dir() -> PathBuf {
    kewl_gtk::home().join(".local/share/fonts/rice-settings")
}

pub fn which(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|path| {
        env::split_paths(&path).any(|directory| {
            fs::metadata(directory.join(program))
                .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        })
    })
}

pub fn run_command(command: &[&str], timeout: Duration) -> Result<String> {
    let program = command.first().copied().unwrap_or_default();
    let spawned = Command::new(program)
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("{program} is not installed"));
        }
        Err(error) => return Err(format!("{program}: {error}")),
    };
    let reader = |stream: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let stdout = reader(child.stdout.take().map(|stream| Box::new(stream) as Box<dyn Read + Send>));
    let stderr = reader(child.stderr.take().map(|stream| Box::new(stream) as Box<dyn Read + Send>));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(5)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{program} timed out"));
            }
            Err(error) => return Err(format!("{program}: {error}")),
        }
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    if !status.success() {
        let output = if stderr.is_empty() { &stdout } else { &stderr };
        let last = output.trim().lines().last().map(str::to_owned);
        let code = status.code().map_or_else(|| "a signal".to_owned(), |code| code.to_string());
        return Err(last.unwrap_or_else(|| format!("{program} exited with {code}")));
    }
    Ok(stdout)
}

fn quiet_status(program: &str, arguments: &[&str]) -> bool {
    Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn process_running(name: &str) -> bool {
    quiet_status("pgrep", &["-x", name])
}

pub fn read_text(path: &Path) -> Result<String> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map_err(|error| format!("cannot read {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

fn backup_before_write(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    let backup = path.with_file_name(format!("{name}.bak-{}", Local::now().format("%Y-%m-%d")));
    if !backup.exists() {
        fs::copy(path, &backup).map_err(|error| format!("cannot back up {}: {error}", path.display()))?;
        if let Ok(metadata) = fs::metadata(path)
            && let Ok(modified) = metadata.modified()
            && let Ok(file) = fs::File::options().write(true).open(&backup)
        {
            let _ = file.set_modified(modified);
        }
    }
    Ok(())
}

fn temporary_path(path: &Path) -> PathBuf {
    let name = path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    path.with_file_name(format!(".{name}.rice-settings-tmp"))
}

pub fn atomic_write(path: &Path, content: &str, backup: bool) -> Result<()> {
    if backup {
        backup_before_write(path)?;
    }
    let failure = |error: std::io::Error| format!("cannot write {}: {error}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failure)?;
    }
    let temporary = temporary_path(path);
    let written = fs::write(&temporary, content).and_then(|()| {
        if let Ok(metadata) = fs::metadata(path) {
            fs::set_permissions(&temporary, metadata.permissions())?;
        }
        fs::rename(&temporary, path)
    });
    written.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        failure(error)
    })
}

fn block_span(text: &str, markers: (&str, &str)) -> Result<Option<(usize, usize)>> {
    let (opening, closing) = markers;
    let Some(start) = text.find(&format!("{opening}\n")) else {
        return Ok(None);
    };
    let Some(offset) = text[start..].find(closing) else {
        return Err(format!("rice-settings block is not closed ({opening})"));
    };
    let mut end = start + offset + closing.len();
    if text[end..].starts_with('\n') {
        end += 1;
    }
    Ok(Some((start, end)))
}

fn block_state(block: &str) -> Values {
    for line in block.lines() {
        let Some(index) = line.find(STATE_PREFIX) else {
            continue;
        };
        let rest = &line[index + STATE_PREFIX.len()..];
        let payload = rest.strip_suffix(" */").unwrap_or(rest);
        return match serde_json::from_str(payload) {
            Ok(Value::Object(state)) => state,
            _ => Values::new(),
        };
    }
    Values::new()
}

fn split_block(text: &str, markers: (&str, &str)) -> Result<(String, String, Values)> {
    let Some((start, end)) = block_span(text, markers)? else {
        return Ok((text.to_owned(), String::new(), Values::new()));
    };
    let block = &text[start..end];
    Ok((
        format!("{}{}", &text[..start], &text[end..]),
        block.to_owned(),
        block_state(block),
    ))
}

fn state_line(prefix: &str, state: &Values, suffix: &str) -> String {
    format!(
        "{prefix} rice-settings-state {}{suffix}\n",
        python_dumps(&Value::Object(state.clone()), None)
    )
}

type Locate = fn(&str) -> Result<(usize, usize)>;

fn append_location(text: &str) -> Result<(usize, usize)> {
    Ok((text.len(), text.len()))
}

fn write_block(path: &Path, markers: (&str, &str), body: &str, locate: Locate) -> Result<bool> {
    let text = read_text(path)?;
    let (opening, closing) = markers;
    let mut block = format!("{opening}\n{body}{closing}\n");
    let (start, end) = match block_span(&text, markers)? {
        Some(span) => span,
        None => {
            let span = locate(&text)?;
            if span.0 == text.len() && !text.is_empty() && !text.ends_with('\n') {
                block.insert(0, '\n');
            }
            span
        }
    };
    let updated = format!("{}{block}{}", &text[..start], &text[end..]);
    if updated == text {
        return Ok(false);
    }
    atomic_write(path, &updated, true)?;
    Ok(true)
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn skip_whitespace(text: &str) -> &str {
    text.trim_start_matches(char::is_whitespace)
}

fn after_assignment<'a>(text: &'a str, name: &str, word_boundary: bool) -> Vec<&'a str> {
    let mut found = Vec::new();
    for (index, _) in text.match_indices(name) {
        if word_boundary && text[..index].chars().next_back().is_some_and(is_word) {
            continue;
        }
        let rest = skip_whitespace(&text[index + name.len()..]);
        if let Some(rest) = rest.strip_prefix('=') {
            found.push(skip_whitespace(rest));
        }
    }
    found
}

fn leading_digits(text: &str) -> Option<i64> {
    let end = text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().ok()
}

fn integer_assignment(text: &str, name: &str, fallback: i64) -> i64 {
    after_assignment(text, name, true)
        .into_iter()
        .find_map(leading_digits)
        .unwrap_or(fallback)
}

fn blur_body(text: &str) -> String {
    after_assignment(text, "blur", false)
        .into_iter()
        .find_map(|rest| {
            let body = rest.strip_prefix('{')?;
            let end = body.find('}')?;
            Some(body[..end].to_owned())
        })
        .unwrap_or_default()
}

fn quoted_word_assignment(text: &str, name: &str) -> Option<String> {
    after_assignment(text, name, false).into_iter().find_map(|rest| {
        let body = rest.strip_prefix('"')?;
        let end = body.find('"')?;
        let word = &body[..end];
        (!word.is_empty() && word.chars().all(is_word)).then(|| word.to_owned())
    })
}

fn animations_enabled(text: &str) -> Option<bool> {
    after_assignment(text, "animations", false).into_iter().find_map(|rest| {
        let rest = skip_whitespace(rest.strip_prefix('{')?);
        let rest = rest.strip_prefix("enabled")?;
        let rest = skip_whitespace(skip_whitespace(rest).strip_prefix('=')?);
        if rest.starts_with("true") {
            Some(true)
        } else if rest.starts_with("false") {
            Some(false)
        } else {
            None
        }
    })
}

fn block_property_pixels(text: &str, opening_word: &str, property: &str) -> Option<i64> {
    let mut search = 0;
    while let Some(offset) = text[search..].find(opening_word) {
        let index = search + offset;
        search = index + opening_word.len();
        let Some(body) = skip_whitespace(&text[search..]).strip_prefix('{') else {
            continue;
        };
        let body = &body[..body.find('}').unwrap_or(body.len())];
        for (position, _) in body.match_indices(property) {
            let rest = skip_whitespace(&body[position + property.len()..]);
            let end = rest.find(|character: char| !character.is_ascii_digit()).unwrap_or(rest.len());
            if end > 0 && rest[end..].starts_with("px") {
                return rest[..end].parse().ok();
            }
        }
    }
    None
}

fn rofi_font(text: &str) -> Option<(String, i64)> {
    for (index, _) in text.match_indices("font:") {
        let Some(body) = skip_whitespace(&text[index + 5..]).strip_prefix('"') else {
            continue;
        };
        let Some(end) = body.find('"') else {
            continue;
        };
        let content = &body[..end];
        let without_digits = content.trim_end_matches(|character: char| character.is_ascii_digit());
        let digits = &content[without_digits.len()..];
        let family = without_digits.trim_end_matches(char::is_whitespace);
        if digits.is_empty() || family.len() == without_digits.len() || family.is_empty() {
            continue;
        }
        if let Ok(size) = digits.parse() {
            return Some((family.to_owned(), size));
        }
    }
    None
}

fn keep_known(overrides: Values, base: &Values) -> Values {
    overrides.into_iter().filter(|(key, _)| base.contains_key(key)).collect()
}

pub type Page = (Values, Values);

pub fn read_hyprland() -> Result<Page> {
    let (text, _, overrides) = split_block(&read_text(&hyprland_config())?, LUA_MARKERS)?;
    let blur_text = blur_body(&text);
    let colors = read_text(&hyprland_colors())?;
    let blur_style = quoted_word_assignment(&colors, "blur").or_else(|| quoted_word_assignment(&text, "blur"));
    let base = as_values(json!({
        "gaps_in": integer_assignment(&text, "gaps_in", 5),
        "gaps_out": integer_assignment(&text, "gaps_out", 20),
        "border_size": integer_assignment(&text, "border_size", 2),
        "rounding": integer_assignment(&text, "rounding", 10),
        "blur_enabled": blur_style.as_deref().unwrap_or("on") != "off",
        "blur_size": integer_assignment(&blur_text, "size", 8),
        "blur_passes": integer_assignment(&blur_text, "passes", 1),
        "animations": animations_enabled(&text).unwrap_or(true),
    }));
    let overrides = keep_known(overrides, &base);
    Ok((base, overrides))
}

fn lua_value(value: &Value) -> String {
    match value {
        Value::Bool(flag) => (if *flag { "true" } else { "false" }).to_owned(),
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|float| float.trunc() as i64))
            .unwrap_or(0)
            .to_string(),
        _ => "0".to_owned(),
    }
}

pub fn integer(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|float| float.trunc() as i64))
        .or_else(|| value.as_bool().map(i64::from))
        .unwrap_or(0)
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|float| float != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
        Value::Null => false,
    }
}

fn joined_assignments(overrides: &Values, pairs: &[(&str, &str)]) -> Vec<String> {
    pairs
        .iter()
        .filter_map(|(key, name)| overrides.get(*key).map(|value| format!("{name} = {}", lua_value(value))))
        .collect()
}

pub fn write_hyprland(overrides: &Values) -> Result<()> {
    let ordered = |keys: &[&str]| -> Vec<(String, Value)> {
        overrides
            .iter()
            .filter(|(key, _)| keys.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    let general = ordered(&["gaps_in", "gaps_out", "border_size"]);
    let blur = joined_assignments(
        overrides,
        &[("blur_enabled", "enabled"), ("blur_size", "size"), ("blur_passes", "passes")],
    );
    let mut sections = Vec::new();
    if !general.is_empty() {
        let parts: Vec<String> = general
            .iter()
            .map(|(key, value)| format!("{key} = {}", lua_value(value)))
            .collect();
        sections.push(format!("    general = {{ {} }},", parts.join(", ")));
    }
    if overrides.contains_key("rounding") || !blur.is_empty() {
        let mut parts = Vec::new();
        if let Some(rounding) = overrides.get("rounding") {
            parts.push(format!("rounding = {}", lua_value(rounding)));
        }
        if !blur.is_empty() {
            parts.push(format!("blur = {{ {} }}", blur.join(", ")));
        }
        sections.push(format!("    decoration = {{ {} }},", parts.join(", ")));
    }
    if let Some(animations) = overrides.get("animations") {
        sections.push(format!("    animations = {{ enabled = {} }},", lua_value(animations)));
    }
    let mut body = state_line("--", overrides, "") + SCREEN_POWER_FUNCTIONS;
    if !sections.is_empty() {
        body += &format!("hl.config({{\n{}\n}})\n", sections.join("\n"));
    }
    write_block(&hyprland_config(), LUA_MARKERS, &body, append_location)?;
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && which("hyprctl") {
        run_command(&["hyprctl", "reload"], COMMAND_TIMEOUT)?;
        let errors = Command::new("hyprctl")
            .arg("configerrors")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_default();
        if !errors.is_empty() && errors.to_lowercase() != "no errors" {
            let first = errors.lines().next().unwrap_or_default();
            return Err(format!("Hyprland: {first}"));
        }
    }
    Ok(())
}

pub fn read_waybar() -> Result<Page> {
    let (text, _, overrides) = split_block(&read_text(&waybar_style())?, CSS_MARKERS)?;
    let base = as_values(json!({
        "font_size": block_property_pixels(&text, "*", "font-size:").unwrap_or(13),
    }));
    let overrides = keep_known(overrides, &base);
    Ok((base, overrides))
}

pub fn write_waybar(overrides: &Values) -> Result<()> {
    let mut body = state_line("/*", overrides, " */");
    if let Some(size) = overrides.get("font_size") {
        body += &format!("* {{ font-size: {}px; }}\n", integer(size));
    }
    write_block(&waybar_style(), CSS_MARKERS, &body, append_location)?;
    if process_running("waybar") {
        run_command(&["pkill", "-USR2", "-x", "waybar"], COMMAND_TIMEOUT)?;
    }
    Ok(())
}

pub fn read_rofi() -> Result<Page> {
    let (text, _, overrides) = split_block(&read_text(&rofi_config())?, CSS_MARKERS)?;
    let (family, size) = rofi_font(&text).unwrap_or_else(|| ("Noto Sans".to_owned(), 10));
    let base = as_values(json!({
        "font_family": family,
        "font_size": size,
        "width": block_property_pixels(&text, "window", "width:").unwrap_or(960),
    }));
    let overrides = overrides
        .into_iter()
        .filter(|(key, _)| key == "font_size" || key == "width")
        .collect();
    Ok((base, overrides))
}

pub fn write_rofi(overrides: &Values, font_family: &str) -> Result<()> {
    let mut body = state_line("/*", overrides, " */");
    if let Some(size) = overrides.get("font_size") {
        body += &format!("* {{ font: \"{font_family} {}\"; }}\n", integer(size));
    }
    if let Some(width) = overrides.get("width") {
        body += &format!("window {{ width: {}px; }}\n", integer(width));
    }
    write_block(&rofi_config(), CSS_MARKERS, &body, append_location)?;
    Ok(())
}

fn mako_global_section(text: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in kewl_hypr::desktop_icons::python_splitlines(text) {
        let stripped = line.trim();
        if stripped.starts_with('[') {
            break;
        }
        if stripped.contains('=') && !stripped.starts_with('#') {
            let (key, value) = stripped.split_once('=').unwrap_or_default();
            values.insert(key.trim().to_owned(), value.trim().to_owned());
        }
    }
    values
}

fn python_floor_div(value: i64, divisor: i64) -> i64 {
    value.div_euclid(divisor)
}

fn python_int(text: &str) -> Option<i64> {
    text.trim().replace('_', "").parse().ok()
}

pub fn read_mako() -> Result<Page> {
    let (text, _, overrides) = split_block(&read_text(&mako_config())?, HASH_MARKERS)?;
    let values = mako_global_section(&text);
    let timeout = python_int(values.get("default-timeout").map_or("0", String::as_str))
        .map_or(0, |milliseconds| python_floor_div(milliseconds, 1000));
    let width = python_int(values.get("width").map_or("300", String::as_str)).unwrap_or(300);
    let anchor = values.get("anchor").cloned().unwrap_or_else(|| "top-right".to_owned());
    let base = as_values(json!({"timeout": timeout, "anchor": anchor, "width": width}));
    let overrides = keep_known(overrides, &base);
    Ok((base, overrides))
}

fn mako_location(text: &str) -> Result<(usize, usize)> {
    let index = if text.starts_with('[') {
        Some(0)
    } else {
        text.find("\n[").map(|index| index + 1)
    };
    let index = index.unwrap_or(text.len());
    Ok((index, index))
}

pub fn write_mako(overrides: &Values) -> Result<()> {
    let mut body = state_line("#", overrides, "");
    if let Some(timeout) = overrides.get("timeout") {
        body += &format!("default-timeout={}\n", integer(timeout) * 1000);
    }
    if let Some(anchor) = overrides.get("anchor") {
        body += &format!("anchor={}\n", anchor.as_str().unwrap_or_default());
    }
    if let Some(width) = overrides.get("width") {
        body += &format!("width={}\n", integer(width));
    }
    write_block(&mako_config(), HASH_MARKERS, &body, mako_location)?;
    if process_running("mako") {
        run_command(&["makoctl", "reload"], COMMAND_TIMEOUT)?;
    }
    Ok(())
}

fn merged(defaults: Values, state: &Values) -> Values {
    let mut values = defaults;
    let keys: Vec<String> = values.keys().cloned().collect();
    for key in keys {
        if let Some(value) = state.get(&key) {
            values.insert(key, value.clone());
        }
    }
    values
}

pub fn read_idle() -> Result<Values> {
    let path = hypridle_config();
    if !path.exists() {
        return Ok(idle_unset());
    }
    let (_, _, state) = split_block(&read_text(&path)?, HASH_MARKERS)?;
    Ok(merged(idle_unset(), &state))
}

pub fn write_idle(values: &Values) -> Result<()> {
    if !read_text(&hyprland_config())?.contains("function RiceSettingsScreenOff") {
        write_hyprland(&read_hyprland()?.1)?;
    }
    let dpms_on = "hyprctl dispatch RiceSettingsScreenOn";
    let dpms_off = "hyprctl dispatch RiceSettingsScreenOff";
    let mut lines = state_line("#", values, "");
    lines += &format!("general {{\n    lock_cmd = {}\n", lock_script().display());
    if values.get("lock_before_sleep").is_some_and(truthy) {
        lines += "    before_sleep_cmd = loginctl lock-session\n";
    }
    lines += &format!("    after_sleep_cmd = {dpms_on}\n}}\n");
    let minutes = |key: &str| values.get(key).map_or(0, integer);
    for (minutes, on_timeout, on_resume) in [
        (minutes("lock_after"), "loginctl lock-session", None),
        (minutes("screen_off_after"), dpms_off, Some(dpms_on)),
        (minutes("sleep_after"), "systemctl suspend", None),
    ] {
        if minutes > 0 {
            lines += &format!(
                "\nlistener {{\n    timeout = {}\n    on-timeout = {on_timeout}\n",
                minutes * 60
            );
            if let Some(on_resume) = on_resume {
                lines += &format!("    on-resume = {on_resume}\n");
            }
            lines += "}\n";
        }
    }
    write_block(&hypridle_config(), HASH_MARKERS, &lines, append_location)?;
    if !which("hypridle") {
        return Err("saved, but hypridle is not installed: sudo pacman -S hypridle".to_owned());
    }
    if process_running("hypridle") {
        quiet_status("pkill", &["-x", "hypridle"]);
    }
    run_command(&["setsid", "-f", "hypridle"], COMMAND_TIMEOUT)
        .map(|_| ())
        .map_err(|error| format!("hypridle failed to start: {error}"))
}

pub fn read_lock() -> Result<(Values, bool)> {
    let (_, block, state) = split_block(&read_text(&hyprlock_template())?, HASH_MARKERS)?;
    Ok((merged(lock_defaults(), &state), !block.is_empty()))
}

fn hyprlock_widget(kind: &str, properties: &[(&str, String)]) -> String {
    let mut lines = vec![format!("{kind} {{"), "    monitor =".to_owned()];
    lines.extend(properties.iter().map(|(key, value)| format!("    {key} = {value}")));
    lines.join("\n") + "\n}\n\n"
}

fn clock_text(hour_format: &str, accent: bool, include_hours: bool, include_minutes: bool) -> String {
    let hours_color = if accent { "{{accent.hex}}" } else { "{{login_text.hex}}" };
    let minutes_color = "{{login_muted.hex}}";
    let mut parts = String::new();
    if include_hours {
        parts += &format!("<span foreground='##{hours_color}'>{hour_format}</span>");
    }
    if include_minutes {
        let colon = if include_hours { ":" } else { "" };
        parts += &format!("<span foreground='##{minutes_color}'>{colon}%M</span>");
    }
    format!("cmd[update:1000] date +\"{parts}\"")
}

fn text_label(text: &str, size: i64, family: &str, position: &str, valign: &str) -> String {
    hyprlock_widget(
        "label",
        &[
            ("text", text.to_owned()),
            ("color", "rgb({{login_text.hex}})".to_owned()),
            ("font_size", size.to_string()),
            ("font_family", family.to_owned()),
            ("text_align", "center".to_owned()),
            ("position", position.to_owned()),
            ("halign", "center".to_owned()),
            ("valign", valign.to_owned()),
        ],
    )
}

pub fn login_name() -> String {
    env::var("LOGNAME")
        .or_else(|_| env::var("USER"))
        .or_else(|_| env::var("LNAME"))
        .or_else(|_| env::var("USERNAME"))
        .ok()
        .filter(|name| !name.is_empty())
        .or_else(|| run_command(&["id", "-un"], COMMAND_TIMEOUT).ok().map(|name| name.trim().to_owned()))
        .unwrap_or_default()
}

fn is_python_printable(character: char) -> bool {
    if character == ' ' {
        return true;
    }
    !(character.is_control()
        || character.is_whitespace()
        || matches!(u32::from(character), 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0xE000..=0xF8FF | 0xD800..=0xDFFF))
}

fn safe_display_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|character| is_python_printable(*character) && !matches!(character, '$' | '\n'))
        .collect();
    let cleaned: String = cleaned.trim().chars().take(32).collect();
    if cleaned.is_empty() || cleaned == login_name() {
        return "$USER".to_owned();
    }
    cleaned.replace('#', "##")
}

fn clock_family(name: &str) -> &'static str {
    CLOCK_FONTS
        .iter()
        .find(|(label, _, _)| *label == name)
        .map_or("Noto Sans Bold", |(label, family, _)| {
            if *label == "Default" { "Noto Sans Bold" } else { family }
        })
}

fn text_value<'a>(values: &'a Values, key: &str) -> &'a str {
    values.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn flag(values: &Values, key: &str) -> bool {
    values.get(key).is_some_and(truthy)
}

fn python_float_fixed(value: &Value) -> String {
    format!("{:.2}", value.as_f64().unwrap_or(0.0))
}

fn lock_block_body(values: &Values, session_text: &str, display_name: &str) -> Result<String> {
    let family = clock_family(text_value(values, "clock_font"));
    let hour_format = if flag(values, "clock_24h") { "%H" } else { "%I" };
    let session = if flag(values, "power_buttons") {
        session_text.to_owned()
    } else {
        split_keepends(session_text)
            .into_iter()
            .map(|line| if line.trim().is_empty() { line.to_owned() } else { format!("# {line}") })
            .collect()
    };
    let mut body = state_line("#", values, "") + SESSION_BEGIN + "\n" + &session + SESSION_END + "\n";
    let path = match text_value(values, "background_source") {
        "screenshot" => "screenshot",
        "wallpaper" => "{{wallpaper}}",
        "color" => "",
        other => return Err(format!("unknown background source {other:?}")),
    };
    body += &hyprlock_widget(
        "background",
        &[
            ("path", path.to_owned()),
            ("color", "rgb({{background.hex}})".to_owned()),
            ("blur_passes", values.get("blur").map_or(0, integer).to_string()),
            ("blur_size", "7".to_owned()),
            ("brightness", python_float_fixed(values.get("brightness").unwrap_or(&Value::Null))),
            ("zindex", "-1".to_owned()),
        ],
    );
    let style = text_value(values, "clock_style");
    let greeting_position = match style {
        "big" => "0, 308",
        "stacked" => "0, 372",
        "minimal" => "0, 210",
        other => return Err(format!("unknown clock style {other:?}")),
    };
    if flag(values, "greeting") {
        body += &text_label(
            "cmd[update:60000] $HOME/.config/hypr/lock/lock-info greeting",
            18,
            "Noto Sans",
            greeting_position,
            "center",
        );
    }
    let accent = flag(values, "accent_clock");
    let (date_position, date_size, date_valign) = match style {
        "big" => {
            body += &text_label(&clock_text(hour_format, accent, true, true), 84, family, "0, 210", "center");
            ("0, 112", 20, "center")
        }
        "stacked" => {
            body += &text_label(&clock_text(hour_format, accent, true, false), 76, family, "0, 282", "center");
            body += &text_label(&clock_text(hour_format, accent, false, true), 76, family, "0, 186", "center");
            ("0, 104", 20, "center")
        }
        _ => {
            body += &text_label(&clock_text(hour_format, accent, true, true), 28, family, "0, -36", "top");
            ("0, -82", 14, "top")
        }
    };
    if flag(values, "show_date") {
        body += &text_label(
            "cmd[update:60000] date +\"%A, %-d %B %Y\"",
            date_size,
            "Noto Sans",
            date_position,
            date_valign,
        );
    }
    if flag(values, "profile_picture") {
        body += &hyprlock_widget(
            "image",
            &[
                ("path", "$HOME/.config/hypr/lock/avatar.png".to_owned()),
                ("size", "200".to_owned()),
                ("rounding", "-1".to_owned()),
                ("border_size", "3".to_owned()),
                ("border_color", "rgba({{login_card_border.hex}})".to_owned()),
                ("position", "0, -40".to_owned()),
                ("halign", "center".to_owned()),
                ("valign", "center".to_owned()),
            ],
        );
    }
    body += &text_label(&safe_display_name(display_name), 17, "Noto Sans Bold", "0, -166", "center");
    let field = text_value(values, "password_field");
    let line_style = field == "line";
    let rounding = match field {
        "pill" => "-1",
        "box" => "10",
        "line" => "0",
        other => return Err(format!("unknown password field {other:?}")),
    };
    body += &hyprlock_widget(
        "input-field",
        &[
            ("size", "340, 42".to_owned()),
            ("outline_thickness", (if line_style { "0" } else { "2" }).to_owned()),
            ("dots_size", "0.22".to_owned()),
            ("dots_spacing", "0.35".to_owned()),
            ("dots_center", "true".to_owned()),
            ("outer_color", "rgba({{primary.hex}}ff)".to_owned()),
            (
                "inner_color",
                (if line_style { "rgba(00000000)" } else { "rgba({{login_field.hex}})" }).to_owned(),
            ),
            ("font_color", "rgb({{login_text.hex}})".to_owned()),
            ("check_color", "rgba({{accent.hex}}ff)".to_owned()),
            ("fail_color", "rgba({{urgent.hex}}ff)".to_owned()),
            ("capslock_color", "rgba({{urgent.hex}}ff)".to_owned()),
            ("placeholder_text", "<span foreground=\"##{{login_muted.hex}}\">Password</span>".to_owned()),
            ("fail_text", "<span foreground=\"##{{urgent.hex}}\">Wrong password</span>".to_owned()),
            ("fade_on_empty", "false".to_owned()),
            ("rounding", rounding.to_owned()),
            ("position", "0, -220".to_owned()),
            ("halign", "center".to_owned()),
            ("valign", "center".to_owned()),
        ],
    );
    if line_style {
        body += &hyprlock_widget(
            "shape",
            &[
                ("size", "340, 2".to_owned()),
                ("color", "rgb({{login_text.hex}})".to_owned()),
                ("rounding", "0".to_owned()),
                ("border_size", "0".to_owned()),
                ("position", "0, -242".to_owned()),
                ("halign", "center".to_owned()),
                ("valign", "center".to_owned()),
            ],
        );
    }
    Ok(body.trim_end_matches('\n').to_owned() + "\n")
}

fn split_keepends(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        let is_break = matches!(
            character,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        let mut end = index + character.len_utf8();
        if character == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
            characters.next();
            end += 1;
        }
        lines.push(&text[start..end]);
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn current_session_text(template: &str) -> Result<String> {
    if let Some((start, end)) = block_span(template, HASH_MARKERS)? {
        let block = &template[start..end];
        let begin = block.find(&format!("{SESSION_BEGIN}\n"));
        let finish = block.find(&format!("{SESSION_END}\n"));
        let (Some(begin), Some(finish)) = (begin, finish) else {
            return Err(
                "lock block is missing its session section, restore hyprlock.conf from the backup".to_owned(),
            );
        };
        let raw = block.get(begin + SESSION_BEGIN.len() + 1..finish).unwrap_or_default();
        return Ok(split_keepends(raw)
            .into_iter()
            .map(|line| line.strip_prefix("# ").unwrap_or(line))
            .collect());
    }
    if template.matches(SESSION_CARD_ANCHOR).count() != 1 {
        return Err("hyprlock template layout changed, the lock block cannot be placed safely".to_owned());
    }
    let start = template.find(SESSION_CARD_ANCHOR).unwrap_or_default();
    let Some(greeting) = template[start..].find(GREETING_ANCHOR) else {
        return Err(
            "hyprlock template greeting label not found, the lock block cannot be placed safely".to_owned(),
        );
    };
    Ok(template[start..start + greeting].to_owned())
}

fn lock_widgets_location(text: &str) -> Result<(usize, usize)> {
    let failure = || "hyprlock template layout changed, the lock block cannot be placed safely".to_owned();
    let start = text.find(SESSION_CARD_ANCHOR).ok_or_else(failure)?;
    let field = start + text[start..].find(INPUT_FIELD_ANCHOR).ok_or_else(failure)?;
    let end = field + 1 + text[field + 1..].find("\n}\n").ok_or_else(failure)?;
    Ok((start, end + 3))
}

fn render_lock_screen() -> Result<()> {
    let paths = Paths::from_environment();
    let name = current_theme(&paths).unwrap_or_else(|| DEFAULT_THEME.to_owned());
    let (theme_dir, palette) = load_palette(&paths, &name).map_err(|error| error.0)?;
    let wallpaper = find_wallpaper(&paths, &theme_dir, &palette);
    let mut full: Palette = palette.clone();
    let accent = palette.get("accent").cloned().unwrap_or_default();
    full.insert(
        "prompt".to_owned(),
        mix_hex(&accent, "#000000", PROMPT_DARKEN).map_err(|error| error.0)?,
    );
    for (key, value) in login_colors(&palette, wallpaper.as_deref()).map_err(|error| error.0)? {
        full.insert(key.to_owned(), value);
    }
    let template_path = hyprlock_template();
    let template = read_text(&template_path)?;
    let wallpaper_text = wallpaper.map(|path| path.display().to_string()).unwrap_or_default();
    let content = render(&template, &full, &template_path, &wallpaper_text).map_err(|error| error.0)?;
    if content != read_text(&hyprlock_config())? {
        atomic_write(&hyprlock_config(), &content, true)?;
    }
    Ok(())
}

pub fn write_lock(values: &Values, display_name: &str) -> Result<()> {
    let template_path = hyprlock_template();
    let template = read_text(&template_path)?;
    if template.is_empty() {
        return Err(format!("{} is missing", template_path.display()));
    }
    let session_text = current_session_text(&template)?;
    let body = lock_block_body(values, &session_text, display_name)?;
    write_block(&template_path, HASH_MARKERS, &body, lock_widgets_location)?;
    render_lock_screen()
}

pub fn installed_font_families() -> HashSet<String> {
    let output = kewl_hypr::command_stdout(Command::new("fc-list").args([":", "family"]), COMMAND_TIMEOUT);
    output
        .lines()
        .flat_map(|line| line.split(','))
        .map(|part| part.trim().to_owned())
        .collect()
}

fn quote_query(query: &str) -> String {
    let mut quoted = String::with_capacity(query.len());
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || b"_.-~:@;/".contains(&byte) {
            quoted.push(char::from(byte));
        } else {
            quoted.push_str(&format!("%{byte:02X}"));
        }
    }
    quoted
}

fn fetch(url: &str, limit: usize, timeout: u64) -> std::result::Result<Vec<u8>, String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", &timeout.to_string(), "-A", "Wget/1.21", "--max-filesize", &limit.to_string(), url])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if message.is_empty() {
            format!("curl exited with {}", output.status.code().unwrap_or(-1))
        } else {
            message
        });
    }
    Ok(output.stdout.into_iter().take(limit).collect())
}

fn truetype_url(stylesheet: &str) -> Option<&str> {
    let prefix = "url(https://fonts.gstatic.com/";
    let mut search = 0;
    while let Some(offset) = stylesheet[search..].find(prefix) {
        let start = search + offset + 4;
        let end = start + stylesheet[start..].find(')')?;
        let url = &stylesheet[start..end];
        if url.ends_with(".ttf") {
            return Some(url);
        }
        search = start;
    }
    None
}

pub fn download_font(label: &str, family: &str, query: &str) -> Result<()> {
    let failed = |error: String| format!("{label} download failed: {error}");
    let stylesheet_url = format!("https://fonts.googleapis.com/css2?family={}", quote_query(query));
    let stylesheet = fetch(&stylesheet_url, 200_000, 15).map_err(failed)?;
    let stylesheet = String::from_utf8_lossy(&stylesheet);
    let Some(url) = truetype_url(&stylesheet) else {
        return Err(format!("Google Fonts has no TrueType file for {label}"));
    };
    let data = fetch(url, 10_000_000, 30).map_err(failed)?;
    let directory = font_dir();
    fs::create_dir_all(&directory).map_err(|error| failed(error.to_string()))?;
    let target = directory.join(format!("{}.ttf", family.replace(' ', "")));
    let temporary = temporary_font_path(&target);
    fs::write(&temporary, data)
        .and_then(|()| fs::rename(&temporary, &target))
        .map_err(|error| failed(error.to_string()))?;
    run_command(&["fc-cache", "-f", &directory.display().to_string()], Duration::from_secs(60))?;
    if !installed_font_families().contains(family) {
        return Err(format!("{label} was downloaded but fontconfig does not list it"));
    }
    Ok(())
}

fn temporary_font_path(target: &Path) -> PathBuf {
    let name = target.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    target.with_file_name(format!(".{name}.tmp"))
}

pub fn read_settings() -> Values {
    let mut settings = fs::read_to_string(settings_file())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(as_values)
        .unwrap_or_default();
    settings.entry("display_name").or_insert_with(|| Value::from(login_name()));
    settings.entry("manage_lock_screen").or_insert(Value::Bool(true));
    settings
}

pub fn write_settings(settings: &Values) -> Result<()> {
    let text = python_dumps(&Value::Object(settings.clone()), Some(2)) + "\n";
    atomic_write(&settings_file(), &text, false)
}

pub fn read_distro() -> String {
    let mut values = HashMap::new();
    if let Ok(text) = fs::read_to_string("/etc/os-release") {
        for line in kewl_hypr::desktop_icons::python_splitlines(&text) {
            let (key, value) = line.split_once('=').unwrap_or((line, ""));
            values.insert(key.to_owned(), value.trim().trim_matches('"').to_owned());
        }
    }
    values.remove("NAME").unwrap_or_else(|| "Linux".to_owned())
}

pub fn read_themes() -> (Vec<(String, Palette)>, String) {
    let paths = Paths::from_environment();
    let themes = available_themes(&paths)
        .into_iter()
        .filter_map(|name| load_palette(&paths, &name).ok().map(|(_, palette)| (name, palette)))
        .collect();
    let current = current_theme(&paths).unwrap_or_else(|| DEFAULT_THEME.to_owned());
    (themes, current)
}

pub fn theme_title(name: &str) -> String {
    kewl_gtk::title_case(&name.replace(['-', '_'], " "))
}

pub fn current_theme_name() -> String {
    current_theme(&Paths::from_environment()).unwrap_or_else(|| DEFAULT_THEME.to_owned())
}

pub fn theme_state_file() -> PathBuf {
    Paths::from_environment().state_file
}

pub fn load_avatar(size: i32) -> Option<Pixbuf> {
    Pixbuf::from_file_at_scale(avatar_file(), size, size, true).ok()
}

pub fn save_avatar(source: &Path) -> Result<()> {
    let pixbuf = Pixbuf::from_file(source).map_err(|error| format!("cannot open picture: {}", error.message()))?;
    let side = pixbuf.width().min(pixbuf.height());
    let square = pixbuf.new_subpixbuf((pixbuf.width() - side) / 2, (pixbuf.height() - side) / 2, side, side);
    let size = side.min(AVATAR_SAVE_SIZE);
    let scaled = square
        .scale_simple(size, size, gdk_pixbuf::InterpType::Hyper)
        .ok_or_else(|| "cannot scale picture".to_owned())?;
    let target = avatar_file();
    backup_before_write(&target)?;
    let temporary = temporary_path(&target);
    let saved = scaled
        .savev(&temporary, "png", &[])
        .map_err(|error| error.to_string())
        .and_then(|()| fs::rename(&temporary, &target).map_err(|error| error.to_string()));
    saved.map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("cannot write {}: {error}", target.display())
    })
}

pub fn focused_monitor_geometry() -> Option<(i32, i32, i32, i32)> {
    let output = kewl_hypr::command_stdout(Command::new("hyprctl").args(["monitors", "-j"]), Duration::from_secs(2));
    let monitors: Vec<Value> = serde_json::from_str(&output).ok()?;
    let focused = monitors
        .iter()
        .find(|monitor| monitor.get("focused").is_some_and(truthy))
        .or_else(|| monitors.first())?;
    let scale = focused
        .get("scale")
        .and_then(Value::as_f64)
        .filter(|scale| *scale != 0.0)
        .unwrap_or(1.0);
    let number = |key: &str| focused.get(key).and_then(Value::as_f64);
    Some((
        number("x")? as i32,
        number("y")? as i32,
        (number("width")? / scale) as i32,
        (number("height")? / scale) as i32,
    ))
}

pub fn readable_on(background: &str) -> &'static str {
    let candidates = ["#ffffff", "#18181b"];
    let ratio = |color: &str| contrast_ratio(color, background).unwrap_or(0.0);
    if ratio(candidates[1]) > ratio(candidates[0]) {
        candidates[1]
    } else {
        candidates[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_python_regexes() {
        let lua = "general = {\n  gaps_in = 7,\n  xgaps_out = 3,\n  gaps_out=9 }\ndecoration = { blur = { enabled = true, size = 4, passes = 2 } }\nanimations = { enabled = false }";
        assert_eq!(integer_assignment(lua, "gaps_in", 5), 7);
        assert_eq!(integer_assignment(lua, "gaps_out", 20), 9);
        assert_eq!(integer_assignment(lua, "rounding", 10), 10);
        let blur = blur_body(lua);
        assert_eq!(integer_assignment(&blur, "size", 8), 4);
        assert_eq!(integer_assignment(&blur, "passes", 1), 2);
        assert_eq!(animations_enabled(lua), Some(false));
        assert_eq!(quoted_word_assignment("x = 1\nblur = \"off\"", "blur").as_deref(), Some("off"));
        assert_eq!(block_property_pixels("* {\n  font-size: 15px;\n}", "*", "font-size:"), Some(15));
        assert_eq!(block_property_pixels("window {\n  width: 900px;\n}", "window", "width:"), Some(900));
        assert_eq!(rofi_font("font: \"Noto Sans 1 12\";"), Some(("Noto Sans 1".to_owned(), 12)));
        assert_eq!(rofi_font("font: \"Mono\";"), None);
    }

    #[test]
    fn state_round_trips_like_json_dumps() {
        let state = as_values(json!({"blur_enabled": true, "blur_passes": 3, "brightness": 0.82}));
        let line = state_line("/*", &state, " */");
        assert_eq!(
            line,
            "/* rice-settings-state {\"blur_enabled\": true, \"blur_passes\": 3, \"brightness\": 0.82} */\n"
        );
        assert_eq!(block_state(&line), state);
    }

    #[test]
    fn blocks_are_replaced_in_place() {
        let text = "a\n# >>> rice-settings >>>\nold\n# <<< rice-settings <<<\nb\n";
        assert_eq!(block_span(text, HASH_MARKERS), Ok(Some((2, text.len() - 2))));
        assert!(block_span("# >>> rice-settings >>>\nopen", HASH_MARKERS).is_err());
        assert_eq!(mako_location("x=1\n[urgency=high]\n"), Ok((4, 4)));
        assert_eq!(split_keepends("a\nb\r\nc"), ["a\n", "b\r\n", "c"]);
    }
}
