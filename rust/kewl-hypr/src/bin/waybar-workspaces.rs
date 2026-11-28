use kewl_hypr::{hyprland_socket, python_json, request_json};
use serde_json::Value;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

const REFRESH_EVENTS: [&str; 10] = [
    "workspace",
    "workspacev2",
    "createworkspace",
    "createworkspacev2",
    "destroyworkspace",
    "destroyworkspacev2",
    "moveworkspace",
    "moveworkspacev2",
    "focusedmon",
    "focusedmonv2",
];

fn render() -> String {
    let workspaces = request_json("workspaces").unwrap_or(Value::Null);
    let active_id = request_json("activeworkspace")
        .ok()
        .and_then(|active| active.get("id").and_then(Value::as_i64));
    let mut ids: Vec<i64> = workspaces
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|workspace| workspace.get("id").and_then(Value::as_i64))
                .filter(|&id| id > 0)
                .collect()
        })
        .unwrap_or_default();
    ids.sort_unstable();
    if ids.len() < 2 {
        return python_json(&[("text", ""), ("class", "single")]);
    }
    let dots: Vec<&str> = ids
        .iter()
        .map(|&id| {
            if Some(id) == active_id {
                "<span weight='bold'>\u{25cf}</span>"
            } else {
                "<span fgalpha='45%'>\u{25cb}</span>"
            }
        })
        .collect();
    let position = active_id
        .and_then(|active| ids.iter().position(|&id| id == active))
        .map_or(0, |index| index + 1);
    let tooltip = format!(
        "Workspace {position} of {}\nCtrl + Tab to switch",
        ids.len()
    );
    python_json(&[
        ("text", &dots.join(" ")),
        ("class", "multiple"),
        ("tooltip", &tooltip),
    ])
}

fn emit(previous: Option<&str>, output: &mut impl Write) -> io::Result<String> {
    let line = render();
    if previous != Some(line.as_str()) {
        writeln!(output, "{line}")?;
        output.flush()?;
    }
    Ok(line)
}

fn is_refresh_event(line: &[u8]) -> bool {
    let event = line
        .windows(2)
        .position(|pair| pair == b">>")
        .map_or(line, |separator| &line[..separator]);
    REFRESH_EVENTS
        .iter()
        .any(|refresh| refresh.as_bytes() == event)
}

fn run() -> io::Result<ExitCode> {
    let mut output = io::stdout().lock();
    let mut previous = emit(None, &mut output)?;
    let socket = hyprland_socket()?.with_file_name(".socket2.sock");
    let mut connection = UnixStream::connect(socket)?;
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    loop {
        let received = connection.read(&mut chunk)?;
        if received == 0 {
            return Ok(ExitCode::FAILURE);
        }
        buffer.extend_from_slice(&chunk[..received]);
        let Some(last_newline) = buffer.iter().rposition(|&byte| byte == b'\n') else {
            continue;
        };
        let refresh = buffer[..last_newline]
            .split(|&byte| byte == b'\n')
            .any(is_refresh_event);
        buffer.drain(..=last_newline);
        if refresh {
            previous = emit(Some(&previous), &mut output)?;
        }
    }
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("waybar-workspaces: {error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_events_match_python_split() {
        assert!(is_refresh_event(b"workspace>>2"));
        assert!(is_refresh_event(b"focusedmonv2>>DP-1,3"));
        assert!(!is_refresh_event(b"activewindow>>kitty,x"));
        assert!(!is_refresh_event(b"workspace>x"));
        assert!(is_refresh_event(b"moveworkspacev2>>3,a>>b"));
        assert!(is_refresh_event(b"workspace"));
    }
}
