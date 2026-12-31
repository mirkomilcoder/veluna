//! The search window: a launcher for apps, settings, files, calculations and
//! definitions, opened by a global shortcut or the menu bar's search button.
//!
//! The dock runs it as a worker process of its own, so that neither can take
//! the other down, and it exits when the dock does.

// A test that cannot set itself up should stop there.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod app;
mod calc;
mod contents;
mod dates;
mod dictionary;
mod history;
mod hotkey;
mod icons;
mod ime;
mod index;
pub mod input;
mod launchpad;
pub mod mirror;
mod render;
mod search;
mod shell;
mod state;
mod strings;
mod surface;
pub mod textfield;
mod uninstall;

/// Every app of the Start menu: its name, and what [`open`] takes. The calling
/// thread must have initialised COM.
pub fn installed_apps() -> Vec<(String, String)> {
    index::apps()
        .unwrap_or_default()
        .into_iter()
        .map(|app| (app.name, app.target))
        .collect()
}

pub use shell::{focus_existing_app, open};

pub use app::run;

/// The argument of `veluna.exe` that starts the search process, followed by
/// the dock's process id.
pub const FLAG: &str = "--search-worker";
