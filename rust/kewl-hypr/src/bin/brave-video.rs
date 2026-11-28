use kewl_hypr::{dispatch, hyprland_socket, request_json};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

const BRAVE_CLASS: &str = "brave-browser";
const DISCORD_CLASS: &str = "discord";
const VIDEO_SITES: [&str; 1] = ["YouTube"];
const SOLID: &str = "1.0";
const SEE_THROUGH: &str = "0.8";
const PROPS: [&str; 3] = ["opacity", "opacity_inactive", "opacity_fullscreen"];
const PACTL_TIMEOUT: Duration = Duration::from_secs(5);

enum Event {
    Start,
    Player(String),
    Discord(bool),
    OpenWindow(String),
    WindowChanged(String),
}

#[derive(Default)]
struct Flag {
    state: Mutex<bool>,
    changed: Condvar,
}

impl Flag {
    fn set(&self, value: bool) {
        if let Ok(mut state) = self.state.lock()
            && *state != value
        {
            *state = value;
            self.changed.notify_all();
        }
    }

    fn is_set(&self) -> bool {
        self.state.lock().map(|state| *state).unwrap_or(false)
    }

    fn wait(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        while !*state {
            match self.changed.wait(state) {
                Ok(next) => state = next,
                Err(_) => return,
            }
        }
    }
}

struct Window {
    address: String,
    class: String,
    title: String,
    pid: Option<i64>,
}

fn clients() -> Option<Vec<Window>> {
    let Value::Array(clients) = request_json("clients").ok()? else {
        return None;
    };
    clients
        .iter()
        .map(|client| {
            Some(Window {
                address: client.get("address")?.as_str()?.to_owned(),
                class: client.get("class")?.as_str()?.to_owned(),
                title: client
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                pid: client.get("pid").and_then(Value::as_i64),
            })
        })
        .collect()
}

fn watched_windows() -> Vec<Window> {
    clients()
        .unwrap_or_default()
        .into_iter()
        .filter(|window| window.class == BRAVE_CLASS || window.class == DISCORD_CLASS)
        .collect()
}

fn process_name(pid: Option<&Value>) -> String {
    let pid = match pid {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => return String::new(),
    };
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|name| name.trim().to_lowercase())
        .unwrap_or_default()
}

fn discord_audio_playing() -> bool {
    let child = Command::new("pactl")
        .args(["-f", "json", "list", "sink-inputs"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let mut stdout = child.stdout.take();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = String::new();
        if let Some(stdout) = stdout.as_mut() {
            let _ = stdout.read_to_string(&mut output);
        }
        let _ = sender.send(output);
    });
    let output = match receiver.recv_timeout(PACTL_TIMEOUT) {
        Ok(output) => output,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
    };
    let _ = child.wait();
    let text = if output.is_empty() {
        "[]"
    } else {
        output.as_str()
    };
    let Ok(Value::Array(streams)) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    streams.iter().any(|stream| {
        if stream
            .get("corked")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            return false;
        }
        let properties = stream.get("properties");
        let binary = properties
            .and_then(|properties| properties.get("application.process.binary"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase();
        binary.contains("discord")
            || process_name(
                properties.and_then(|properties| properties.get("application.process.id")),
            )
            .contains("discord")
    })
}

fn watch_discord(events: Sender<Event>, discord_open: Arc<Flag>) {
    let mut playing = false;
    loop {
        discord_open.wait();
        let now = discord_audio_playing();
        if now != playing {
            playing = now;
            let _ = events.send(Event::Discord(playing));
        }
        let spawned = Command::new("pactl")
            .arg("subscribe")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut process = match spawned {
            Ok(process) => process,
            Err(_) => {
                thread::sleep(Duration::from_secs(5));
                continue;
            }
        };
        if let Some(stdout) = process.stdout.take() {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else {
                    break;
                };
                if !discord_open.is_set() {
                    break;
                }
                if !line.contains("sink-input") {
                    continue;
                }
                let now = discord_audio_playing();
                if now != playing {
                    playing = now;
                    let _ = events.send(Event::Discord(playing));
                }
            }
        }
        let _ = Command::new("kill")
            .args(["-TERM", &process.id().to_string()])
            .stderr(Stdio::null())
            .status();
        let _ = process.wait();
        if playing && !discord_open.is_set() {
            playing = false;
            let _ = events.send(Event::Discord(playing));
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn launched_by_steam(pid: Option<i64>) -> bool {
    let Some(pid) = pid else {
        return false;
    };
    fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environment| {
        environment
            .split(|&byte| byte == 0)
            .any(|entry| entry.starts_with(b"SteamAppId=") || entry.starts_with(b"SteamGameId="))
    })
}

fn set_opacity(address: &str, value: &str) {
    for prop in PROPS {
        let _ = dispatch(&format!(
            "hl.dsp.window.set_prop({{ window = \"address:{address}\", prop = \"{prop}\", value = \"{value}\" }})"
        ));
    }
}

fn solidify_steam_game(address: &str) {
    let Some(clients) = clients() else {
        return;
    };
    if let Some(window) = clients.iter().find(|window| window.address == address)
        && launched_by_steam(window.pid)
    {
        set_opacity(address, SOLID);
    }
}

fn watch_player(events: Sender<Event>) {
    loop {
        let spawned = Command::new("playerctl")
            .args(["--player=brave", "--follow", "status"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut process) = spawned {
            if let Some(stdout) = process.stdout.take() {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let _ = events.send(Event::Player(line.trim().to_owned()));
                }
            }
            let _ = process.wait();
        }
        let _ = events.send(Event::Player("Stopped".to_owned()));
        thread::sleep(Duration::from_secs(2));
    }
}

fn watch_hyprland(events: Sender<Event>) -> io::Result<()> {
    let mut connection = UnixStream::connect(hyprland_socket()?.with_file_name(".socket2.sock"))?;
    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    loop {
        let received = connection.read(&mut chunk)?;
        if received == 0 {
            std::process::exit(0);
        }
        buffer.extend_from_slice(&chunk[..received]);
        while let Some(newline) = buffer.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = buffer.drain(..=newline).take(newline).collect();
            let separator = line.windows(2).position(|pair| pair == b">>");
            let (name, payload) = match separator {
                Some(index) => (&line[..index], &line[index + 2..]),
                None => (&line[..], &b""[..]),
            };
            let payload = String::from_utf8_lossy(payload).into_owned();
            let event = match name {
                b"openwindow" => Event::OpenWindow(payload),
                b"closewindow" | b"windowtitlev2" => Event::WindowChanged(payload),
                _ => continue,
            };
            let _ = events.send(event);
        }
    }
}

fn address_of(payload: &str) -> String {
    format!("0x{}", payload.split(',').next().unwrap_or_default())
}

fn run() -> io::Result<()> {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let lock = File::create(runtime.join("brave-video.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let (sender, receiver) = mpsc::channel();
    let discord_open = Arc::new(Flag::default());
    {
        let sender = sender.clone();
        thread::spawn(move || watch_player(sender));
    }
    {
        let sender = sender.clone();
        thread::spawn(move || {
            if let Err(error) = watch_hyprland(sender) {
                eprintln!("brave-video: {error}");
            }
        });
    }
    {
        let sender = sender.clone();
        let discord_open = Arc::clone(&discord_open);
        thread::spawn(move || watch_discord(sender, discord_open));
    }
    let mut playing = false;
    let mut discord_playing = false;
    let mut applied: HashMap<String, &'static str> = HashMap::new();
    sender
        .send(Event::Start)
        .map_err(|error| io::Error::other(error.to_string()))?;
    for event in receiver {
        match event {
            Event::Start => {}
            Event::Player(status) => playing = status == "Playing",
            Event::Discord(state) => discord_playing = state,
            Event::OpenWindow(payload) => {
                let class = payload.split(',').nth(2);
                if class != Some(BRAVE_CLASS) && class != Some(DISCORD_CLASS) {
                    solidify_steam_game(&address_of(&payload));
                    continue;
                }
            }
            Event::WindowChanged(payload) => {
                if !applied.contains_key(&address_of(&payload)) {
                    continue;
                }
            }
        }
        let windows = watched_windows();
        discord_open.set(windows.iter().any(|window| window.class == DISCORD_CLASS));
        for window in &windows {
            let solid = if window.class == DISCORD_CLASS {
                discord_playing
            } else {
                playing || VIDEO_SITES.iter().any(|site| window.title.contains(site))
            };
            let wanted = if solid { SOLID } else { SEE_THROUGH };
            if applied.get(&window.address) != Some(&wanted) {
                set_opacity(&window.address, wanted);
                applied.insert(window.address.clone(), wanted);
            }
        }
        let alive: HashSet<&str> = windows
            .iter()
            .map(|window| window.address.as_str())
            .collect();
        applied.retain(|address, _| alive.contains(address.as_str()));
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("brave-video: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_window_payload_splits_like_python() {
        assert_eq!(
            "a,1,brave-browser,t,x".split(',').nth(2),
            Some("brave-browser")
        );
        assert_eq!("a,1".split(',').nth(2), None);
        assert_eq!(address_of("55aa,1,x"), "0x55aa");
    }
}
