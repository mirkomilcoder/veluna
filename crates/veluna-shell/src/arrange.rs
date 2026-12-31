//! What Windows has no single button for: keeping a window above the others,
//! putting the two in front side by side, and keeping the computer awake.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            },
        },
        System::Power::{
            ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, HWND_NOTOPMOST, HWND_TOP,
                HWND_TOPMOST, IsIconic, IsZoomed, SET_WINDOW_POS_FLAGS, SW_SHOWNOACTIVATE,
                SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
                SetWindowPos, ShowWindowAsync, WS_EX_TOPMOST,
            },
        },
    },
    core::BOOL,
};

use crate::tracker::is_app_window;

/// Room between the windows and around them, in logical pixels.
const GAP: f32 = 8.0;

/// The apps' windows that can be seen, the front one first.
fn seen() -> Vec<HWND> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` points to the caller's vector during the call; the
        // rest are read-only queries.
        unsafe {
            if !IsIconic(window).as_bool() && is_app_window(window, false) {
                (*(found.0 as *mut Vec<HWND>)).push(window);
            }
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: The callback uses the vector only until the call returns.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut found as isize));
    }
    found
}

/// The window the user works in, though the island was just clicked: it never
/// takes the keyboard. A window kept above the others only counts when it is
/// the one in front.
#[must_use]
pub fn front() -> Option<isize> {
    let foreground = crate::tracker::foreground_window();
    let windows = seen();
    windows
        .iter()
        .find(|window| window.0 as isize == foreground)
        .or_else(|| windows.iter().find(|window| !above(**window)))
        .map(|window| window.0 as isize)
}

fn above(window: HWND) -> bool {
    // SAFETY: Read-only; a window that is gone has no styles.
    unsafe { GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

#[must_use]
pub fn is_kept_above(window: isize) -> bool {
    above(HWND(window as *mut _))
}

/// Keeps the window above the others, or no longer. One that fills the screen
/// is made smaller first: above everything it would hide the dock and
/// whatever is opened next. `false` when Windows did not allow it.
pub fn keep_above(window: isize, keep: bool) -> bool {
    let window = HWND(window as *mut _);
    let place = if keep { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: Neither moves nor activates the window, which may be gone.
    unsafe {
        if keep && IsZoomed(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(
            window,
            Some(place),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        )
        .is_ok()
    }
}

/// `work` in two halves with `gap` between them and around.
fn halves(work: RECT, gap: i32) -> [RECT; 2] {
    let width = (work.right - work.left - gap * 3) / 2;
    let (top, bottom) = (work.top + gap, work.bottom - gap);
    [
        RECT {
            left: work.left + gap,
            top,
            right: work.left + gap + width,
            bottom,
        },
        RECT {
            left: work.right - gap - width,
            top,
            right: work.right - gap,
            bottom,
        },
    ]
}

/// Where a window has to be put for its visible frame to be `wanted`: around
/// it Windows keeps an invisible border to grab.
fn with_border(wanted: RECT, whole: RECT, frame: RECT) -> RECT {
    RECT {
        left: wanted.left - (frame.left - whole.left),
        top: wanted.top - (frame.top - whole.top),
        right: wanted.right + (whole.right - frame.right),
        bottom: wanted.bottom + (whole.bottom - frame.bottom),
    }
}

/// Puts the front window on the left half of its screen and the one behind it
/// on the right; says how many it placed.
pub fn side_by_side() -> usize {
    let windows = seen();
    let Some(first) = front().map(|window| HWND(window as *mut _)) else {
        return 0;
    };
    // SAFETY: Read-only questions about windows and screens, then requests
    // that each window's own thread carries out.
    unsafe {
        let screen_of = |window| -> HMONITOR { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        let screen = screen_of(first);
        let second = windows
            .into_iter()
            .find(|window| *window != first && screen_of(*window) == screen);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(screen, &mut info).as_bool() {
            return 0;
        }
        let gap = (GAP * GetDpiForWindow(first) as f32 / 96.0).round() as i32;
        let mut placed = 0;
        // The front one last, so it stays in front.
        for (window, wanted) in [second, Some(first)]
            .into_iter()
            .zip(halves(info.rcWork, gap).into_iter().rev())
        {
            let Some(window) = window else {
                continue;
            };
            if IsZoomed(window).as_bool() {
                // Waited for: the border is only right once it is smaller.
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    window,
                    SW_SHOWNOACTIVATE,
                );
            }
            let (mut whole, mut frame) = (RECT::default(), RECT::default());
            if GetWindowRect(window, &mut whole).is_err() {
                continue;
            }
            if DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut frame).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
            {
                frame = whole;
            }
            let place = with_border(wanted, whole, frame);
            let keeps = SET_WINDOW_POS_FLAGS(0) | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            let order = if above(window) { HWND_TOPMOST } else { HWND_TOP };
            placed += usize::from(
                SetWindowPos(
                    window,
                    Some(order),
                    place.left,
                    place.top,
                    place.right - place.left,
                    place.bottom - place.top,
                    keeps,
                )
                .is_ok(),
            );
        }
        placed
    }
}

static AWAKE: AtomicBool = AtomicBool::new(false);

/// Whether the computer was told to stay awake.
#[must_use]
pub fn awake() -> bool {
    AWAKE.load(Ordering::Relaxed)
}

/// Neither the computer nor the screen goes to sleep by itself, until told
/// otherwise or until the calling thread ends.
pub fn stay_awake(awake: bool) -> bool {
    AWAKE.store(awake, Ordering::Relaxed);
    let wish = if awake {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: Only sets what this thread asks of Windows; zero is a refusal.
    unsafe { SetThreadExecutionState(wish) }.0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_halves_are_equal_and_fill_the_room_between_bar_and_dock() {
        for (work, gap) in [
            (rect(0, 35, 1920, 980), 8),
            (rect(-1366, 0, 0, 728), 10),
            (rect(0, 35, 2561, 1300), 13),
        ] {
            let [a, b] = halves(work, gap);
            assert_eq!(a.right - a.left, b.right - b.left);
            assert_eq!((a.left - work.left, work.right - b.right), (gap, gap));
            assert!((gap..=gap + 1).contains(&(b.left - a.right)));
            assert_eq!((a.top, a.bottom), (work.top + gap, work.bottom - gap));
        }
    }

    #[test]
    fn the_border_nobody_sees_is_not_counted() {
        let whole = rect(93, 100, 907, 607);
        let frame = rect(100, 100, 900, 600);
        let wanted = rect(8, 43, 952, 972);
        assert_eq!(with_border(wanted, whole, frame), rect(1, 43, 959, 979));
        assert_eq!(with_border(wanted, whole, whole), wanted);
    }

    #[test]
    fn staying_awake_can_be_asked_for_and_taken_back() {
        assert!(stay_awake(true) && awake());
        assert!(stay_awake(false) && !awake());
    }
}
