//! The frame drawn while icons are chosen by dragging over the desktop.
//!
//! `veluna_hook.dll` follows the mouse and chooses the icons inside Explorer;
//! this only draws: one rounded sheet of light right above the desktop and
//! under every window, stretched by the compositor. It exists only while the
//! button is down, and for the moment it takes to fade.

use std::sync::OnceLock;

use anyhow::Result;
use veluna_shell::{desktop_icons::desktop_list, system};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionRoundedRectangleGeometry, ContainerVisual, ShapeVisual, SpriteVisual},
    Win32::{
        Foundation::{HWND, POINT},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                GA_ROOT, GW_HWNDPREV, GWLP_USERDATA, GetAncestor, GetSystemMetrics, GetWindow,
                HWND_BOTTOM, HWND_NOTOPMOST, RegisterWindowMessageW,
                SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetTimer, SetWindowLongPtrW, SetWindowPos,
            },
        },
        Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
    },
    core::{h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink},
    menubar::paint::{add_rounded_box, retained_rounded_box, rgba},
    overlay::{Overlay, answering, white},
};

/// Fades for so long once the button is up.
const FADE_MS: u32 = 130;
const GONE: usize = 1;
/// From this many icons on, their number is told.
const TELLS: usize = 2;

/// What the hook posts: `wParam` is the event and, from its second byte on,
/// the number of icons; `lParam` the place on screen.
pub fn message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: Registers a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Veluna.DesktopFrame")) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Begins,
    Moves(usize),
    Ends(usize),
}

/// `None` for a word this version does not know.
pub fn step(word: usize) -> Option<Step> {
    let count = word >> 8;
    match word & 0xFF {
        1 => Some(Step::Begins),
        2 => Some(Step::Moves(count)),
        3 => Some(Step::Ends(count)),
        _ => None,
    }
}

/// The rectangle between two corners, wherever the second one is.
fn between(a: (f32, f32), b: (f32, f32)) -> (f32, f32, f32, f32) {
    (
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs(),
        (a.1 - b.1).abs(),
    )
}

/// Round as a window's corner, and rounder than it is wide never.
fn radius(width: f32, height: f32, scale: f32) -> f32 {
    (9.0 * scale).min(width / 2.0).min(height / 2.0)
}

pub struct Frame {
    window: Overlay,
    root: ContainerVisual,
    sheet: ShapeVisual,
    outline: CompositionRoundedRectangleGeometry,
    /// The number beside the pointer, and what it says.
    count: Option<(usize, Number)>,
    /// The top left of all screens.
    origin: (i32, i32),
    corner: (f32, f32),
    scale: f32,
    ending: bool,
}

struct Number {
    whole: ContainerVisual,
    size: (f32, f32),
}

/// The window right above the desktop's own: Explorer keeps the icons in one
/// of two windows, and what lies under the wallpaper would not be seen.
fn right_above_the_desktop() -> HWND {
    let above = desktop_list().and_then(|list| {
        // SAFETY: Read-only queries.
        unsafe { GetWindow(GetAncestor(list, GA_ROOT), GW_HWNDPREV) }.ok()
    });
    above.unwrap_or(HWND_BOTTOM)
}

fn scale_at(place: POINT) -> f32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: Fills in two numbers of ours.
    let known = unsafe {
        GetDpiForMonitor(
            MonitorFromPoint(place, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut x,
            &mut y,
        )
    };
    if known.is_ok() { x as f32 / 96.0 } else { 1.0 }
}

impl Frame {
    pub fn begin(gfx: &Gfx, at: POINT) -> Result<Self> {
        // SAFETY: Reads four numbers.
        let (left, top, width, height) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let window = Overlay::new(gfx, w!("Veluna selection"))?;
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width as f32, height as f32))?;
        window.set_root(&root)?;
        let (sheet, outline) = retained_rounded_box(
            c,
            &root.Children()?,
            0.0,
            0.0,
            2.0,
            2.0,
            1.0,
            rgba(214, 226, 255, 40),
            Some(white(168)),
        )?;
        // SAFETY: Our own live window. The mouse is Explorer's meanwhile.
        unsafe {
            SetWindowLongPtrW(window.hwnd, GWLP_USERDATA, answering(1, 1, 0));
            SetWindowPos(
                window.hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )?;
            SetWindowPos(
                window.hwnd,
                Some(right_above_the_desktop()),
                left,
                top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(Self {
            window,
            root,
            sheet,
            outline,
            count: None,
            origin: (left, top),
            corner: ((at.x - left) as f32, (at.y - top) as f32),
            scale: scale_at(at),
            ending: false,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.window.hwnd
    }

    pub fn stretch(&mut self, gfx: &Gfx, at: POINT, icons: usize) -> Result<()> {
        if self.ending {
            return Ok(());
        }
        let to = ((at.x - self.origin.0) as f32, (at.y - self.origin.1) as f32);
        let (x, y, width, height) = between(self.corner, to);
        let round = radius(width, height, self.scale);
        self.sheet.SetOffset(Vector3::new(x, y, 0.0))?;
        self.sheet.SetSize(Vector2::new(width, height))?;
        // The line lies on whole pixels, inside the sheet.
        self.outline
            .SetSize(Vector2::new((width - 1.0).max(0.0), (height - 1.0).max(0.0)))?;
        self.outline.SetCornerRadius(Vector2::new(round, round))?;
        self.tell(gfx, to, icons)
    }

    /// The number of icons stands off the pointer's lower right.
    fn tell(&mut self, gfx: &Gfx, at: (f32, f32), icons: usize) -> Result<()> {
        if self.count.as_ref().is_none_or(|(told, _)| *told != icons) {
            if let Some((_, old)) = self.count.take() {
                self.root.Children()?.Remove(&old.whole)?;
                crate::weather::close_tree(&old.whole);
            }
            if icons >= TELLS {
                self.count = Some((icons, self.number(gfx, icons)?));
            }
        }
        if let Some((_, number)) = &self.count {
            let size = self.root.Size()?;
            let away = (18.0 * self.scale).round();
            let place = |at: f32, long: f32, room: f32| {
                // At the edge of the screens it goes to the other side.
                if at + away + long > room { at - away - long } else { at + away }
            };
            number.whole.SetOffset(Vector3::new(
                place(at.0, number.size.0, size.X).round(),
                place(at.1, number.size.1, size.Y).round(),
                0.0,
            ))?;
        }
        Ok(())
    }

    fn number(&self, gfx: &Gfx, icons: usize) -> Result<Number> {
        let c = &gfx.compositor;
        let label = gfx.text_brush(&icons.to_string(), self.scale, true, Ink::Light)?;
        let height = (24.0 * self.scale).round();
        let width = (label.width + 16.0 * self.scale).round().max(height);
        let whole = c.CreateContainerVisual()?;
        whole.SetSize(Vector2::new(width, height))?;
        let layers = whole.Children()?;
        add_rounded_box(
            c,
            &layers,
            0.0,
            0.0,
            width,
            height,
            height / 2.0,
            rgba(20, 22, 36, 214),
            Some(white(64)),
        )?;
        let text: SpriteVisual = c.CreateSpriteVisual()?;
        text.SetBrush(&label.brush)?;
        text.SetSize(Vector2::new(label.width, label.height))?;
        text.SetOffset(Vector3::new(
            ((width - label.width) / 2.0).round(),
            ((height - label.height) / 2.0).round(),
            0.0,
        ))?;
        layers.InsertAtTop(&text)?;
        self.root.Children()?.InsertAtTop(&whole)?;
        Ok(Number {
            whole,
            size: (width, height),
        })
    }

    /// The button is up; `true` once there is nothing left to see.
    pub fn end(&mut self, gfx: &Gfx) -> Result<bool> {
        if !system::animations_enabled() {
            return Ok(true);
        }
        self.ending = true;
        let fade = gfx.compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(TimeSpan {
            Duration: i64::from(FADE_MS) * 10_000,
        })?;
        self.root.StartAnimation(h!("Opacity"), &fade)?;
        // SAFETY: A timer of our own window, gone with it.
        unsafe { SetTimer(Some(self.window.hwnd), GONE, FADE_MS + 20, None) };
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hooks_words_are_understood() {
        assert_eq!(step(1), Some(Step::Begins));
        assert_eq!(step(2 | 7 << 8), Some(Step::Moves(7)));
        assert_eq!(step(3 | 300 << 8), Some(Step::Ends(300)));
        assert_eq!(step(0), None);
        assert_eq!(step(9), None);
    }

    #[test]
    fn a_frame_grows_every_way_and_stays_a_rectangle() {
        assert_eq!(between((10.0, 20.0), (4.0, 50.0)), (4.0, 20.0, 6.0, 30.0));
        assert_eq!(between((5.0, 5.0), (5.0, 5.0)), (5.0, 5.0, 0.0, 0.0));
        assert_eq!(radius(200.0, 100.0, 1.0), 9.0);
        assert_eq!(radius(6.0, 100.0, 1.0), 3.0);
    }
}
