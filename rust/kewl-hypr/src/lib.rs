pub mod desktop_icons;
pub mod alttab;
pub mod python_random;
pub mod sha1;

use serde_json::Value;
use std::env;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

const WINDOWED_APPS: [&str; 4] = ["brave-browser", "firefox", "chromium", "google-chrome"];

pub fn hyprland_socket() -> io::Result<PathBuf> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set"))?;
    let signature = env::var_os("HYPRLAND_INSTANCE_SIGNATURE").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "HYPRLAND_INSTANCE_SIGNATURE is not set",
        )
    })?;
    Ok(PathBuf::from(runtime_dir)
        .join("hypr")
        .join(signature)
        .join(".socket.sock"))
}

pub fn request(command: &str) -> io::Result<String> {
    let mut connection = UnixStream::connect(hyprland_socket()?)?;
    connection.write_all(command.as_bytes())?;
    let mut reply = String::new();
    connection.read_to_string(&mut reply)?;
    Ok(reply)
}

pub fn request_json(command: &str) -> io::Result<Value> {
    let reply = request(&format!("j/{command}"))?;
    if reply.trim().is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_str(&reply).map_err(io::Error::other)
}

pub fn dispatch(arguments: &str) -> io::Result<()> {
    request(&format!("dispatch {arguments}")).map(drop)
}

pub fn workspace_name(window: &Value) -> &str {
    window
        .pointer("/workspace/name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

pub fn list_windows() -> io::Result<Vec<Value>> {
    let Value::Array(clients) = request_json("clients")? else {
        return Ok(Vec::new());
    };
    let mut windows: Vec<Value> = clients
        .into_iter()
        .filter(|client| {
            client
                .get("mapped")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        })
        .filter(|client| workspace_name(client) != "special:hidden")
        .collect();
    windows.sort_by_key(|window| {
        window
            .get("focusHistoryID")
            .and_then(Value::as_i64)
            .unwrap_or(i64::MAX)
    });
    Ok(windows)
}

pub fn active_window_address() -> io::Result<Option<String>> {
    Ok(request_json("activewindow")?
        .get("address")
        .and_then(Value::as_str)
        .map(str::to_owned))
}

pub fn switch_to_window(window: &Value) -> io::Result<()> {
    let address = window
        .get("address")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "window has no address"))?;
    let target = format!("address:{address}");
    if workspace_name(window).starts_with("special:") {
        let current = request_json("activeworkspace")?
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        dispatch(&format!(
            "hl.dsp.window.move({{ workspace = \"{current}\", window = \"{target}\", follow = false }})"
        ))?;
    }
    dispatch(&format!("hl.dsp.focus({{ window = \"{target}\" }})"))?;
    if active_window_address()?.as_deref() != Some(address) {
        return Ok(());
    }
    let fullscreen = match window.get("fullscreen") {
        Some(Value::Bool(state)) => *state,
        Some(Value::Number(state)) => state.as_i64().unwrap_or(0) != 0,
        _ => false,
    };
    let class = window
        .get("class")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    if !fullscreen && !WINDOWED_APPS.contains(&class.as_str()) {
        dispatch("hl.dsp.window.fullscreen({ action = \"set\" })")?;
    }
    Ok(())
}

pub fn python_json(entries: &[(&str, &str)]) -> String {
    let fields: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("{}: {}", python_json_string(key), python_json_string(value)))
        .collect();
    format!("{{{}}}", fields.join(", "))
}

pub fn python_dumps(value: &Value, indent: Option<usize>) -> String {
    let mut output = String::new();
    write_python_value(&mut output, value, indent, 0);
    output
}

fn write_python_value(output: &mut String, value: &Value, indent: Option<usize>, depth: usize) {
    let newline = |output: &mut String, level: usize| {
        if let Some(width) = indent {
            output.push('\n');
            output.push_str(&" ".repeat(width * level));
        }
    };
    let separator = if indent.is_some() { "," } else { ", " };
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(flag) => output.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => output.push_str(&number.to_string()),
        Value::String(text) => output.push_str(&python_json_string(text)),
        Value::Array(items) => {
            if items.is_empty() {
                output.push_str("[]");
                return;
            }
            output.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push_str(separator);
                }
                newline(output, depth + 1);
                write_python_value(output, item, indent, depth + 1);
            }
            newline(output, depth);
            output.push(']');
        }
        Value::Object(entries) => {
            if entries.is_empty() {
                output.push_str("{}");
                return;
            }
            output.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    output.push_str(separator);
                }
                newline(output, depth + 1);
                output.push_str(&python_json_string(key));
                output.push_str(": ");
                write_python_value(output, item, indent, depth + 1);
            }
            newline(output, depth);
            output.push('}');
        }
    }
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

pub fn command_stdout(command: &mut std::process::Command, timeout: std::time::Duration) -> String {
    use std::process::Stdio;
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return String::new();
    };
    let mut stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut output = String::new();
        if let Some(stdout) = stdout.as_mut() {
            let _ = stdout.read_to_string(&mut output);
        }
        output
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return String::new();
            }
        }
    }
    reader.join().unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_dumps_matches_json_dumps() {
        let value = json!({"a": 1, "b": [true, 0.82], "c": "\u{e9}", "d": {}});
        assert_eq!(
            python_dumps(&value, None),
            "{\"a\": 1, \"b\": [true, 0.82], \"c\": \"\\u00e9\", \"d\": {}}"
        );
        assert_eq!(
            python_dumps(&json!({"x": true}), Some(2)),
            "{\n  \"x\": true\n}"
        );
    }

    #[test]
    fn python_json_matches_python_escaping() {
        assert_eq!(
            python_json(&[("text", "2\u{b0}\n\"x\""), ("icon", "\u{f075a}")]),
            "{\"text\": \"2\\u00b0\\n\\\"x\\\"\", \"icon\": \"\\udb81\\udf5a\"}"
        );
    }
}
