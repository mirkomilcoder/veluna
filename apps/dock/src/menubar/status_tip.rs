//! The figure under the battery, the speaker and a clock that shows only the
//! time while the pointer rests on them: a small pill of Veluna's own glass
//! that springs out from under the bar. The bar itself is left as it is.
//!
//! The wait before it shows is part of its animation, so nothing here runs a
//! timer; its window lets every click through.

use std::sync::OnceLock;

use anyhow::Result;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{ContainerVisual, Desktop::DesktopWindowTarget},
    Win32::{
        Foundation::{HWND, RECT},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, RegisterClassW,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, WNDCLASSW, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use super::paint::{add_rounded_box, add_visual, rgba};
use crate::gfx::{Gfx, Ink};

/// Rested on for this long before it shows; none when it follows another.
const WAIT_MS: i64 = 320;
const LEAVE_MS: i64 = 130;
const HEIGHT: f32 = 26.0;
/// Room in its window for the spring to go past its end.
const ROOM: f32 = 10.0;

/// What the tip under the pointer tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tip {
    Date,
    Battery,
    Volume,
}

pub(super) struct StatusTip {
    window: HWND,
    target: DesktopWindowTarget,
    /// The icon it tells about, and what it says; `None` while away.
    showing: Option<(Tip, (f32, f32))>,
    said: String,
    pill: Option<ContainerVisual>,
}

fn time(ms: i64) -> TimeSpan {
    TimeSpan {
        Duration: ms * 10_000,
    }
}

impl StatusTip {
    pub(super) fn new(gfx: &Gfx) -> Result<Self> {
        static CLASS: OnceLock<()> = OnceLock::new();
        // SAFETY: The class is registered once with Windows' own procedure;
        // the window is destroyed in `drop`, or here if it gets no target.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("VelunaTip");
            CLASS.get_or_init(|| {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: instance.into(),
                    lpszClassName: class,
                    ..Default::default()
                });
            });
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                class,
                w!("Veluna"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let target = gfx
                .compositor
                .cast::<ICompositorDesktopInterop>()
                .and_then(|interop| interop.CreateDesktopWindowTarget(window, true));
            match target {
                Ok(target) => Ok(Self {
                    window,
                    target,
                    showing: None,
                    said: String::new(),
                    pill: None,
                }),
                Err(error) => {
                    let _ = DestroyWindow(window);
                    Err(error.into())
                }
            }
        }
    }

    /// Tells `text` under the icon `at` of the bar at `bar`, or goes away.
    pub(super) fn cover(
        &mut self,
        gfx: &Gfx,
        at: Option<(Tip, (f32, f32))>,
        (bar, scale): (RECT, f32),
        text: impl FnOnce() -> String,
    ) -> Result<()> {
        if at == self.showing {
            return Ok(());
        }
        let followed = self.showing.is_some();
        self.showing = at;
        let Some((_, span)) = at else {
            return self.leave(gfx);
        };
        self.said = text();
        self.draw(gfx, span, (bar, scale), Some(if followed { 0 } else { WAIT_MS }))
    }

    pub(super) fn showing(&self) -> Option<Tip> {
        self.showing.map(|(tip, _)| tip)
    }

    /// Says `text` from now on, on the same icon, as the figure changes.
    pub(super) fn retell(&mut self, gfx: &Gfx, place: (RECT, f32), text: String) -> Result<()> {
        match self.showing {
            Some((_, span)) if self.said != text => {
                self.said = text;
                self.draw(gfx, span, place, None)
            }
            _ => Ok(()),
        }
    }

    /// `wait`: milliseconds before it springs out; `None` replaces what it
    /// says in place.
    fn draw(
        &mut self,
        gfx: &Gfx,
        (left, right): (f32, f32),
        (bar, scale): (RECT, f32),
        wait: Option<i64>,
    ) -> Result<()> {
        let c = &gfx.compositor;
        let px = |value: f32| (value * scale).round();
        let label = gfx.text_brush_sized(&self.said, scale, 12.5, true, Ink::Light)?;
        let (width, height, room) = (label.width + px(20.0), px(HEIGHT), px(ROOM));
        let center = bar.left as f32 + (left + right) / 2.0;
        let x = (center - width / 2.0)
            .min(bar.right as f32 - width - px(8.0))
            .max(bar.left as f32 + px(8.0))
            .round();
        let y = bar.bottom as f32 + px(6.0);

        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width + room * 2.0, height + room * 2.0))?;
        let pill = c.CreateContainerVisual()?;
        pill.SetSize(Vector2::new(width, height))?;
        pill.SetOffset(Vector3::new(room, room, 0.0))?;
        // Grows from the icon it belongs to.
        pill.SetCenterPoint(Vector3::new((center - x).clamp(0.0, width), 0.0, 0.0))?;
        root.Children()?.InsertAtTop(&pill)?;
        let layers = pill.Children()?;
        add_rounded_box(
            c,
            &layers,
            0.0,
            0.0,
            width,
            height,
            height / 2.0,
            rgba(26, 24, 40, 238),
            Some(rgba(255, 255, 255, 52)),
        )?;
        add_visual(
            c,
            &layers,
            &label.brush.cast()?,
            px(10.0),
            ((height - label.height) / 2.0).round(),
            label.width,
            label.height,
        )?;
        if let Some(wait) = wait {
            let still = !veluna_shell::system::animations_enabled();
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            fade.SetDuration(time(if still { 1 } else { 150 }))?;
            fade.SetDelayTime(time(wait))?;
            pill.SetOpacity(0.0)?;
            pill.StartAnimation(h!("Opacity"), &fade)?;
            if !still {
                let grow = crate::motion::POP.vector(
                    c,
                    Vector3::new(0.7, 0.7, 1.0),
                    Vector3::new(1.0, 1.0, 1.0),
                )?;
                grow.SetDelayTime(time(wait))?;
                pill.StartAnimation(h!("Scale"), &grow)?;
            }
        }
        // SAFETY: Our own window.
        unsafe {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                (x - room) as i32,
                (y - room) as i32,
                (width + room * 2.0) as i32,
                (height + room * 2.0) as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        self.show(Some(root))?;
        self.pill = Some(pill);
        Ok(())
    }

    fn leave(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(pill) = &self.pill else {
            return Ok(());
        };
        let fade = gfx.compositor.CreateScalarKeyFrameAnimation()?;
        // From wherever it is: it may still be waiting to show.
        fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(time(LEAVE_MS))?;
        pill.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }

    fn show(&mut self, root: Option<ContainerVisual>) -> Result<()> {
        let previous = self
            .target
            .Root()
            .ok()
            .and_then(|visual| visual.cast::<ContainerVisual>().ok());
        match &root {
            Some(root) => self.target.SetRoot(root)?,
            None => self.target.SetRoot(None)?,
        }
        if let Some(previous) = previous {
            crate::weather::close_tree(&previous);
        }
        Ok(())
    }
}

impl Drop for StatusTip {
    fn drop(&mut self) {
        let _ = self.show(None);
        let _ = self.target.Close();
        // SAFETY: Our own window.
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    w: windows::Win32::Foundation::WPARAM,
    l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: Standard handling with the arguments Windows passed.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::control_panel::tour::{prepare, settle, shoot_area};

    /// Shows the tip as it springs out, stays, follows and goes.
    #[test]
    #[ignore = "shows a small window on this screen"]
    fn shows() -> Result<()> {
        let _queue = prepare()?;
        let gfx = Gfx::new()?;
        let bar = RECT { left: 0, top: 0, right: 1920, bottom: 35 };
        let area = RECT { left: 1480, top: 0, right: 1720, bottom: 100 };
        let mut tip = StatusTip::new(&gfx)?;
        let battery = Some((Tip::Battery, (1590.0, 1626.0)));
        tip.cover(&gfx, battery, (bar, 1.25), || "32%".into())?;
        settle(Duration::from_millis(WAIT_MS as u64 + 70));
        shoot_area(area, "tip-1")?;
        settle(Duration::from_millis(500));
        shoot_area(area, "tip-2")?;
        tip.retell(&gfx, (bar, 1.25), "31%".into())?;
        settle(Duration::from_millis(120));
        shoot_area(area, "tip-3")?;
        tip.cover(&gfx, None, (bar, 1.25), String::new)?;
        settle(Duration::from_millis(400));
        shoot_area(area, "tip-4")
    }
}
