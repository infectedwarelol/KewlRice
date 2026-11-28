use cairo::{Context, Format, ImageSurface, LinearGradient, Operator};
use gdk::prelude::*;
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use kewl_gtk::{hex_to_rgb, play, use_rgba_visual};
use std::cell::{Cell, RefCell};
use std::env;
use std::f64::consts::PI;
use std::io::{self, Write};
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::time::Duration;

const SWEEP_SECONDS: f64 = 0.6;
const EDGE_WIDTH: f64 = 260.0;
const GLOW_WIDTH: f64 = 90.0;
const WAIT_FOR_GO: Duration = Duration::from_millis(4000);

fn ease_in_out(progress: f64) -> f64 {
    0.5 - 0.5 * (PI * progress).cos()
}

fn capture_screen() -> Option<Pixbuf> {
    let output = capture_bytes()?;
    let loader = gdk_pixbuf::PixbufLoader::new();
    loader.write(&output).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

fn capture_bytes() -> Option<Vec<u8>> {
    let mut child = Command::new("grim")
        .args(["-t", "ppm", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = io::Read::read_to_end(&mut stdout, &mut data);
        data
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok()
}

fn snapshot_surface(screen: &Pixbuf, monitor: &gdk::Monitor) -> Option<ImageSurface> {
    let geometry = monitor.geometry();
    let scale = monitor.scale_factor();
    let surface = ImageSurface::create(
        Format::Rgb24,
        geometry.width() * scale,
        geometry.height() * scale,
    )
    .ok()?;
    surface.set_device_scale(f64::from(scale), f64::from(scale));
    {
        let cr = Context::new(&surface).ok()?;
        cr.scale(1.0 / f64::from(scale), 1.0 / f64::from(scale));
        cr.set_source_pixbuf(
            screen,
            -f64::from(geometry.x() * scale),
            -f64::from(geometry.y() * scale),
        );
        cr.paint().ok()?;
    }
    surface.flush();
    Some(surface)
}

struct Sweep {
    width: f64,
    height: f64,
    snapshot: ImageSurface,
    accent: [f64; 3],
    started: Cell<Option<f64>>,
    running: Cell<bool>,
    done: Cell<bool>,
    shown: Cell<bool>,
    drawn_front: Cell<Option<f64>>,
    window: gtk::Window,
    tick: RefCell<Option<gtk::TickCallbackId>>,
}

impl Sweep {
    fn create(monitor: &gdk::Monitor, snapshot: ImageSurface, accent: [f64; 3]) -> Rc<Self> {
        let geometry = monitor.geometry();
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("kewl-theme-transition");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_monitor(monitor);
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            window.set_anchor(edge, true);
        }
        use_rgba_visual(&window);
        window.set_app_paintable(true);
        let sweep = Rc::new(Sweep {
            width: f64::from(geometry.width()),
            height: f64::from(geometry.height()),
            snapshot,
            accent,
            started: Cell::new(None),
            running: Cell::new(false),
            done: Cell::new(false),
            shown: Cell::new(false),
            drawn_front: Cell::new(None),
            window,
            tick: RefCell::new(None),
        });
        {
            let drawing = Rc::clone(&sweep);
            sweep.window.connect_draw(move |_, cr| {
                let _ = drawing.draw(cr);
                glib::Propagation::Proceed
            });
        }
        sweep.window.connect_realize(|window| {
            window.input_shape_combine_region(Some(&cairo::Region::create()));
        });
        sweep.window.show_all();
        sweep
    }

    fn start(self: &Rc<Self>) {
        self.running.set(true);
        let ticking = Rc::clone(self);
        let id = self.window.add_tick_callback(move |widget, clock| {
            if ticking.on_tick(widget, clock) {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        *self.tick.borrow_mut() = Some(id);
    }

    fn now(&self) -> Option<f64> {
        self.window
            .frame_clock()
            .map(|clock| clock.frame_time() as f64 / 1_000_000.0)
    }

    fn progress(&self) -> f64 {
        let Some(started) = self.started.get().filter(|_| self.running.get()) else {
            return 0.0;
        };
        let now = self.now().unwrap_or(started);
        ease_in_out(((now - started) / SWEEP_SECONDS).clamp(0.0, 1.0))
    }

    fn front(&self) -> f64 {
        -EDGE_WIDTH + self.progress() * (self.width + EDGE_WIDTH + GLOW_WIDTH)
    }

    fn on_tick(&self, widget: &gtk::Window, clock: &gdk::FrameClock) -> bool {
        let now = clock.frame_time() as f64 / 1_000_000.0;
        let started = *self.started.get().get_or_insert(now);
        self.started.set(Some(started));
        let current = self.front();
        let previous = self.drawn_front.get().unwrap_or(current);
        let left = (previous.min(current) - EDGE_WIDTH - GLOW_WIDTH) as i32 - 2;
        let right = (previous.max(current) + GLOW_WIDTH) as i32 + 2;
        let clipped_left = left.max(0);
        let clipped_right = right.min(self.width as i32);
        widget.queue_draw_area(
            clipped_left,
            0,
            (clipped_right - clipped_left).max(1),
            self.height as i32,
        );
        if now - started >= SWEEP_SECONDS {
            widget.queue_draw();
            self.done.set(true);
            return false;
        }
        true
    }

    fn draw(&self, cr: &Context) -> Result<(), cairo::Error> {
        self.shown.set(true);
        cr.set_operator(Operator::Source);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
        cr.paint()?;
        if self.running.get() && self.progress() >= 1.0 {
            return Ok(());
        }
        let front = if self.running.get() {
            self.front()
        } else {
            -EDGE_WIDTH
        };
        self.drawn_front.set(Some(front));
        cr.set_operator(Operator::Over);
        cr.rectangle(front.max(0.0), 0.0, self.width, self.height);
        cr.set_source_surface(&self.snapshot, 0.0, 0.0)?;
        cr.fill()?;
        if !self.running.get() {
            return Ok(());
        }
        let band_left = front - EDGE_WIDTH;
        let mask = LinearGradient::new(band_left, 0.0, front, 0.0);
        mask.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
        mask.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 1.0);
        cr.save()?;
        cr.rectangle(band_left, 0.0, EDGE_WIDTH, self.height);
        cr.clip();
        cr.set_source_surface(&self.snapshot, 0.0, 0.0)?;
        cr.mask(&mask)?;
        cr.restore()?;
        let strength = (PI * self.progress()).sin();
        let [red, green, blue] = self.accent;
        let glow = LinearGradient::new(front - GLOW_WIDTH, 0.0, front + GLOW_WIDTH * 0.35, 0.0);
        glow.add_color_stop_rgba(0.0, red, green, blue, 0.0);
        glow.add_color_stop_rgba(0.72, red, green, blue, 0.45 * strength);
        glow.add_color_stop_rgba(0.8, 1.0, 1.0, 1.0, 0.55 * strength);
        glow.add_color_stop_rgba(1.0, red, green, blue, 0.0);
        cr.rectangle(front - GLOW_WIDTH, 0.0, GLOW_WIDTH * 1.35, self.height);
        cr.set_source(&glow)?;
        cr.fill()
    }
}

fn announce_ready() {
    let mut output = io::stdout().lock();
    let _ = writeln!(output, "ready");
    let _ = output.flush();
}

fn main() -> ExitCode {
    let accent = env::args()
        .nth(1)
        .map(|color| hex_to_rgb(&color).unwrap_or([1.0; 3]))
        .unwrap_or([1.0; 3]);
    if gtk::init().is_err() {
        announce_ready();
        return ExitCode::FAILURE;
    }
    let (Some(display), Some(screen)) = (gdk::Display::default(), capture_screen()) else {
        announce_ready();
        return ExitCode::FAILURE;
    };
    let sweeps: Rc<Vec<Rc<Sweep>>> = Rc::new(
        (0..display.n_monitors())
            .filter_map(|index| display.monitor(index))
            .filter_map(|monitor| {
                let snapshot = snapshot_surface(&screen, &monitor)?;
                Some(Sweep::create(&monitor, snapshot, accent))
            })
            .collect(),
    );
    let announced = Rc::new(Cell::new(false));
    {
        let sweeps = Rc::clone(&sweeps);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            if !announced.get() && sweeps.iter().all(|sweep| sweep.shown.get()) {
                announced.set(true);
                announce_ready();
            }
            if sweeps.iter().all(|sweep| sweep.done.get()) {
                gtk::main_quit();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
    let go = {
        let sweeps = Rc::clone(&sweeps);
        move || {
            if !sweeps.iter().any(|sweep| sweep.running.get()) {
                play("theme-switch.mp3");
            }
            for sweep in sweeps.iter() {
                if !sweep.running.get() {
                    sweep.start();
                }
            }
        }
    };
    let go = Rc::new(go);
    {
        let go = Rc::clone(&go);
        glib::source::unix_fd_add_local(
            0,
            glib::IOCondition::IN | glib::IOCondition::HUP,
            move |_, _| {
                go();
                glib::ControlFlow::Break
            },
        );
    }
    {
        let go = Rc::clone(&go);
        glib::timeout_add_local_once(WAIT_FOR_GO, move || go());
    }
    glib::timeout_add_local_once(
        WAIT_FOR_GO + Duration::from_secs_f64(SWEEP_SECONDS + 1.0),
        gtk::main_quit,
    );
    gtk::main();
    ExitCode::SUCCESS
}
