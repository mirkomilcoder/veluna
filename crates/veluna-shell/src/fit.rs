//! Windows that stop where the hidden taskbar would begin.
//!
//! Some programs (WPS Office's viewers among them) fill the screen without
//! maximizing, and ask Windows where the taskbar is to leave it room. Windows
//! names the place it would slide out to, though Veluna keeps it hidden, so
//! an empty strip as tall as the taskbar stays under them. That strip, and
//! nothing else, is given back to the window.

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    },
    UI::{
        Shell::{ABM_GETTASKBARPOS, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::{
            GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, SWP_ASYNCWINDOWPOS,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
        },
    },
};

/// Pixels two edges may differ by and still be the same edge.
const NEAR: i32 = 3;

/// How much taller a window that fills `work` but for `strip` should be.
fn missing(window: RECT, work: RECT, strip: i32) -> Option<i32> {
    let near = |a: i32, b: i32| (a - b).abs() <= NEAR;
    (strip > 0
        && near(window.left, work.left)
        && near(window.right, work.right)
        && near(window.top, work.top)
        && near(window.bottom, work.bottom - strip))
    .then_some(work.bottom - window.bottom)
}

/// Gives `window` the strip it left for the hidden taskbar, if it left
/// exactly that. A few reads otherwise.
pub fn settle(window: HWND) {
    let mut frame = RECT::default();
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Read-only queries on a window that may be gone, which then
    // fail; the last call only asks the window's own thread to resize.
    unsafe {
        if !IsWindowVisible(window).as_bool()
            || IsIconic(window).as_bool()
            || IsZoomed(window).as_bool()
            || DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut frame).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
            || !GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut screen,
            )
            .as_bool()
        {
            return;
        }
        // The dock holds that room itself: the window is right as it is.
        if screen.rcWork.bottom != screen.rcMonitor.bottom
            || frame.bottom >= screen.rcWork.bottom - NEAR
        {
            return;
        }
        let mut bar = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut bar) == 0
            || bar.rc.right - bar.rc.left <= bar.rc.bottom - bar.rc.top
        {
            return;
        }
        let Some(more) = missing(frame, screen.rcWork, bar.rc.bottom - bar.rc.top) else {
            return;
        };
        let mut whole = RECT::default();
        if GetWindowRect(window, &mut whole).is_ok() {
            let _ = SetWindowPos(
                window,
                None,
                0,
                0,
                whole.right - whole.left,
                whole.bottom - whole.top + more,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_that_left_the_taskbar_its_room_grows() {
        let work = RECT { left: 0, top: 35, right: 1920, bottom: 1080 };
        let at = |left, top, right, bottom| RECT { left, top, right, bottom };
        assert_eq!(missing(at(0, 36, 1920, 1020), work, 60), Some(60));
        assert_eq!(missing(at(0, 35, 1920, 1080), work, 60), None);
        assert_eq!(missing(at(0, 35, 1920, 990), work, 60), None);
        assert_eq!(missing(at(0, 35, 960, 1020), work, 60), None);
        assert_eq!(missing(at(200, 100, 1700, 1020), work, 60), None);
        assert_eq!(missing(at(0, 36, 1920, 1020), work, 0), None);
    }
}
