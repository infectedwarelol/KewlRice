use atk::prelude::*;
use cairo::{
    Context, Filter, FontSlant, FontWeight, Format, ImageSurface, LinearGradient, Operator,
};
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use kewl_gtk::{
    Rgb, fullscreen_overlay, hex_to_rgb, reduce_motion, rounded_rectangle, runtime_dir, text_scale,
    title_case, use_rgba_visual,
};
use kewl_hypr::sha1::sha1_hex;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;
use std::f64::consts::PI;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::SystemTime;
use theme_switch::{Palette, contrast_ratio};

const THUMBNAIL_HEIGHT: i32 = 720;
const THUMBNAIL_LIMIT: usize = 40;
const DOT_KEYS: [&str; 6] = [
    "background",
    "surface",
    "primary",
    "secondary",
    "accent",
    "foreground",
];
const SCROLL_RATE: f64 = 12.0;
const FOCUS_GROWTH: f64 = 0.16;
const CARD_MARGIN: f64 = 40.0;
const FONT: &str = "Noto Sans";
const BASE_FONT_POINTS: f64 = 10.0;

pub struct Entry {
    pub name: String,
    pub palette: Palette,
    pub wallpaper: Option<PathBuf>,
    thumbnail: Option<Pixbuf>,
}

impl Entry {
    pub fn new(name: String, palette: Palette, wallpaper: Option<PathBuf>) -> Self {
        Entry {
            name,
            palette,
            wallpaper,
            thumbnail: None,
        }
    }

    fn color(&self, key: &str) -> Rgb {
        self.palette
            .get(key)
            .and_then(|value| hex_to_rgb(value))
            .unwrap_or([0.0; 3])
    }

    fn label(&self) -> String {
        title_case(&self.name.replace(['-', '_'], " "))
    }
}

fn pid_file() -> PathBuf {
    runtime_dir().join("kewl-theme-picker.pid")
}

fn thumbnail_dir() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| kewl_gtk::home().join(".cache"))
        .join("kewlrice/thumbnails")
}

fn is_theme_switcher(pid: i32) -> bool {
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|command_line| {
        [&b"theme_switch"[..], b"theme-switch", b"theme-picker"]
            .iter()
            .any(|marker| {
                command_line
                    .windows(marker.len())
                    .any(|window| window == *marker)
            })
    })
}

fn close_running_picker() -> bool {
    let Some(pid) = fs::read_to_string(pid_file())
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
    else {
        return false;
    };
    if pid == std::process::id() as i32 || !is_theme_switcher(pid) {
        let _ = fs::remove_file(pid_file());
        return false;
    }
    let delivered = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !delivered && !Path::new(&format!("/proc/{pid}")).exists() {
        let _ = fs::remove_file(pid_file());
    }
    delivered
}

fn prune_thumbnails(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|extension| extension.to_str()) == Some("png")
                && !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        })
        .map(|path| {
            let modified = fs::metadata(&path)
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            (modified, path)
        })
        .collect();
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(THUMBNAIL_LIMIT) {
        let _ = fs::remove_file(path);
    }
}

fn load_thumbnail(wallpaper: Option<&Path>) -> Option<Pixbuf> {
    let wallpaper = wallpaper?;
    let metadata = fs::metadata(wallpaper).ok()?;
    let modified = i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec());
    let key = sha1_hex(
        format!(
            "{}:{modified}:{}:{THUMBNAIL_HEIGHT}",
            wallpaper.display(),
            metadata.len()
        )
        .as_bytes(),
    );
    let directory = thumbnail_dir();
    let cached = directory.join(format!("{key}.png"));
    if cached.is_file() {
        if let Ok(file) = fs::File::options().write(true).open(&cached) {
            let _ = file.set_modified(SystemTime::now());
        }
        return Pixbuf::from_file(&cached).ok();
    }
    let pixbuf = Pixbuf::from_file_at_scale(wallpaper, -1, THUMBNAIL_HEIGHT, true).ok()?;
    fs::create_dir_all(&directory).ok()?;
    let temporary = directory.join(format!(".{key}.{}.png", std::process::id()));
    if pixbuf.savev(&temporary, "png", &[]).is_ok() && fs::rename(&temporary, &cached).is_ok() {
        prune_thumbnails(&directory);
    } else {
        let _ = fs::remove_file(&temporary);
    }
    Some(pixbuf)
}

fn card_path(cr: &Context, cx: f64, cy: f64, width: f64, height: f64, skew: f64) {
    cr.new_path();
    cr.move_to(cx - width / 2.0 + skew / 2.0, cy - height / 2.0);
    cr.line_to(cx + width / 2.0 + skew / 2.0, cy - height / 2.0);
    cr.line_to(cx + width / 2.0 - skew / 2.0, cy + height / 2.0);
    cr.line_to(cx - width / 2.0 - skew / 2.0, cy + height / 2.0);
    cr.close_path();
}

fn readable_on(background: &str, palette: &Palette) -> Rgb {
    let foreground = palette.get("foreground").map_or("#ffffff", String::as_str);
    let back = palette.get("background").map_or("#000000", String::as_str);
    let foreground_ratio = contrast_ratio(foreground, background).unwrap_or(0.0);
    let background_ratio = contrast_ratio(back, background).unwrap_or(0.0);
    let chosen = if background_ratio > foreground_ratio {
        back
    } else {
        foreground
    };
    hex_to_rgb(chosen).unwrap_or([1.0; 3])
}

#[derive(Clone, Copy)]
struct Layout {
    width: i32,
    height: i32,
    card_width: f64,
    card_height: f64,
    skew: f64,
    cx: f64,
    cy: f64,
    dirty: (i32, i32, i32, i32),
    cards: (i32, i32, i32, i32),
}

fn compute_layout(width: i32, height: i32) -> Layout {
    let card_height = f64::from(height) * 0.42;
    let card_width = card_height * 0.6;
    let skew = card_height * 0.22;
    let (cx, cy) = (f64::from(width) / 2.0, f64::from(height) / 2.0 + 10.0);
    let top = (cy - card_height * 0.58 - 70.0) as i32;
    let bottom = (cy + card_height * 0.58 + 70.0) as i32;
    let band = card_height * (1.0 + FOCUS_GROWTH) / 2.0;
    let cards_top = (cy - band - 12.0) as i32;
    let cards_bottom = (cy + band + 52.0) as i32;
    Layout {
        width,
        height,
        card_width,
        card_height,
        skew,
        cx,
        cy,
        dirty: (0, top, width, bottom - top),
        cards: (0, cards_top, width, cards_bottom - cards_top),
    }
}

type CardBox = (usize, (f64, f64, f64, f64));

struct Picker {
    entries: Vec<Entry>,
    current: Option<String>,
    selected: Cell<usize>,
    position: Cell<f64>,
    choice: RefCell<Option<String>>,
    finished: Cell<bool>,
    card_boxes: RefCell<Vec<CardBox>>,
    layout: Cell<Option<Layout>>,
    background: RefCell<Option<ImageSurface>>,
    sprites: RefCell<HashMap<(usize, bool), ImageSurface>>,
    labels: RefCell<HashMap<usize, ImageSurface>>,
    last_frame_time: Cell<Option<f64>>,
    drawn_position: Cell<Option<f64>>,
    drawn_selected: Cell<Option<usize>>,
    reduce_motion: bool,
    text_scale: f64,
    window: gtk::Window,
    area: gtk::DrawingArea,
}

impl Picker {
    fn describe(&self) {
        let entry = &self.entries[self.selected.get()];
        let active = if Some(&entry.name) == self.current.as_ref() {
            ", active"
        } else {
            ""
        };
        let description = format!(
            "Theme picker. {}{active}. Arrows to choose, Enter to apply, Escape to close",
            entry.label()
        );
        if let Some(accessible) = self.area.accessible() {
            accessible.set_name(&description);
        }
    }

    fn move_by(&self, step: isize) {
        let count = self.entries.len() as isize;
        let next = (self.selected.get() as isize + step).rem_euclid(count) as usize;
        self.selected.set(next);
        self.describe();
    }

    fn finish(&self, choice: Option<String>) {
        if self.finished.replace(true) {
            return;
        }
        *self.choice.borrow_mut() = choice;
        gtk::main_quit();
    }

    fn selected_name(&self) -> String {
        self.entries[self.selected.get()].name.clone()
    }

    fn on_frame(&self, clock: &gdk::FrameClock) {
        let now = clock.frame_time() as f64 / 1_000_000.0;
        let elapsed = self
            .last_frame_time
            .get()
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.last_frame_time.set(Some(now));
        let selected = self.selected.get() as f64;
        let difference = selected - self.position.get();
        if difference.abs() > 0.0005 && !self.reduce_motion {
            self.position
                .set(self.position.get() + difference * (1.0 - (-SCROLL_RATE * elapsed).exp()));
        } else {
            self.position.set(selected);
        }
        if let Some(layout) = self.layout.get() {
            let area = if Some(self.selected.get()) != self.drawn_selected.get() {
                Some(layout.dirty)
            } else if Some(self.position.get()) != self.drawn_position.get() {
                Some(layout.cards)
            } else {
                None
            };
            if let Some((x, y, width, height)) = area {
                self.area.queue_draw_area(x, y, width, height);
            }
        }
    }

    fn on_key(&self, key: gdk::keys::Key) {
        use gdk::keys::constants as keys;
        if key == keys::Escape {
            self.finish(None);
        } else if [keys::Return, keys::KP_Enter, keys::space].contains(&key) {
            self.finish(Some(self.selected_name()));
        } else if [keys::Left, keys::Up, keys::ISO_Left_Tab].contains(&key) {
            self.move_by(-1);
        } else if [keys::Right, keys::Down, keys::Tab].contains(&key) {
            self.move_by(1);
        }
    }

    fn on_click(&self, event: &gdk::EventButton) {
        if event.button() == 3 {
            self.finish(None);
            return;
        }
        let (x, y) = event.position();
        let hit = self
            .card_boxes
            .borrow()
            .iter()
            .rev()
            .find(|(_, (left, top, right, bottom))| {
                *left <= x && x <= *right && *top <= y && y <= *bottom
            })
            .map(|(index, _)| *index);
        match hit {
            Some(index) if index == self.selected.get() => {
                self.finish(Some(self.entries[index].name.clone()))
            }
            Some(index) => {
                self.selected.set(index);
                self.describe();
            }
            None => self.finish(None),
        }
    }

    fn on_scroll(&self, event: &gdk::EventScroll) {
        match event.direction() {
            gdk::ScrollDirection::Up | gdk::ScrollDirection::Left => self.move_by(-1),
            gdk::ScrollDirection::Down | gdk::ScrollDirection::Right => self.move_by(1),
            gdk::ScrollDirection::Smooth => {
                let (delta_x, delta_y) = event.delta();
                let delta = if delta_y.abs() >= delta_x.abs() {
                    delta_y
                } else {
                    delta_x
                };
                if delta.abs() >= 0.5 {
                    self.move_by(if delta > 0.0 { 1 } else { -1 });
                }
            }
            _ => {}
        }
    }

    fn card_sprite(&self, index: usize, focused: bool) -> Option<ImageSurface> {
        if let Some(sprite) = self.sprites.borrow().get(&(index, focused)) {
            return Some(sprite.clone());
        }
        let layout = self.layout.get()?;
        let grow = 1.0 + FOCUS_GROWTH;
        let (width, height, skew) = (
            layout.card_width * grow,
            layout.card_height * grow,
            layout.skew * grow,
        );
        let box_width = width + skew;
        let surface = ImageSurface::create(
            Format::ARgb32,
            box_width.ceil() as i32 + 2 * CARD_MARGIN as i32,
            height.ceil() as i32 + 2 * CARD_MARGIN as i32,
        )
        .ok()?;
        {
            let cr = Context::new(&surface).ok()?;
            let (cx, cy) = (
                f64::from(surface.width()) / 2.0,
                f64::from(surface.height()) / 2.0,
            );
            let entry = &self.entries[index];
            if focused {
                for ring in (1..=6).rev() {
                    let grow_by = f64::from(ring) * 5.0;
                    card_path(&cr, cx, cy + 8.0, width + grow_by, height + grow_by, skew);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.06);
                    cr.fill().ok()?;
                }
            }
            cr.save().ok()?;
            card_path(&cr, cx, cy, width, height, skew);
            cr.clip();
            match &entry.thumbnail {
                Some(thumbnail) => {
                    let (thumbnail_width, thumbnail_height) =
                        (f64::from(thumbnail.width()), f64::from(thumbnail.height()));
                    let scale = (box_width / thumbnail_width).max(height / thumbnail_height);
                    cr.save().ok()?;
                    cr.translate(
                        cx - thumbnail_width * scale / 2.0,
                        cy - thumbnail_height * scale / 2.0,
                    );
                    cr.scale(scale, scale);
                    cr.set_source_pixbuf(thumbnail, 0.0, 0.0);
                    cr.source().set_filter(Filter::Good);
                    cr.paint().ok()?;
                    cr.restore().ok()?;
                }
                None => {
                    let gradient = LinearGradient::new(
                        cx - box_width / 2.0,
                        cy - height / 2.0,
                        cx + box_width / 2.0,
                        cy + height / 2.0,
                    );
                    let [r, g, b] = entry.color("primary");
                    gradient.add_color_stop_rgb(0.0, r, g, b);
                    let [r, g, b] = entry.color("background");
                    gradient.add_color_stop_rgb(1.0, r, g, b);
                    cr.set_source(&gradient).ok()?;
                    cr.paint().ok()?;
                }
            }
            if !focused {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                cr.paint().ok()?;
            }
            let shine = LinearGradient::new(cx, cy - height / 2.0, cx, cy + height / 2.0);
            shine.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.10);
            shine.add_color_stop_rgba(0.4, 1.0, 1.0, 1.0, 0.0);
            cr.set_source(&shine).ok()?;
            cr.paint().ok()?;
            cr.restore().ok()?;
            card_path(&cr, cx, cy, width, height, skew);
            if focused {
                let [r, g, b] = entry.color("accent");
                cr.set_source_rgba(r, g, b, 1.0);
                cr.set_line_width(3.0);
            } else {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                cr.set_line_width(1.0);
            }
            cr.stroke().ok()?;
        }
        surface.flush();
        self.sprites
            .borrow_mut()
            .insert((index, focused), surface.clone());
        Some(surface)
    }

    fn draw_card(&self, cr: &Context, index: usize, cx: f64, cy: f64, focus: f64) {
        let scale = (1.0 + FOCUS_GROWTH * focus) / (1.0 + FOCUS_GROWTH);
        let mut layers = Vec::with_capacity(2);
        if focus < 0.995
            && let Some(sprite) = self.card_sprite(index, false)
        {
            layers.push((sprite, 1.0));
        }
        if focus > 0.005
            && let Some(sprite) = self.card_sprite(index, true)
        {
            layers.push((sprite, if focus >= 0.995 { 1.0 } else { focus }));
        }
        for (sprite, alpha) in layers {
            let _ = cr.save();
            cr.translate(
                cx - f64::from(sprite.width()) * scale / 2.0,
                cy - f64::from(sprite.height()) * scale / 2.0,
            );
            cr.scale(scale, scale);
            let _ = cr.set_source_surface(&sprite, 0.0, 0.0);
            cr.source().set_filter(Filter::Bilinear);
            let _ = cr.paint_with_alpha(alpha);
            let _ = cr.restore();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &self,
        cr: &Context,
        text: &str,
        x: f64,
        y: f64,
        size: f64,
        color: Rgb,
        bold: bool,
    ) -> f64 {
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
        let advance = cr
            .text_extents(text)
            .map_or(0.0, |extents| extents.x_advance());
        cr.move_to(x, y);
        cr.set_source_rgba(color[0], color[1], color[2], 1.0);
        let _ = cr.show_text(text);
        advance
    }

    fn draw_pill(&self, cr: &Context, entry: &Entry, cx: f64, y: f64) {
        let foreground = entry.color("foreground");
        let label = entry.label();
        let badge = if Some(&entry.name) == self.current.as_ref() {
            "Active"
        } else {
            ""
        };
        cr.select_font_face(FONT, FontSlant::Normal, FontWeight::Bold);
        cr.set_font_size(15.0 * self.text_scale);
        let label_width = cr
            .text_extents(&label)
            .map_or(0.0, |extents| extents.x_advance());
        cr.select_font_face(FONT, FontSlant::Normal, FontWeight::Bold);
        cr.set_font_size(11.0 * self.text_scale);
        let badge_width = if badge.is_empty() {
            0.0
        } else {
            cr.text_extents(badge)
                .map_or(0.0, |extents| extents.x_advance())
                + 16.0
        };
        let (dot, gap, padding) = (16.0, 8.0, 14.0);
        let width = padding * 2.0 + label_width + 14.0 + DOT_KEYS.len() as f64 * (dot + gap) - gap
            + if badge.is_empty() {
                0.0
            } else {
                badge_width + 10.0
            };
        let height = 38.0;
        let left = cx - width / 2.0;
        rounded_rectangle(cr, left, y, width, height, height / 2.0);
        let [r, g, b] = entry.color("surface");
        cr.set_source_rgba(r, g, b, 0.85);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(foreground[0], foreground[1], foreground[2], 0.15);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        let mut x = left + padding;
        x += self.draw_text(cr, &label, x, y + 25.0, 15.0, foreground, true) + 14.0;
        for key in DOT_KEYS {
            cr.new_path();
            cr.arc(x + dot / 2.0, y + height / 2.0, dot / 2.0, 0.0, 2.0 * PI);
            let [r, g, b] = entry.color(key);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(foreground[0], foreground[1], foreground[2], 0.35);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            x += dot + gap;
        }
        if !badge.is_empty() {
            x += 10.0 - gap;
            rounded_rectangle(cr, x, y + 9.0, badge_width, 20.0, 10.0);
            let [r, g, b] = entry.color("accent");
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
            let accent = entry
                .palette
                .get("accent")
                .map_or("#ffffff", String::as_str);
            self.draw_text(
                cr,
                badge,
                x + 8.0,
                y + 23.0,
                11.0,
                readable_on(accent, &entry.palette),
                true,
            );
        }
    }

    fn label_sprite(&self, index: usize) -> Option<ImageSurface> {
        if let Some(sprite) = self.labels.borrow().get(&index) {
            return Some(sprite.clone());
        }
        let layout = self.layout.get()?;
        let sprite = ImageSurface::create(Format::ARgb32, layout.width, layout.dirty.3).ok()?;
        {
            let cr = Context::new(&sprite).ok()?;
            cr.translate(0.0, -f64::from(layout.dirty.1));
            self.draw_pill(
                &cr,
                &self.entries[index],
                layout.cx,
                layout.cy - layout.card_height * 0.58 - 62.0,
            );
        }
        sprite.flush();
        self.labels.borrow_mut().insert(index, sprite.clone());
        Some(sprite)
    }

    fn render_background(&self) {
        let Some(layout) = self.layout.get() else {
            return;
        };
        let Ok(surface) = ImageSurface::create(Format::ARgb32, layout.width, layout.height) else {
            return;
        };
        if let Ok(cr) = Context::new(&surface) {
            let current = self
                .entries
                .iter()
                .find(|entry| Some(&entry.name) == self.current.as_ref())
                .unwrap_or(&self.entries[0]);
            let [r, g, b] = current.color("background");
            cr.set_source_rgba(r, g, b, 0.6);
            let _ = cr.paint();
        }
        surface.flush();
        *self.background.borrow_mut() = Some(surface);
    }

    fn draw(&self, cr: &Context) {
        let (width, height) = (self.area.allocated_width(), self.area.allocated_height());
        let stale = self
            .layout
            .get()
            .is_none_or(|layout| layout.width != width || layout.height != height);
        if stale {
            self.layout.set(Some(compute_layout(width, height)));
            self.sprites.borrow_mut().clear();
            self.labels.borrow_mut().clear();
            self.render_background();
        }
        let Some(layout) = self.layout.get() else {
            return;
        };
        cr.set_operator(Operator::Source);
        if let Some(background) = self.background.borrow().as_ref() {
            let _ = cr.set_source_surface(background, 0.0, 0.0);
            let _ = cr.paint();
        }
        cr.set_operator(Operator::Over);
        let position = self.position.get();
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        order.sort_by(|first, second| {
            let first = -(*first as f64 - position).abs();
            let second = -(*second as f64 - position).abs();
            first
                .partial_cmp(&second)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut boxes = Vec::with_capacity(order.len());
        for index in order {
            let distance = index as f64 - position;
            let focus = (1.0 - distance.abs()).max(0.0);
            let scale = 1.0 + FOCUS_GROWTH * focus;
            let x = layout.cx + distance * layout.card_width * 1.02;
            if x + layout.card_width < -layout.skew
                || x - layout.card_width > f64::from(width) + layout.skew
            {
                continue;
            }
            let (card_width, card_height) = (layout.card_width * scale, layout.card_height * scale);
            self.draw_card(cr, index, x, layout.cy, focus);
            boxes.push((
                index,
                (
                    x - card_width / 2.0 - layout.skew / 2.0,
                    layout.cy - card_height / 2.0,
                    x + card_width / 2.0 + layout.skew / 2.0,
                    layout.cy + card_height / 2.0,
                ),
            ));
        }
        *self.card_boxes.borrow_mut() = boxes;
        if let Some(labels) = self.label_sprite(self.selected.get()) {
            let _ = cr.set_source_surface(&labels, 0.0, f64::from(layout.dirty.1));
            let _ = cr.paint();
        }
        self.drawn_position.set(Some(position));
        self.drawn_selected.set(Some(self.selected.get()));
    }

    fn prerender(&self) {
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let Some(monitor) = display.primary_monitor().or_else(|| display.monitor(0)) else {
            return;
        };
        let geometry = monitor.geometry();
        self.layout
            .set(Some(compute_layout(geometry.width(), geometry.height())));
        self.render_background();
        for index in 0..self.entries.len() {
            self.card_sprite(index, false);
            self.card_sprite(index, true);
            self.label_sprite(index);
        }
    }
}

fn build(entries: Vec<Entry>, current: Option<String>) -> Rc<Picker> {
    let selected = current
        .as_ref()
        .and_then(|current| entries.iter().position(|entry| &entry.name == current))
        .unwrap_or(0);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    fullscreen_overlay(
        &window,
        "kewl-theme-picker",
        gtk_layer_shell::KeyboardMode::Exclusive,
    );
    use_rgba_visual(&window);
    window.set_app_paintable(true);
    let area = gtk::DrawingArea::new();
    area.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::SCROLL_MASK
            | gdk::EventMask::SMOOTH_SCROLL_MASK,
    );
    window.add(&area);
    let picker = Rc::new(Picker {
        entries,
        current,
        selected: Cell::new(selected),
        position: Cell::new(selected as f64),
        choice: RefCell::new(None),
        finished: Cell::new(false),
        card_boxes: RefCell::new(Vec::new()),
        layout: Cell::new(None),
        background: RefCell::new(None),
        sprites: RefCell::new(HashMap::new()),
        labels: RefCell::new(HashMap::new()),
        last_frame_time: Cell::new(None),
        drawn_position: Cell::new(None),
        drawn_selected: Cell::new(None),
        reduce_motion: reduce_motion(),
        text_scale: text_scale(BASE_FONT_POINTS),
        window,
        area,
    });
    {
        let drawing = Rc::clone(&picker);
        picker.area.connect_draw(move |_, cr| {
            drawing.draw(cr);
            glib::Propagation::Proceed
        });
    }
    {
        let clicking = Rc::clone(&picker);
        picker.area.connect_button_press_event(move |_, event| {
            clicking.on_click(event);
            glib::Propagation::Stop
        });
    }
    {
        let scrolling = Rc::clone(&picker);
        picker.area.connect_scroll_event(move |_, event| {
            scrolling.on_scroll(event);
            glib::Propagation::Stop
        });
    }
    {
        let typing = Rc::clone(&picker);
        picker.window.connect_key_press_event(move |_, event| {
            typing.on_key(event.keyval());
            glib::Propagation::Stop
        });
    }
    picker.describe();
    picker
}

fn run(picker: &Rc<Picker>) -> Option<String> {
    picker.prerender();
    picker.window.show_all();
    {
        let ticking = Rc::clone(picker);
        picker.area.add_tick_callback(move |_, clock| {
            ticking.on_frame(clock);
            glib::ControlFlow::Continue
        });
    }
    let signal_fired = Rc::new(Cell::new(false));
    let close_signal = {
        let closing = Rc::clone(picker);
        let fired = Rc::clone(&signal_fired);
        glib::unix_signal_add_local(15, move || {
            fired.set(true);
            closing.finish(None);
            glib::ControlFlow::Break
        })
    };
    gtk::main();
    if !signal_fired.get() {
        close_signal.remove();
    }
    unsafe { picker.window.destroy() };
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    picker.choice.borrow_mut().take()
}

pub fn pick_theme(mut entries: Vec<Entry>, current: Option<String>) -> Option<String> {
    if close_running_picker() || entries.is_empty() {
        return None;
    }
    let own_pid = std::process::id().to_string();
    let _ = fs::write(pid_file(), &own_pid);
    for entry in &mut entries {
        entry.thumbnail = load_thumbnail(entry.wallpaper.as_deref());
    }
    let picker = build(entries, current);
    let choice = run(&picker);
    if fs::read_to_string(pid_file()).is_ok_and(|text| text.trim() == own_pid) {
        let _ = fs::remove_file(pid_file());
    }
    choice
}
