use gtk::prelude::*;
use kewl_ui::popups::PopupHost;
use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let Some(name) = arguments.first().filter(|name| PopupHost::is_known(name)) else {
        return ExitCode::from(2);
    };
    if gtk::init().is_err() {
        eprintln!("popups: failed to initialize GTK");
        return ExitCode::FAILURE;
    }
    let host = PopupHost::new();
    host.toggle(name);
    let Some(window) = host.window(name) else {
        return ExitCode::SUCCESS;
    };
    window.connect_destroy(|_| gtk::main_quit());
    gtk::main();
    ExitCode::SUCCESS
}
