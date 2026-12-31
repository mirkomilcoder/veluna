//! How other Veluna processes talk to the running dock.

use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            FindWindowW, PostMessageW, RegisterWindowMessageW, SPI_SETDESKWALLPAPER,
            WM_SETTINGCHANGE,
        },
    },
    core::{PCWSTR, w},
};

pub const DOCK_WINDOW_CLASS: PCWSTR = w!("VelunaWindow");
/// Name of the registered window message meaning "the configuration file changed".
pub const CONFIG_CHANGED: PCWSTR = w!("Veluna.ConfigChanged");
/// Name of the registered window message with which Settings asks for a look
/// for updates, or for the one that is ready to be installed.
pub const UPDATE_ASKED: PCWSTR = w!("Veluna.UpdateAsked");
pub const UPDATE_LOOK: usize = 1;
pub const UPDATE_INSTALL: usize = 2;
/// The dock's own word to itself: a new version waits to be offered.
pub const UPDATE_READY: usize = 3;
/// Settings wants to see what the guardian says and how.
pub const CARE_TRY: usize = 4;
/// Settings asks for the ear: its small language, its large one, to learn how
/// its owner calls it, or to listen now.
pub const VOICE_FETCH: usize = 5;
pub const VOICE_FETCH_STRONG: usize = 6;
pub const VOICE_TEACH: usize = 7;
pub const VOICE_LISTEN: usize = 8;
/// Turned on in Settings: the island leads through the rest.
pub const VOICE_SETUP: usize = 9;
/// A direct selection in Settings requests a finite preview after reloading.
pub const PREVIEW_MASCOT: usize = 1;
/// `true` if a dock is running in this session.
#[must_use]
pub fn is_running() -> bool {
    // SAFETY: Read-only window lookup.
    unsafe { FindWindowW(DOCK_WINDOW_CLASS, None).is_ok() }
}

/// Tells the dock, if it is running, to reload its configuration. A window
/// message instead of a file watcher: the dock spends nothing while idle.
pub fn notify_config_changed() {
    notify_config_changed_with_preview(false);
}

/// Asks the running dock to look for an update or to install it (see
/// `UPDATE_ASKED`); `false` when there is no dock to ask.
#[must_use]
pub fn ask_update(what: usize) -> bool {
    // SAFETY: Looks up a window and posts a message without associated data.
    unsafe {
        FindWindowW(DOCK_WINDOW_CLASS, None).is_ok_and(|dock| {
            let message = RegisterWindowMessageW(UPDATE_ASKED);
            PostMessageW(Some(dock), message, WPARAM(what), LPARAM(0)).is_ok()
        })
    }
}

/// Like `notify_config_changed`, with an explicit selection preview. No
/// character or pointer crosses processes; the saved config stays authoritative.
pub fn notify_config_changed_with_preview(preview_mascot: bool) {
    // SAFETY: Looks up a window and posts a message without associated data.
    unsafe {
        if let Ok(dock) = FindWindowW(DOCK_WINDOW_CLASS, None) {
            let message = RegisterWindowMessageW(CONFIG_CHANGED);
            let _ = PostMessageW(
                Some(dock),
                message,
                WPARAM(if preview_mascot { PREVIEW_MASCOT } else { 0 }),
                LPARAM(0),
            );
        }
    }
}

/// Refreshes Veluna's backdrop after a successful wallpaper change. Posting
/// only to our window neither waits for nor wakes unrelated applications.
pub fn notify_wallpaper_changed() {
    // SAFETY: No pointers or borrowed data cross the process boundary.
    unsafe {
        if let Ok(dock) = FindWindowW(DOCK_WINDOW_CLASS, None) {
            let _ = PostMessageW(
                Some(dock),
                WM_SETTINGCHANGE,
                WPARAM(SPI_SETDESKWALLPAPER.0 as usize),
                LPARAM(0),
            );
        }
    }
}
