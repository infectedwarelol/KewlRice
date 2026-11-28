use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use theme_switch::{
    DEFAULT_THEME, Palette, Paths, ThemeError, available_themes, contrast_ratio, current_theme,
    find_wallpaper, full_palette, load_palette, login_colors, mix_hex, python_repr,
    relative_luminance, render_templates,
};

const USAGE: &str = "usage: theme_switch.py <theme-name> | --menu | --restore | --list | --current";
const GTK_IMPORT: &str = "@import 'kewlrice.css';";
const WALLPAPER_SWAP_DELAY: Duration = Duration::from_millis(400);
const TRANSITION_READY: Duration = Duration::from_millis(800);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const DAEMON_TIMEOUT: Duration = Duration::from_millis(300);
const LOGIN_SCREEN_DIR: &str = "/var/lib/kewlrice-sddm";
const WAYBAR_ICON_SIZE: u32 = 16;
const MINIMUM_ICON_CONTRAST: f64 = 3.0;
const WAYBAR_ICONS: [(&str, &str, f64, &[&str]); 7] = [
    (
        "foreground",
        "foreground",
        1.0,
        &[
            "cog-6-tooth",
            "speaker-wave",
            "backward",
            "forward",
            "play",
            "eye-slash",
            "globe-alt",
            "wifi",
            "cpu-chip",
            "circle-stack",
            "fire",
            "battery-50",
        ],
    ),
    ("muted", "foreground", 0.55, &["speaker-x-mark", "play"]),
    (
        "accent",
        "accent",
        1.0,
        &["pause", "sun", "cloud", "bolt", "battery-50"],
    ),
    ("urgent", "urgent", 1.0, &["power", "signal-slash", "fire"]),
    ("background", "background", 1.0, &["eye"]),
    ("yellow", "color3", 1.0, &["battery-50"]),
    ("red", "color1", 1.0, &["battery-50"]),
];
const HYPRLOCK_ICONS: [(&str, u32); 11] = [
    ("computer-desktop", 18),
    ("power", 32),
    ("arrow-path", 32),
    ("moon", 32),
    ("sun", 32),
    ("cloud", 32),
    ("bolt", 32),
    ("cpu-chip", 36),
    ("fire", 36),
    ("circle-stack", 36),
    ("clock", 36),
];

fn warn(message: &str) {
    eprintln!("theme-switch: {message}");
}

fn which(program: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path)
            .map(|directory| directory.join(program))
            .find(|candidate| candidate.is_file())
    })
}

fn has_env(name: &str) -> bool {
    env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn get<'a>(palette: &'a Palette, key: &str) -> Result<&'a str, ThemeError> {
    palette
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| ThemeError(python_repr(key)))
}

fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<bool> {
    if fs::read(path).is_ok_and(|existing| existing == content) {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.kewlrice-tmp"));
    fs::write(&temporary, content)?;
    fs::rename(&temporary, path)?;
    Ok(true)
}

fn gtk_css_with_import(path: &Path) -> io::Result<String> {
    let mut text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if text.lines().any(|line| line == GTK_IMPORT) {
        return Ok(text);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(GTK_IMPORT);
    text.push('\n');
    Ok(text)
}

fn copy_preserving_times(source: &Path, destination: &Path) -> io::Result<()> {
    fs::copy(source, destination)?;
    let metadata = fs::metadata(source)?;
    let times = fs::FileTimes::new()
        .set_accessed(metadata.accessed()?)
        .set_modified(metadata.modified()?);
    File::options()
        .write(true)
        .open(destination)?
        .set_times(times)
}

fn backup_once(paths: &Paths, outputs: &[PathBuf]) -> io::Result<()> {
    if paths.state_file.exists() {
        return Ok(());
    }
    let existing: Vec<&PathBuf> = outputs.iter().filter(|path| path.is_file()).collect();
    if existing.is_empty() {
        return Ok(());
    }
    let backup_dir = paths
        .backup_root
        .join(chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
    for path in &existing {
        let relative = path
            .strip_prefix(&paths.home)
            .or_else(|_| path.strip_prefix("/"))
            .unwrap_or(path);
        let destination = backup_dir.join(relative);
        if destination.exists() {
            continue;
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        copy_preserving_times(path, &destination)?;
    }
    println!(
        "theme-switch: backed up {} files to {}",
        existing.len(),
        backup_dir.display()
    );
    Ok(())
}

fn recolored_svg(
    paths: &Paths,
    name: &str,
    color: &str,
    opacity: f64,
    size: Option<u32>,
) -> io::Result<String> {
    let source = fs::read_to_string(paths.icons.join(format!("{name}.svg")))?;
    let mut attributes = String::new();
    if let Some(size) = size {
        attributes.push_str(&format!("width=\"{size}\" height=\"{size}\" "));
    }
    if opacity < 1.0 {
        attributes.push_str(&format!("stroke-opacity=\"{opacity}\" "));
    }
    Ok(source
        .replace("currentColor", color)
        .replacen("<svg ", &format!("<svg {attributes}"), 1))
}

fn rasterize(svg: &str, size: u32) -> io::Result<Vec<u8>> {
    let mut child = Command::new("rsvg-convert")
        .args(["--width", &size.to_string(), "--height", &size.to_string()])
        .args(["--format", "png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no stdin"))?;
    let svg = svg.as_bytes().to_vec();
    let writer = thread::spawn(move || input.write_all(&svg));
    let output = wait_with_timeout(child, COMMAND_TIMEOUT)?;
    writer
        .join()
        .map_err(|_| io::Error::other("rsvg-convert writer panicked"))??;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "Command '['rsvg-convert', '--width', '{size}', '--height', '{size}', '--format', 'png']' returned non-zero exit status {}.",
            output.status.code().unwrap_or(-1)
        )));
    }
    Ok(output.stdout)
}

fn icon_color(palette: &Palette) -> Result<&str, ThemeError> {
    let surface = palette
        .get("login_glass")
        .map_or(get(palette, "background")?, String::as_str);
    let surface: String = surface.chars().take(7).collect();
    let preferred = get(palette, "primary")?;
    if contrast_ratio(preferred, &surface)? >= MINIMUM_ICON_CONTRAST {
        return Ok(preferred);
    }
    Ok(palette
        .get("login_text")
        .map_or(get(palette, "foreground")?, String::as_str))
}

fn build_icons(paths: &Paths, palette: &Palette) -> Result<Vec<PathBuf>, String> {
    let themed = paths.icons.join("themed");
    let mut changed = Vec::new();
    for (role, key, opacity, names) in WAYBAR_ICONS {
        let color = get(palette, key).map_err(|error| error.0)?;
        for name in names {
            let path = themed.join("waybar").join(format!("{name}-{role}.svg"));
            let svg = recolored_svg(paths, name, color, opacity, Some(WAYBAR_ICON_SIZE))
                .map_err(|error| error.to_string())?;
            if write_if_changed(&path, svg.as_bytes()).map_err(|error| error.to_string())? {
                changed.push(path);
            }
        }
    }
    let color = icon_color(palette).map_err(|error| error.0)?;
    for (name, size) in HYPRLOCK_ICONS {
        let path = themed.join("hyprlock").join(format!("{name}-{size}.png"));
        let svg =
            recolored_svg(paths, name, color, 1.0, None).map_err(|error| error.to_string())?;
        let png = rasterize(&svg, size).map_err(|error| error.to_string())?;
        if write_if_changed(&path, &png).map_err(|error| error.to_string())? {
            changed.push(path);
        }
    }
    Ok(changed)
}

fn themed_icons(paths: &Paths, palette: &Palette) -> Vec<PathBuf> {
    build_icons(paths, palette).unwrap_or_else(|error| {
        warn(&format!("themed icons were not rebuilt: {error}"));
        Vec::new()
    })
}

fn write_theme(
    paths: &Paths,
    name: &str,
    palette: &Palette,
    wallpaper: Option<&Path>,
) -> Result<Vec<PathBuf>, ThemeError> {
    let full = full_palette(palette, wallpaper)?;
    let wallpaper_text = wallpaper.map_or_else(String::new, |path| path.display().to_string());
    let mut outputs = render_templates(paths, &full, &wallpaper_text)?;
    for css_file in [
        paths.config.join("gtk-3.0/gtk.css"),
        paths.config.join("gtk-4.0/gtk.css"),
    ] {
        let parent_exists = css_file.parent().is_some_and(Path::is_dir);
        if parent_exists && !outputs.iter().any(|(path, _)| path == &css_file) {
            let content = gtk_css_with_import(&css_file)?;
            outputs.push((css_file, content));
        }
    }
    let targets: Vec<PathBuf> = outputs.iter().map(|(path, _)| path.clone()).collect();
    backup_once(paths, &targets)?;
    let mut changed = Vec::new();
    for (path, content) in &outputs {
        if write_if_changed(path, content.as_bytes())? {
            changed.push(path.clone());
        }
    }
    changed.extend(themed_icons(paths, &full));
    fs::create_dir_all(&paths.state)?;
    write_if_changed(&paths.state_file, format!("{name}\n").as_bytes())?;
    Ok(changed)
}

fn check_contrast(palette: &Palette) -> Result<(), ThemeError> {
    for (key, minimum, label) in [("foreground", 4.5, "4.5"), ("accent", 3.0, "3.0")] {
        let ratio = contrast_ratio(get(palette, key)?, get(palette, "background")?)?;
        if ratio < minimum {
            warn(&format!(
                "low contrast: {key} on background is {ratio:.1}:1, aim for {label}:1"
            ));
        }
    }
    Ok(())
}

fn qml_color(color: &str) -> String {
    let color = color.trim_start_matches('#');
    if color.chars().count() == 8 {
        format!("#{}{}", &color[6..8], &color[..6])
    } else {
        format!("#{color}")
    }
}

fn ascii_json(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii() && character != '\u{7f}' {
            output.push(character);
        } else {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                output.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    output
}

fn files_equal(first: &Path, second: &Path) -> bool {
    match (fs::metadata(first), fs::metadata(second)) {
        (Ok(a), Ok(b)) if a.len() == b.len() => {
            matches!((fs::read(first), fs::read(second)), (Ok(a), Ok(b)) if a == b)
        }
        _ => false,
    }
}

fn replace_file(source: &Path, target: &Path) -> io::Result<()> {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporary = target.with_file_name(format!(".{name}.kewlrice-tmp"));
    fs::copy(source, &temporary)?;
    fs::rename(&temporary, target)
}

fn process_ids() -> Option<(u32, Vec<u32>)> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(|rest| {
                rest.split_whitespace()
                    .filter_map(|value| value.parse::<u32>().ok())
                    .collect::<Vec<u32>>()
            })
    };
    let user = *field("Uid:")?.get(1)?;
    let mut groups = vec![*field("Gid:")?.get(1)?];
    groups.extend(field("Groups:").unwrap_or_default());
    Some((user, groups))
}

fn directory_writable(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_dir() {
        return false;
    }
    let Some((user, groups)) = process_ids() else {
        return false;
    };
    let mode = metadata.mode();
    if user == 0 {
        return true;
    }
    if metadata.uid() == user {
        return mode & 0o200 != 0;
    }
    if groups.contains(&metadata.gid()) {
        return mode & 0o020 != 0;
    }
    mode & 0o002 != 0
}

fn sync_login_screen(
    palette: &Palette,
    wallpaper: Option<&Path>,
) -> Result<Vec<String>, ThemeError> {
    let login_dir = Path::new(LOGIN_SCREEN_DIR);
    if !directory_writable(login_dir) {
        return Ok(Vec::new());
    }
    let login: BTreeMap<&str, String> = login_colors(palette, wallpaper)?.into_iter().collect();
    let login_value = |key: &str| login.get(key).cloned().unwrap_or_default();
    let background = get(palette, "background")?;
    let primary = get(palette, "primary")?;
    let secondary = get(palette, "secondary")?;
    let accent = get(palette, "accent")?;
    let foreground = get(palette, "foreground")?;
    let mut theme = json!({
        "text": login_value("login_text"),
        "muted": login_value("login_muted"),
        "accent": primary,
        "accentLight": accent,
        "error": get(palette, "urgent")?,
        "card": qml_color(&login_value("login_card")),
        "cardBorder": qml_color(&login_value("login_card_border")),
        "frame": qml_color(&login_value("login_frame")),
        "frameBorder": qml_color(&login_value("login_frame_border")),
        "glass": qml_color(&login_value("login_glass")),
        "field": qml_color(&login_value("login_field")),
        "swatches": [
            background,
            mix_hex(background, primary, 0.5)?,
            primary,
            secondary,
            mix_hex(primary, accent, 0.5)?,
            accent,
            mix_hex(accent, "#ffffff", 0.5)?,
            foreground,
        ],
        "blobs": [primary, accent, secondary],
        "background": "",
    });
    let result = (|| -> io::Result<()> {
        if let Some(wallpaper) = wallpaper {
            let suffix = wallpaper
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy().to_lowercase()))
                .unwrap_or_default();
            let target = login_dir.join(format!("background{suffix}"));
            if !target.is_file() || !files_equal(wallpaper, &target) {
                replace_file(wallpaper, &target)?;
            }
            theme["background"] = Value::String(target.display().to_string());
        }
        let text = serde_json::to_string_pretty(&theme).map_err(io::Error::other)?;
        write_if_changed(
            &login_dir.join("theme.json"),
            format!("{}\n", ascii_json(&text)).as_bytes(),
        )?;
        Ok(())
    })();
    Ok(match result {
        Ok(()) => Vec::new(),
        Err(error) => vec![format!("login screen: {error}")],
    })
}

fn files_under(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    Ok(files)
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            copy_preserving_times(&entry.path(), &target)?;
        }
    }
    Ok(())
}

fn sync_sounds(paths: &Paths, theme_dir: &Path) -> Vec<String> {
    let theme_sounds = theme_dir.join("sounds");
    let result = (|| -> io::Result<()> {
        if !paths.default_sounds.is_dir() {
            if !theme_sounds.is_dir() || !paths.sounds.is_dir() {
                return Ok(());
            }
            copy_tree(&paths.sounds, &paths.default_sounds)?;
        }
        let mut sources: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
        for root in [&paths.default_sounds, &theme_sounds] {
            if !root.is_dir() {
                continue;
            }
            for path in files_under(root)? {
                if let Ok(relative) = path.strip_prefix(root) {
                    sources.insert(relative.to_path_buf(), path);
                }
            }
        }
        for (relative, source) in &sources {
            let target = paths.sounds.join(relative);
            if target.is_file() && files_equal(source, &target) {
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            replace_file(source, &target)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => Vec::new(),
        Err(error) => vec![format!("sounds: {error}")],
    }
}

fn wait_with_timeout(mut child: Child, timeout: Duration) -> io::Result<std::process::Output> {
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let read_all = |stream: Option<Box<dyn io::Read + Send>>| {
        thread::spawn(move || {
            let mut buffer = Vec::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_end(&mut buffer);
            }
            buffer
        })
    };
    let stdout_reader = read_all(stdout.map(|stream| Box::new(stream) as Box<dyn io::Read + Send>));
    let stderr_reader = read_all(stderr.map(|stream| Box::new(stream) as Box<dyn io::Read + Send>));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("timed out after {} seconds", timeout.as_secs()),
            ));
        }
        thread::sleep(Duration::from_millis(5));
    };
    Ok(std::process::Output {
        status,
        stdout: stdout_reader.join().unwrap_or_default(),
        stderr: stderr_reader.join().unwrap_or_default(),
    })
}

fn run_quietly(program: &str, arguments: &[&str]) -> Option<String> {
    let child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let output = match child.and_then(|child| wait_with_timeout(child, COMMAND_TIMEOUT)) {
        Ok(output) => output,
        Err(error) => return Some(error.to_string()),
    };
    if output.status.success() {
        return None;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let message = if stderr.is_empty() { stdout } else { stderr };
    let message = message.trim();
    Some(if message.is_empty() {
        format!("exit code {}", output.status.code().unwrap_or(-1))
    } else {
        message.to_owned()
    })
}

fn command_stdout(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn is_running(process_name: &str) -> bool {
    Command::new("pgrep")
        .args(["-x", process_name])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn reload_apps(palette: &Palette) -> Result<Vec<String>, ThemeError> {
    let mut failures = Vec::new();
    if has_env("HYPRLAND_INSTANCE_SIGNATURE") && which("hyprctl").is_some() {
        if let Some(error) = run_quietly("hyprctl", &["reload"]) {
            failures.push(format!("hyprctl reload: {error}"));
        } else {
            let config_errors = command_stdout("hyprctl", &["configerrors"]);
            if !config_errors.is_empty() && config_errors.to_lowercase() != "no errors" {
                failures.push(format!("hyprland config errors: {config_errors}"));
            }
        }
    }
    for (process_name, signal_name) in [("waybar", "USR2"), ("kitty", "USR1")] {
        if is_running(process_name)
            && let Some(error) =
                run_quietly("pkill", &[&format!("-{signal_name}"), "-x", process_name])
        {
            failures.push(format!("{process_name} reload: {error}"));
        }
    }
    if is_running("mako")
        && which("makoctl").is_some()
        && let Some(error) = run_quietly("makoctl", &["reload"])
    {
        failures.push(format!("makoctl reload: {error}"));
    }
    if which("gsettings").is_some() {
        let scheme = if relative_luminance(get(palette, "background")?)? < 0.18 {
            "prefer-dark"
        } else {
            "prefer-light"
        };
        let current = command_stdout(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "color-scheme"],
        );
        let current = current.trim_matches('\'');
        if !current.is_empty()
            && current != scheme
            && let Some(error) = run_quietly(
                "gsettings",
                &["set", "org.gnome.desktop.interface", "color-scheme", scheme],
            )
        {
            failures.push(format!("gsettings: {error}"));
        }
    }
    Ok(failures)
}

fn process_arguments() -> Vec<(i32, Vec<Vec<u8>>)> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let command_line = fs::read(entry.path().join("cmdline")).ok()?;
            Some((
                pid,
                command_line
                    .split(|&byte| byte == 0)
                    .map(<[u8]>::to_vec)
                    .collect(),
            ))
        })
        .collect()
}

fn basename(argument: &[u8]) -> &[u8] {
    argument
        .rsplit(|&byte| byte == b'/')
        .next()
        .unwrap_or(argument)
}

fn send_signal(pid: i32, signal: &str) {
    let _ = Command::new("kill")
        .args([format!("-{signal}"), pid.to_string()])
        .stderr(Stdio::null())
        .status();
}

fn set_wallpaper(wallpaper: Option<&Path>, palette: &Palette) -> Result<Vec<String>, ThemeError> {
    if !has_env("WAYLAND_DISPLAY") {
        return Ok(Vec::new());
    }
    if which("swaybg").is_none() {
        return Ok(vec![
            "swaybg is not installed, wallpaper not changed".to_owned(),
        ]);
    }
    let command: Vec<String> = match wallpaper {
        Some(wallpaper) => vec![
            "swaybg".into(),
            "-m".into(),
            "fill".into(),
            "-i".into(),
            wallpaper.display().to_string(),
        ],
        None => vec![
            "swaybg".into(),
            "-c".into(),
            get(palette, "background")?.to_owned(),
        ],
    };
    let running: Vec<(i32, Vec<String>)> = process_arguments()
        .into_iter()
        .filter(|(_, arguments)| {
            arguments
                .first()
                .is_some_and(|first| basename(first) == b"swaybg")
        })
        .map(|(pid, arguments)| {
            (
                pid,
                arguments
                    .iter()
                    .filter(|argument| !argument.is_empty())
                    .map(|argument| String::from_utf8_lossy(argument).into_owned())
                    .collect(),
            )
        })
        .collect();
    if running.len() == 1
        && running
            .iter()
            .any(|(_, arguments)| arguments.get(1..) == command.get(1..))
    {
        return Ok(Vec::new());
    }
    let spawned = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let mut new_process = match spawned {
        Ok(child) => child,
        Err(error) => return Ok(vec![format!("swaybg: {error}")]),
    };
    thread::sleep(WALLPAPER_SWAP_DELAY);
    if let Ok(Some(status)) = new_process.try_wait() {
        return Ok(vec![format!(
            "swaybg exited with code {} for {}",
            status.code().unwrap_or(-1),
            command[1..].join(" ")
        )]);
    }
    for (pid, _) in running {
        send_signal(pid, "TERM");
    }
    Ok(Vec::new())
}

fn window_frame_processes(paths: &Paths) -> Vec<i32> {
    let marker = paths.window_frame.display().to_string().into_bytes();
    process_arguments()
        .into_iter()
        .filter(|(_, arguments)| {
            arguments
                .first()
                .is_some_and(|program| program == &marker || basename(program) == b"window-frame")
                || (arguments.len() > 1
                    && basename(&arguments[0]).starts_with(b"python")
                    && basename(&arguments[1]) == b"window_frame.py")
        })
        .map(|(pid, _)| pid)
        .collect()
}

fn sync_window_frame(paths: &Paths, palette: &Palette) -> Result<Vec<String>, ThemeError> {
    let running = window_frame_processes(paths);
    if get(palette, "style")? == "plain" {
        for pid in running {
            send_signal(pid, "TERM");
        }
        return Ok(Vec::new());
    }
    for &pid in &running {
        send_signal(pid, "USR1");
    }
    if !running.is_empty() || !has_env("WAYLAND_DISPLAY") || !paths.window_frame.is_file() {
        return Ok(Vec::new());
    }
    let spawned = Command::new(&paths.window_frame)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    Ok(match spawned {
        Ok(_) => Vec::new(),
        Err(error) => vec![format!("window frame: {error}")],
    })
}

fn start_globe_build(paths: &Paths, name: &str) {
    let builder = paths.config.join("hypr/window-switcher/globe-builder");
    if !builder.is_file() {
        return;
    }
    let _ = Command::new("sh")
        .args(["-c", "sleep 1.5; exec \"$0\" \"$1\""])
        .arg(&builder)
        .arg(name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
}

fn start_theme_transition(paths: &Paths, palette: &Palette) -> Option<Child> {
    if !paths.theme_transition.is_file() || !has_env("WAYLAND_DISPLAY") {
        return None;
    }
    let mut transition = Command::new(&paths.theme_transition)
        .arg(palette.get("accent")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    if let Some(stdout) = transition.stdout.take() {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let _ = BufReader::new(stdout).read_line(&mut line);
            let _ = sender.send(());
        });
        let _ = receiver.recv_timeout(TRANSITION_READY);
    }
    Some(transition)
}

fn finish_theme_transition(transition: Option<Child>) {
    if let Some(mut transition) = transition
        && let Some(mut stdin) = transition.stdin.take()
    {
        let _ = stdin.write_all(b"go\n");
    }
}

fn apply_theme(paths: &Paths, name: &str) -> Result<Vec<String>, ThemeError> {
    let (theme_dir, palette) = load_palette(paths, name)?;
    let wallpaper = find_wallpaper(paths, &theme_dir, &palette);
    let transition = start_theme_transition(paths, &palette);
    let changed = write_theme(paths, name, &palette, wallpaper.as_deref())?;
    check_contrast(&palette)?;
    if wallpaper.is_none() {
        warn(&format!(
            "theme {} has no wallpaper file, using a plain {} background",
            python_repr(name),
            get(&palette, "background")?
        ));
    }
    let mut failures = if changed.is_empty() {
        Vec::new()
    } else {
        reload_apps(&palette)?
    };
    failures.extend(sync_sounds(paths, &theme_dir));
    failures.extend(sync_login_screen(&palette, wallpaper.as_deref())?);
    failures.extend(set_wallpaper(wallpaper.as_deref(), &palette)?);
    failures.extend(sync_window_frame(paths, &palette)?);
    finish_theme_transition(transition);
    start_globe_build(paths, name);
    Ok(failures)
}

fn restore_theme(paths: &Paths) -> Result<Vec<String>, ThemeError> {
    let mut name = current_theme(paths).unwrap_or_else(|| DEFAULT_THEME.to_owned());
    let (theme_dir, palette) = match load_palette(paths, &name) {
        Ok(loaded) => loaded,
        Err(error) if name != DEFAULT_THEME => {
            warn(&format!(
                "{error}, falling back to {}",
                python_repr(DEFAULT_THEME)
            ));
            name = DEFAULT_THEME.to_owned();
            load_palette(paths, &name)?
        }
        Err(error) => return Err(error),
    };
    let wallpaper = find_wallpaper(paths, &theme_dir, &palette);
    write_theme(paths, &name, &palette, wallpaper.as_deref())?;
    let mut failures = sync_sounds(paths, &theme_dir);
    failures.extend(sync_login_screen(&palette, wallpaper.as_deref())?);
    failures.extend(set_wallpaper(wallpaper.as_deref(), &palette)?);
    failures.extend(sync_window_frame(paths, &palette)?);
    Ok(failures)
}

fn send_to_ui_daemon(message: &str) -> bool {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let attempt = || -> io::Result<()> {
        let mut connection = UnixStream::connect(runtime.join("kewl-ui.sock"))?;
        connection.set_write_timeout(Some(DAEMON_TIMEOUT))?;
        connection.write_all(message.as_bytes())
    };
    attempt().is_ok()
}

fn run(arguments: &[String]) -> ExitCode {
    let [option] = arguments else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let paths = Paths::from_environment();
    match option.as_str() {
        "--list" => {
            println!("{}", available_themes(&paths).join("\n"));
            return ExitCode::SUCCESS;
        }
        "--current" => {
            println!("{}", current_theme(&paths).unwrap_or_default());
            return ExitCode::SUCCESS;
        }
        "--menu" => {
            if send_to_ui_daemon("menu") {
                return ExitCode::SUCCESS;
            }
            let error = Command::new(paths.config.join("hypr/theme-switch/theme-picker")).exec();
            warn(&error.to_string());
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    if let Some(parent) = paths.lock_file.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        warn(&error.to_string());
        return ExitCode::FAILURE;
    }
    let lock = match File::create(&paths.lock_file) {
        Ok(lock) => lock,
        Err(error) => {
            warn(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = lock.lock() {
        warn(&error.to_string());
        return ExitCode::FAILURE;
    }
    let (result, applied) = if option == "--restore" {
        (restore_theme(&paths), None)
    } else if option.starts_with('-') {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    } else {
        (apply_theme(&paths, option), Some(option.as_str()))
    };
    drop(lock);
    let failures = match result {
        Ok(failures) => failures,
        Err(error) => {
            warn(&error.0);
            return ExitCode::FAILURE;
        }
    };
    for failure in &failures {
        warn(failure);
    }
    if !failures.is_empty() {
        return ExitCode::FAILURE;
    }
    if let Some(name) = applied {
        println!("theme-switch: applied {}", python_repr(name));
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    run(&arguments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qml_colors_move_alpha_first() {
        assert_eq!(qml_color("#11223344"), "#44112233");
        assert_eq!(qml_color("#112233"), "#112233");
    }

    #[test]
    fn json_is_escaped_like_python() {
        assert_eq!(ascii_json("caf\u{e9}"), "caf\\u00e9");
    }
}
