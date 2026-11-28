use gdk_pixbuf::Pixbuf;
use gdk_pixbuf::prelude::*;
use kewl_hypr::request_json;
use serde_json::Value;
use std::collections::HashSet;
use std::io::Write;
use std::process::{Command, Stdio};

pub type WindowRect = (f64, f64, f64, f64);

pub struct Monitor {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub scale: f64,
    pub active_workspace: Option<String>,
    pub special_workspace: Option<String>,
}

fn number(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn workspace_name(value: &Value, key: &str) -> Option<String> {
    value
        .pointer(&format!("/{key}/name"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

pub fn focused_monitor() -> Option<Monitor> {
    let Value::Array(monitors) = request_json("monitors").ok()? else {
        return None;
    };
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.get("focused").and_then(Value::as_bool) == Some(true))
        .or_else(|| monitors.first())?;
    Some(Monitor {
        name: monitor.get("name")?.as_str()?.to_owned(),
        x: number(monitor, "x"),
        y: number(monitor, "y"),
        width: number(monitor, "width"),
        scale: monitor.get("scale").and_then(Value::as_f64).unwrap_or(1.0),
        active_workspace: workspace_name(monitor, "activeWorkspace"),
        special_workspace: workspace_name(monitor, "specialWorkspace"),
    })
}

pub fn capture_monitor(monitor: &Monitor) -> Option<Pixbuf> {
    let output = Command::new("grim")
        .args(["-t", "ppm", "-o", &monitor.name, "-"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let loader = gdk_pixbuf::PixbufLoader::with_type("pnm").ok()?;
    loader.write(&output.stdout).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

pub fn visible_windows(monitor: &Monitor) -> Vec<WindowRect> {
    let mut shown: HashSet<Option<String>> = HashSet::new();
    shown.insert(monitor.active_workspace.clone());
    if let Some(special) = &monitor.special_workspace {
        shown.insert(Some(special.clone()));
    }
    let Ok(Value::Array(clients)) = request_json("clients") else {
        return Vec::new();
    };
    let mut windows: Vec<&Value> = clients
        .iter()
        .filter(|client| {
            client
                .get("mapped")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        })
        .filter(|client| {
            !client
                .get("hidden")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .filter(|client| {
            let name = client
                .pointer("/workspace/name")
                .and_then(Value::as_str)
                .map(str::to_owned);
            shown.contains(&name)
        })
        .collect();
    windows.sort_by_key(|client| {
        (
            !client
                .get("floating")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            client
                .get("focusHistoryID")
                .and_then(Value::as_i64)
                .unwrap_or(i64::MAX),
        )
    });
    windows
        .iter()
        .filter_map(|client| {
            let at = client.get("at")?.as_array()?;
            let size = client.get("size")?.as_array()?;
            Some((
                at.first()?.as_f64()? - monitor.x,
                at.get(1)?.as_f64()? - monitor.y,
                size.first()?.as_f64()?,
                size.get(1)?.as_f64()?,
            ))
        })
        .collect()
}

pub fn copy_image(pixbuf: &Pixbuf) {
    let Ok(png) = pixbuf.save_to_bufferv("png", &[]) else {
        return;
    };
    let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&png);
    }
    let _ = child.wait();
}
