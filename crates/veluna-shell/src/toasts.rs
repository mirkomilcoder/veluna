//! Windows' pop-up notifications, kept off the dock: they open in the bottom
//! right corner, where they covered the dock's end and took its clicks.
//!
//! Windows places its window again for every notification, so a move lasts
//! only as long as the one it was made for. Nothing has to be put back.

use std::sync::{
    Mutex,
    atomic::{AtomicIsize, Ordering},
};

use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::WindowsAndMessaging::{
            FindWindowExW, GetForegroundWindow, GetWindowRect, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
            SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        },
    },
    core::w,
};

/// Where the dock is while it is out, in physical desktop coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub rect: RECT,
    /// It stands on the display's side: notifications step aside, not up.
    pub upright: bool,
}

static BAR: Mutex<Option<Bar>> = Mutex::new(None);
/// The notifications' window, once seen: spares the look at its process.
static KNOWN: AtomicIsize = AtomicIsize::new(0);

/// The dock came out, moved, or went away (`None`).
pub fn keep_clear(bar: Option<Bar>) {
    {
        let Ok(mut current) = BAR.lock() else {
            return;
        };
        if *current == bar {
            return;
        }
        *current = bar;
    }
    if bar.is_none() {
        return;
    }
    // One may be on screen already.
    let mut after = None;
    // SAFETY: Read-only lookups; a window gone meanwhile only ends the walk.
    while let Ok(window) =
        unsafe { FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None) }
    {
        appeared(window);
        after = Some(window);
    }
}

/// A window appeared or moved: a notification over the dock moves off it.
pub fn appeared(window: HWND) {
    let Some(bar) = BAR.try_lock().ok().and_then(|bar| *bar) else {
        return;
    };
    if !is_host(window) {
        return;
    }
    // The calendar and quick settings share the class and the process, but
    // the user opened those: they have the focus.
    // SAFETY: Read-only queries of a window that may be gone, into a local.
    let rect = unsafe {
        let mut rect = RECT::default();
        if GetForegroundWindow() == window
            || crate::tracker::is_cloaked(window)
            || GetWindowRect(window, &raw mut rect).is_err()
        {
            return;
        }
        rect
    };
    let Some(monitor) = crate::system::monitor_at(POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    }) else {
        return;
    };
    let Some((x, y)) = beside(rect, bar, monitor.screen) else {
        return;
    };
    // SAFETY: Moves another process's window without waiting for it.
    let moved = unsafe {
        SetWindowPos(
            window,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    };
    if let Err(error) = moved {
        // Refused once, refused always: no further tries until the dock moves.
        if let Ok(mut current) = BAR.try_lock() {
            *current = None;
        }
        crate::log::line(&format!("notification: could not move it: {error}"));
    }
}

fn is_host(window: HWND) -> bool {
    let id = window.0 as isize;
    if id != 0 && KNOWN.load(Ordering::Relaxed) == id {
        // A handle can be given to another window later: the class is cheap.
        return crate::tracker::class_name(window) == "Windows.UI.Core.CoreWindow";
    }
    let host = crate::launcher::is_notification_host(window);
    if host {
        KNOWN.store(id, Ordering::Relaxed);
    }
    host
}

/// Where a notification at `rect` goes to clear the dock; `None` if it does
/// already, is no notification by its size, or there is no room.
fn beside(rect: RECT, bar: Bar, screen: RECT) -> Option<(i32, i32)> {
    let height = rect.bottom - rect.top;
    let over = rect.left < bar.rect.right
        && rect.right > bar.rect.left
        && rect.top < bar.rect.bottom
        && rect.bottom > bar.rect.top;
    if !over || height <= 0 || height > (screen.bottom - screen.top) * 3 / 4 {
        return None;
    }
    let (x, y) = if bar.upright {
        (bar.rect.left - (rect.right - rect.left), rect.top)
    } else {
        (rect.left, bar.rect.top - height)
    };
    (x >= screen.left && y >= screen.top).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_notification_goes_above_the_dock_and_stays_there() {
        let bar = Bar {
            rect: rect(200, 970, 1720, 1080),
            upright: false,
        };
        // As Windows 11 opens it, at 125 %.
        let at = rect(1425, 568, 1920, 1020);
        assert_eq!(beside(at, bar, SCREEN), Some((1425, 518)));
        assert_eq!(beside(rect(1425, 518, 1920, 970), bar, SCREEN), None);
    }

    #[test]
    fn a_dock_on_the_side_pushes_it_aside() {
        let bar = Bar {
            rect: rect(1810, 100, 1920, 980),
            upright: true,
        };
        assert_eq!(
            beside(rect(1425, 568, 1920, 1020), bar, SCREEN),
            Some((1315, 568))
        );
    }

    #[test]
    fn tall_panels_and_other_displays_are_left_alone() {
        let bar = Bar {
            rect: rect(200, 970, 1720, 1080),
            upright: false,
        };
        assert_eq!(beside(rect(1425, 28, 1920, 1020), bar, SCREEN), None);
        assert_eq!(beside(rect(3345, 568, 3840, 1020), bar, SCREEN), None);
        // A dock short enough to end before it.
        let short = Bar {
            rect: rect(600, 970, 1300, 1080),
            upright: false,
        };
        assert_eq!(beside(rect(1425, 568, 1920, 1020), short, SCREEN), None);
    }
}
