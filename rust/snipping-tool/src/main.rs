mod capture;
mod editor;
mod overlay;

use capture::{capture_monitor, focused_monitor, visible_windows};
use editor::SnipEditor;
use gdk_pixbuf::Pixbuf;
use gtk::prelude::*;
use kewl_gtk::{hypr_dir, runtime_dir};
use overlay::SnipOverlay;
use std::cell::RefCell;
use std::env;
use std::fs::File;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

fn load_theme() {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
        settings.set_gtk_icon_theme_name(Some("breeze-dark"));
    }
    let provider = gtk::CssProvider::new();
    let _ = provider.load_from_path(&hypr_dir().join("snipping-tool/theme.css").to_string_lossy());
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

fn skip_next_open_sound() {
    let _ = File::create(runtime_dir().join("snipping-tool-quiet-open"));
}

fn take_snip(on_result: Box<dyn FnOnce(Option<Pixbuf>)>, delay: f64) {
    let on_result = RefCell::new(Some(on_result));
    glib::timeout_add_local_once(Duration::from_secs_f64(delay.max(0.0)), move || {
        let Some(on_result) = on_result.borrow_mut().take() else {
            return;
        };
        let Some(monitor) = focused_monitor() else {
            on_result(None);
            return;
        };
        let Some(screenshot) = capture_monitor(&monitor) else {
            on_result(None);
            return;
        };
        let windows = visible_windows(&monitor);
        let _ = SnipOverlay::open(screenshot, &monitor, windows, on_result);
    });
}

struct SnipApp {
    editor: RefCell<Option<Rc<SnipEditor>>>,
}

impl SnipApp {
    fn open_editor(self: &Rc<Self>, pixbuf: Option<Pixbuf>) {
        if self.editor.borrow().is_none() {
            let weak = Rc::downgrade(self);
            let editor = SnipEditor::new(Box::new(move |delay| {
                if let Some(app) = weak.upgrade() {
                    app.new_snip(delay);
                }
            }));
            editor.window.connect_destroy(|_| gtk::main_quit());
            *self.editor.borrow_mut() = Some(editor);
        }
        let editor = self.editor.borrow().clone();
        if let Some(editor) = editor {
            if let Some(pixbuf) = pixbuf {
                editor.load(pixbuf);
            }
            editor.window.present();
        }
    }

    fn new_snip(self: &Rc<Self>, delay: f64) {
        let editor = self.editor.borrow().clone();
        if let Some(editor) = editor {
            editor.window.hide();
        }
        let weak = Rc::downgrade(self);
        take_snip(
            Box::new(move |pixbuf| {
                if let Some(app) = weak.upgrade() {
                    app.snip_done(pixbuf);
                }
            }),
            delay + 0.3,
        );
    }

    fn snip_done(&self, pixbuf: Option<Pixbuf>) {
        let editor = self.editor.borrow().clone();
        let Some(editor) = editor else {
            return;
        };
        if let Some(pixbuf) = pixbuf {
            editor.load(pixbuf);
        }
        skip_next_open_sound();
        editor.window.show();
        editor.window.present();
    }
}

fn quick_snip() {
    let Ok(lock) = File::create(runtime_dir().join("snipping-tool-snip.lock")) else {
        return;
    };
    if lock.try_lock().is_err() {
        return;
    }
    let result: Rc<RefCell<Option<Pixbuf>>> = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&result);
    take_snip(
        Box::new(move |pixbuf| {
            *slot.borrow_mut() = pixbuf;
            gtk::main_quit();
        }),
        0.0,
    );
    gtk::main();
    let Some(pixbuf) = result.borrow_mut().take() else {
        return;
    };
    drop(lock);
    let app = Rc::new(SnipApp {
        editor: RefCell::new(None),
    });
    skip_next_open_sound();
    app.open_editor(Some(pixbuf));
    gtk::main();
}

fn main() -> ExitCode {
    glib::set_prgname(Some("snipping-tool"));
    if gtk::init().is_err() {
        eprintln!("snipping-tool: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    load_theme();
    if env::args().skip(1).any(|argument| argument == "snip") {
        quick_snip();
        return ExitCode::SUCCESS;
    }
    let app = Rc::new(SnipApp {
        editor: RefCell::new(None),
    });
    app.open_editor(None);
    gtk::main();
    ExitCode::SUCCESS
}
