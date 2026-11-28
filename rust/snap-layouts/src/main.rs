use kewl_hypr::desktop_icons::icon_names_by_window_class;
use kewl_hypr::{dispatch, request_json};
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use theme_switch::{Paths, active_palette, contrast_ratio};

const OUTER_GAP: f64 = 20.0;
const INNER_GAP: f64 = 10.0;
const ICON_WIDTH: f64 = 160.0;
const ICON_HEIGHT: f64 = 100.0;
const ICON_PAD: f64 = 6.0;
const ICON_GAP: f64 = 6.0;
const FALLBACK_ZONE_COLORS: (&str, &str) = ("#4a6380", "#ffffff");
const LAYOUT_MENU_THEME: &str = "listview { columns: 4; lines: 2; spacing: 6px; } element { orientation: vertical; padding: 8px; } element-icon { size: 112px; } element-text { horizontal-align: 0.5; }";
const APP_MENU_THEME: &str = "message { border: 0; padding: 4px 8px; } mainbox { children: [ inputbar, message, listview ]; }";

struct Zone {
    name: &'static str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

const fn zone(name: &'static str, x: f64, y: f64, width: f64, height: f64) -> Zone {
    Zone {
        name,
        x,
        y,
        width,
        height,
    }
}

const LAYOUTS: [(&str, &[Zone]); 8] = [
    (
        "Two halves",
        &[
            zone("Left half", 0.0, 0.0, 1.0 / 2.0, 1.0),
            zone("Right half", 1.0 / 2.0, 0.0, 1.0 / 2.0, 1.0),
        ],
    ),
    (
        "Big left, small right",
        &[
            zone("Big left", 0.0, 0.0, 2.0 / 3.0, 1.0),
            zone("Small right", 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        ],
    ),
    (
        "Three columns",
        &[
            zone("Left", 0.0, 0.0, 1.0 / 3.0, 1.0),
            zone("Middle", 1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
            zone("Right", 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
        ],
    ),
    (
        "Big middle, two sides",
        &[
            zone("Big middle", 1.0 / 4.0, 0.0, 1.0 / 2.0, 1.0),
            zone("Left side", 0.0, 0.0, 1.0 / 4.0, 1.0),
            zone("Right side", 3.0 / 4.0, 0.0, 1.0 / 4.0, 1.0),
        ],
    ),
    (
        "Big left, two stacked right",
        &[
            zone("Big left", 0.0, 0.0, 1.0 / 2.0, 1.0),
            zone("Top right", 1.0 / 2.0, 0.0, 1.0 / 2.0, 1.0 / 2.0),
            zone("Bottom right", 1.0 / 2.0, 1.0 / 2.0, 1.0 / 2.0, 1.0 / 2.0),
        ],
    ),
    (
        "Four corners",
        &[
            zone("Top left", 0.0, 0.0, 1.0 / 2.0, 1.0 / 2.0),
            zone("Top right", 1.0 / 2.0, 0.0, 1.0 / 2.0, 1.0 / 2.0),
            zone("Bottom left", 0.0, 1.0 / 2.0, 1.0 / 2.0, 1.0 / 2.0),
            zone("Bottom right", 1.0 / 2.0, 1.0 / 2.0, 1.0 / 2.0, 1.0 / 2.0),
        ],
    ),
    (
        "Top and bottom",
        &[
            zone("Top half", 0.0, 0.0, 1.0, 1.0 / 2.0),
            zone("Bottom half", 0.0, 1.0 / 2.0, 1.0, 1.0 / 2.0),
        ],
    ),
    (
        "Big top, two below",
        &[
            zone("Big top", 0.0, 0.0, 1.0, 2.0 / 3.0),
            zone("Bottom left", 0.0, 2.0 / 3.0, 1.0 / 2.0, 1.0 / 3.0),
            zone("Bottom right", 1.0 / 2.0, 2.0 / 3.0, 1.0 / 2.0, 1.0 / 3.0),
        ],
    ),
];

struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn zone_colors() -> (String, String) {
    let attempt = || -> Option<(String, String)> {
        let palette = active_palette(&Paths::from_environment()).ok()?;
        let fill = palette.get("primary")?.clone();
        let foreground = palette.get("foreground")?;
        let background = palette.get("background")?;
        let foreground_ratio = contrast_ratio(foreground, &fill).ok()?;
        let background_ratio = contrast_ratio(background, &fill).ok()?;
        let text = if background_ratio > foreground_ratio {
            background
        } else {
            foreground
        };
        Some((fill, text.clone()))
    };
    attempt().unwrap_or_else(|| {
        (
            FALLBACK_ZONE_COLORS.0.to_owned(),
            FALLBACK_ZONE_COLORS.1.to_owned(),
        )
    })
}

fn icon_dir() -> PathBuf {
    match env::var_os("XDG_CACHE_HOME") {
        Some(cache) => PathBuf::from(cache),
        None => env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"))
            .join(".cache"),
    }
    .join("snap-layouts")
}

fn draw(zones: &[Zone], fill: &str, text: &str) -> String {
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">",
        w = ICON_WIDTH as i64,
        h = ICON_HEIGHT as i64
    );
    let inner_width = ICON_WIDTH - 2.0 * ICON_PAD;
    let inner_height = ICON_HEIGHT - 2.0 * ICON_PAD;
    for (index, zone) in zones.iter().enumerate() {
        let x = ICON_PAD + zone.x * inner_width + ICON_GAP / 2.0;
        let y = ICON_PAD + zone.y * inner_height + ICON_GAP / 2.0;
        let width = zone.width * inner_width - ICON_GAP;
        let height = zone.height * inner_height - ICON_GAP;
        svg.push_str(&format!(
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"5\" fill=\"{fill}\"/>"
        ));
        svg.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"Noto Sans\" font-size=\"17\" font-weight=\"bold\" fill=\"{text}\" text-anchor=\"middle\">{}</text>",
            x + width / 2.0,
            y + height / 2.0 + 6.0,
            index + 1
        ));
    }
    svg.push_str("</svg>");
    svg
}

fn icon_path(index: usize, zones: &[Zone], colors: &(String, String)) -> io::Result<PathBuf> {
    let directory = icon_dir();
    fs::create_dir_all(&directory)?;
    let path = directory.join(format!("layout-{index}.svg"));
    let content = draw(zones, &colors.0, &colors.1);
    if fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
        fs::write(&path, content)?;
    }
    Ok(path)
}

fn rofi(rows: &str, extra: &[&str]) -> io::Result<Option<usize>> {
    let mut child = Command::new("rofi")
        .args(["-dmenu", "-i", "-p", "", "-format", "i"])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(rows.as_bytes());
    }
    let output = child.wait_with_output()?;
    let choice = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success()
        || choice.is_empty()
        || !choice.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Ok(None);
    }
    Ok(choice.parse().ok())
}

fn pick_layout() -> io::Result<Option<usize>> {
    let colors = zone_colors();
    let mut rows = String::new();
    for (index, (name, zones)) in LAYOUTS.iter().enumerate() {
        let path = icon_path(index, zones, &colors)?;
        rows.push_str(&format!("{name}\0icon\x1f{}\n", path.display()));
    }
    rofi(&rows, &["-theme-str", LAYOUT_MENU_THEME])
}

fn text(window: &Value, key: &str) -> String {
    match window.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn pick_window(
    candidates: &[Value],
    zones: &[Zone],
    zone_index: usize,
    icons: &HashMap<String, String>,
) -> io::Result<Option<usize>> {
    let rows: String = candidates
        .iter()
        .map(|window| {
            let class = text(window, "class");
            let lowered = class.to_lowercase();
            let icon = icons.get(&lowered).unwrap_or(&lowered);
            format!("{class}   {}\0icon\x1f{icon}\n", text(window, "title"))
        })
        .collect();
    let message = format!(
        "Pick the app for zone {}: {}",
        zone_index + 1,
        zones[zone_index].name
    );
    rofi(&rows, &["-mesg", &message, "-theme-str", APP_MENU_THEME])
}

fn number(value: &Value, key: &str) -> io::Result<f64> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| invalid(format!("monitor has no {key}")))
}

fn usable_area() -> io::Result<Area> {
    let monitors = request_json("monitors")?;
    let monitor = monitors
        .as_array()
        .and_then(|monitors| {
            monitors
                .iter()
                .find(|monitor| monitor.get("focused").and_then(Value::as_bool) == Some(true))
        })
        .ok_or_else(|| invalid("no focused monitor"))?;
    let reserved: Vec<f64> = monitor
        .get("reserved")
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let [left, top, right, bottom] = reserved[..] else {
        return Err(invalid("monitor reserved area is malformed"));
    };
    let scale = number(monitor, "scale")?;
    let width = number(monitor, "width")? / scale;
    let height = number(monitor, "height")? / scale;
    Ok(Area {
        x: number(monitor, "x")? + left + OUTER_GAP,
        y: number(monitor, "y")? + top + OUTER_GAP,
        width: width - left - right - 2.0 * OUTER_GAP,
        height: height - top - bottom - 2.0 * OUTER_GAP,
    })
}

fn zone_geometry(zone: &Zone, area: &Area) -> (i64, i64, i64, i64) {
    let half_gap = INNER_GAP / 2.0;
    let x = area.x + zone.x * area.width + if zone.x > 0.0 { half_gap } else { 0.0 };
    let y = area.y + zone.y * area.height + if zone.y > 0.0 { half_gap } else { 0.0 };
    let right = area.x + (zone.x + zone.width) * area.width
        - if zone.x + zone.width < 0.999 {
            half_gap
        } else {
            0.0
        };
    let bottom = area.y + (zone.y + zone.height) * area.height
        - if zone.y + zone.height < 0.999 {
            half_gap
        } else {
            0.0
        };
    (
        x.round_ties_even() as i64,
        y.round_ties_even() as i64,
        (right - x).round_ties_even() as i64,
        (bottom - y).round_ties_even() as i64,
    )
}

fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(state)) => *state,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(entries)) => !entries.is_empty(),
        Some(Value::Null) | None => false,
    }
}

fn place(window: &Value, zone: &Zone, area: &Area, workspace: &str) -> io::Result<()> {
    let target = format!("address:{}", text(window, "address"));
    let window_workspace = window
        .pointer("/workspace/name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if window_workspace != workspace {
        dispatch(&format!(
            "hl.dsp.window.move({{ workspace = \"{workspace}\", window = \"{target}\", follow = false }})"
        ))?;
    }
    if is_truthy(window.get("fullscreen")) {
        dispatch(&format!("hl.dsp.focus({{ window = \"{target}\" }})"))?;
        dispatch("hl.dsp.window.fullscreen({ action = \"unset\" })")?;
    }
    let (x, y, width, height) = zone_geometry(zone, area);
    dispatch(&format!(
        "hl.dsp.window.float({{ action = \"set\", window = \"{target}\" }})"
    ))?;
    dispatch(&format!(
        "hl.dsp.window.resize({{ x = {width}, y = {height}, window = \"{target}\" }})"
    ))?;
    dispatch(&format!(
        "hl.dsp.window.move({{ x = {x}, y = {y}, window = \"{target}\" }})"
    ))
}

fn run() -> io::Result<()> {
    let active = request_json("activewindow")?;
    let address = text(&active, "address");
    if address.is_empty() {
        return Ok(());
    }
    let Some(layout_index) = pick_layout()? else {
        return Ok(());
    };
    let zones = LAYOUTS
        .get(layout_index)
        .ok_or_else(|| invalid(format!("layout {layout_index} does not exist")))?
        .1;
    let workspace = active
        .pointer("/workspace/name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("active window has no workspace"))?
        .to_owned();
    let area = usable_area()?;
    place(&active, &zones[0], &area, &workspace)?;
    let mut windows: Vec<Value> = match request_json("clients")? {
        Value::Array(clients) => clients
            .into_iter()
            .filter(|client| {
                client
                    .get("mapped")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            })
            .collect(),
        _ => Vec::new(),
    };
    windows.sort_by_key(|window| {
        window
            .get("focusHistoryID")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MAX)
    });
    let mut candidates: Vec<Value> = windows
        .into_iter()
        .filter(|window| text(window, "address") != address)
        .collect();
    let icons = icon_names_by_window_class();
    for zone_index in 1..zones.len() {
        if candidates.is_empty() {
            break;
        }
        let Some(choice) = pick_window(&candidates, zones, zone_index, &icons)? else {
            break;
        };
        if choice >= candidates.len() {
            return Err(invalid(format!("window choice {choice} is out of range")));
        }
        let window = candidates.remove(choice);
        place(&window, &zones[zone_index], &area, &workspace)?;
    }
    dispatch(&format!(
        "hl.dsp.focus({{ window = \"address:{address}\" }})"
    ))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("snap-layouts: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_geometry_matches_python() {
        let area = Area {
            x: 20.0,
            y: 58.0,
            width: 1880.0,
            height: 1002.0,
        };
        let expected: [&[(i64, i64, i64, i64)]; 8] = [
            &[(20, 58, 935, 1002), (965, 58, 935, 1002)],
            &[(20, 58, 1248, 1002), (1278, 58, 622, 1002)],
            &[
                (20, 58, 622, 1002),
                (652, 58, 617, 1002),
                (1278, 58, 622, 1002),
            ],
            &[
                (495, 58, 930, 1002),
                (20, 58, 465, 1002),
                (1435, 58, 465, 1002),
            ],
            &[
                (20, 58, 935, 1002),
                (965, 58, 935, 496),
                (965, 564, 935, 496),
            ],
            &[
                (20, 58, 935, 496),
                (965, 58, 935, 496),
                (20, 564, 935, 496),
                (965, 564, 935, 496),
            ],
            &[(20, 58, 1880, 496), (20, 564, 1880, 496)],
            &[
                (20, 58, 1880, 663),
                (20, 731, 935, 329),
                (965, 731, 935, 329),
            ],
        ];
        for ((_, zones), expected) in LAYOUTS.iter().zip(expected) {
            let actual: Vec<_> = zones
                .iter()
                .map(|zone| zone_geometry(zone, &area))
                .collect();
            assert_eq!(actual, expected);
        }
        let odd = Area {
            x: 1940.5,
            y: 31.0,
            width: 1239.3333,
            height: 667.0,
        };
        assert_eq!(zone_geometry(&LAYOUTS[2].1[1], &odd), (2359, 31, 403, 667));
        assert_eq!(zone_geometry(&LAYOUTS[7].1[0], &odd), (1940, 31, 1239, 440));
    }
}
