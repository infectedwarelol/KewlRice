use kewl_hypr::python_json;
use lock_info::{current_condition, field, weather_code, weather_data, weather_icon_name};
use serde_json::Value;
use std::env;
use std::process::ExitCode;

fn has_data(data: &Value) -> bool {
    match data {
        Value::Null => false,
        Value::Object(entries) => !entries.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

fn render(icon_only: bool) -> Result<String, String> {
    let Some(data) = weather_data().filter(has_data) else {
        return Ok(python_json(&[
            ("text", ""),
            ("class", "unavailable"),
            ("tooltip", "Weather unavailable"),
        ]));
    };
    let current = current_condition(&data)?;
    let tooltip = format!(
        "{}, feels like {}\u{b0}  \u{b7}  Humidity {}%",
        field(current, "/weatherDesc/0/value")?,
        field(current, "/FeelsLikeC")?,
        field(current, "/humidity")?,
    );
    if icon_only {
        let class = weather_icon_name(weather_code(current.get("weatherCode")));
        return Ok(python_json(&[
            ("text", " "),
            ("class", class),
            ("tooltip", &tooltip),
        ]));
    }
    let text = format!("{}\u{b0}", field(current, "/temp_C")?);
    Ok(python_json(&[("text", &text), ("tooltip", &tooltip)]))
}

fn main() -> ExitCode {
    let icon_only = env::args().skip(1).any(|argument| argument == "icon");
    match render(icon_only) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("waybar-weather: {error}");
            ExitCode::FAILURE
        }
    }
}
