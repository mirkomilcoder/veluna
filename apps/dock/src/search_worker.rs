//! The search window runs in a process of its own (`veluna.exe
//! --search-worker`), which the dock starts while search is on. It exits by
//! itself when the dock does.

use std::{
    env, process,
    process::Command,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use veluna_shell::{launcher, search_link};

/// The setting in effect, for the menu bar's button.
static ENABLED: AtomicBool = AtomicBool::new(false);

/// Starts the search process as the dock starts, if search is on. A previous
/// dock's process may still be closing; the new one waits for it.
pub fn launch(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if enabled {
        start();
    }
}

/// Starts, updates or closes the search process after the settings change.
/// Never waits for it.
pub fn sync(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        search_link::quit();
    } else if search_link::is_running() {
        search_link::reload();
    } else {
        start();
    }
}

/// Called now and then: a search that stopped by itself took the Windows key
/// and Win+S with it, so it is started again.
pub fn keep() {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut looked = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
    // The first look is late enough for the one just started.
    let at = *looked.get_or_insert_with(Instant::now);
    if at.elapsed() < Duration::from_secs(20) {
        return;
    }
    *looked = Some(Instant::now());
    if ENABLED.load(Ordering::Relaxed) && !search_link::is_running() {
        veluna_shell::log::line("search had stopped; started again");
        start();
    }
}

/// The dock's Start button while Launchpad takes Start's place.
pub fn open_launchpad() {
    if !search_link::show_launchpad() {
        // It stopped by itself; have it ready for next time.
        start();
    }
}

/// The menu bar's search button: the search window, or Windows Search while
/// ours is off or not running.
pub fn open() {
    let enabled = ENABLED.load(Ordering::Relaxed);
    if enabled && search_link::show() {
        return;
    }
    launcher::open_search();
    // If it stopped by itself, have it ready for next time.
    if enabled {
        start();
    }
}

/// The island's question: the search comes out from under it.
pub fn open_under_island() {
    if !(ENABLED.load(Ordering::Relaxed) && search_link::show_under_island()) {
        open();
    }
}

fn start() {
    // A second copy started meanwhile leaves the first in charge.
    let started = env::current_exe().and_then(|exe| {
        Command::new(exe)
            .args([veluna_search::FLAG, &process::id().to_string()])
            .spawn()
    });
    if let Err(error) = started {
        veluna_shell::log::line(&format!("could not start search: {error}"));
    }
}
