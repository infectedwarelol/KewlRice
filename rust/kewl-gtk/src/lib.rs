use gdk_pixbuf::Pixbuf;
use gdk_pixbuf::prelude::*;
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::env;
use std::f64::consts::PI;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use theme_switch::{Paths, active_palette};

const SLASH_SUFFIX: &str = "-slash";
const SLASH_PATH: &str =
    "<path stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"m3 3 18 18\"/>";

pub type Rgb = [f64; 3];

pub fn home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn hypr_dir() -> PathBuf {
    home().join(".config").join("hypr")
}

pub fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn hex_to_rgb(color: &str) -> Option<Rgb> {
    let color = color.trim_start_matches('#');
    let channel = |start: usize| {
        color
            .get(start..start + 2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .map(|value| f64::from(value) / 255.0)
    };
    Some([channel(0)?, channel(2)?, channel(4)?])
}

pub fn rgb_to_hex(color: Rgb) -> String {
    let channel = |value: f64| (value * 255.0).round_ties_even() as i64;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(color[0]),
        channel(color[1]),
        channel(color[2])
    )
}

pub fn rgba_to_hex(color: &gdk::RGBA) -> String {
    rgb_to_hex([color.red(), color.green(), color.blue()])
}

pub fn theme_colors(fallback: &[(&'static str, &'static str)]) -> HashMap<&'static str, Rgb> {
    let fallback_colors = || {
        fallback
            .iter()
            .filter_map(|(key, value)| Some((*key, hex_to_rgb(value)?)))
            .collect()
    };
    let Ok(palette) = active_palette(&Paths::from_environment()) else {
        return fallback_colors();
    };
    let mut colors = HashMap::with_capacity(fallback.len());
    for (key, value) in fallback {
        let chosen = palette.get(*key).map_or(*value, String::as_str);
        match hex_to_rgb(chosen) {
            Some(color) => {
                colors.insert(*key, color);
            }
            None => return fallback_colors(),
        }
    }
    colors
}

pub fn palette_hex(fallback: &[(&'static str, &'static str)]) -> HashMap<&'static str, String> {
    let palette = active_palette(&Paths::from_environment()).ok();
    fallback
        .iter()
        .map(|(key, value)| {
            let chosen = palette
                .as_ref()
                .and_then(|palette| palette.get(*key))
                .map_or(*value, String::as_str);
            (*key, chosen.to_owned())
        })
        .collect()
}

pub fn rgba(color: &str, alpha: f64) -> String {
    let color = color.trim_start_matches('#');
    let channel = |start: usize| {
        color
            .get(start..start + 2)
            .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            .unwrap_or(0)
    };
    format!(
        "rgba({}, {}, {}, {alpha})",
        channel(0),
        channel(2),
        channel(4)
    )
}

pub fn title_case(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut previous_is_letter = false;
    for character in text.chars() {
        if previous_is_letter {
            output.extend(character.to_lowercase());
        } else {
            output.extend(character.to_uppercase());
        }
        previous_is_letter = character.is_alphabetic();
    }
    output
}

pub fn reduce_motion() -> bool {
    gtk::Settings::default().is_some_and(|settings| !settings.is_gtk_enable_animations())
}

pub fn text_scale(base_points: f64) -> f64 {
    let points = gtk::Settings::default()
        .and_then(|settings| settings.gtk_font_name())
        .map(|name| {
            f64::from(pango::FontDescription::from_string(&name).size()) / f64::from(pango::SCALE)
        })
        .unwrap_or(0.0);
    if points > 0.0 {
        points / base_points
    } else {
        1.0
    }
}

pub fn play(sound: &str) {
    let path = hypr_dir().join("sounds").join(sound);
    if path.is_file() {
        let _ = Command::new("pw-play")
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
    }
}

pub fn rounded_rectangle(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) {
    cr.new_sub_path();
    cr.arc(x + width - radius, y + radius, radius, -PI / 2.0, 0.0);
    cr.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        PI / 2.0,
    );
    cr.arc(x + radius, y + height - radius, radius, PI / 2.0, PI);
    cr.arc(x + radius, y + radius, radius, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

thread_local! {
    static ICON_SOURCES: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
    static ICON_CACHE: RefCell<HashMap<(String, i32, String), Option<Pixbuf>>> = RefCell::new(HashMap::new());
}

fn icon_sources() -> HashMap<String, String> {
    let mut sources = HashMap::new();
    let Ok(entries) = fs::read_dir(hypr_dir().join("icons")) else {
        return sources;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("svg") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if let Ok(text) = fs::read_to_string(&path) {
            sources.insert(stem.to_owned(), text);
        }
    }
    sources
}

fn icon_source(name: &str) -> Option<String> {
    ICON_SOURCES.with(|sources| {
        let mut sources = sources.borrow_mut();
        let sources = sources.get_or_insert_with(icon_sources);
        if let Some(source) = sources.get(name) {
            return Some(source.clone());
        }
        let base = name.strip_suffix(SLASH_SUFFIX)?;
        sources
            .get(base)
            .map(|source| source.replacen("</svg>", &format!("  {SLASH_PATH}\n</svg>"), 1))
    })
}

fn render_icon(name: &str, size: i32, color: &str) -> Option<Pixbuf> {
    let source = icon_source(name)?;
    let markup = source.replace("currentColor", color).replacen(
        "<svg ",
        &format!("<svg width=\"{size}\" height=\"{size}\" "),
        1,
    );
    let loader = gdk_pixbuf::PixbufLoader::with_type("svg").ok()?;
    loader.write(markup.as_bytes()).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

pub fn icon_pixbuf(name: &str, size: i32, color: &str) -> Option<Pixbuf> {
    let key = (name.to_owned(), size, color.to_owned());
    if let Some(cached) = ICON_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return cached;
    }
    let pixbuf = render_icon(name, size, color);
    ICON_CACHE.with(|cache| cache.borrow_mut().insert(key, pixbuf.clone()));
    pixbuf
}

pub fn use_rgba_visual(window: &gtk::Window) {
    if let Some(visual) = WidgetExt::screen(window).and_then(|screen| screen.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
}

pub fn fullscreen_overlay(
    window: &gtk::Window,
    namespace: &str,
    keyboard: gtk_layer_shell::KeyboardMode,
) {
    use gtk_layer_shell::{Edge, Layer, LayerShell};
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(namespace);
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(keyboard);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }
}

#[derive(Clone)]
pub struct ThemedImage {
    pub image: gtk::Image,
    name: std::rc::Rc<RefCell<String>>,
    size: i32,
}

impl ThemedImage {
    pub fn new(name: &str, size: i32) -> Self {
        let themed = ThemedImage {
            image: gtk::Image::new(),
            name: std::rc::Rc::new(RefCell::new(name.to_owned())),
            size,
        };
        let painter = themed.clone();
        themed.image.connect_style_updated(move |_| painter.paint());
        let painter = themed.clone();
        themed
            .image
            .connect_state_flags_changed(move |_, _| painter.paint());
        themed
    }

    pub fn paint(&self) {
        let context = self.image.style_context();
        let color = rgba_to_hex(&context.color(self.image.state_flags()));
        if let Some(pixbuf) = icon_pixbuf(&self.name.borrow(), self.size, &color) {
            self.image.set_from_pixbuf(Some(&pixbuf));
        }
    }

    pub fn set_icon(&self, name: &str) {
        if *self.name.borrow() == name {
            return;
        }
        *self.name.borrow_mut() = name.to_owned();
        self.paint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_round_like_python() {
        assert_eq!(rgb_to_hex([0.5, 1.0, 0.0]), "#80ff00");
        assert_eq!(hex_to_rgb("#ff0000"), Some([1.0, 0.0, 0.0]));
    }
}
