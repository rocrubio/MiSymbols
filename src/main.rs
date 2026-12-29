#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::process::ExitCode;

use windows::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

use misymbols::cli::{self, Command, Parsed};
use misymbols::{app, install, render};

fn main() -> ExitCode {
    // Runs elevated: DLLs loaded from here on come from System32 only.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match cli::parse(&args) {
        Ok(Parsed::Render(options)) => render::render(&options).map_err(|e| e.to_string()),
        Ok(Parsed::Run {
            command,
            instance,
            settings_dir,
        }) => match command {
            // Setup reads the answer from the exit code; nothing is shown.
            Command::Setup(step) => return ExitCode::from(install::step(step)),
            Command::Quit => install::quit(),
            Command::Open | Command::Background => {
                app::run(command, instance, settings_dir).inspect_err(|m| install::report(m))
            }
        },
        Err(message) => Err(message),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("misymbols: {message}");
            ExitCode::FAILURE
        }
    }
}
