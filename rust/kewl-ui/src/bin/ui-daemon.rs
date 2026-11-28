use kewl_hypr::alttab::{STALE_PRESS_SECONDS, alt_released, clear_presses, lock_file, tabs_pressed};
use kewl_hypr::desktop_icons::icon_names_by_window_class;
use kewl_hypr::{list_windows, switch_to_window};
use kewl_ui::planet_view::choose_window;
use kewl_ui::popups::PopupHost;
use kewl_ui::theme_picker::pick_theme;
use kewl_ui::{notify_theme_failure, theme_entries};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, SystemTime};
use theme_switch::{Paths, current_theme};

const TRIM_DELAY: Duration = Duration::from_millis(500);
const READ_TIMEOUT: Duration = Duration::from_millis(500);
const MESSAGE_LIMIT: u64 = 256;

unsafe extern "C" {
    fn malloc_trim(pad: usize) -> i32;
}

#[derive(Clone, Copy, PartialEq)]
enum Busy {
    Idle,
    AltTab,
    Menu,
}

struct Daemon {
    busy: Cell<Busy>,
    popups: Rc<PopupHost>,
    executable: Option<PathBuf>,
    signature: Option<SystemTime>,
    listener: RefCell<Option<UnixListener>>,
    socket_path: PathBuf,
}

fn executable_signature(path: Option<&PathBuf>) -> Option<SystemTime> {
    fs::metadata(path?).and_then(|metadata| metadata.modified()).ok()
}

fn release_memory_later() {
    glib::timeout_add_local_once(TRIM_DELAY, || unsafe {
        malloc_trim(0);
    });
}

impl Daemon {
    fn dispatch(self: &Rc<Self>, message: Vec<String>) {
        match message.as_slice() {
            [command, pressed_at] if command == "alttab" => {
                let daemon = Rc::clone(self);
                let pressed_at = pressed_at.clone();
                glib::idle_add_local_once(move || daemon.alttab(&pressed_at));
            }
            [command, ..] if command == "menu" => {
                let daemon = Rc::clone(self);
                glib::idle_add_local_once(move || daemon.menu());
            }
            [command, name] if command == "popup" => {
                let popups = Rc::clone(&self.popups);
                let name = name.clone();
                glib::idle_add_local_once(move || popups.toggle(&name));
            }
            _ => {}
        }
    }

    fn on_request(self: &Rc<Self>) {
        let accepted = self
            .listener
            .borrow()
            .as_ref()
            .map(|listener| listener.accept());
        let Some(Ok((connection, _))) = accepted else {
            return;
        };
        let _ = connection.set_nonblocking(false);
        let _ = connection.set_read_timeout(Some(READ_TIMEOUT));
        let mut bytes = Vec::new();
        if connection.take(MESSAGE_LIMIT).read_to_end(&mut bytes).is_err() && bytes.is_empty() {
            return;
        }
        let message: Vec<String> = String::from_utf8_lossy(&bytes)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if message.is_empty() {
            return;
        }
        if self.busy.get() == Busy::Idle
            && executable_signature(self.executable.as_ref()) != self.signature
            && let Some(executable) = &self.executable
        {
            self.listener.borrow_mut().take();
            let _ = fs::remove_file(&self.socket_path);
            let error = Command::new(executable).args(&message).exec();
            eprintln!("ui-daemon: restart failed: {error}");
            std::process::exit(1);
        }
        self.dispatch(message);
    }

    fn alttab(&self, pressed_at: &str) {
        if self.busy.get() != Busy::Idle {
            return;
        }
        let Ok(pressed_at) = pressed_at.parse::<f64>() else {
            return;
        };
        let since = pressed_at - STALE_PRESS_SECONDS;
        let Ok(lock) = File::create(lock_file()) else {
            return;
        };
        if lock.try_lock().is_err() {
            return;
        }
        self.busy.set(Busy::AltTab);
        run_switcher(since);
        clear_presses();
        self.busy.set(Busy::Idle);
        drop(lock);
        release_memory_later();
    }

    fn menu(&self) {
        match self.busy.get() {
            Busy::Menu => {
                let _ = Command::new("kill")
                    .args(["-TERM", &std::process::id().to_string()])
                    .status();
                return;
            }
            Busy::AltTab => return,
            Busy::Idle => {}
        }
        self.busy.set(Busy::Menu);
        let paths = Paths::from_environment();
        let name = match theme_entries(&paths) {
            Ok(entries) => pick_theme(entries, current_theme(&paths)),
            Err(error) => {
                notify_theme_failure(&error.0);
                None
            }
        };
        self.busy.set(Busy::Idle);
        release_memory_later();
        let Some(name) = name else {
            return;
        };
        let spawned = Command::new(paths.config.join("hypr/theme-switch/theme-switch"))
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
}

fn run_switcher(since: f64) {
    let windows = match list_windows() {
        Ok(windows) => windows,
        Err(error) => {
            eprintln!("ui-daemon: {error}");
            return;
        }
    };
    if windows.len() < 2 {
        return;
    }
    if alt_released(since) {
        if let Err(error) = switch_to_window(&windows[tabs_pressed(since) % windows.len()]) {
            eprintln!("ui-daemon: {error}");
        }
        return;
    }
    let targets = windows.clone();
    choose_window(
        windows,
        &icon_names_by_window_class(),
        Box::new(move || tabs_pressed(since)),
        Box::new(move || alt_released(since)),
        Some(Box::new(move |choice| {
            if let Some(window) = targets.get(choice)
                && let Err(error) = switch_to_window(window)
            {
                eprintln!("ui-daemon: {error}");
            }
        })),
    );
}

fn main() -> ExitCode {
    let runtime = kewl_gtk::runtime_dir();
    let Ok(daemon_lock) = File::create(runtime.join("kewl-ui.lock")) else {
        return ExitCode::FAILURE;
    };
    if daemon_lock.try_lock().is_err() {
        return ExitCode::SUCCESS;
    }
    if gtk::init().is_err() {
        eprintln!("ui-daemon: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    let socket_path = runtime.join("kewl-ui.sock");
    let _ = fs::remove_file(&socket_path);
    let listener = match UnixListener::bind(&socket_path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("ui-daemon: {error}");
            return ExitCode::FAILURE;
        }
    };
    let _ = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600));
    let _ = listener.set_nonblocking(true);
    let fd = listener.as_raw_fd();
    let executable = env::current_exe().ok();
    let daemon = Rc::new(Daemon {
        busy: Cell::new(Busy::Idle),
        popups: PopupHost::new(),
        signature: executable_signature(executable.as_ref()),
        executable,
        listener: RefCell::new(Some(listener)),
        socket_path,
    });
    let watcher = Rc::clone(&daemon);
    glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
        if watcher.listener.borrow().is_none() {
            return glib::ControlFlow::Break;
        }
        watcher.on_request();
        glib::ControlFlow::Continue
    });
    let replay: Vec<String> = env::args().skip(1).collect();
    if !replay.is_empty() {
        daemon.dispatch(replay);
    }
    gtk::main();
    drop(daemon_lock);
    ExitCode::SUCCESS
}
