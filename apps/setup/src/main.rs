//! Veluna Setup: installs Veluna for the current user, without administrator
//! rights, from the release zip the release script appends to this program.
//!
//! - `/S`       installs without a window; the exit code tells how it went
//! - `/tekshir` only checks the zip inside (the release script runs it)
//! - `/korish`  shows the window and only pretends to install

#![windows_subsystem = "windows"]
#![allow(non_snake_case, reason = "the program is called Veluna-Setup.exe")]

mod install;
mod payload;
mod system;
mod window;
mod words;

use std::{env, fs, process::ExitCode};

use anyhow::{Result, ensure};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::{
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
            Threading::CreateMutexW,
        },
        UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
    },
    core::{HSTRING, Owned, w},
};

use words::Stop;

/// Exit codes: 1 is any other failure.
const EMPTY: u8 = 2;
const BUSY: u8 = 3;

fn carried() -> Result<Vec<u8>> {
    payload::read(&mut fs::File::open(env::current_exe()?)?)
}

/// The whole installation, for the window and for `/S` alike.
fn run(report: &dyn Fn(f32)) -> Result<()> {
    // SAFETY: A static name; the handle closes when the installation is over.
    let _single = unsafe {
        let single = Owned::new(CreateMutexW(None, false, w!("Local\\Veluna.Setup"))?);
        ensure!(GetLastError() != ERROR_ALREADY_EXISTS, Stop::Running);
        single
    };
    let place = install::Place::of_this_user()?;
    install::install(&place, &carried()?, report)?;
    system::start(&place.install.join(install::PARTS[0]));
    Ok(())
}

fn code(done: &Result<()>) -> u8 {
    let Err(error) = done else { return 0 };
    match error.downcast_ref() {
        Some(Stop::Empty) => EMPTY,
        Some(Stop::Running | Stop::Updating) => BUSY,
        None => 1,
    }
}

fn main() -> ExitCode {
    // Whatever lies beside a downloaded program is not part of it.
    // SAFETY: Only narrows where DLLs are looked for from here on.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let asked = env::args().nth(1).unwrap_or_default().to_ascii_lowercase();
    let done = match asked.as_str() {
        "/s" => run(&|_| ()),
        "/tekshir" => carried().and_then(|zip| payload::unpack(&zip, None, &|_| ())),
        "/korish" => window::show(true),
        _ => match carried() {
            Ok(_) => window::show(false),
            Err(error) => {
                // SAFETY: Both texts outlive the call.
                unsafe {
                    MessageBoxW(
                        None,
                        &HSTRING::from(error.to_string()),
                        w!("Veluna"),
                        MB_OK | MB_ICONWARNING,
                    )
                };
                Err(error)
            }
        },
    };
    ExitCode::from(code(&done))
}
