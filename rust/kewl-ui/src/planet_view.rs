use atk::prelude::*;
use cairo::{
    Antialias, Context, Extend, Filter, FontOptions, FontSlant, FontWeight, Format, HintMetrics,
    HintStyle, ImageSurface, LinearGradient, Matrix, Operator, RadialGradient, SurfacePattern,
};
use chrono::Timelike;
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use globe_render::{
    GlobeParams, globe_bind, globe_grade, globe_prepare, globe_render, mip_chain_texels,
};
use gtk::prelude::*;
use gtk_layer_shell::{KeyboardMode, LayerShell};
use kewl_gtk::Rgb;
use kewl_hypr::python_random::MersenneTwister;
use kewl_hypr::sha1::sha1_hex;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use theme_switch::{DEFAULT_THEME, Paths, current_theme, load_palette};

const FALLBACK_COLORS: [(&str, &str); 6] = [
    ("background", "#2c0809"),
    ("foreground", "#f3e6e4"),
    ("surface", "#460f11"),
    ("primary", "#800020"),
    ("secondary", "#893f45"),
    ("accent", "#c06a73"),
];
const GLOBE_COLOR_KEYS: [&str; 4] = ["background", "foreground", "primary", "accent"];
const GLOBE_BUILD_VERSION: u32 = 8;
const RUNTIME_WIDTH: i32 = 2048;
const RUNTIME_HEIGHT: i32 = 1024;
const LAYER_NAMES: [&str; 2] = ["color.mip", "surface.mip"];
const MAC_ICON_THEMES: [&str; 2] = ["WhiteSur-dark", "WhiteSur"];
const FALLBACK_ICON: &str = "application-x-executable";
const ICON_PIXELS: i32 = 192;
const ICON_CACHE_LIMIT: usize = 200;
const MAX_ICON_SIZE: f64 = 68.0;
const MIN_ICON_SIZE: f64 = 40.0;
const SELECTED_GROWTH: f64 = 0.3;
const APP_SPACING_DEGREES: f64 = 40.0;
const APP_LATITUDES: [f64; 12] = [
    14.0, -4.0, 28.0, 6.0, 22.0, -10.0, 16.0, 0.0, 32.0, 10.0, 24.0, -2.0,
];
const GLOBE_PITCH: f64 = 14.0;
const MAX_GLOBE_SIZE: f64 = 480.0;
const LABEL_SPACE: f64 = 110.0;
const HALO_EXTENT: f64 = 1.16;
const DAWN_ORANGE: Rgb = [1.0, 0.58, 0.3];
const DAY_WARMTH: Rgb = [1.0, 0.96, 0.9];
const WHITE: Rgb = [1.0, 1.0, 1.0];
const BLACK: Rgb = [0.0, 0.0, 0.0];
const CITY_WARMTH: Rgb = [1.0, 0.78, 0.5];
const FONT: &str = "Noto Sans";
const BASE_FONT_POINTS: f64 = 10.0;
const YAW_FREQUENCY: f64 = 11.0;
const SCALE_FREQUENCY: f64 = 16.0;
const OPEN_FREQUENCY: f64 = 15.0;
const MAX_OVERSHOOT_DEGREES: f64 = 2.0;
const MAX_FRAME_SECONDS: f64 = 0.05;
const OPEN_SCALE: f64 = 0.92;
const OPEN_FADE_SECONDS: f64 = 0.18;
const CLOSE_SCALE: f64 = 1.04;
const CLOSE_SECONDS: f64 = 0.12;
const IDLE_DELAY_SECONDS: f64 = 1.5;
const IDLE_DEGREES_PER_SECOND: f64 = 2.0;
const CLOUD_SPEED_RATIO: f64 = 1.15;
const CLOUD_DRIFT_DEGREES_PER_SECOND: f64 = 0.8;
const READY_POLL_SECONDS: f64 = 0.5;
const REDRAW_PIXELS: f64 = 0.15;
const BACKDROP_ALPHA: f64 = 0.42;
const VIGNETTE_ALPHA: f64 = 0.35;
const STAR_LAYERS: [StarLayer; 3] = [
    StarLayer {
        tile: 512.0,
        count: 150,
        smallest: 0.35,
        largest: 0.7,
        brightness: 0.45,
        factor: 0.02,
        glints: 0,
    },
    StarLayer {
        tile: 640.0,
        count: 70,
        smallest: 0.5,
        largest: 1.0,
        brightness: 0.65,
        factor: 0.05,
        glints: 2,
    },
    StarLayer {
        tile: 768.0,
        count: 26,
        smallest: 0.8,
        largest: 1.5,
        brightness: 0.9,
        factor: 0.1,
        glints: 4,
    },
];
const NEBULA_SEED: u64 = 11;
const NEBULA_DOWNSCALE: f64 = 8.0;
const STAR_SEED: u64 = 23;
const EXPOSURE: f32 = 1.0;
const BLOOM_THRESHOLD: f32 = 0.35;
const BLOOM_STRENGTH: f32 = 0.35;
const GRAIN_AMOUNT: f32 = 1.4;

type DrawResult<T = ()> = Result<T, cairo::Error>;
pub type Commit = Box<dyn FnOnce(usize) + Send>;

struct StarLayer {
    tile: f64,
    count: usize,
    smallest: f64,
    largest: f64,
    brightness: f64,
    factor: f64,
    glints: usize,
}

struct Lighting {
    key: Rgb,
    intensity: f64,
    warmth: f64,
}

fn lighting(time_of_day: &str) -> Lighting {
    let (key, intensity, warmth) = match time_of_day {
        "dawn" => ([1.0, 0.76, 0.52], 1.5, 1.0),
        "dusk" => ([1.0, 0.72, 0.48], 1.5, 1.0),
        "night" => ([0.72, 0.8, 1.0], 1.0, 0.5),
        _ => ([1.0, 0.96, 0.9], 1.6, 0.35),
    };
    Lighting {
        key,
        intensity,
        warmth,
    }
}

fn mix(first: Rgb, second: Rgb, amount: f64) -> Rgb {
    [0, 1, 2].map(|index| first[index] + (second[index] - first[index]) * amount)
}

fn linear(color: Rgb) -> Rgb {
    color.map(|value| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn scaled(color: Rgb, amount: f64) -> Rgb {
    color.map(|value| value * amount)
}

fn as_f32(color: Rgb) -> [f32; 3] {
    color.map(|value| value as f32)
}

fn luminance(color: Rgb) -> f64 {
    let [red, green, blue] = linear(color);
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn wrap_degrees(value: f64) -> f64 {
    (value + 180.0).rem_euclid(360.0) - 180.0
}

fn spring(error: f64, velocity: f64, frequency: f64, elapsed: f64) -> (f64, f64) {
    let decay = (-frequency * elapsed).exp();
    let pull = velocity + frequency * error;
    (
        (error + pull * elapsed) * decay,
        (velocity - frequency * pull * elapsed) * decay,
    )
}

fn ease_out(progress: f64) -> f64 {
    1.0 - (1.0 - progress).powi(3)
}

fn python_round(value: f64) -> f64 {
    value.round_ties_even()
}

fn is_python_lower(text: &str) -> bool {
    let mut cased = false;
    for character in text.chars() {
        if character.is_uppercase() {
            return false;
        }
        if character.is_lowercase() {
            cased = true;
        }
    }
    cased
}

fn pretty_app_name(window_class: &str) -> String {
    let class = if window_class.is_empty() {
        "App"
    } else {
        window_class
    };
    let last = class.rsplit('.').next().unwrap_or_default();
    let name = last.replace(['-', '_'], " ");
    let name = name.trim();
    if is_python_lower(name) {
        kewl_gtk::title_case(name)
    } else if name.is_empty() {
        "App".to_owned()
    } else {
        name.to_owned()
    }
}

fn window_text(window: &Value, key: &str) -> String {
    window
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn squircle_path(cr: &Context, x: f64, y: f64, size: f64) {
    let radius = size * 0.2237;
    cr.new_sub_path();
    cr.arc(x + size - radius, y + radius, radius, -PI / 2.0, 0.0);
    cr.arc(x + size - radius, y + size - radius, radius, 0.0, PI / 2.0);
    cr.arc(x + radius, y + size - radius, radius, PI / 2.0, PI);
    cr.arc(x + radius, y + radius, radius, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn monitor_scale() -> f64 {
    let Some(display) = gdk::Display::default() else {
        return 1.0;
    };
    display
        .primary_monitor()
        .or_else(|| display.monitor(0))
        .map_or(1.0, |monitor| f64::from(monitor.scale_factor()))
}

fn device_surface(width: f64, height: f64, scale: f64) -> DrawResult<ImageSurface> {
    let surface = ImageSurface::create(
        Format::ARgb32,
        ((width * scale).ceil() as i32).max(1),
        ((height * scale).ceil() as i32).max(1),
    )?;
    surface.set_device_scale(scale, scale);
    Ok(surface)
}

fn paint_alpha(cr: &Context, alpha: f64) -> DrawResult {
    if alpha >= 0.999 {
        cr.paint()
    } else {
        cr.paint_with_alpha(alpha)
    }
}

fn stop_rgba(pattern: &cairo::Gradient, offset: f64, color: Rgb, alpha: f64) {
    pattern.add_color_stop_rgba(offset, color[0], color[1], color[2], alpha);
}

fn stop_rgb(pattern: &cairo::Gradient, offset: f64, color: Rgb) {
    pattern.add_color_stop_rgb(offset, color[0], color[1], color[2]);
}

fn cache_root() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| kewl_gtk::home().join(".cache"))
        .join("kewlrice")
}

fn icon_cache_dir() -> PathBuf {
    cache_root().join("switcher-icons")
}

fn random_seed() -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    (nanos as u32) ^ ((nanos >> 32) as u32) ^ std::process::id().rotate_left(16)
}

struct Theme {
    hex: HashMap<&'static str, String>,
    background: Rgb,
    foreground: Rgb,
    primary: Rgb,
    secondary: Rgb,
    accent: Rgb,
}

impl Theme {
    fn from_hex(hex: HashMap<&'static str, String>) -> Option<Self> {
        let color = |key: &str| hex.get(key).and_then(|value| kewl_gtk::hex_to_rgb(value));
        Some(Theme {
            background: color("background")?,
            foreground: color("foreground")?,
            primary: color("primary")?,
            secondary: color("secondary")?,
            accent: color("accent")?,
            hex,
        })
    }

    fn fallback() -> Self {
        let hex = FALLBACK_COLORS
            .iter()
            .map(|(key, value)| (*key, (*value).to_owned()))
            .collect();
        Theme::from_hex(hex).unwrap_or_else(|| unreachable!("fallback colors are valid"))
    }

    fn load_active() -> (Self, String) {
        let paths = Paths::from_environment();
        let name = current_theme(&paths)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| DEFAULT_THEME.to_owned());
        let Ok((_, palette)) = load_palette(&paths, &name) else {
            return (Theme::fallback(), "default".to_owned());
        };
        let hex = FALLBACK_COLORS
            .iter()
            .map(|(key, value)| {
                let chosen = palette.get(*key).map_or(*value, String::as_str);
                (*key, chosen.to_owned())
            })
            .collect();
        match Theme::from_hex(hex) {
            Some(theme) => (theme, name),
            None => (Theme::fallback(), "default".to_owned()),
        }
    }

    fn globe_directory(&self) -> PathBuf {
        let lowered: Vec<String> = GLOBE_COLOR_KEYS
            .iter()
            .map(|key| {
                let value = self.hex.get(key).map_or("", String::as_str).to_lowercase();
                serde_json::to_string(&value).unwrap_or_default()
            })
            .collect();
        let payload = format!(
            "[{GLOBE_BUILD_VERSION}, {RUNTIME_WIDTH}, {RUNTIME_HEIGHT}, [{}]]",
            lowered.join(", ")
        );
        cache_root()
            .join("globe")
            .join(&sha1_hex(payload.as_bytes())[..16])
    }
}

struct Sky {
    time_of_day: &'static str,
    light: [f64; 3],
}

impl Sky {
    fn now() -> Self {
        let now = chrono::Local::now();
        let hour = f64::from(now.hour()) + f64::from(now.minute()) / 60.0;
        let time_of_day = if !(5.0..20.0).contains(&hour) {
            "night"
        } else if hour < 7.0 {
            "dawn"
        } else if hour >= 17.0 {
            "dusk"
        } else {
            "day"
        };
        let angle = 2.0 * PI * (hour - 13.5) / 24.0;
        let x = angle.sin();
        let y = 0.35 + 0.15 * angle.cos().max(0.0);
        let z = angle.cos();
        let length = (x * x + y * y + z * z).sqrt();
        Sky {
            time_of_day,
            light: [x / length, y / length, z / length],
        }
    }
}

fn mip_bytes() -> u64 {
    mip_chain_texels(RUNTIME_WIDTH, RUNTIME_HEIGHT) as u64 * 4
}

fn globe_is_ready(directory: &Path) -> bool {
    directory.join("ready").is_file()
        && LAYER_NAMES.iter().all(|name| {
            fs::metadata(directory.join(name))
                .is_ok_and(|metadata| metadata.len() == mip_bytes())
        })
}

fn geodata_available() -> bool {
    let geodata = cache_root().join("geodata");
    geodata.join("ne_50m_land.geojson").is_file()
        && geodata
            .join("ne_50m_populated_places_simple.geojson")
            .is_file()
}

fn read_layer(path: &Path) -> Option<Vec<u32>> {
    let mut file = File::open(path).ok()?;
    if file.metadata().ok()?.len() != mip_bytes() {
        return None;
    }
    let mut texels = vec![0u32; mip_chain_texels(RUNTIME_WIDTH, RUNTIME_HEIGHT)];
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(texels.as_mut_ptr().cast::<u8>(), texels.len() * 4)
    };
    file.read_exact(bytes).ok()?;
    Some(texels)
}

fn start_globe_build(name: &str) {
    let builder = kewl_gtk::hypr_dir()
        .join("window-switcher")
        .join("globe-builder");
    let spawned = Command::new(builder)
        .arg(name)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    if let Ok(mut child) = spawned {
        thread::spawn(move || child.wait());
    }
}

struct GlobeRenderer {
    ready: bool,
    waiting: bool,
    next_poll: f64,
    directory: PathBuf,
    layers: Vec<Vec<u32>>,
    params: GlobeParams,
    size: i32,
    radius: f32,
    u: Vec<f32>,
    v: Vec<f32>,
    lod: Vec<f32>,
    bright: Vec<u32>,
    bloom_accumulator: Vec<f32>,
    bloom_scratch: Vec<f32>,
    bloom: Vec<f32>,
    surface: Option<ImageSurface>,
}

impl GlobeRenderer {
    fn new(theme: &Theme, theme_name: &str) -> Self {
        let mut globe = GlobeRenderer {
            ready: false,
            waiting: false,
            next_poll: 0.0,
            directory: theme.globe_directory(),
            layers: Vec::new(),
            params: GlobeParams::default(),
            size: 0,
            radius: 0.0,
            u: Vec::new(),
            v: Vec::new(),
            lod: Vec::new(),
            bright: Vec::new(),
            bloom_accumulator: Vec::new(),
            bloom_scratch: Vec::new(),
            bloom: Vec::new(),
            surface: None,
        };
        if !globe.load() && geodata_available() {
            start_globe_build(theme_name);
            globe.waiting = true;
        }
        globe
    }

    fn load(&mut self) -> bool {
        if !globe_is_ready(&self.directory) {
            return false;
        }
        let layers: Option<Vec<Vec<u32>>> = LAYER_NAMES
            .iter()
            .map(|name| read_layer(&self.directory.join(name)))
            .collect();
        let Some(layers) = layers else {
            return false;
        };
        self.layers = layers;
        unsafe {
            globe_bind(
                self.layers[0].as_ptr(),
                self.layers[1].as_ptr(),
                RUNTIME_WIDTH,
                RUNTIME_HEIGHT,
            );
        }
        self.ready = true;
        self.waiting = false;
        true
    }

    fn poll(&mut self, now: f64) -> bool {
        if self.ready || !self.waiting || now < self.next_poll {
            return false;
        }
        self.next_poll = now + READY_POLL_SECONDS;
        self.load()
    }

    fn set_scene(&mut self, theme: &Theme, sky: &Sky) {
        let light = lighting(sky.time_of_day);
        let params = &mut self.params;
        params.light = as_f32(sky.light);
        params.key_color = as_f32(scaled(light.key, light.intensity));
        params.rim_color = as_f32(scaled(linear(mix(theme.accent, WHITE, 0.4)), 0.9));
        params.sky_ambient = as_f32(scaled(
            linear(mix(theme.background, theme.accent, 0.35)),
            0.35,
        ));
        params.ground_ambient = as_f32(scaled(linear(theme.background), 0.12));
        params.atmosphere_lit = as_f32(linear(mix(theme.accent, WHITE, 0.15)));
        params.atmosphere_dark = as_f32(scaled(
            linear(mix(theme.background, theme.primary, 0.5)),
            0.6,
        ));
        params.emissive_color = as_f32(scaled(linear(mix(theme.accent, CITY_WARMTH, 0.6)), 1.6));
        params.cloud_color = as_f32(scaled(linear(mix(theme.foreground, WHITE, 0.5)), 0.85));
        params.warm_color = as_f32(linear(DAWN_ORANGE));
        params.warm_amount = light.warmth as f32;
        params.bump = (0.35
            + 0.65 * (1.0f64).min((luminance(theme.primary) - luminance(theme.background)).abs() * 3.0))
            as f32;
        params.pitch_degrees = GLOBE_PITCH as f32;
        params.exposure = EXPOSURE;
        params.bloom_threshold = BLOOM_THRESHOLD;
        params.bloom_strength = BLOOM_STRENGTH;
        params.grain_amount = GRAIN_AMOUNT;
        params.halo_extent = HALO_EXTENT as f32;
        params.grain_seed = random_seed();
        let average = theme.primary.iter().sum::<f64>() / 3.0;
        let gamma = theme
            .primary
            .map(|value| (1.0 - 0.08 * (value - average)) as f32);
        let lift = as_f32(scaled(theme.background, 0.03));
        unsafe { globe_grade(gamma.as_ptr(), lift.as_ptr()) };
    }

    fn prepare(&mut self, size: i32, radius: f64) -> DrawResult {
        if !self.ready || size == self.size || size <= 0 {
            return Ok(());
        }
        let count = (size * size) as usize;
        let quarter = ((size + 3) / 4) as usize;
        let bloom_len = quarter * quarter * 3;
        self.surface = Some(ImageSurface::create(Format::ARgb32, size, size)?);
        self.size = size;
        self.radius = radius as f32;
        self.u = vec![0.0; count];
        self.v = vec![0.0; count];
        self.lod = vec![0.0; count];
        self.bloom_accumulator = vec![0.0; bloom_len];
        self.bloom_scratch = vec![0.0; bloom_len];
        self.bloom = vec![0.0; bloom_len];
        self.bright = vec![0; count];
        unsafe {
            globe_prepare(
                size,
                self.radius,
                GLOBE_PITCH,
                RUNTIME_WIDTH,
                RUNTIME_HEIGHT,
                self.u.as_mut_ptr(),
                self.v.as_mut_ptr(),
                self.lod.as_mut_ptr(),
            );
        }
        Ok(())
    }

    fn render(&mut self, yaw: f64, cloud_yaw: f64) -> Option<&ImageSurface> {
        let surface = self.surface.as_ref()?;
        self.params.shift = (yaw.rem_euclid(360.0) / 360.0 * f64::from(RUNTIME_WIDTH)) as f32;
        self.params.cloud_shift =
            (cloud_yaw.rem_euclid(360.0) / 360.0 * f64::from(RUNTIME_WIDTH)) as f32;
        surface.flush();
        let output = unsafe { cairo::ffi::cairo_image_surface_get_data(surface.to_raw_none()) };
        if output.is_null() {
            return None;
        }
        unsafe {
            globe_render(
                &self.params,
                self.u.as_ptr(),
                self.v.as_ptr(),
                self.lod.as_ptr(),
                self.size,
                self.radius,
                output.cast::<u32>(),
                surface.stride(),
                self.bright.as_mut_ptr(),
                self.bloom_accumulator.as_mut_ptr(),
                self.bloom_scratch.as_mut_ptr(),
                self.bloom.as_mut_ptr(),
            );
        }
        surface.mark_dirty();
        Some(surface)
    }

    fn close(&mut self) {
        if !self.layers.is_empty() {
            unsafe { globe_bind(std::ptr::null(), std::ptr::null(), 0, 0) };
        }
        self.ready = false;
        self.surface = None;
        self.layers = Vec::new();
        self.u = Vec::new();
        self.v = Vec::new();
        self.lod = Vec::new();
        self.bright = Vec::new();
        self.bloom_accumulator = Vec::new();
        self.bloom_scratch = Vec::new();
        self.bloom = Vec::new();
    }
}

impl Drop for GlobeRenderer {
    fn drop(&mut self) {
        self.close();
    }
}

enum IconSource {
    Info(gtk::IconInfo),
    File(PathBuf),
}

impl IconSource {
    fn filename(&self) -> Option<PathBuf> {
        match self {
            IconSource::Info(info) => info.filename(),
            IconSource::File(path) => Some(path.clone()),
        }
    }
}

struct Sprite {
    surface: ImageSurface,
    size: f64,
}

struct BucketSprite {
    surface: ImageSurface,
    bucket: i32,
    padding: f64,
}

struct IconSprite {
    surface: ImageSurface,
    padding: i32,
}

struct StarTile {
    _surface: ImageSurface,
    pattern: SurfacePattern,
    factor: f64,
}

struct Label {
    surface: ImageSurface,
    half_width: f64,
    baseline: f64,
}

#[derive(Clone, Copy)]
struct Layout {
    width: i32,
    height: i32,
    scale: i32,
    cx: f64,
    cy: f64,
    radius: f64,
    dirty: (i32, i32, i32, i32),
    globe_pixels: i32,
    ready: bool,
}

struct Scene {
    fallback_globe: ImageSurface,
    backdrop_base: ImageSurface,
    backdrop: ImageSurface,
    star_layers: Vec<StarTile>,
    shadow: Sprite,
    ring: Sprite,
}

type LabelKey = (String, u32, bool, Option<u64>, i32);

struct Switcher {
    window: gtk::Window,
    area: gtk::DrawingArea,
    windows: Vec<Value>,
    count: usize,
    tabs_pressed: Box<dyn Fn() -> usize>,
    alt_released: Box<dyn Fn() -> bool>,
    commit: Option<Commit>,
    commit_thread: Option<JoinHandle<()>>,
    offset: i64,
    tab_count: usize,
    choice: Option<usize>,
    theme: Theme,
    sky: Sky,
    globe: GlobeRenderer,
    icon_pixels: i32,
    app_positions: Vec<(f64, f64)>,
    icon_sprites: Vec<Option<IconSprite>>,
    sprite_buckets: Vec<HashMap<i32, BucketSprite>>,
    yaw: f64,
    yaw_velocity: f64,
    yaw_travel: f64,
    idle_offset: f64,
    cloud_drift: f64,
    reduce_motion: bool,
    text_scale: f64,
    scales: Vec<f64>,
    scale_velocities: Vec<f64>,
    open_error: f64,
    open_velocity: f64,
    opened_at: Option<f64>,
    closing_at: Option<f64>,
    quit_requested: Rc<Cell<bool>>,
    frame_time: Option<f64>,
    drawn_yaw: Option<f64>,
    drawn_cloud: f64,
    last_change: f64,
    layout: Option<Layout>,
    scene: Option<Scene>,
    parallax: Option<Vec<i64>>,
    hit_boxes: Vec<(usize, (f64, f64, f64))>,
    last_selected: Option<usize>,
    label_cache: HashMap<LabelKey, Label>,
    font_options: Option<FontOptions>,
}

fn now_seconds() -> f64 {
    glib::monotonic_time() as f64 / 1_000_000.0
}

impl Switcher {
    fn new(
        windows: Vec<Value>,
        icon_names: &HashMap<String, String>,
        tabs_pressed: Box<dyn Fn() -> usize>,
        alt_released: Box<dyn Fn() -> bool>,
        commit: Option<Commit>,
    ) -> Self {
        let count = windows.len();
        let tab_count = tabs_pressed().max(1);
        let (theme, theme_name) = Theme::load_active();
        let globe = GlobeRenderer::new(&theme, &theme_name);
        let icon_pixels = ICON_PIXELS.max(
            (2.0 * MAX_ICON_SIZE * (1.0 + SELECTED_GROWTH) * monitor_scale()).ceil() as i32,
        );
        let mac_themes: Vec<gtk::IconTheme> = MAC_ICON_THEMES
            .iter()
            .map(|name| {
                let theme = gtk::IconTheme::new();
                theme.set_custom_theme(Some(name));
                theme
            })
            .collect();
        let spacing = (360.0 / count as f64).min(APP_SPACING_DEGREES);
        let app_positions: Vec<(f64, f64)> = (0..count)
            .map(|index| {
                (
                    wrap_degrees(index as f64 * spacing),
                    APP_LATITUDES[index % APP_LATITUDES.len()],
                )
            })
            .collect();
        let icon_sprites = windows
            .iter()
            .map(|window| icon_sprite(window, icon_names, &mac_themes, icon_pixels).ok())
            .collect();
        let selected = tab_count % count;
        let reduce_motion = kewl_gtk::reduce_motion();
        let mut font_options = FontOptions::new().ok();
        if let Some(options) = &mut font_options {
            options.set_antialias(Antialias::Gray);
            options.set_hint_style(HintStyle::Slight);
            options.set_hint_metrics(HintMetrics::On);
        }
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        kewl_gtk::fullscreen_overlay(&window, "kewl-switcher", KeyboardMode::Exclusive);
        kewl_gtk::use_rgba_visual(&window);
        window.set_app_paintable(true);
        let area = gtk::DrawingArea::new();
        area.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::POINTER_MOTION_MASK
                | gdk::EventMask::SCROLL_MASK
                | gdk::EventMask::SMOOTH_SCROLL_MASK,
        );
        window.add(&area);
        Switcher {
            window,
            area,
            count,
            tabs_pressed,
            alt_released,
            commit,
            commit_thread: None,
            offset: 0,
            tab_count,
            choice: None,
            sky: Sky::now(),
            globe,
            icon_pixels,
            yaw: app_positions[selected].0,
            app_positions,
            icon_sprites,
            sprite_buckets: (0..count).map(|_| HashMap::new()).collect(),
            yaw_velocity: 0.0,
            yaw_travel: 0.0,
            idle_offset: 0.0,
            cloud_drift: 0.0,
            reduce_motion,
            text_scale: kewl_gtk::text_scale(BASE_FONT_POINTS),
            scales: (0..count)
                .map(|index| if index == selected { 1.0 } else { 0.0 })
                .collect(),
            scale_velocities: vec![0.0; count],
            open_error: if reduce_motion { 0.0 } else { OPEN_SCALE - 1.0 },
            open_velocity: 0.0,
            opened_at: None,
            closing_at: None,
            quit_requested: Rc::new(Cell::new(false)),
            frame_time: None,
            drawn_yaw: None,
            drawn_cloud: 0.0,
            last_change: 0.0,
            layout: None,
            scene: None,
            parallax: None,
            hit_boxes: Vec::new(),
            last_selected: None,
            label_cache: HashMap::new(),
            font_options,
            theme,
            windows,
        }
    }

    fn tab_index(&self) -> i64 {
        (self.tab_count % self.count) as i64
    }

    fn selected_index(&self) -> usize {
        (self.tab_index() + self.offset).rem_euclid(self.count as i64) as usize
    }

    fn select(&mut self, index: usize) {
        self.offset = index as i64 - self.tab_index();
    }

    fn finish(&mut self, choice: Option<usize>) {
        if self.closing_at.is_some() {
            return;
        }
        self.choice = choice;
        self.closing_at = Some(now_seconds());
        self.window.set_keyboard_mode(KeyboardMode::None);
        if let Some(choice) = choice
            && let Some(commit) = self.commit.take()
        {
            self.commit_thread = Some(thread::spawn(move || commit(choice)));
        }
        let quit_requested = Rc::clone(&self.quit_requested);
        glib::timeout_add_local_once(
            Duration::from_millis((CLOSE_SECONDS * 1000.0) as u64 + 150),
            move || {
                if !quit_requested.replace(true) {
                    gtk::main_quit();
                }
            },
        );
        self.area.queue_draw();
    }

    fn quit(&mut self) {
        if !self.quit_requested.replace(true) {
            gtk::main_quit();
        }
    }

    fn compute_layout(&self, width: i32, height: i32, scale: i32) -> Layout {
        let width_f = f64::from(width);
        let height_f = f64::from(height);
        let scale_f = f64::from(scale);
        let radius = (height_f * 0.24).min(MAX_GLOBE_SIZE / 2.0).trunc();
        let cx = width_f / 2.0;
        let cy = height_f / 2.0 + height_f * 0.11;
        let reach = (radius * HALO_EXTENT).max(radius + MAX_ICON_SIZE * (1.0 + SELECTED_GROWTH));
        Layout {
            width,
            height,
            scale,
            cx,
            cy,
            radius,
            dirty: (
                (cx - reach) as i32 - 2,
                (cy - reach) as i32 - 2,
                (2.0 * reach) as i32 + 4,
                (2.0 * reach + LABEL_SPACE) as i32 + 4,
            ),
            globe_pixels: ((2.0 * radius * HALO_EXTENT * scale_f / 2.0).ceil() as i32) * 2,
            ready: self.globe.ready,
        }
    }

    fn prepare_layout(&mut self, layout: Layout) -> DrawResult {
        let scale = f64::from(layout.scale);
        let lighting = self.render_lighting(layout.radius, scale)?;
        let fallback_globe = self.render_fallback_globe(&lighting, layout.radius, scale)?;
        let (backdrop_base, star_layers) =
            self.build_backdrop(f64::from(layout.width), f64::from(layout.height), scale)?;
        let backdrop = device_surface(f64::from(layout.width), f64::from(layout.height), scale)?;
        let (shadow, ring) = self.build_icon_decorations(scale)?;
        self.scene = Some(Scene {
            fallback_globe,
            backdrop_base,
            backdrop,
            star_layers,
            shadow,
            ring,
        });
        self.parallax = None;
        self.compose_backdrop()?;
        self.sprite_buckets = (0..self.count).map(|_| HashMap::new()).collect();
        if self.globe.ready {
            self.globe.set_scene(&self.theme, &self.sky);
            self.globe
                .prepare(layout.globe_pixels, layout.radius * scale)?;
        }
        Ok(())
    }

    fn build_backdrop(
        &self,
        width: f64,
        height: f64,
        scale: f64,
    ) -> DrawResult<(ImageSurface, Vec<StarTile>)> {
        let theme = &self.theme;
        let mut rng = MersenneTwister::python_seeded(NEBULA_SEED);
        let nebula = ImageSurface::create(
            Format::ARgb32,
            (width / NEBULA_DOWNSCALE).ceil() as i32,
            (height / NEBULA_DOWNSCALE).ceil() as i32,
        )?;
        {
            let cr = Context::new(&nebula)?;
            cr.scale(1.0 / NEBULA_DOWNSCALE, 1.0 / NEBULA_DOWNSCALE);
            let dark = mix(theme.background, BLACK, 0.5);
            cr.set_source_rgba(dark[0], dark[1], dark[2], BACKDROP_ALPHA);
            cr.paint()?;
            for (color, alpha) in [
                (theme.primary, 0.12),
                (theme.accent, 0.08),
                (theme.secondary, 0.1),
            ] {
                let center_x = rng.uniform(0.15, 0.85) * width;
                let center_y = rng.uniform(0.15, 0.85) * height;
                for _ in 0..5 {
                    let x = center_x + rng.uniform(-0.12, 0.12) * width;
                    let y = center_y + rng.uniform(-0.12, 0.12) * height;
                    let reach = rng.uniform(0.12, 0.3) * width;
                    let blob = RadialGradient::new(x, y, 0.0, x, y, reach);
                    stop_rgba(&blob, 0.0, color, alpha * rng.uniform(0.5, 1.0));
                    stop_rgba(&blob, 0.5, color, alpha * 0.35);
                    stop_rgba(&blob, 1.0, color, 0.0);
                    cr.set_source(&blob)?;
                    cr.paint()?;
                }
            }
            let diagonal = width.hypot(height) / 2.0;
            let vignette = RadialGradient::new(
                width / 2.0,
                height / 2.0,
                diagonal * 0.4,
                width / 2.0,
                height / 2.0,
                diagonal,
            );
            vignette.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
            vignette.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, VIGNETTE_ALPHA);
            cr.set_source(&vignette)?;
            cr.paint()?;
        }
        nebula.flush();
        let base = device_surface(width, height, scale)?;
        {
            let cr = Context::new(&base)?;
            cr.scale(NEBULA_DOWNSCALE, NEBULA_DOWNSCALE);
            cr.set_source_surface(&nebula, 0.0, 0.0)?;
            let source = cr.source();
            source.set_filter(Filter::Bilinear);
            source.set_extend(Extend::Pad);
            cr.paint()?;
        }
        base.flush();
        let stars = STAR_LAYERS
            .iter()
            .enumerate()
            .map(|(index, layer)| self.star_tile(index, layer, scale))
            .collect::<DrawResult<Vec<_>>>()?;
        Ok((base, stars))
    }

    fn star_tile(&self, index: usize, layer: &StarLayer, scale: f64) -> DrawResult<StarTile> {
        let tile = layer.tile;
        let mut rng = MersenneTwister::python_seeded(STAR_SEED + index as u64);
        let surface = device_surface(tile, tile, scale)?;
        {
            let cr = Context::new(&surface)?;
            let foreground = self.theme.foreground;
            let accent = self.theme.accent;
            for star in 0..layer.count {
                let x = rng.uniform(0.0, tile);
                let y = rng.uniform(0.0, tile);
                let radius = rng.uniform(layer.smallest, layer.largest);
                let color = mix(mix(foreground, WHITE, 0.4), accent, rng.uniform(0.0, 0.35));
                let alpha = layer.brightness * rng.uniform(0.45, 1.0);
                for shift_x in [-tile, 0.0, tile] {
                    for shift_y in [-tile, 0.0, tile] {
                        let star_x = x + shift_x;
                        let star_y = y + shift_y;
                        if !(-8.0 < star_x && star_x < tile + 8.0 && -8.0 < star_y && star_y < tile + 8.0) {
                            continue;
                        }
                        let glow =
                            RadialGradient::new(star_x, star_y, 0.0, star_x, star_y, radius * 2.5);
                        stop_rgba(&glow, 0.0, color, alpha);
                        stop_rgba(&glow, 0.35, color, alpha * 0.45);
                        stop_rgba(&glow, 1.0, color, 0.0);
                        cr.set_source(&glow)?;
                        cr.arc(star_x, star_y, radius * 2.5, 0.0, 2.0 * PI);
                        cr.fill()?;
                        if star < layer.glints {
                            for horizontal in [true, false] {
                                let length = radius * 9.0;
                                let (start, end) = if horizontal {
                                    ((star_x - length, star_y), (star_x + length, star_y))
                                } else {
                                    ((star_x, star_y - length), (star_x, star_y + length))
                                };
                                let ray = LinearGradient::new(start.0, start.1, end.0, end.1);
                                stop_rgba(&ray, 0.0, color, 0.0);
                                stop_rgba(&ray, 0.5, color, alpha * 0.7);
                                stop_rgba(&ray, 1.0, color, 0.0);
                                cr.set_source(&ray)?;
                                cr.set_line_width(0.6);
                                cr.move_to(start.0, start.1);
                                cr.line_to(end.0, end.1);
                                cr.stroke()?;
                            }
                        }
                    }
                }
            }
        }
        surface.flush();
        let pattern = SurfacePattern::create(&surface);
        pattern.set_extend(Extend::Repeat);
        pattern.set_filter(Filter::Nearest);
        Ok(StarTile {
            _surface: surface,
            pattern,
            factor: layer.factor,
        })
    }

    fn parallax_offsets(&self) -> Vec<i64> {
        let Some(layout) = self.layout else {
            return Vec::new();
        };
        let Some(scene) = &self.scene else {
            return Vec::new();
        };
        scene
            .star_layers
            .iter()
            .map(|layer| python_round(layer.factor * self.yaw_travel * f64::from(layout.scale)) as i64)
            .collect()
    }

    fn compose_backdrop(&mut self) -> DrawResult {
        let offsets = self.parallax_offsets();
        let (Some(scene), Some(layout)) = (&self.scene, self.layout) else {
            return Ok(());
        };
        let scale = f64::from(layout.scale);
        {
            let cr = Context::new(&scene.backdrop)?;
            cr.set_operator(Operator::Source);
            cr.set_source_surface(&scene.backdrop_base, 0.0, 0.0)?;
            cr.paint()?;
            cr.set_operator(Operator::Over);
            for (layer, offset) in scene.star_layers.iter().zip(&offsets) {
                let mut matrix = Matrix::identity();
                matrix.translate(-(*offset as f64) / scale, 0.0);
                layer.pattern.set_matrix(matrix);
                cr.set_source(&layer.pattern)?;
                cr.paint()?;
            }
        }
        scene.backdrop.flush();
        self.parallax = Some(offsets);
        Ok(())
    }

    fn parallax_moved(&self) -> bool {
        self.parallax
            .as_ref()
            .is_some_and(|parallax| *parallax != self.parallax_offsets())
    }

    fn build_icon_decorations(&self, scale: f64) -> DrawResult<(Sprite, Sprite)> {
        let size = 64.0;
        let shadow = device_surface(size, size, scale)?;
        {
            let cr = Context::new(&shadow)?;
            let gradient =
                RadialGradient::new(size / 2.0, size / 2.0, 0.0, size / 2.0, size / 2.0, size / 2.0);
            gradient.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.55);
            gradient.add_color_stop_rgba(0.5, 0.0, 0.0, 0.0, 0.22);
            gradient.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
            cr.set_source(&gradient)?;
            cr.paint()?;
        }
        shadow.flush();
        let ring_size = 128.0;
        let ring = device_surface(ring_size, ring_size, scale)?;
        {
            let cr = Context::new(&ring)?;
            let accent = self.theme.accent;
            let half = ring_size / 2.0;
            let gradient = RadialGradient::new(half, half, 0.0, half, half, half);
            stop_rgba(&gradient, 0.0, accent, 0.18);
            stop_rgba(&gradient, 0.55, accent, 0.12);
            stop_rgba(&gradient, 0.72, mix(accent, WHITE, 0.3), 0.5);
            stop_rgba(&gradient, 0.82, accent, 0.16);
            stop_rgba(&gradient, 1.0, accent, 0.0);
            cr.set_source(&gradient)?;
            cr.paint()?;
        }
        ring.flush();
        Ok((
            Sprite {
                surface: shadow,
                size,
            },
            Sprite {
                surface: ring,
                size: ring_size,
            },
        ))
    }

    fn render_lighting(&self, radius: f64, scale: f64) -> DrawResult<ImageSurface> {
        let period = self.sky.time_of_day;
        let size = (2.0 * radius).trunc();
        let surface = device_surface(size, size, scale)?;
        {
            let cr = Context::new(&surface)?;
            let center = size / 2.0;
            cr.arc(center, center, radius, 0.0, 2.0 * PI);
            cr.clip();
            let [light_x, light_y, _] = self.sky.light;
            let shade = if period == "night" {
                cr.set_source_rgba(0.02, 0.04, 0.12, 0.28);
                cr.paint()?;
                let shade = RadialGradient::new(center, center, radius * 0.45, center, center, radius);
                shade.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.35);
                shade.add_color_stop_rgba(1.0, 0.0, 0.02, 0.08, 0.7);
                shade
            } else {
                let lit_x = center + light_x * radius * 0.8;
                let lit_y = center - light_y * radius * 0.8;
                let twilight = period == "dawn" || period == "dusk";
                let warmth = if twilight { DAWN_ORANGE } else { DAY_WARMTH };
                let darkness = if twilight { 0.82 } else { 0.6 };
                let shade = RadialGradient::new(lit_x, lit_y, 0.0, lit_x, lit_y, radius * 2.1);
                stop_rgba(&shade, 0.0, warmth, if period == "day" { 0.3 } else { 0.35 });
                stop_rgba(&shade, 0.3, warmth, 0.05);
                shade.add_color_stop_rgba(0.6, 0.0, 0.0, 0.0, darkness * 0.45);
                shade.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, darkness);
                shade
            };
            cr.set_source(&shade)?;
            cr.paint()?;
        }
        surface.flush();
        Ok(surface)
    }

    fn render_fallback_globe(
        &self,
        lighting: &ImageSurface,
        radius: f64,
        scale: f64,
    ) -> DrawResult<ImageSurface> {
        let theme = &self.theme;
        let extent = radius * HALO_EXTENT;
        let surface = device_surface(2.0 * extent, 2.0 * extent, scale)?;
        {
            let cr = Context::new(&surface)?;
            let center = extent;
            let halo = RadialGradient::new(center, center, radius * 0.96, center, center, extent);
            stop_rgba(&halo, 0.0, theme.accent, 0.45);
            stop_rgba(&halo, 0.12, theme.accent, 0.22);
            stop_rgba(&halo, 1.0, theme.accent, 0.0);
            cr.arc(center, center, extent, 0.0, 2.0 * PI);
            cr.set_source(&halo)?;
            cr.fill()?;
            let sphere = RadialGradient::new(
                center - radius * 0.3,
                center - radius * 0.3,
                0.0,
                center,
                center,
                radius,
            );
            stop_rgb(&sphere, 0.0, mix(theme.primary, WHITE, 0.1));
            stop_rgb(&sphere, 1.0, mix(theme.background, BLACK, 0.6));
            cr.arc(center, center, radius, 0.0, 2.0 * PI);
            cr.set_source(&sphere)?;
            cr.fill()?;
            cr.set_source_surface(lighting, center - radius, center - radius)?;
            cr.paint()?;
            let rim = RadialGradient::new(center, center, radius * 0.82, center, center, radius);
            stop_rgba(&rim, 0.0, theme.accent, 0.0);
            stop_rgba(&rim, 1.0, mix(theme.accent, WHITE, 0.2), 0.35);
            cr.arc(center, center, radius, 0.0, 2.0 * PI);
            cr.set_source(&rim)?;
            cr.fill()?;
        }
        surface.flush();
        Ok(surface)
    }

    fn on_frame(&mut self, frame_time: i64) -> bool {
        let now = frame_time as f64 / 1_000_000.0;
        let elapsed = self
            .frame_time
            .map_or(0.0, |previous| (now - previous).clamp(0.0, MAX_FRAME_SECONDS));
        self.frame_time = Some(now);
        self.tick(now, elapsed)
    }

    fn animation_state(&self, now: f64) -> (f64, f64) {
        if let Some(closing_at) = self.closing_at {
            let progress = ((now - closing_at) / CLOSE_SECONDS).clamp(0.0, 1.0);
            let eased = ease_out(progress);
            let zoom = if self.reduce_motion {
                1.0
            } else {
                1.0 + (CLOSE_SCALE - 1.0) * eased
            };
            return (zoom, 1.0 - eased);
        }
        let opened = self.opened_at.map_or(0.0, |opened_at| now - opened_at);
        (1.0 + self.open_error, (opened / OPEN_FADE_SECONDS).min(1.0))
    }

    fn cloud_yaw(&self) -> f64 {
        self.yaw_travel * CLOUD_SPEED_RATIO + self.cloud_drift
    }

    fn tick(&mut self, now: f64, elapsed: f64) -> bool {
        if let Some(closing_at) = self.closing_at {
            if now - closing_at >= CLOSE_SECONDS {
                self.quit();
                return false;
            }
            self.area.queue_draw();
            return true;
        }
        if (self.alt_released)() {
            self.tab_count = (self.tabs_pressed)().max(1);
            self.finish(Some(self.selected_index()));
            return true;
        }
        if self.opened_at.is_none() {
            self.opened_at = Some(now);
            self.last_change = now;
        }
        let opened_at = self.opened_at.unwrap_or(now);
        let mut full_redraw = false;
        if self.globe.poll(now) {
            self.layout = None;
            full_redraw = true;
        }
        self.tab_count = (self.tabs_pressed)().max(1);
        let selected = self.selected_index();
        let mut changed = Some(selected) != self.last_selected;
        if changed {
            self.last_change = now;
            self.idle_offset = 0.0;
            self.describe(selected);
        } else if now - self.last_change > IDLE_DELAY_SECONDS && !self.reduce_motion {
            self.idle_offset += IDLE_DEGREES_PER_SECOND * elapsed;
        }
        let target = self.app_positions[selected].0 + self.idle_offset;
        let error = wrap_degrees(self.yaw - target);
        if self.reduce_motion && error.abs() > 0.01 {
            self.yaw_travel += wrap_degrees(target - self.yaw);
            self.yaw = wrap_degrees(target);
            self.yaw_velocity = 0.0;
            changed = true;
        } else if error.abs() > 0.01 || self.yaw_velocity.abs() > 0.01 {
            let (mut new_error, velocity) =
                spring(error, self.yaw_velocity, YAW_FREQUENCY, elapsed);
            self.yaw_velocity = velocity;
            if new_error * error < 0.0 && new_error.abs() > MAX_OVERSHOOT_DEGREES {
                new_error = MAX_OVERSHOOT_DEGREES.copysign(new_error);
                self.yaw_velocity = 0.0;
            }
            let new_yaw = wrap_degrees(target + new_error);
            self.yaw_travel += wrap_degrees(new_yaw - self.yaw);
            self.yaw = new_yaw;
        }
        if !self.reduce_motion {
            self.cloud_drift += CLOUD_DRIFT_DEGREES_PER_SECOND * elapsed;
        }
        if let (Some(layout), Some(drawn_yaw)) = (self.layout, self.drawn_yaw) {
            let pixels_per_degree = 1.0f64.to_radians() * layout.radius * f64::from(layout.scale);
            let mut moved = wrap_degrees(self.yaw - drawn_yaw).abs();
            if self.globe.ready {
                moved = moved.max((self.cloud_yaw() - self.drawn_cloud).abs());
            }
            changed = changed || moved * pixels_per_degree >= REDRAW_PIXELS;
        }
        for index in 0..self.count {
            let goal = if index == selected { 1.0 } else { 0.0 };
            let error = self.scales[index] - goal;
            if self.reduce_motion && error.abs() > 0.002 {
                self.scales[index] = goal;
                self.scale_velocities[index] = 0.0;
                changed = true;
            } else if error.abs() > 0.002 || self.scale_velocities[index].abs() > 0.002 {
                let (error, velocity) =
                    spring(error, self.scale_velocities[index], SCALE_FREQUENCY, elapsed);
                self.scale_velocities[index] = velocity;
                self.scales[index] = goal + error;
                changed = true;
            }
        }
        if self.open_error.abs() > 0.0005 || self.open_velocity.abs() > 0.0005 {
            (self.open_error, self.open_velocity) =
                spring(self.open_error, self.open_velocity, OPEN_FREQUENCY, elapsed);
            changed = true;
        } else {
            self.open_error = 0.0;
        }
        if now - opened_at < OPEN_FADE_SECONDS + 0.02 {
            full_redraw = true;
        }
        if self.layout.is_some() && self.parallax_moved() {
            let _ = self.compose_backdrop();
            full_redraw = true;
        }
        match self.layout {
            Some(layout) if !full_redraw => {
                if changed {
                    let (x, y, width, height) = layout.dirty;
                    self.area.queue_draw_area(x, y, width, height);
                }
            }
            _ => self.area.queue_draw(),
        }
        self.last_selected = Some(selected);
        true
    }

    fn describe(&self, selected: usize) {
        let window = &self.windows[selected];
        let app_name = pretty_app_name(&window_text(window, "class"));
        let title = window_text(window, "title");
        let trimmed = title.trim();
        let detail = if !trimmed.is_empty() && trimmed.to_lowercase() != app_name.to_lowercase() {
            format!(", {title}")
        } else {
            String::new()
        };
        if let Some(accessible) = self.area.accessible() {
            accessible.set_name(&format!(
                "Window switcher. {app_name}{detail}. {} of {}",
                selected + 1,
                self.count
            ));
        }
    }

    fn on_key(&mut self, key: gdk::keys::Key) {
        use gdk::keys::constants;
        if self.closing_at.is_some() {
            return;
        }
        if key == constants::Escape {
            self.finish(None);
        } else if key == constants::Return || key == constants::KP_Enter || key == constants::space {
            self.finish(Some(self.selected_index()));
        } else if key == constants::Left || key == constants::Up || key == constants::ISO_Left_Tab {
            self.offset -= 1;
        } else if key == constants::Right || key == constants::Down {
            self.offset += 1;
        }
    }

    fn hit_test(&self, x: f64, y: f64) -> Option<usize> {
        self.hit_boxes
            .iter()
            .rev()
            .find(|(_, (left, top, size))| {
                *left <= x && x <= left + size && *top <= y && y <= top + size
            })
            .map(|(index, _)| *index)
    }

    fn on_click(&mut self, x: f64, y: f64, button: u32) {
        if self.closing_at.is_some() {
            return;
        }
        match self.hit_test(x, y) {
            Some(index) => self.finish(Some(index)),
            None if button == 3 => self.finish(None),
            None => {}
        }
    }

    fn on_motion(&mut self, x: f64, y: f64) {
        if self.closing_at.is_some() {
            return;
        }
        if let Some(index) = self.hit_test(x, y)
            && index != self.selected_index()
        {
            self.select(index);
        }
    }

    fn on_scroll(&mut self, event: &gdk::EventScroll) {
        if self.closing_at.is_some() {
            return;
        }
        match event.direction() {
            gdk::ScrollDirection::Up => self.offset -= 1,
            gdk::ScrollDirection::Down => self.offset += 1,
            gdk::ScrollDirection::Smooth => {
                let (_, delta) = event.delta();
                if delta.abs() >= 0.5 {
                    self.offset += if delta > 0.0 { 1 } else { -1 };
                }
            }
            _ => {}
        }
    }

    fn draw_globe(&mut self, cr: &Context, layout: &Layout) -> DrawResult {
        self.drawn_yaw = Some(self.yaw);
        self.drawn_cloud = self.cloud_yaw();
        let scale = f64::from(layout.scale);
        if self.globe.ready {
            let half = f64::from(layout.globe_pixels) / 2.0;
            let (yaw, cloud) = (self.yaw, self.drawn_cloud);
            if let Some(surface) = self.globe.render(yaw, cloud) {
                let left = python_round(layout.cx * scale - half) / scale;
                let top = python_round(layout.cy * scale - half) / scale;
                cr.save()?;
                cr.translate(left, top);
                cr.scale(1.0 / scale, 1.0 / scale);
                cr.set_source_surface(surface, 0.0, 0.0)?;
                cr.paint()?;
                cr.restore()?;
            }
            return Ok(());
        }
        let Some(scene) = &self.scene else {
            return Ok(());
        };
        let extent = layout.radius * HALO_EXTENT;
        cr.set_source_surface(&scene.fallback_globe, layout.cx - extent, layout.cy - extent)?;
        cr.paint()
    }

    fn bucket_sprite(&mut self, index: usize, device_size: f64) -> DrawResult<Option<&BucketSprite>> {
        let bucket = 8.max((python_round(device_size / 2.0) as i32) * 2);
        let Some(source) = &self.icon_sprites[index] else {
            return Ok(None);
        };
        if !self.sprite_buckets[index].contains_key(&bucket) {
            let ratio = f64::from(bucket) / f64::from(self.icon_pixels);
            let side = (f64::from(source.surface.width()) * ratio).ceil() as i32;
            let surface = ImageSurface::create(Format::ARgb32, side, side)?;
            {
                let cr = Context::new(&surface)?;
                cr.scale(ratio, ratio);
                cr.set_source_surface(&source.surface, 0.0, 0.0)?;
                cr.source().set_filter(Filter::Good);
                cr.paint()?;
            }
            surface.flush();
            let padding = f64::from(source.padding) * ratio;
            self.sprite_buckets[index].insert(
                bucket,
                BucketSprite {
                    surface,
                    bucket,
                    padding,
                },
            );
        }
        Ok(self.sprite_buckets[index].get(&bucket))
    }

    fn draw_icons(&mut self, cr: &Context, layout: &Layout) -> DrawResult {
        let (cx, cy, radius) = (layout.cx, layout.cy, layout.radius);
        let scale = f64::from(layout.scale);
        let base = MAX_ICON_SIZE
            .min(radius * 1.2 / (self.count as f64).sqrt())
            .max(MIN_ICON_SIZE);
        let pitch = GLOBE_PITCH.to_radians();
        let mut placed: Vec<(f64, usize, f64, f64)> = Vec::with_capacity(self.count);
        for (index, (lon, lat)) in self.app_positions.iter().enumerate() {
            let dlon = (lon - self.yaw).to_radians();
            let latitude = lat.to_radians();
            let x = latitude.cos() * dlon.sin();
            let world_y = latitude.sin();
            let world_z = latitude.cos() * dlon.cos();
            let y = world_y * pitch.cos() - world_z * pitch.sin();
            let z = world_y * pitch.sin() + world_z * pitch.cos();
            if z > 0.08 {
                placed.push((z, index, x, y));
            }
        }
        placed.sort_by(|first, second| {
            first
                .0
                .total_cmp(&second.0)
                .then(first.1.cmp(&second.1))
                .then(first.2.total_cmp(&second.2))
                .then(first.3.total_cmp(&second.3))
        });
        let [light_x, light_y, _] = self.sky.light;
        self.hit_boxes.clear();
        for (z, index, x, y) in placed {
            let highlight = self.scales[index];
            let size = base * (0.55 + 0.45 * z) * (1.0 + SELECTED_GROWTH * highlight);
            let center_x = cx + x * radius;
            let center_y = cy - y * radius;
            let alpha = ((z - 0.08) / 0.3).min(1.0);
            if let Some(scene) = &self.scene {
                paint_sprite(
                    cr,
                    &scene.shadow,
                    center_x - light_x * size * 0.12,
                    center_y + size * 0.42 + light_y * size * 0.06,
                    size * 1.05,
                    size * 0.38 * (0.5 + 0.5 * z),
                    alpha * 0.8,
                )?;
                if highlight > 0.01 {
                    let ring = size * 1.75;
                    paint_sprite(
                        cr,
                        &scene.ring,
                        center_x,
                        center_y,
                        ring,
                        ring,
                        alpha * highlight.min(1.0),
                    )?;
                }
            }
            let left = center_x - size / 2.0;
            let top = center_y - size / 2.0;
            if let Some(sprite) = self.bucket_sprite(index, size * scale)? {
                let ratio = size * scale / f64::from(sprite.bucket);
                cr.save()?;
                cr.translate(left, top);
                cr.scale(ratio / scale, ratio / scale);
                cr.translate(-sprite.padding, -sprite.padding);
                cr.set_source_surface(&sprite.surface, 0.0, 0.0)?;
                cr.source().set_filter(Filter::Bilinear);
                paint_alpha(cr, alpha)?;
                cr.restore()?;
            }
            self.hit_boxes.push((index, (left, top, size)));
        }
        Ok(())
    }

    fn set_label_font(&self, cr: &Context, size: f64, bold: bool) {
        cr.select_font_face(
            FONT,
            FontSlant::Normal,
            if bold {
                FontWeight::Bold
            } else {
                FontWeight::Normal
            },
        );
        cr.set_font_size(size * self.text_scale);
        if let Some(options) = &self.font_options {
            cr.set_font_options(options);
        }
    }

    fn label(
        &mut self,
        cr: &Context,
        text: &str,
        size: f64,
        bold: bool,
        max_width: Option<f64>,
        scale: i32,
    ) -> DrawResult<&Label> {
        let key: LabelKey = (
            text.to_owned(),
            size as u32,
            bold,
            max_width.map(f64::to_bits),
            scale,
        );
        if !self.label_cache.contains_key(&key) {
            let label = self.render_label(cr, text, size, bold, max_width, f64::from(scale))?;
            self.label_cache.insert(key.clone(), label);
        }
        self.label_cache
            .get(&key)
            .ok_or(cairo::Error::InvalidStatus)
    }

    fn render_label(
        &self,
        cr: &Context,
        text: &str,
        size: f64,
        bold: bool,
        max_width: Option<f64>,
        scale: f64,
    ) -> DrawResult<Label> {
        let filtered: String = text
            .chars()
            .filter(|character| {
                let code = u32::from(*character);
                code <= 0xFFFF && !(0x2600..=0x27BF).contains(&code)
            })
            .collect();
        let mut text: Vec<char> = filtered.trim().chars().collect();
        cr.save()?;
        self.set_label_font(cr, size, bold);
        if let Some(max_width) = max_width.filter(|width| *width != 0.0) {
            while text.len() > 4
                && cr.text_extents(&text.iter().collect::<String>())?.width() > max_width
            {
                text.truncate(text.len() - 2);
                while text.last().is_some_and(|character| character.is_whitespace()) {
                    text.pop();
                }
                text.push('…');
            }
        }
        let text: String = text.into_iter().collect();
        let extents = cr.text_extents(&text)?;
        let font = cr.font_extents()?;
        cr.restore()?;
        let padding = 3.0;
        let surface = device_surface(
            extents.width() + 2.0 * padding,
            font.ascent() + font.descent() + 2.0 * padding,
            scale,
        )?;
        let origin_x = padding - extents.x_bearing();
        let origin_y = padding + font.ascent();
        {
            let label = Context::new(&surface)?;
            self.set_label_font(&label, size, bold);
            for (dx, dy, shadow) in [(0.0, 2.0, 0.55), (1.0, 1.0, 0.35), (-1.0, 1.0, 0.35)] {
                label.move_to(origin_x + dx, origin_y + dy);
                label.set_source_rgba(0.0, 0.0, 0.0, shadow);
                label.show_text(&text)?;
            }
            label.move_to(origin_x, origin_y);
            let foreground = self.theme.foreground;
            label.set_source_rgb(foreground[0], foreground[1], foreground[2]);
            label.show_text(&text)?;
        }
        surface.flush();
        Ok(Label {
            surface,
            half_width: extents.width() / 2.0 + padding,
            baseline: origin_y,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        cr: &Context,
        text: &str,
        cx: f64,
        y: f64,
        size: f64,
        alpha: f64,
        scale: i32,
        bold: bool,
        max_width: Option<f64>,
    ) -> DrawResult {
        let label = self.label(cr, text, size, bold, max_width, scale)?;
        let scale = f64::from(scale);
        cr.set_source_surface(
            &label.surface,
            python_round((cx - label.half_width) * scale) / scale,
            python_round((y - label.baseline) * scale) / scale,
        )?;
        paint_alpha(cr, alpha)
    }

    fn on_draw(&mut self, cr: &Context) -> DrawResult {
        let width = self.area.allocated_width();
        let height = self.area.allocated_height();
        let scale = self.area.scale_factor();
        let stale = self.layout.is_none_or(|layout| {
            (layout.width, layout.height, layout.scale, layout.ready)
                != (width, height, scale, self.globe.ready)
        });
        if stale {
            let layout = self.compute_layout(width, height, scale);
            self.layout = Some(layout);
            self.prepare_layout(layout)?;
        }
        let Some(layout) = self.layout else {
            return Ok(());
        };
        let now = self.frame_time.unwrap_or_else(now_seconds);
        let (zoom, fade) = self.animation_state(now);
        let (cx, cy, radius) = (layout.cx, layout.cy, layout.radius);
        if let Some(scene) = &self.scene {
            cr.set_operator(Operator::Source);
            cr.set_source_surface(&scene.backdrop, 0.0, 0.0)?;
            paint_alpha(cr, fade)?;
            cr.set_operator(Operator::Over);
        }
        let animating = (zoom - 1.0).abs() > 0.0005 || fade < 1.0;
        if animating {
            cr.push_group();
            cr.translate(cx, cy);
            cr.scale(zoom, zoom);
            cr.translate(-cx, -cy);
        }
        self.draw_globe(cr, &layout)?;
        self.draw_icons(cr, &layout)?;
        if animating {
            cr.pop_group_to_source()?;
            cr.paint_with_alpha(fade)?;
        }
        let selected = &self.windows[self.selected_index()];
        let app_name = pretty_app_name(&window_text(selected, "class"));
        let title = window_text(selected, "title");
        let label_top = cy + radius + 52.0;
        let max_width = Some(f64::from(width) * 0.4);
        self.draw_text(cr, &app_name, cx, label_top, 22.0, fade, scale, true, max_width)?;
        if title.trim().to_lowercase() != app_name.to_lowercase() {
            let subtitle_top = label_top + 24.0 * self.text_scale;
            self.draw_text(
                cr,
                &title,
                cx,
                subtitle_top,
                13.0,
                0.8 * fade,
                scale,
                false,
                max_width,
            )?;
        }
        Ok(())
    }

    fn release(&mut self) {
        self.globe.close();
        self.scene = None;
        self.icon_sprites.clear();
        self.sprite_buckets.clear();
        self.label_cache.clear();
    }
}

fn paint_sprite(
    cr: &Context,
    sprite: &Sprite,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    alpha: f64,
) -> DrawResult {
    cr.save()?;
    cr.translate(x - width / 2.0, y - height / 2.0);
    cr.scale(width / sprite.size, height / sprite.size);
    cr.set_source_surface(&sprite.surface, 0.0, 0.0)?;
    cr.source().set_filter(Filter::Bilinear);
    paint_alpha(cr, alpha)?;
    cr.restore()
}

fn icon_candidates(window: &Value, icon_names: &HashMap<String, String>) -> Vec<String> {
    let window_class = window_text(window, "class").to_lowercase();
    let names = [
        icon_names.get(&window_class).cloned(),
        Some(window_class.clone()),
        window_class.rsplit('.').next().map(str::to_owned),
    ];
    let mut unique: Vec<String> = Vec::with_capacity(names.len());
    for name in names.into_iter().flatten() {
        if !name.is_empty() && !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}

fn icon_source(
    window: &Value,
    icon_names: &HashMap<String, String>,
    mac_themes: &[gtk::IconTheme],
    pixels: i32,
) -> (Option<IconSource>, bool) {
    let candidates = icon_candidates(window, icon_names);
    for theme in mac_themes {
        for name in &candidates {
            if name.starts_with('/') {
                continue;
            }
            if let Some(info) = theme.lookup_icon(name, pixels, gtk::IconLookupFlags::FORCE_SIZE) {
                return (Some(IconSource::Info(info)), true);
            }
        }
    }
    let Some(default) = gtk::IconTheme::default() else {
        return (None, false);
    };
    for name in candidates.iter().map(String::as_str).chain([FALLBACK_ICON]) {
        if name.starts_with('/') {
            if Path::new(name).is_file() {
                return (Some(IconSource::File(PathBuf::from(name))), true);
            }
            continue;
        }
        if let Some(info) = default.lookup_icon(name, pixels, gtk::IconLookupFlags::FORCE_SIZE) {
            return (Some(IconSource::Info(info)), false);
        }
    }
    (None, false)
}

fn load_pixbuf(source: &IconSource, pixels: i32) -> Option<Pixbuf> {
    match source {
        IconSource::File(path) => Pixbuf::from_file_at_scale(path, pixels, pixels, true).ok(),
        IconSource::Info(info) => info.load_icon().ok(),
    }
}

fn icon_cache_path(source: &IconSource, native: bool, pixels: i32) -> Option<PathBuf> {
    let filename = source.filename()?;
    let metadata = fs::metadata(&filename).ok()?;
    let modified = i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec());
    let native = if native { "True" } else { "False" };
    let payload = format!("{}|{modified}|{pixels}|{native}", filename.display());
    let key = sha1_hex(payload.as_bytes());
    Some(icon_cache_dir().join(format!("{}.png", &key[..20])))
}

fn store_icon(surface: &ImageSurface, path: &Path) {
    let directory = icon_cache_dir();
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let temporary = path.with_file_name(format!(".{name}.{}", std::process::id()));
    let written = File::create(&temporary)
        .ok()
        .is_some_and(|mut file| surface.write_to_png(&mut file).is_ok());
    if !written || fs::rename(&temporary, path).is_err() {
        let _ = fs::remove_file(&temporary);
        return;
    }
    let Ok(entries) = fs::read_dir(&directory) else {
        return;
    };
    let mut cached: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
        .filter_map(|path| {
            let modified = fs::metadata(&path).and_then(|metadata| metadata.modified()).ok()?;
            Some((modified, path))
        })
        .collect();
    if cached.len() <= ICON_CACHE_LIMIT {
        return;
    }
    cached.sort();
    let stale = cached.len() - ICON_CACHE_LIMIT;
    for (_, path) in cached.into_iter().take(stale) {
        let _ = fs::remove_file(path);
    }
}

fn paint_pixbuf(cr: &Context, pixbuf: &Pixbuf, x: f64, y: f64, scale: f64) -> DrawResult {
    cr.save()?;
    cr.translate(x, y);
    cr.scale(scale, scale);
    cr.set_source_pixbuf(pixbuf, 0.0, 0.0);
    cr.source().set_filter(Filter::Good);
    cr.paint()?;
    cr.restore()
}

fn icon_sprite(
    window: &Value,
    icon_names: &HashMap<String, String>,
    mac_themes: &[gtk::IconTheme],
    pixels: i32,
) -> DrawResult<IconSprite> {
    let (source, native) = icon_source(window, icon_names, mac_themes, pixels);
    let padding = (f64::from(pixels) * 0.12) as i32;
    let side = pixels + 2 * padding;
    let cache_path = source
        .as_ref()
        .and_then(|source| icon_cache_path(source, native, pixels));
    if let Some(path) = &cache_path
        && let Ok(mut file) = File::open(path)
        && let Ok(cached) = ImageSurface::create_from_png(&mut file)
        && cached.width() == side
        && cached.format() == Format::ARgb32
    {
        return Ok(IconSprite {
            surface: cached,
            padding,
        });
    }
    let pixbuf = source
        .as_ref()
        .and_then(|source| load_pixbuf(source, pixels));
    let surface = ImageSurface::create(Format::ARgb32, side, side)?;
    {
        let cr = Context::new(&surface)?;
        let size = f64::from(pixels);
        let pad = f64::from(padding);
        match &pixbuf {
            Some(pixbuf) if native => {
                let scale = size / f64::from(pixbuf.width().max(pixbuf.height()));
                paint_pixbuf(&cr, pixbuf, pad, pad, scale)?;
            }
            _ => {
                squircle_path(&cr, pad, pad, size);
                let tile = LinearGradient::new(0.0, pad, 0.0, pad + size);
                tile.add_color_stop_rgb(0.0, 0.99, 0.99, 1.0);
                tile.add_color_stop_rgb(1.0, 0.89, 0.89, 0.92);
                cr.set_source(&tile)?;
                cr.fill()?;
                if let Some(pixbuf) = &pixbuf {
                    let inner = size * 0.7;
                    let scale = inner / f64::from(pixbuf.width().max(pixbuf.height()));
                    paint_pixbuf(
                        &cr,
                        pixbuf,
                        pad + (size - f64::from(pixbuf.width()) * scale) / 2.0,
                        pad + (size - f64::from(pixbuf.height()) * scale) / 2.0,
                        scale,
                    )?;
                }
            }
        }
    }
    surface.flush();
    if let Some(path) = &cache_path {
        store_icon(&surface, path);
    }
    Ok(IconSprite { surface, padding })
}

fn connect(switcher: &Rc<RefCell<Switcher>>) {
    let state = switcher.borrow();
    let handle = Rc::clone(switcher);
    state.area.connect_draw(move |_, cr| {
        if let Ok(mut switcher) = handle.try_borrow_mut()
            && let Err(error) = switcher.on_draw(cr)
        {
            eprintln!("planet-view: {error}");
        }
        glib::Propagation::Proceed
    });
    let handle = Rc::clone(switcher);
    state.area.connect_button_press_event(move |_, event| {
        if let Ok(mut switcher) = handle.try_borrow_mut() {
            let (x, y) = event.position();
            switcher.on_click(x, y, event.button());
        }
        glib::Propagation::Stop
    });
    let handle = Rc::clone(switcher);
    state.area.connect_motion_notify_event(move |_, event| {
        if let Ok(mut switcher) = handle.try_borrow_mut() {
            let (x, y) = event.position();
            switcher.on_motion(x, y);
        }
        glib::Propagation::Stop
    });
    let handle = Rc::clone(switcher);
    state.area.connect_scroll_event(move |_, event| {
        if let Ok(mut switcher) = handle.try_borrow_mut() {
            switcher.on_scroll(event);
        }
        glib::Propagation::Stop
    });
    let handle = Rc::clone(switcher);
    state.window.connect_key_press_event(move |_, event| {
        if let Ok(mut switcher) = handle.try_borrow_mut() {
            switcher.on_key(event.keyval());
        }
        glib::Propagation::Stop
    });
}

pub fn choose_window(
    windows: Vec<Value>,
    icon_names: &HashMap<String, String>,
    tabs_pressed: Box<dyn Fn() -> usize>,
    alt_released: Box<dyn Fn() -> bool>,
    commit: Option<Commit>,
) -> Option<usize> {
    if windows.is_empty() {
        return None;
    }
    let switcher = Rc::new(RefCell::new(Switcher::new(
        windows,
        icon_names,
        tabs_pressed,
        alt_released,
        commit,
    )));
    connect(&switcher);
    let (window, area) = {
        let state = switcher.borrow();
        (state.window.clone(), state.area.clone())
    };
    window.show_all();
    let ticking = Rc::clone(&switcher);
    area.add_tick_callback(move |_, clock| {
        let Ok(mut switcher) = ticking.try_borrow_mut() else {
            return glib::ControlFlow::Continue;
        };
        if switcher.on_frame(clock.frame_time()) {
            glib::ControlFlow::Continue
        } else {
            glib::ControlFlow::Break
        }
    });
    gtk::main();
    let (commit_thread, choice) = {
        let mut state = switcher.borrow_mut();
        state.quit_requested.set(true);
        (state.commit_thread.take(), state.choice)
    };
    if let Some(thread) = commit_thread {
        let _ = thread.join();
    }
    switcher.borrow_mut().release();
    unsafe { window.destroy() };
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    choice
}
