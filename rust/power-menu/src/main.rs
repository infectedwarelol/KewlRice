use atk::prelude::*;
use cairo::{Context, Filter, FontSlant, FontWeight, Operator};
use gdk::prelude::GdkPixbufExt;
use gtk::prelude::*;
use kewl_gtk::{
    Rgb, fullscreen_overlay, hypr_dir, icon_pixbuf, play, reduce_motion, rgb_to_hex,
    rounded_rectangle, runtime_dir, text_scale, theme_colors, use_rgba_visual,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

const LOGOUT_COMMAND: &str =
    "command -v hyprshutdown >/dev/null 2>&1 && hyprshutdown || hyprctl dispatch 'hl.dsp.exit()'";
const FALLBACK_COLORS: [(&str, &str); 6] = [
    ("background", "#2c0809"),
    ("foreground", "#f3e6e4"),
    ("surface", "#460f11"),
    ("primary", "#800020"),
    ("accent", "#c06a73"),
    ("urgent", "#ffc857"),
];
const ICON_PIXELS: i32 = 128;
const ICON_SCALE: f64 = 0.32;
const TILE_SIZE: f64 = 150.0;
const TILE_GAP: f64 = 34.0;
const FOCUS_GROWTH: f64 = 0.12;
const EASE_RATE: f64 = 16.0;
const FONT: &str = "Noto Sans";
const BASE_FONT_POINTS: f64 = 10.0;
const SCRIM_ALPHA: f64 = 0.75;
const HINT_ALPHA: f64 = 0.8;
const ACTION_DELAY: Duration = Duration::from_millis(700);

struct Action {
    key: &'static str,
    label: &'static str,
    icon: &'static str,
    confirm: bool,
}

const ACTIONS: [Action; 4] = [
    Action {
        key: "lock",
        label: "Lock",
        icon: "lock-closed",
        confirm: false,
    },
    Action {
        key: "logout",
        label: "Log out",
        icon: "arrow-right-start-on-rectangle",
        confirm: true,
    },
    Action {
        key: "reboot",
        label: "Restart",
        icon: "arrow-path",
        confirm: true,
    },
    Action {
        key: "shutdown",
        label: "Shut down",
        icon: "power",
        confirm: true,
    },
];

fn confirm_text(key: &str) -> &'static str {
    match key {
        "logout" => "Press again to log out",
        "reboot" => "Press again to restart",
        _ => "Press again to shut down",
    }
}

fn pid_file() -> PathBuf {
    runtime_dir().join("kewl-power-menu.pid")
}

fn is_power_menu(pid: i32) -> bool {
    fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|command_line| {
        command_line
            .windows(b"power-menu".len())
            .any(|window| window == b"power-menu")
    })
}

fn close_running_menu() -> bool {
    let Some(pid) = fs::read_to_string(pid_file())
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
    else {
        return false;
    };
    if pid == std::process::id() as i32 || !is_power_menu(pid) {
        let _ = fs::remove_file(pid_file());
        return false;
    }
    let delivered = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !delivered {
        if !std::path::Path::new(&format!("/proc/{pid}")).exists() {
            let _ = fs::remove_file(pid_file());
        }
        return false;
    }
    true
}

struct State {
    colors: HashMap<&'static str, Rgb>,
    selected: usize,
    focus: [f64; 4],
    armed: Option<usize>,
    choice: Option<&'static str>,
    opacity: f64,
    last_frame_time: Option<f64>,
    hit_boxes: Vec<(usize, f64, f64, f64)>,
    reduce_motion: bool,
    text_scale: f64,
    icons: Vec<Option<cairo::Surface>>,
    started: Instant,
}

impl State {
    fn color(&self, key: &str) -> Rgb {
        self.colors.get(key).copied().unwrap_or([0.0; 3])
    }

    fn description(&self) -> String {
        let text = match self.armed {
            Some(armed) => confirm_text(ACTIONS[armed].key).to_owned(),
            None => format!(
                "{} selected. Arrows to choose, Enter to confirm, Escape to close",
                ACTIONS[self.selected].label
            ),
        };
        format!("Power menu. {text}")
    }
}

struct PowerMenu {
    state: RefCell<State>,
    area: gtk::DrawingArea,
    window: gtk::Window,
}

impl PowerMenu {
    fn describe(&self) {
        let description = self.state.borrow().description();
        if let Some(accessible) = self.area.accessible() {
            accessible.set_name(&description);
        }
    }

    fn select(&self, index: isize) {
        let index = index.rem_euclid(ACTIONS.len() as isize) as usize;
        let changed = {
            let mut state = self.state.borrow_mut();
            if index != state.selected {
                state.selected = index;
                state.armed = None;
                true
            } else {
                false
            }
        };
        if changed {
            self.describe();
        }
    }

    fn activate(&self, index: usize) {
        let action = &ACTIONS[index];
        {
            let mut state = self.state.borrow_mut();
            if action.confirm && state.armed != Some(index) {
                state.selected = index;
                state.armed = Some(index);
                drop(state);
                self.describe();
                return;
            }
            state.choice = Some(action.key);
        }
        gtk::main_quit();
    }

    fn cancel(&self) {
        self.state.borrow_mut().choice = None;
        gtk::main_quit();
    }

    fn hit_test(&self, x: f64, y: f64) -> Option<usize> {
        self.state
            .borrow()
            .hit_boxes
            .iter()
            .find(|(_, left, top, size)| {
                *left <= x && x <= left + size && *top <= y && y <= top + size
            })
            .map(|(index, ..)| *index)
    }

    fn on_key(&self, key: gdk::keys::Key) {
        use gdk::keys::constants as keys;
        let selected = self.state.borrow().selected as isize;
        if key == keys::Escape {
            self.cancel();
        } else if [keys::Left, keys::Up, keys::ISO_Left_Tab, keys::h, keys::k].contains(&key) {
            self.select(selected - 1);
        } else if [keys::Right, keys::Down, keys::Tab, keys::l, keys::j].contains(&key) {
            self.select(selected + 1);
        } else if [keys::Return, keys::KP_Enter, keys::space].contains(&key) {
            self.activate(selected as usize);
        } else if *key >= *keys::_1 && *key <= *keys::_4 {
            self.activate((*key - *keys::_1) as usize);
        }
    }

    fn on_frame(&self, clock: &gdk::FrameClock) {
        let now = clock.frame_time() as f64 / 1_000_000.0;
        let mut state = self.state.borrow_mut();
        let elapsed = state
            .last_frame_time
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        state.last_frame_time = Some(now);
        let blend = if state.reduce_motion {
            1.0
        } else {
            1.0 - (-EASE_RATE * elapsed).exp()
        };
        let mut moving = false;
        for index in 0..ACTIONS.len() {
            let target = if index == state.selected { 1.0 } else { 0.0 };
            if (target - state.focus[index]).abs() > 0.002 {
                state.focus[index] += (target - state.focus[index]) * blend;
                moving = true;
            }
        }
        if state.opacity < 0.999 {
            state.opacity += (1.0 - state.opacity) * blend;
            moving = true;
        }
        if moving || state.armed.is_some() {
            self.area.queue_draw();
        }
    }

    fn draw(&self, cr: &Context) -> Result<(), cairo::Error> {
        let width = f64::from(self.area.allocated_width());
        let height = f64::from(self.area.allocated_height());
        let mut state = self.state.borrow_mut();
        let background = state.color("background");
        cr.set_operator(Operator::Source);
        cr.set_source_rgba(
            background[0],
            background[1],
            background[2],
            SCRIM_ALPHA * state.opacity,
        );
        cr.paint()?;
        cr.set_operator(Operator::Over);
        cr.push_group();
        let count = ACTIONS.len() as f64;
        let total = count * TILE_SIZE + (count - 1.0) * TILE_GAP;
        let left_edge = (width - total) / 2.0;
        let cy = height / 2.0 - 10.0;
        state.hit_boxes.clear();
        let (surface, accent, urgent, foreground) = (
            state.color("surface"),
            state.color("accent"),
            state.color("urgent"),
            state.color("foreground"),
        );
        for (index, action) in ACTIONS.iter().enumerate() {
            let focus = state.focus[index];
            let size = TILE_SIZE * (1.0 + FOCUS_GROWTH * focus);
            let cx = left_edge + index as f64 * (TILE_SIZE + TILE_GAP) + TILE_SIZE / 2.0;
            let (left, top) = (cx - size / 2.0, cy - size / 2.0);
            let danger = matches!(action.key, "reboot" | "shutdown") && state.armed == Some(index);
            let border = if danger { urgent } else { accent };
            rounded_rectangle(cr, left, top, size, size, size * 0.24);
            cr.set_source_rgba(surface[0], surface[1], surface[2], 0.78 + 0.17 * focus);
            cr.fill_preserve()?;
            cr.set_source_rgba(border[0], border[1], border[2], 0.25 + 0.75 * focus);
            cr.set_line_width(1.5 + 1.5 * focus);
            cr.stroke()?;
            if let Some(icon) = &state.icons[index] {
                let icon_size = size * ICON_SCALE;
                let scale = icon_size / f64::from(ICON_PIXELS);
                cr.save()?;
                cr.translate(cx - icon_size / 2.0, top + size * 0.42 - icon_size / 2.0);
                cr.scale(scale, scale);
                cr.set_source_surface(icon, 0.0, 0.0)?;
                cr.source().set_filter(Filter::Good);
                cr.paint()?;
                cr.restore()?;
            }
            draw_text(
                cr,
                state.text_scale,
                action.label,
                cx,
                top + size * 0.86,
                15.0 + 2.0 * focus,
                foreground,
                0.75 + 0.25 * focus,
                focus > 0.5,
            )?;
            state.hit_boxes.push((index, left, top, size));
        }
        match state.armed {
            Some(armed) => {
                let pulse = if state.reduce_motion {
                    1.0
                } else {
                    0.65 + 0.35 * (state.started.elapsed().as_secs_f64() * 5.0).sin()
                };
                draw_text(
                    cr,
                    state.text_scale,
                    confirm_text(ACTIONS[armed].key),
                    width / 2.0,
                    cy + TILE_SIZE * 0.95,
                    16.0,
                    urgent,
                    pulse,
                    true,
                )?;
            }
            None => draw_text(
                cr,
                state.text_scale,
                "Arrows to choose  \u{b7}  Enter to confirm  \u{b7}  Esc to close",
                width / 2.0,
                cy + TILE_SIZE * 0.95,
                13.0,
                foreground,
                HINT_ALPHA,
                false,
            )?,
        }
        cr.pop_group_to_source()?;
        cr.paint_with_alpha(state.opacity)?;
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    cr: &Context,
    scale: f64,
    text: &str,
    cx: f64,
    y: f64,
    size: f64,
    color: Rgb,
    alpha: f64,
    bold: bool,
) -> Result<(), cairo::Error> {
    cr.new_path();
    cr.select_font_face(
        FONT,
        FontSlant::Normal,
        if bold {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        },
    );
    cr.set_font_size(size * scale);
    let extents = cr.text_extents(text)?;
    cr.move_to(cx - extents.width() / 2.0 - extents.x_bearing(), y);
    cr.set_source_rgba(color[0], color[1], color[2], alpha);
    cr.show_text(text)?;
    cr.new_path();
    Ok(())
}

fn load_icons(foreground: Rgb) -> Vec<Option<cairo::Surface>> {
    let color = rgb_to_hex(foreground);
    ACTIONS
        .iter()
        .map(|action| {
            let pixbuf = icon_pixbuf(action.icon, ICON_PIXELS, &color)?;
            pixbuf.create_surface(1, None::<&gdk::Window>)
        })
        .collect()
}

fn build() -> Rc<PowerMenu> {
    let colors = theme_colors(&FALLBACK_COLORS);
    let foreground = colors.get("foreground").copied().unwrap_or([1.0; 3]);
    let state = State {
        colors,
        selected: 0,
        focus: [1.0, 0.0, 0.0, 0.0],
        armed: None,
        choice: None,
        opacity: 0.0,
        last_frame_time: None,
        hit_boxes: Vec::new(),
        reduce_motion: reduce_motion(),
        text_scale: text_scale(BASE_FONT_POINTS),
        icons: load_icons(foreground),
        started: Instant::now(),
    };
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    fullscreen_overlay(
        &window,
        "kewl-power",
        gtk_layer_shell::KeyboardMode::Exclusive,
    );
    use_rgba_visual(&window);
    window.set_app_paintable(true);
    let area = gtk::DrawingArea::new();
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::POINTER_MOTION_MASK);
    window.add(&area);
    let menu = Rc::new(PowerMenu {
        state: RefCell::new(state),
        area,
        window,
    });
    {
        let menu = Rc::clone(&menu);
        menu.clone().area.connect_draw(move |_, cr| {
            let _ = menu.draw(cr);
            glib::Propagation::Proceed
        });
    }
    {
        let menu = Rc::clone(&menu);
        menu.clone()
            .area
            .connect_button_press_event(move |_, event| {
                let (x, y) = event.position();
                match menu.hit_test(x, y) {
                    Some(index) => menu.activate(index),
                    None => menu.cancel(),
                }
                glib::Propagation::Stop
            });
    }
    {
        let menu = Rc::clone(&menu);
        menu.clone()
            .area
            .connect_motion_notify_event(move |_, event| {
                let (x, y) = event.position();
                if let Some(index) = menu.hit_test(x, y) {
                    menu.select(index as isize);
                }
                glib::Propagation::Stop
            });
    }
    {
        let menu = Rc::clone(&menu);
        menu.clone()
            .window
            .connect_key_press_event(move |_, event| {
                menu.on_key(event.keyval());
                glib::Propagation::Stop
            });
    }
    menu.describe();
    menu
}

fn run_menu() -> Option<&'static str> {
    if gtk::init().is_err() {
        eprintln!("power-menu: failed to initialize GTK");
        return None;
    }
    let menu = build();
    menu.window.show_all();
    {
        let ticking = Rc::clone(&menu);
        menu.area.add_tick_callback(move |_, clock| {
            ticking.on_frame(clock);
            glib::ControlFlow::Continue
        });
    }
    {
        let cancelling = Rc::clone(&menu);
        glib::unix_signal_add_local(15, move || {
            cancelling.cancel();
            glib::ControlFlow::Break
        });
    }
    play("app-open.mp3");
    gtk::main();
    unsafe { menu.window.destroy() };
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    menu.state.borrow().choice
}

fn detached(command: &mut Command) {
    let _ = command.process_group(0).spawn();
}

fn perform(choice: Option<&str>) {
    let Some(choice) = choice else {
        play("app-close.mp3");
        return;
    };
    play(&format!("power-{choice}.mp3"));
    if choice == "lock" {
        detached(&mut Command::new(hypr_dir().join("lock/lock.sh")));
        return;
    }
    thread::sleep(ACTION_DELAY);
    match choice {
        "logout" => detached(Command::new("sh").args(["-c", LOGOUT_COMMAND])),
        "reboot" => detached(Command::new("systemctl").arg("reboot")),
        "shutdown" => detached(Command::new("systemctl").arg("poweroff")),
        _ => {}
    }
}

fn main() -> ExitCode {
    if close_running_menu() {
        return ExitCode::SUCCESS;
    }
    let own_pid = std::process::id().to_string();
    let _ = fs::write(pid_file(), &own_pid);
    let choice = run_menu();
    if fs::read_to_string(pid_file()).is_ok_and(|text| text.trim() == own_pid) {
        let _ = fs::remove_file(pid_file());
    }
    perform(choice);
    ExitCode::SUCCESS
}
