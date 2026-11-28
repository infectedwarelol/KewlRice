use chrono::{Datelike, Local, NaiveDate, Timelike};
use kewl_hypr::python_random::MersenneTwister;
use lock_info::{
    cached_weather, current_condition, field, home, weather_code, weather_data, weather_icon,
    weather_icon_name,
};
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

const NERD_FONT: &str = "JetBrainsMono Nerd Font";
const FORECAST_ICON_SIZE: u32 = 32;
const CPU_SAMPLE_DELAY: Duration = Duration::from_millis(250);
const TIPS: [&str; 12] = [
    "Tip: Super + Q opens a terminal",
    "Tip: Super + R opens the app launcher",
    "Tip: Super + A toggles the overview",
    "Tip: Alt + Tab spins the planet",
    "Tip: Super + Tab picks a theme",
    "Tip: Super + Esc opens the power menu",
    "Tip: pacman -Qdt lists orphaned packages",
    "Tip: paccache -r keeps only the last 3 versions of each package",
    "Tip: journalctl -b -p err shows this boot's errors",
    "Tip: systemd-analyze blame shows what slows down your boot",
    "Tip: checkupdates shows pending updates without syncing the database",
    "Tip: read the Arch news before big updates",
];

struct Palette {
    text: String,
    muted: String,
    accent: String,
}

impl Palette {
    fn load() -> Self {
        let mut palette = Palette {
            text: "#2e1a47".to_owned(),
            muted: "#6b5a85".to_owned(),
            accent: "#9b59ff".to_owned(),
        };
        let path = home().join(".config/hypr/lock/colors.json");
        let Some(Value::Object(colors)) = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        else {
            return palette;
        };
        let color = |key: &str| colors.get(key).map(python_str);
        if let Some(value) = color("text") {
            palette.text = value;
        }
        if let Some(value) = color("muted") {
            palette.muted = value;
        }
        if let Some(value) = color("accent") {
            palette.accent = value;
        }
        palette
    }
}

fn python_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        other => other.to_string(),
    }
}

fn escape_html(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#x27;"),
            _ => output.push(character),
        }
    }
    output
}

#[derive(Default)]
struct Style<'a> {
    points: Option<u32>,
    bold: bool,
    family: Option<&'a str>,
}

fn span(text: &str, color: &str, style: Style) -> String {
    let mut attributes = format!("foreground=\"{color}\"");
    if let Some(points) = style.points {
        attributes.push_str(&format!(" size=\"{}\"", points * 1024));
    }
    if style.bold {
        attributes.push_str(" weight=\"bold\"");
    }
    if let Some(family) = style.family {
        attributes.push_str(&format!(" font_family=\"{family}\""));
    }
    format!("<span {attributes}>{}</span>", escape_html(text))
}

fn sized(points: u32) -> Style<'static> {
    Style {
        points: Some(points),
        ..Style::default()
    }
}

fn bold(points: u32) -> Style<'static> {
    Style {
        points: Some(points),
        bold: true,
        family: None,
    }
}

fn glyph(points: u32) -> Style<'static> {
    Style {
        points: Some(points),
        bold: false,
        family: Some(NERD_FONT),
    }
}

fn weather_now(palette: &Palette) -> Result<String, String> {
    let Some(data) = weather_data().filter(is_truthy) else {
        return Ok(span("Weather unavailable", &palette.muted, sized(12)));
    };
    let current = current_condition(&data)?;
    let icon = weather_icon(weather_code(current.get("weatherCode")));
    let description = field(current, "/weatherDesc/0/value")?;
    let temperature = field(current, "/temp_C")?;
    let feels_like = field(current, "/FeelsLikeC")?;
    let humidity = field(current, "/humidity")?;
    Ok(format!(
        "{}    {}\n{}\n{}",
        span(icon, &palette.accent, glyph(42)),
        span(&format!("{temperature}\u{b0}C"), &palette.text, bold(28)),
        span(&description, &palette.text, sized(14)),
        span(
            &format!("Feels like {feels_like}\u{b0}  \u{b7}  Humidity {humidity}%"),
            &palette.muted,
            sized(10)
        ),
    ))
}

fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(state) => *state,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(entries) => !entries.is_empty(),
    }
}

fn forecast_days(data: &Value) -> &[Value] {
    data.get("weather")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn forecast(palette: &Palette, index: usize) -> Result<String, String> {
    let Some(data) = weather_data().filter(is_truthy) else {
        return Ok(String::new());
    };
    let Some(day) = forecast_days(&data).get(index) else {
        return Ok(String::new());
    };
    let date = field(day, "/date")?;
    let name = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
        .map_err(|error| format!("invalid forecast date {date:?}: {error}"))?
        .format("%a")
        .to_string();
    let maximum = field(day, "/maxtempC")?;
    let minimum = field(day, "/mintempC")?;
    Ok(format!(
        "{}\n{}\n{}",
        span(&name, &palette.muted, sized(10)),
        span(" ", &palette.accent, glyph(26)),
        span(
            &format!("{maximum}\u{b0} / {minimum}\u{b0}"),
            &palette.text,
            bold(11)
        ),
    ))
}

fn forecast_code(day: &Value) -> i64 {
    match day
        .get("hourly")
        .and_then(Value::as_array)
        .filter(|hours| !hours.is_empty())
    {
        Some(hours) => weather_code(hours[hours.len() / 2].get("weatherCode")),
        None => 113,
    }
}

fn forecast_icon_path(index: usize) -> String {
    let code = cached_weather()
        .filter(is_truthy)
        .and_then(|data| forecast_days(&data).get(index).map(forecast_code))
        .unwrap_or(116);
    home()
        .join(".config/hypr/icons/themed/hyprlock")
        .join(format!(
            "{}-{FORECAST_ICON_SIZE}.png",
            weather_icon_name(code)
        ))
        .display()
        .to_string()
}

fn run(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn uptime_text() -> Result<String, String> {
    let uptime = fs::read_to_string("/proc/uptime").map_err(|error| error.to_string())?;
    let seconds = uptime
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<f64>().ok())
        .ok_or_else(|| "invalid /proc/uptime".to_owned())? as u64;
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    Ok(if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    })
}

fn installed_packages() -> usize {
    let Ok(entries) = fs::read_dir("/var/lib/pacman/local") else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .count()
}

fn os_name() -> String {
    let mut name = "Linux".to_owned();
    if let Ok(release) = fs::read_to_string("/etc/os-release") {
        for line in release.lines() {
            if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
                name = value.trim_matches('"').to_owned();
            }
        }
    }
    name
}

fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|release| release.trim_end().to_owned())
        .unwrap_or_default()
}

fn system_info(palette: &Palette) -> Result<String, String> {
    let shell = env::var("SHELL").unwrap_or_else(|_| "bash".to_owned());
    let shell = Path::new(&shell)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rows = [
        ("OS", os_name()),
        ("Kernel", kernel_release()),
        ("Uptime", uptime_text()?),
        ("Packages", installed_packages().to_string()),
        ("Shell", shell),
        ("WM", "Hyprland".to_owned()),
    ];
    Ok(rows
        .iter()
        .map(|(key, value)| {
            span(&format!("{key}: "), &palette.accent, bold(11))
                + &span(value, &palette.text, sized(11))
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn month_calendar(palette: &Palette) -> String {
    let today = Local::now().date_naive();
    let mut lines = vec![span(
        &today.format("%B %Y").to_string(),
        &palette.text,
        bold(11),
    )];
    lines.push(
        ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .map(|day| span(day, &palette.accent, bold(10)))
            .collect::<Vec<_>>()
            .join(" "),
    );
    let first = today.with_day(1).unwrap_or(today);
    let leading = first.weekday().num_days_from_monday();
    let days_in_month = first
        .checked_add_months(chrono::Months::new(1))
        .and_then(|next| next.pred_opt())
        .map_or(31, |last| last.day());
    let mut cells: Vec<u32> = vec![0; leading as usize];
    cells.extend(1..=days_in_month);
    while !cells.len().is_multiple_of(7) {
        cells.push(0);
    }
    for week in cells.chunks(7) {
        let row: Vec<String> = week
            .iter()
            .map(|&day| match day {
                0 => "  ".to_owned(),
                day if day == today.day() => format!(
                    "<span background=\"{}\" foreground=\"#ffffff\" weight=\"bold\" size=\"{}\">{day:>2}</span>",
                    palette.accent,
                    10 * 1024
                ),
                day => span(&format!("{day:>2}"), &palette.text, sized(10)),
            })
            .collect();
        lines.push(row.join(" "));
    }
    lines.join("\n")
}

fn cpu_sample() -> Result<(u64, u64), String> {
    let stat = fs::read_to_string("/proc/stat").map_err(|error| error.to_string())?;
    let values: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .map(|value| {
            value
                .parse()
                .map_err(|_| format!("invalid /proc/stat value {value:?}"))
        })
        .collect::<Result<_, _>>()?;
    if values.len() < 5 {
        return Err("short /proc/stat line".to_owned());
    }
    Ok((values[3] + values[4], values.iter().sum()))
}

fn cpu_usage() -> Result<i64, String> {
    let (idle_before, total_before) = cpu_sample()?;
    thread::sleep(CPU_SAMPLE_DELAY);
    let (idle_after, total_after) = cpu_sample()?;
    let total = total_after.saturating_sub(total_before);
    if total == 0 {
        return Ok(0);
    }
    let idle = idle_after.saturating_sub(idle_before) as f64;
    Ok((100.0 * (1.0 - idle / total as f64)).round_ties_even() as i64)
}

fn cpu_temperature() -> Option<i64> {
    let mut monitors: Vec<PathBuf> = fs::read_dir("/sys/class/hwmon")
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("hwmon"))
        .map(|entry| entry.path())
        .collect();
    monitors.sort();
    monitors.iter().find_map(|monitor| {
        let name = fs::read_to_string(monitor.join("name")).ok()?;
        if !matches!(name.trim(), "coretemp" | "k10temp" | "zenpower") {
            return None;
        }
        let millidegrees: i64 = fs::read_to_string(monitor.join("temp1_input"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        Some((millidegrees as f64 / 1000.0).round_ties_even() as i64)
    })
}

fn memory_usage() -> Result<i64, String> {
    let meminfo = fs::read_to_string("/proc/meminfo").map_err(|error| error.to_string())?;
    let info: HashMap<&str, f64> = meminfo
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            Some((key, value.split_whitespace().next()?.parse().ok()?))
        })
        .collect();
    let available = info.get("MemAvailable").ok_or("missing MemAvailable")?;
    let total = info
        .get("MemTotal")
        .filter(|total| **total > 0.0)
        .ok_or("missing MemTotal")?;
    Ok((100.0 * (1.0 - available / total)).round_ties_even() as i64)
}

fn stat(palette: &Palette, name: &str) -> Result<String, String> {
    let (value, label) = match name {
        "cpu" => (format!("{}%", cpu_usage()?), "CPU"),
        "temp" => (
            cpu_temperature().map_or_else(
                || "\u{2014}".to_owned(),
                |degrees| format!("{degrees}\u{b0}C"),
            ),
            "Temperature",
        ),
        "memory" => (format!("{}%", memory_usage()?), "Memory"),
        _ => (uptime_text()?, "Uptime"),
    };
    Ok(format!(
        "{}\n{}\n{}",
        span(" ", &palette.accent, glyph(30)),
        span(&value, &palette.text, bold(22)),
        span(label, &palette.muted, sized(10)),
    ))
}

fn capitalize(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first
            .to_uppercase()
            .chain(characters.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

fn greeting(palette: &Palette) -> String {
    let hour = Local::now().hour();
    let text = match hour {
        0..12 => "Good morning",
        12..18 => "Good afternoon",
        _ => "Good evening",
    };
    let name = capitalize(&env::var("USER").unwrap_or_default());
    let line = if name.is_empty() {
        text.to_owned()
    } else {
        format!("{text}, {name}")
    };
    span(&line, &palette.text, sized(18))
}

fn media(palette: &Palette) -> String {
    let status = run("playerctl", &["status"]);
    if status != "Playing" && status != "Paused" {
        return String::new();
    }
    let title = run("playerctl", &["metadata", "title"]);
    let artist = run("playerctl", &["metadata", "artist"]);
    if title.is_empty() {
        return String::new();
    }
    let icon = if status == "Playing" {
        "\u{f075a}"
    } else {
        "\u{f03e4}"
    };
    let text = if artist.is_empty() {
        title
    } else {
        format!("{title}  \u{b7}  {artist}")
    };
    format!(
        "{}  {}",
        span(icon, &palette.accent, glyph(12)),
        span(&text, &palette.text, sized(12))
    )
}

fn python_ordinal(date: NaiveDate) -> u64 {
    date.num_days_from_ce() as u64
}

fn tip(palette: &Palette) -> String {
    let ordinal = python_ordinal(Local::now().date_naive());
    let choice = MersenneTwister::python_seeded(ordinal).below(TIPS.len() as u32) as usize;
    format!("<i>{}</i>", span(TIPS[choice], &palette.text, sized(12)))
}

fn index_argument(arguments: &[String]) -> Result<usize, String> {
    match arguments.get(1) {
        Some(value) => value
            .trim()
            .parse()
            .map_err(|_| format!("invalid index {value:?}")),
        None => Ok(0),
    }
}

fn render(arguments: &[String]) -> Result<Option<String>, String> {
    let palette = Palette::load();
    let output = match arguments.first().map(String::as_str).unwrap_or_default() {
        "weather" => weather_now(&palette)?,
        "forecast" => forecast(&palette, index_argument(arguments)?)?,
        "forecast-icon" => forecast_icon_path(index_argument(arguments)?),
        "system" => system_info(&palette)?,
        "calendar" => month_calendar(&palette),
        "stat" => stat(&palette, arguments.get(1).map_or("cpu", String::as_str))?,
        "greeting" => greeting(&palette),
        "media" => media(&palette),
        "tip" => tip(&palette),
        _ => return Ok(None),
    };
    Ok(Some(output))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match render(&arguments) {
        Ok(Some(output)) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("lock-info: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinal_matches_python_toordinal() {
        assert_eq!(
            python_ordinal(NaiveDate::from_ymd_opt(2026, 11, 28).unwrap_or_default()),
            739_948
        );
        assert_eq!(
            python_ordinal(NaiveDate::from_ymd_opt(1, 1, 1).unwrap_or_default()),
            1
        );
    }

    #[test]
    fn html_escape_matches_python() {
        assert_eq!(escape_html("a&b<c>\"d'"), "a&amp;b&lt;c&gt;&quot;d&#x27;");
    }

    #[test]
    fn capitalize_matches_python() {
        assert_eq!(capitalize("jULES"), "Jules");
        assert_eq!(capitalize(""), "");
    }
}
