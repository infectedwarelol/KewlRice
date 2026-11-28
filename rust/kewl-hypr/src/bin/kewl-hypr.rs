use kewl_hypr::{list_windows, switch_to_window};
use serde_json::Value;
use std::env;
use std::io;
use std::process::ExitCode;

fn run(arguments: &[String]) -> io::Result<ExitCode> {
    match arguments {
        [command] if command == "clients" => {
            println!("{}", Value::Array(list_windows()?));
            Ok(ExitCode::SUCCESS)
        }
        [command, window] if command == "switch" => {
            let window: Value = serde_json::from_str(window)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            switch_to_window(&window)?;
            Ok(ExitCode::SUCCESS)
        }
        _ => {
            eprintln!("usage: kewl-hypr clients | kewl-hypr switch <window-json>");
            Ok(ExitCode::from(2))
        }
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    run(&arguments).unwrap_or_else(|error| {
        eprintln!("kewl-hypr: {error}");
        ExitCode::FAILURE
    })
}
