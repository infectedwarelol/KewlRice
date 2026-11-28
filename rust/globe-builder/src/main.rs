mod sha1;

use cairo::{Context, FillRule, Format, ImageSurface, LineJoin, RadialGradient};
use globe_render::{BakeParams, BakeSource, bake, build_mips, mip_chain_texels};
use kewl_hypr::python_random::MersenneTwister;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::f64::consts::PI;
use std::fmt;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};
use theme_switch::{DEFAULT_THEME, Paths, available_themes, current_theme, load_palette};

const BUILD_VERSION: u32 = 8;
const TEXTURE_WIDTH: i32 = 4096;
const TEXTURE_HEIGHT: i32 = 2048;
const RUNTIME_WIDTH: i32 = 2048;
const RUNTIME_HEIGHT: i32 = 1024;
const MASK_WIDTH: i32 = 1024;
const MASK_HEIGHT: i32 = 512;
const NETWORK_POINTS: usize = 2200;
const NEIGHBOURS: usize = 3;
const LINK_DEGREES: f64 = 6.5;
const COLOR_KEYS: [&str; 4] = ["background", "foreground", "primary", "accent"];
const LAYER_NAMES: [&str; 2] = ["color.mip", "surface.mip"];
const BAKE_SEED: u32 = 7;
const STALE_STAGING: Duration = Duration::from_secs(3600);
const WHITE: [f64; 3] = [1.0, 1.0, 1.0];
const BLACK: [f64; 3] = [0.0, 0.0, 0.0];

#[derive(Debug)]
struct BuildError(String);

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

macro_rules! convert_errors {
    ($($source:ty),*) => {
        $(impl From<$source> for BuildError {
            fn from(error: $source) -> Self {
                BuildError(error.to_string())
            }
        })*
    };
}

convert_errors!(
    std::io::Error,
    cairo::Error,
    cairo::BorrowError,
    serde_json::Error,
    std::num::ParseIntError,
    theme_switch::ThemeError
);

type Result<T> = std::result::Result<T, BuildError>;
type Ring = Vec<(f64, f64)>;
type Point = (f64, f64, f64);

struct Colors {
    values: [String; 4],
}

impl Colors {
    fn get(&self, key: &str) -> &str {
        COLOR_KEYS
            .iter()
            .position(|candidate| *candidate == key)
            .map_or("", |index| self.values[index].as_str())
    }
}

fn cache_root() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"))
                .join(".cache")
        })
        .join("kewlrice")
}

fn geodata_dir() -> PathBuf {
    cache_root().join("geodata")
}

fn globe_root() -> PathBuf {
    cache_root().join("globe")
}

fn hex_to_rgb(color: &str) -> Result<[f64; 3]> {
    let color = color.trim_start_matches('#');
    let channel = |start: usize| -> Result<f64> {
        let digits = color
            .get(start..start + 2)
            .ok_or_else(|| BuildError(format!("invalid color {color:?}")))?;
        Ok(f64::from(u8::from_str_radix(digits, 16)?) / 255.0)
    };
    Ok([channel(0)?, channel(2)?, channel(4)?])
}

fn mix(first: [f64; 3], second: [f64; 3], amount: f64) -> [f64; 3] {
    [0, 1, 2].map(|index| first[index] + (second[index] - first[index]) * amount)
}

fn cache_dir(colors: &Colors) -> PathBuf {
    let lowered: Vec<String> = colors
        .values
        .iter()
        .map(|color| format!("\"{}\"", color.to_lowercase()))
        .collect();
    let payload = format!(
        "[{BUILD_VERSION}, {RUNTIME_WIDTH}, {RUNTIME_HEIGHT}, [{}]]",
        lowered.join(", ")
    );
    globe_root().join(&sha1::sha1_hex(payload.as_bytes())[..16])
}

fn mip_bytes() -> u64 {
    mip_chain_texels(RUNTIME_WIDTH, RUNTIME_HEIGHT) as u64 * 4
}

fn layer_paths(directory: &Path) -> [PathBuf; 2] {
    LAYER_NAMES.map(|name| directory.join(name))
}

fn is_ready(directory: &Path) -> bool {
    directory.join("ready").is_file()
        && layer_paths(directory)
            .iter()
            .all(|path| fs::metadata(path).is_ok_and(|metadata| metadata.len() == mip_bytes()))
}

fn to_texture(lon: f64, lat: f64, width: f64, height: f64) -> (f64, f64) {
    ((lon + 180.0) / 360.0 * width, (90.0 - lat) / 180.0 * height)
}

fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn coordinate_pair(value: &Value) -> Result<(f64, f64)> {
    let pair = value
        .as_array()
        .filter(|pair| pair.len() >= 2)
        .ok_or_else(|| BuildError("invalid coordinate".to_owned()))?;
    let number = |item: &Value| {
        item.as_f64()
            .ok_or_else(|| BuildError("invalid coordinate value".to_owned()))
    };
    Ok((number(&pair[0])?, number(&pair[1])?))
}

fn land_rings(path: &Path) -> Result<Vec<Ring>> {
    let data = read_json(path)?;
    let features = data
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| BuildError("'features'".to_owned()))?;
    let mut rings = Vec::new();
    for feature in features {
        let geometry = feature
            .get("geometry")
            .ok_or_else(|| BuildError("'geometry'".to_owned()))?;
        let coordinates = geometry
            .get("coordinates")
            .and_then(Value::as_array)
            .ok_or_else(|| BuildError("'coordinates'".to_owned()))?;
        let is_polygon = geometry.get("type").and_then(Value::as_str) == Some("Polygon");
        let polygons: Vec<&Value> = if is_polygon {
            vec![geometry.get("coordinates").unwrap_or(&Value::Null)]
        } else {
            coordinates.iter().collect()
        };
        for polygon in polygons {
            for ring in polygon.as_array().map_or(&[][..], Vec::as_slice) {
                let points = ring
                    .as_array()
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .map(coordinate_pair)
                    .collect::<Result<Ring>>()?;
                rings.push(points);
            }
        }
    }
    Ok(rings)
}

fn cities(path: &Path) -> Result<Vec<Point>> {
    let data = read_json(path)?;
    let features = data
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| BuildError("'features'".to_owned()))?;
    features
        .iter()
        .map(|feature| {
            let properties = feature
                .get("properties")
                .ok_or_else(|| BuildError("'properties'".to_owned()))?;
            let number = |key: &str| {
                properties
                    .get(key)
                    .and_then(Value::as_f64)
                    .ok_or_else(|| BuildError(format!("'{key}'")))
            };
            let population = properties
                .get("pop_max")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            Ok((number("longitude")?, number("latitude")?, population))
        })
        .collect()
}

fn trace(context: &Context, ring: &Ring, width: f64, height: f64) {
    let mut previous_x: Option<f64> = None;
    for &(lon, lat) in ring {
        let (x, y) = to_texture(lon, lat, width, height);
        match previous_x {
            Some(previous) if (x - previous).abs() <= width / 2.0 => context.line_to(x, y),
            _ => context.move_to(x, y),
        }
        previous_x = Some(x);
    }
}

fn fill_rings(context: &Context, rings: &[Ring], width: f64, height: f64) -> Result<()> {
    for shift in [-width, 0.0, width] {
        for ring in rings {
            let mut previous: Option<f64> = None;
            for &(original_lon, lat) in ring {
                let mut lon = original_lon;
                if let Some(previous) = previous {
                    lon += ((previous - lon) / 360.0).round_ties_even() * 360.0;
                }
                let (x, y) = to_texture(lon, lat, width, height);
                if previous.is_none() {
                    context.move_to(x + shift, y);
                } else {
                    context.line_to(x + shift, y);
                }
                previous = Some(lon);
            }
            context.close_path();
        }
    }
    context.fill()?;
    Ok(())
}

fn a8_surface(width: i32, height: i32) -> Result<ImageSurface> {
    Ok(ImageSurface::create(Format::A8, width, height)?)
}

fn land_mask(rings: &[Ring]) -> Result<(Vec<u8>, usize)> {
    let mut surface = a8_surface(MASK_WIDTH, MASK_HEIGHT)?;
    {
        let context = Context::new(&surface)?;
        context.set_fill_rule(FillRule::Winding);
        fill_rings(
            &context,
            rings,
            f64::from(MASK_WIDTH),
            f64::from(MASK_HEIGHT),
        )?;
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data()?.to_vec();
    Ok((data, stride))
}

fn network_points(
    rings: &[Ring],
    places: &[Point],
    random: &mut MersenneTwister,
) -> Result<Vec<Point>> {
    let (mask, stride) = land_mask(rings)?;
    let mut points = places.to_vec();
    let mut attempts = 0;
    while points.len() < NETWORK_POINTS + places.len() && attempts < NETWORK_POINTS * 40 {
        attempts += 1;
        let lat = random.uniform(-0.96, 0.98).asin().to_degrees();
        let lon = random.uniform(-180.0, 180.0);
        let (x, y) = to_texture(lon, lat, f64::from(MASK_WIDTH), f64::from(MASK_HEIGHT));
        let row = (y as i64).min(i64::from(MASK_HEIGHT) - 1);
        let column = (x as i64).min(i64::from(MASK_WIDTH) - 1);
        let index = row * stride as i64 + column;
        let covered = usize::try_from(index)
            .ok()
            .and_then(|index| mask.get(index))
            .is_some_and(|&value| value > 127);
        if covered {
            points.push((lon, lat, 0.0));
        }
    }
    Ok(points)
}

fn angular_distance(first: &Point, second: &Point) -> f64 {
    let delta_lon = (first.0 - second.0 + 540.0).rem_euclid(360.0) - 180.0;
    let delta_lat = first.1 - second.1;
    (delta_lon * ((first.1 + second.1) / 2.0).to_radians().cos()).hypot(delta_lat)
}

fn bucket(value: f64, offset: f64) -> i64 {
    ((value + offset) / LINK_DEGREES).floor() as i64
}

fn network_links(points: &[Point]) -> Vec<(usize, usize)> {
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (index, point) in points.iter().enumerate() {
        buckets
            .entry((bucket(point.0, 180.0), bucket(point.1, 90.0)))
            .or_default()
            .push(index);
    }
    let columns = (360.0 / LINK_DEGREES).floor() as i64 + 1;
    let mut links: HashSet<(usize, usize)> = HashSet::new();
    let mut ordered = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let (bucket_x, bucket_y) = (bucket(point.0, 180.0), bucket(point.1, 90.0));
        let mut candidates: Vec<(f64, usize)> = Vec::new();
        for dx in [-1, 0, 1] {
            for dy in [-1, 0, 1] {
                let key = ((bucket_x + dx).rem_euclid(columns), bucket_y + dy);
                for &other in buckets.get(&key).map_or(&[][..], Vec::as_slice) {
                    if other == index {
                        continue;
                    }
                    let distance = angular_distance(point, &points[other]);
                    if distance <= LINK_DEGREES {
                        candidates.push((distance, other));
                    }
                }
            }
        }
        candidates.sort_by(|first, second| {
            first
                .partial_cmp(second)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for &(_, other) in candidates.iter().take(NEIGHBOURS) {
            let link = (index.min(other), index.max(other));
            if links.insert(link) {
                ordered.push(link);
            }
        }
    }
    ordered
}

fn draw_lights(
    rings: &[Ring],
    places: &[Point],
    random: &mut MersenneTwister,
) -> Result<ImageSurface> {
    let surface = a8_surface(TEXTURE_WIDTH, TEXTURE_HEIGHT)?;
    {
        let context = Context::new(&surface)?;
        let points = network_points(rings, places, random)?;
        let (width, height) = (f64::from(TEXTURE_WIDTH), f64::from(TEXTURE_HEIGHT));
        context.set_line_width(1.3);
        context.set_source_rgba(0.0, 0.0, 0.0, 0.3);
        for (first, second) in network_links(&points) {
            let (x1, y1) = to_texture(points[first].0, points[first].1, width, height);
            let (x2, y2) = to_texture(points[second].0, points[second].1, width, height);
            if (x2 - x1).abs() > width / 2.0 {
                continue;
            }
            context.move_to(x1, y1);
            context.line_to(x2, y2);
        }
        context.stroke()?;
        for &(lon, lat, population) in &points {
            let (x, y) = to_texture(lon, lat, width, height);
            if population <= 0.0 {
                context.arc(x, y, 1.2, 0.0, 2.0 * PI);
                context.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                context.fill()?;
                continue;
            }
            let size = 2.5 + 7.0 * (population.max(10.0).log10() / 7.5).min(1.0).powf(3.0);
            let glow = RadialGradient::new(x, y, 0.0, x, y, size * 1.5);
            glow.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 1.0);
            glow.add_color_stop_rgba(0.2, 0.0, 0.0, 0.0, 0.6);
            glow.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
            context.arc(x, y, size * 1.5, 0.0, 2.0 * PI);
            context.set_source(&glow)?;
            context.fill()?;
        }
    }
    surface.flush();
    Ok(surface)
}

fn draw_land(rings: &[Ring]) -> Result<ImageSurface> {
    let surface = a8_surface(TEXTURE_WIDTH, TEXTURE_HEIGHT)?;
    {
        let context = Context::new(&surface)?;
        context.set_fill_rule(FillRule::Winding);
        fill_rings(
            &context,
            rings,
            f64::from(TEXTURE_WIDTH),
            f64::from(TEXTURE_HEIGHT),
        )?;
    }
    surface.flush();
    Ok(surface)
}

fn draw_coast(rings: &[Ring], colors: &Colors) -> Result<ImageSurface> {
    let accent = hex_to_rgb(colors.get("accent"))?;
    let foreground = hex_to_rgb(colors.get("foreground"))?;
    let line = mix(foreground, accent, 0.3);
    let bright = mix(foreground, WHITE, 0.6);
    let surface = ImageSurface::create(Format::ARgb32, TEXTURE_WIDTH, TEXTURE_HEIGHT)?;
    {
        let context = Context::new(&surface)?;
        context.set_line_join(LineJoin::Round);
        for (width, color, alpha) in [
            (14.0, accent, 0.05),
            (8.0, accent, 0.1),
            (4.0, line, 0.28),
            (2.2, bright, 0.75),
        ] {
            context.set_line_width(width);
            context.set_source_rgba(color[0], color[1], color[2], alpha);
            for ring in rings {
                trace(
                    &context,
                    ring,
                    f64::from(TEXTURE_WIDTH),
                    f64::from(TEXTURE_HEIGHT),
                );
            }
            context.stroke()?;
        }
    }
    surface.flush();
    Ok(surface)
}

fn as_f32(color: [f64; 3]) -> [f32; 3] {
    color.map(|channel| channel as f32)
}

fn bake_params(colors: &Colors) -> Result<BakeParams> {
    let background = hex_to_rgb(colors.get("background"))?;
    let foreground = hex_to_rgb(colors.get("foreground"))?;
    let primary = hex_to_rgb(colors.get("primary"))?;
    let accent = hex_to_rgb(colors.get("accent"))?;
    Ok(BakeParams::new(
        as_f32(mix(background, BLACK, 0.74)),
        as_f32(mix(mix(background, accent, 0.3), BLACK, 0.5)),
        as_f32(mix(primary, BLACK, 0.45)),
        as_f32(mix(mix(primary, foreground, 0.3), BLACK, 0.25)),
        1.0,
        BAKE_SEED,
    ))
}

fn write_layer(path: &Path, texels: &[u32]) -> Result<()> {
    let mut bytes = Vec::with_capacity(texels.len() * 4);
    for texel in texels {
        bytes.extend_from_slice(&texel.to_ne_bytes());
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn build_layers(colors: &Colors, directory: &Path) -> Result<()> {
    let mut random = MersenneTwister::python_seeded(u64::from(BAKE_SEED));
    let geodata = geodata_dir();
    let rings = land_rings(&geodata.join("ne_50m_land.geojson"))?;
    let mut land = draw_land(&rings)?;
    let mut coast = draw_coast(&rings, colors)?;
    let places = cities(&geodata.join("ne_50m_populated_places_simple.geojson"))?;
    let mut lights = draw_lights(&rings, &places, &mut random)?;
    let texels = mip_chain_texels(RUNTIME_WIDTH, RUNTIME_HEIGHT);
    let mut color_layer = vec![0u32; texels];
    let mut surface_layer = vec![0u32; texels];
    let params = bake_params(colors)?;
    let (land_stride, coast_stride, lights_stride) = (
        land.stride() as usize,
        coast.stride() as usize,
        lights.stride() as usize,
    );
    let result = {
        let land_data = land.data()?;
        let coast_data = coast.data()?;
        let lights_data = lights.data()?;
        let source = BakeSource {
            land: &land_data,
            land_stride,
            coast: &coast_data,
            coast_stride,
            lights: &lights_data,
            lights_stride,
            width: TEXTURE_WIDTH as usize,
            height: TEXTURE_HEIGHT as usize,
        };
        bake(
            &source,
            &params,
            &mut color_layer,
            &mut surface_layer,
            RUNTIME_WIDTH,
            RUNTIME_HEIGHT,
        )
    };
    if result != 0 {
        return Err(BuildError(format!(
            "baking the globe layers failed ({result})"
        )));
    }
    let paths = layer_paths(directory);
    for (layer, path) in [&mut color_layer, &mut surface_layer]
        .into_iter()
        .zip(paths.iter())
    {
        build_mips(layer, RUNTIME_WIDTH, RUNTIME_HEIGHT);
        write_layer(path, layer)?;
    }
    Ok(())
}

fn is_globe_directory_name(name: &str) -> bool {
    name.len() == 16
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn theme_colors(paths: &Paths, name: &str) -> Result<Colors> {
    let (_, palette) = load_palette(paths, name)?;
    let value = |key: &str| {
        palette
            .get(key)
            .cloned()
            .ok_or_else(|| BuildError(format!("'{key}'")))
    };
    Ok(Colors {
        values: [
            value(COLOR_KEYS[0])?,
            value(COLOR_KEYS[1])?,
            value(COLOR_KEYS[2])?,
            value(COLOR_KEYS[3])?,
        ],
    })
}

fn wanted_directories(paths: &Paths) -> HashSet<String> {
    available_themes(paths)
        .iter()
        .filter_map(|name| theme_colors(paths, name).ok())
        .filter_map(|colors| {
            cache_dir(&colors)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect()
}

fn older_than(path: &Path, age: Duration) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|elapsed| elapsed > age)
}

fn prune_cache(paths: &Paths, current: &Path) {
    let mut wanted = wanted_directories(paths);
    if wanted.is_empty() {
        return;
    }
    if let Some(name) = current.file_name() {
        wanted.insert(name.to_string_lossy().into_owned());
    }
    let Ok(entries) = fs::read_dir(globe_root()) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let is_directory = path.is_dir();
        let stale = older_than(&path, STALE_STAGING);
        let remove_directory = is_directory
            && ((is_globe_directory_name(&name) && !wanted.contains(&name))
                || (name.starts_with('.') && stale));
        let is_file = path.is_file();
        let remove_file = is_file
            && ((name.starts_with("libglobe-") && name.ends_with(".so"))
                || (name.starts_with(".libglobe-") && stale));
        if remove_directory {
            let _ = fs::remove_dir_all(&path);
        } else if remove_file {
            let _ = fs::remove_file(&path);
        }
    }
}

fn build(paths: &Paths, colors: &Colors) -> Result<PathBuf> {
    let directory = cache_dir(colors);
    if is_ready(&directory) {
        return Ok(directory);
    }
    let geodata = geodata_dir();
    if !geodata.join("ne_50m_land.geojson").is_file()
        || !geodata
            .join("ne_50m_populated_places_simple.geojson")
            .is_file()
    {
        return Err(BuildError(format!(
            "map data missing in {}",
            geodata.display()
        )));
    }
    let root = globe_root();
    fs::create_dir_all(&root)?;
    let lock = File::create(root.join(".build.lock"))?;
    lock.lock()?;
    if !is_ready(&directory) {
        let name = directory
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let staging = root.join(format!(".{name}.{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir(&staging)?;
        let result = build_layers(colors, &staging)
            .and_then(|()| Ok(fs::write(staging.join("ready"), "ok\n")?))
            .and_then(|()| {
                let _ = fs::remove_dir_all(&directory);
                Ok(fs::rename(&staging, &directory)?)
            });
        let _ = fs::remove_dir_all(&staging);
        result?;
    }
    prune_cache(paths, &directory);
    Ok(directory)
}

fn run(arguments: &[String]) -> Result<String> {
    let paths = Paths::from_environment();
    let name = match arguments.first().filter(|name| !name.is_empty()) {
        Some(name) => name.clone(),
        None => current_theme(&paths).unwrap_or_else(|| DEFAULT_THEME.to_owned()),
    };
    let directory = build(&paths, &theme_colors(&paths, &name)?)?;
    let mut size = 0u64;
    for path in layer_paths(&directory) {
        size += fs::metadata(path)?.len();
    }
    Ok(format!(
        "{} {:.1} MB",
        directory.display(),
        size as f64 / 1_000_000.0
    ))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("globe-builder: {error}");
            ExitCode::FAILURE
        }
    }
}
