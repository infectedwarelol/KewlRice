use std::env;
use std::f64::consts::PI;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_LOGO_RGB: &str = "208;144;255";
const RESET: &str = "\x1b[0m";
const GAP: usize = 4;
const TURNS: f64 = 2.0;
const DURATION_SECONDS: f64 = 2.5;
const MIN_INFO_WIDTH: i64 = 20;
const FPS: f64 = 40.0;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_interrupt(_signal: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

fn install_interrupt_handler() {
    let handler: extern "C" fn(libc::c_int) = on_interrupt;
    unsafe {
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
    }
}

fn script_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .unwrap_or_default()
}

fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn is_valid_rgb(text: &str) -> bool {
    let parts: Vec<&str> = text.split(';').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            (1..=3).contains(&part.len())
                && part.chars().all(|character| character.is_numeric())
                && part.parse::<u32>().is_ok_and(|value| value <= 255)
        })
}

fn logo_color() -> String {
    let rgb = fs::read_to_string(script_dir().join("logo-color"))
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    let rgb = if is_valid_rgb(&rgb) {
        rgb.as_str()
    } else {
        DEFAULT_LOGO_RGB
    };
    format!("\x1b[1;38;2;{rgb}m")
}

fn fastfetch(arguments: &[&str]) -> String {
    Command::new("fastfetch")
        .args(["--pipe", "false"])
        .args(arguments)
        .stderr(Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

fn ansi_length(characters: &[char], start: usize) -> Option<usize> {
    if characters.get(start) != Some(&'\x1b') || characters.get(start + 1) != Some(&'[') {
        return None;
    }
    let mut index = start + 2;
    while characters
        .get(index)
        .is_some_and(|character| character.is_ascii_digit() || *character == ';')
    {
        index += 1;
    }
    (characters.get(index) == Some(&'m')).then_some(index + 1 - start)
}

fn strip_ansi(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        if let Some(length) = ansi_length(&characters, index) {
            index += length;
            continue;
        }
        output.push(characters[index]);
        index += 1;
    }
    output
}

fn truncate(text: &str, limit: i64) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut output: Vec<String> = Vec::new();
    let mut visible: Vec<usize> = Vec::new();
    let mut index = 0;
    while index < characters.len() {
        if let Some(length) = ansi_length(&characters, index) {
            output.push(characters[index..index + length].iter().collect());
            index += length;
            continue;
        }
        if visible.len() as i64 == limit {
            if let Some(&last) = visible.last() {
                output[last] = "\u{2026}".to_owned();
            }
            break;
        }
        visible.push(output.len());
        output.push(characters[index].to_string());
        index += 1;
    }
    output.concat()
}

fn mirror(character: char) -> char {
    match character {
        '/' => '\\',
        '\\' => '/',
        '(' => ')',
        ')' => '(',
        '<' => '>',
        '>' => '<',
        '[' => ']',
        ']' => '[',
        other => other,
    }
}

fn spun_line(line: &[char], width: usize, cos_angle: f64) -> String {
    let center = (width as f64 - 1.0) / 2.0;
    let mut cells = vec![' '; width];
    for (x, &character) in line.iter().enumerate() {
        if character == ' ' {
            continue;
        }
        let position = (center + (x as f64 - center) * cos_angle).round_ties_even();
        if position >= 0.0 && (position as usize) < width {
            cells[position as usize] = if cos_angle < 0.0 {
                mirror(character)
            } else {
                character
            };
        }
    }
    cells.into_iter().collect()
}

fn frame(
    color: &str,
    logo: &[Vec<char>],
    width: usize,
    info: &[String],
    rows: usize,
    cos_angle: f64,
) -> String {
    let mut lines = Vec::with_capacity(rows);
    for row in 0..rows {
        let left = match logo.get(row) {
            Some(line) => spun_line(line, width, cos_angle),
            None => " ".repeat(width),
        };
        let right = info.get(row).map_or("", String::as_str);
        lines.push(format!(
            "{color}{left}{RESET}{}{right}{RESET}\x1b[K",
            " ".repeat(GAP)
        ));
    }
    lines.join("\n")
}

fn python_splitlines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let is_break = matches!(
            character,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            current.push(character);
            continue;
        }
        if character == '\r' && characters.peek() == Some(&'\n') {
            characters.next();
        }
        lines.push(std::mem::take(&mut current));
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn load_logo() -> (Vec<Vec<char>>, usize) {
    let mut logo: Vec<Vec<char>> = python_splitlines(&fastfetch(&["--structure", " "]))
        .iter()
        .map(|line| strip_ansi(line).trim_end().chars().collect::<Vec<char>>())
        .filter(|line| line.iter().any(|character| !character.is_whitespace()))
        .collect();
    if logo.is_empty() {
        logo.push(Vec::new());
    }
    let width = logo.iter().map(Vec::len).max().unwrap_or(0);
    for line in &mut logo {
        line.resize(width, ' ');
    }
    (logo, width)
}

fn environment_size(name: &str) -> Option<i64> {
    env::var(name)
        .ok()?
        .parse()
        .ok()
        .filter(|value: &i64| *value > 0)
}

fn terminal_size() -> (i64, i64) {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let result = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    if result == 0 {
        return (i64::from(size.ws_col), i64::from(size.ws_row));
    }
    (
        environment_size("COLUMNS").unwrap_or(80),
        environment_size("LINES").unwrap_or(24),
    )
}

fn ease_out(progress: f64) -> f64 {
    1.0 - (1.0 - progress).powi(3)
}

fn exec_plain_fastfetch() -> io::Error {
    Command::new("fastfetch").exec()
}

fn start_sound() -> Option<Child> {
    let candidates = [
        home().join(".config/hypr/sounds/spin.wav"),
        script_dir().join("spin.wav"),
    ];
    let sound = candidates.into_iter().find(|path| path.exists())?;
    Command::new("pw-play")
        .arg(sound)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()
}

fn main() -> io::Result<()> {
    if !io::stdout().is_terminal() {
        return Err(exec_plain_fastfetch());
    }
    let info_text = match env::args().nth(1) {
        Some(text) => text,
        None => fastfetch(&["--logo", "none"]),
    };
    let info = python_splitlines(&info_text);
    let (columns, lines) = terminal_size();
    let (logo, width) = load_logo();
    if columns < width as i64 || lines < logo.len() as i64 + 2 {
        return Err(exec_plain_fastfetch());
    }
    let color = logo_color();
    let rows = logo.len();
    install_interrupt_handler();
    let mut output = io::stdout().lock();
    output.write_all(b"\x1b[?25l")?;
    let mut first = true;
    let mut sound = start_sound();
    let start = Instant::now();
    loop {
        if INTERRUPTED.load(Ordering::SeqCst) {
            break;
        }
        let progress = (start.elapsed().as_secs_f64() / DURATION_SECONDS).min(1.0);
        let angle = ease_out(progress) * TURNS * 2.0 * PI;
        if !first {
            write!(output, "\x1b[{}A\r", rows as i64 - 1)?;
        }
        output.write_all(frame(&color, &logo, width, &[], rows, angle.cos()).as_bytes())?;
        output.flush()?;
        first = false;
        if progress >= 1.0 {
            break;
        }
        thread::sleep(Duration::from_secs_f64(1.0 / FPS));
    }
    if INTERRUPTED.load(Ordering::SeqCst)
        && let Some(sound) = sound.as_mut()
        && matches!(sound.try_wait(), Ok(None))
    {
        let _ = Command::new("kill")
            .args(["-TERM", &sound.id().to_string()])
            .status();
    }
    let (columns, _) = terminal_size();
    let room = columns - width as i64 - GAP as i64 - 1;
    let beside = room >= MIN_INFO_WIDTH;
    let final_info: Vec<String> = if beside {
        info.iter().map(|line| truncate(line, room)).collect()
    } else {
        Vec::new()
    };
    if !first {
        write!(output, "\x1b[{}A\r", rows as i64 - 1)?;
    }
    output.write_all(
        frame(
            &color,
            &logo,
            width,
            &final_info,
            rows.max(final_info.len()),
            1.0,
        )
        .as_bytes(),
    )?;
    output.write_all(b"\n\x1b[?25h")?;
    if !beside {
        write!(output, "\n{}{RESET}\n", info.join("\n"))?;
    }
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_matches_python() {
        assert_eq!(truncate("\x1b[1mabcdef\x1b[0m", 3), "\x1b[1mab\u{2026}");
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(truncate("abc", 0), "");
    }

    #[test]
    fn spinning_mirrors_when_flipped() {
        let line: Vec<char> = "/ab(".chars().collect();
        assert_eq!(spun_line(&line, 4, 1.0), "/ab(");
        assert_eq!(spun_line(&line, 4, -1.0), ")ba\\");
    }
}
