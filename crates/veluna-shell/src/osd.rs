//! Windows' own volume flyout, put away while the island shows the volume.
//!
//! The shell makes one window for it, at the first press of a volume key, and
//! shows that same one from then on. Minimized, it stays out of sight however
//! often the shell shows it; restored, it works as before.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            FindWindowExW, GetShellWindow, GetWindowThreadProcessId, SW_HIDE, SW_MINIMIZE,
            SW_SHOWNOACTIVATE, ShowWindowAsync,
        },
    },
    core::w,
};

static OURS: AtomicBool = AtomicBool::new(false);

/// Whether the island tells the volume now. Costs one comparison unless it
/// changed.
pub fn take_over(ours: bool) {
    if OURS.swap(ours, Ordering::Relaxed) == ours {
        return;
    }
    let mut after = None;
    // SAFETY: Looks windows up by class; a window gone meanwhile only fails.
    while let Ok(window) = unsafe { FindWindowExW(None, after, w!("NativeHWNDHost"), None) } {
        after = Some(window);
        if !is_flyout(window) {
            continue;
        }
        if ours {
            put_away(window);
        } else {
            // SAFETY: As above. Hidden again, so it waits for the next key.
            unsafe {
                let _ = ShowWindowAsync(window, SW_SHOWNOACTIVATE);
                let _ = ShowWindowAsync(window, SW_HIDE);
            }
        }
    }
}

/// A window appeared: the flyout of a fresh Explorer goes away too.
pub fn appeared(window: HWND) {
    if OURS.load(Ordering::Relaxed)
        && crate::tracker::class_name(window) == "NativeHWNDHost"
        && is_flyout(window)
    {
        put_away(window);
    }
}

fn put_away(window: HWND) {
    // SAFETY: Only asks the window's own thread.
    let _ = unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
}

/// The shell's, and drawn as the flyout is.
fn is_flyout(window: HWND) -> bool {
    let process = |window| {
        let mut id = 0;
        // SAFETY: Read-only query with a valid out pointer.
        unsafe { GetWindowThreadProcessId(window, Some(&raw mut id)) };
        id
    };
    // SAFETY: Read-only queries.
    unsafe {
        FindWindowExW(Some(window), None, w!("DirectUIHWND"), None).is_ok()
            && process(window) == process(GetShellWindow())
    }
}
