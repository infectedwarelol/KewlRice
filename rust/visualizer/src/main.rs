use cairo::{Context, Format, ImageSurface};
use gdk_pixbuf::{InterpType, Pixbuf};
use kewl_hypr::request_json;
use serde_json::Value;
use std::env;
use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const BARS_PATH: &str = "/tmp/kewlrice-visualizer.png";
const DISC_PATH: &str = "/tmp/kewlrice-disc.png";
const FALLBACK_ACCENT: &str = "f0a050";
const BAR_COUNT: usize = 5;
const FRAMERATE: u32 = 30;
const FRAME_INTERVAL: f64 = 0.05;
const MAX_LEVEL: u32 = 1000;
const BARS_CANVAS: i32 = 64;
const BAR_WIDTH: f64 = 5.0;
const BAR_GAP: f64 = 7.0;
const MIN_HEIGHT: f64 = BAR_WIDTH;
const SMOOTHING: f64 = 0.35;
const DISC_CANVAS: i32 = 104;
const SECONDS_PER_TURN: f64 = 8.0;
const STATUS_INTERVAL: f64 = 1.0;
const CLOCK_OFFSET: f64 = 1000.0;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
static TEMPORARY_COUNTER: AtomicU64 = AtomicU64::new(0);

extern "C" fn request_stop(_signal: libc::c_int) {
    STOP_REQUESTED.store(true, Ordering::SeqCst);
}

fn install_stop_handlers() {
    let handler: extern "C" fn(libc::c_int) = request_stop;
    unsafe {
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
    }
}

fn cava_config() -> String {
    format!(
        "\n[general]\nbars = {BAR_COUNT}\nframerate = {FRAMERATE}\nsleep_timer = 0\n\n[output]\nmethod = raw\nchannels = mono\nraw_target = /dev/stdout\ndata_format = ascii\nascii_max_range = {MAX_LEVEL}\nbar_delimiter = 59\nframe_delimiter = 10\n\n[smoothing]\nnoise_reduction = 66\nmonstercat = 1\n"
    )
}

fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn config_dir() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"))
                .join(".config")
        })
}

fn run(program: &Path) -> String {
    run_command(Command::new(program))
}

fn run_command(mut command: Command) -> String {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return String::new();
    };
    let mut stdout = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut output = String::new();
        if let Some(stdout) = stdout.as_mut() {
            let _ = stdout.read_to_string(&mut output);
        }
        output
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < COMMAND_TIMEOUT => {
                thread::sleep(Duration::from_millis(5))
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

fn accent_rgb() -> [f64; 3] {
    let text = fs::read_to_string(config_dir().join("waybar/colors.css")).unwrap_or_default();
    let color = text
        .match_indices("@define-color")
        .find_map(|(index, _)| {
            let rest = &text[index + "@define-color".len()..];
            let trimmed = rest.trim_start();
            if trimmed.len() == rest.len() {
                return None;
            }
            let rest = trimmed.strip_prefix("kewl_accent")?;
            let trimmed = rest.trim_start();
            if trimmed.len() == rest.len() {
                return None;
            }
            let digits = trimmed.strip_prefix('#')?.get(..6)?;
            digits
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
                .then(|| digits.to_owned())
        })
        .unwrap_or_else(|| FALLBACK_ACCENT.to_owned());
    [0, 2, 4].map(|index| {
        f64::from(u8::from_str_radix(&color[index..index + 2], 16).unwrap_or(0)) / 255.0
    })
}

fn player_status() -> Option<String> {
    let mut command = Command::new("playerctl");
    command.arg("status");
    let status = run_command(command);
    matches!(status.as_str(), "Playing" | "Paused").then_some(status)
}

fn fullscreen_active() -> bool {
    match request_json("activeworkspace") {
        Ok(workspace) => match workspace.get("hasfullscreen") {
            Some(Value::Bool(state)) => *state,
            Some(Value::Number(number)) => number.as_f64() != Some(0.0),
            _ => false,
        },
        Err(_) => false,
    }
}

fn album_art_path() -> String {
    let output = run(&config_dir().join("waybar/album-art.sh"));
    match output.lines().next() {
        Some(first) if Path::new(first).is_file() => first.to_owned(),
        _ => String::new(),
    }
}

fn load_art(path: &str) -> Option<Pixbuf> {
    if path.is_empty() {
        return None;
    }
    let pixbuf = Pixbuf::from_file(path).ok()?;
    let side = pixbuf.width().min(pixbuf.height());
    if side <= 0 {
        return None;
    }
    let square = pixbuf.new_subpixbuf(
        (pixbuf.width() - side) / 2,
        (pixbuf.height() - side) / 2,
        side,
        side,
    );
    square.scale_simple(DISC_CANVAS, DISC_CANVAS, InterpType::Bilinear)
}

fn premultiply(channel: u8, alpha: u8) -> u8 {
    let product = u32::from(channel) * u32::from(alpha) + 0x80;
    (((product >> 8) + product) >> 8) as u8
}

fn pixbuf_surface(pixbuf: &Pixbuf) -> Option<ImageSurface> {
    let (width, height) = (pixbuf.width(), pixbuf.height());
    let channels = pixbuf.n_channels() as usize;
    let has_alpha = pixbuf.has_alpha();
    let format = if has_alpha {
        Format::ARgb32
    } else {
        Format::Rgb24
    };
    let mut surface = ImageSurface::create(format, width, height).ok()?;
    let source_stride = pixbuf.rowstride() as usize;
    let target_stride = surface.stride() as usize;
    let source = pixbuf.read_pixel_bytes();
    {
        let mut target = surface.data().ok()?;
        for row in 0..height as usize {
            for column in 0..width as usize {
                let input = row * source_stride + column * channels;
                let output = row * target_stride + column * 4;
                let (red, green, blue) = (source[input], source[input + 1], source[input + 2]);
                let pixel = if has_alpha {
                    let alpha = source[input + 3];
                    [
                        premultiply(blue, alpha),
                        premultiply(green, alpha),
                        premultiply(red, alpha),
                        alpha,
                    ]
                } else {
                    [blue, green, red, 0xff]
                };
                let bytes = if cfg!(target_endian = "little") {
                    pixel
                } else {
                    [pixel[3], pixel[2], pixel[1], pixel[0]]
                };
                target[output..output + 4].copy_from_slice(&bytes);
            }
        }
    }
    surface.mark_dirty();
    Some(surface)
}

fn write_png(surface: &ImageSurface, path: &str) {
    let target = Path::new(path);
    let directory = target.parent().unwrap_or_else(|| Path::new("/tmp"));
    let temporary = directory.join(format!(
        ".kewlrice-{}-{}.png",
        std::process::id(),
        TEMPORARY_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let written = File::create(&temporary)
        .map_err(|error| error.to_string())
        .and_then(|mut file| {
            surface
                .write_to_png(&mut file)
                .map_err(|error| error.to_string())
        });
    if written.is_err() || fs::rename(&temporary, target).is_err() {
        let _ = fs::remove_file(&temporary);
    }
}

fn rounded_bar(context: &Context, x: f64, y: f64, width: f64, height: f64) {
    let radius = width / 2.0;
    context.new_sub_path();
    context.arc(x + radius, y + radius, radius, PI, 0.0);
    context.arc(x + radius, y + height - radius, radius, 0.0, PI);
    context.close_path();
}

fn render_bars(levels: &[f64; BAR_COUNT], color: [f64; 3]) -> Result<(), cairo::Error> {
    let surface = ImageSurface::create(Format::ARgb32, BARS_CANVAS, BARS_CANVAS)?;
    {
        let context = Context::new(&surface)?;
        context.set_source_rgb(color[0], color[1], color[2]);
        let canvas = f64::from(BARS_CANVAS);
        let total_width = BAR_COUNT as f64 * BAR_WIDTH + (BAR_COUNT as f64 - 1.0) * BAR_GAP;
        let start_x = (canvas - total_width) / 2.0;
        for (index, level) in levels.iter().enumerate() {
            let height = MIN_HEIGHT.max(level * canvas * 0.9);
            rounded_bar(
                &context,
                start_x + index as f64 * (BAR_WIDTH + BAR_GAP),
                (canvas - height) / 2.0,
                BAR_WIDTH,
                height,
            );
        }
        context.fill()?;
    }
    write_png(&surface, BARS_PATH);
    Ok(())
}

fn render_disc(
    art: Option<&ImageSurface>,
    angle: f64,
    color: [f64; 3],
) -> Result<(), cairo::Error> {
    let surface = ImageSurface::create(Format::ARgb32, DISC_CANVAS, DISC_CANVAS)?;
    {
        let context = Context::new(&surface)?;
        let center = f64::from(DISC_CANVAS) / 2.0;
        context.translate(center, center);
        context.rotate(angle);
        context.arc(0.0, 0.0, center, 0.0, 2.0 * PI);
        context.clip();
        match art {
            Some(art) => context.set_source_surface(
                art,
                -f64::from(art.width()) / 2.0,
                -f64::from(art.height()) / 2.0,
            )?,
            None => context.set_source_rgb(color[0], color[1], color[2]),
        }
        context.paint()?;
    }
    write_png(&surface, DISC_PATH);
    Ok(())
}

fn parse(line: &str) -> Option<[f64; BAR_COUNT]> {
    let values: Vec<f64> = line
        .trim()
        .split(';')
        .filter(|part| !part.is_empty() && part.chars().all(|character| character.is_numeric()))
        .filter_map(|part| part.parse::<u64>().ok())
        .map(|value| value.min(u64::from(MAX_LEVEL)) as f64 / f64::from(MAX_LEVEL))
        .collect();
    values.try_into().ok()
}

fn clear() {
    let _ = fs::remove_file(BARS_PATH);
    let _ = fs::remove_file(DISC_PATH);
}

fn stop(cava: &mut Child) -> ExitCode {
    let _ = Command::new("kill")
        .args(["-TERM", &cava.id().to_string()])
        .status();
    clear();
    ExitCode::SUCCESS
}

fn art_surface(path: &str) -> Option<ImageSurface> {
    load_art(path).as_ref().and_then(pixbuf_surface)
}

fn run_visualizer() -> io::Result<ExitCode> {
    let lock = File::create(runtime_dir().join("kewl-visualizer.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(ExitCode::SUCCESS);
    }
    let config_path = runtime_dir().join("kewl-visualizer-cava.conf");
    fs::write(&config_path, cava_config())?;
    let mut cava = Command::new("cava")
        .arg("-p")
        .arg(&config_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    install_stop_handlers();
    let stdout = cava
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("cava has no output"))?;
    let mut color = accent_rgb();
    let mut smoothed = [0.0f64; BAR_COUNT];
    let mut status = player_status();
    let mut fullscreen = fullscreen_active();
    let mut art_path = if status.is_some() {
        album_art_path()
    } else {
        String::new()
    };
    let mut art = art_surface(&art_path);
    let mut angle = 0.0f64;
    let clock = Instant::now();
    let mut last_status_check = CLOCK_OFFSET + clock.elapsed().as_secs_f64();
    let mut last_frame = 0.0f64;
    if status.is_none() {
        clear();
    }
    for line in BufReader::new(stdout).lines() {
        if STOP_REQUESTED.load(Ordering::SeqCst) {
            return Ok(stop(&mut cava));
        }
        let Ok(line) = line else {
            break;
        };
        let now = CLOCK_OFFSET + clock.elapsed().as_secs_f64();
        if now - last_status_check >= STATUS_INTERVAL {
            last_status_check = now;
            let previous_status = status.take();
            status = player_status();
            fullscreen = fullscreen_active();
            color = accent_rgb();
            if status.is_none() {
                if previous_status.is_some() {
                    clear();
                }
                art_path.clear();
                art = None;
            } else {
                let current_path = album_art_path();
                if current_path != art_path {
                    art = art_surface(&current_path);
                    art_path = current_path;
                }
            }
        }
        if let Some(levels) = parse(&line) {
            for (previous, target) in smoothed.iter_mut().zip(levels) {
                *previous += (target - *previous) * (1.0 - SMOOTHING);
            }
        }
        if status.is_none() || fullscreen {
            last_frame = 0.0;
            continue;
        }
        if now - last_frame < FRAME_INTERVAL {
            continue;
        }
        if status.as_deref() == Some("Playing") && last_frame != 0.0 {
            angle = (angle + (now - last_frame) * 2.0 * PI / SECONDS_PER_TURN).rem_euclid(2.0 * PI);
        }
        last_frame = now;
        let _ = render_bars(&smoothed, color);
        let _ = render_disc(art.as_ref(), angle, color);
    }
    if STOP_REQUESTED.load(Ordering::SeqCst) {
        return Ok(stop(&mut cava));
    }
    clear();
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run_visualizer().unwrap_or_else(|error| {
        eprintln!("visualizer: {error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_python_rendering() {
        let Ok(directory) = env::var("VISUALIZER_REFERENCE") else {
            return;
        };
        let art = art_surface(&format!("{directory}/art.png"));
        assert!(render_bars(&[0.1, 0.5, 0.93, 0.0, 1.0], [0.94, 0.63, 0.31]).is_ok());
        assert!(render_disc(art.as_ref(), 1.234, [0.94, 0.63, 0.31]).is_ok());
        assert_eq!(
            fs::read(BARS_PATH).ok(),
            fs::read(format!("{directory}/bars.png")).ok()
        );
        assert_eq!(
            fs::read(DISC_PATH).ok(),
            fs::read(format!("{directory}/disc.png")).ok()
        );
    }

    #[test]
    fn cava_lines_parse_like_python() {
        assert_eq!(
            parse("0;500;1000;2000;1;\n"),
            Some([0.0, 0.5, 1.0, 1.0, 0.001])
        );
        assert_eq!(parse("1;2;3"), None);
    }
}
