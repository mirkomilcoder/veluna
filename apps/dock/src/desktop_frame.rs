//! The light that chooses icons by dragging over the desktop.
//!
//! No frame: a light spreads from where the button went down to the pointer,
//! without an edge, and each icon it reaches lights up by itself.
//! `veluna_hook.dll` follows the mouse and knows the icons inside Explorer;
//! this only draws. Over the living wallpaper the light falls on the silk
//! itself (`glass_board`), which goes on moving under it; elsewhere it is a
//! soft sheet right above the desktop and under every window. It exists only
//! while the button is down, and for the moment it takes to go.

use std::sync::OnceLock;

use anyhow::Result;
use veluna_shell::{desktop_icons::desktop_list, system};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    UI::Composition::{CompositionBatchTypes, CompositionRoundedRectangleGeometry, ContainerVisual, ShapeVisual, SpriteVisual},
    Win32::{
        Foundation::{HWND, POINT, RECT},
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
    glass_board::{self, Shape, Slot},
    gfx::{Gfx, Ink},
    menubar::paint::{add_rounded_box, retained_rounded_box, rgba},
    overlay::{Overlay, answering, white},
};

/// Fades for so long once the button is up.
const FADE_MS: u32 = 320;
const GONE: usize = 1;
/// Round enough that nobody sees a rectangle.
const ROUND: f32 = 34.0;
/// How far an icon's light reaches past it, and how round it is.
const AROUND: f32 = 7.0;
const HALO: f32 = 16.0;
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
    /// The light came over an icon, or left it.
    Takes(usize),
    Leaves(usize),
}

/// `None` for a word this version does not know.
pub fn step(word: usize) -> Option<Step> {
    let count = word >> 8;
    match word & 0xFF {
        1 => Some(Step::Begins),
        2 => Some(Step::Moves(count)),
        3 => Some(Step::Ends(count)),
        4 => Some(Step::Takes(count)),
        5 => Some(Step::Leaves(count)),
        _ => None,
    }
}

/// Where an icon is on screen, as the hook packs it.
pub fn place(word: isize) -> RECT {
    let part = |index: u32| i32::from((word as u64 >> (index * 16)) as u16 as i16);
    RECT {
        left: part(0),
        top: part(1),
        right: part(0) + part(2),
        bottom: part(1) + part(3),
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

/// Where something `long` goes along one side: past the end of the drag that
/// went from `from` to `at`, unless the screens end there.
fn outside(from: f32, at: f32, long: f32, away: f32, room: f32) -> f32 {
    let (after, before) = (at + away, at - away - long);
    if at >= from {
        if after + long > room { before } else { after }
    } else if before < 0.0 {
        after
    } else {
        before
    }
}

/// Round as a window's corner, and rounder than it is wide never.
fn radius(width: f32, height: f32, scale: f32) -> f32 {
    (ROUND * scale).min(width / 2.0).min(height / 2.0)
}

pub struct Frame {
    window: Overlay,
    root: ContainerVisual,
    sheet: ShapeVisual,
    outline: CompositionRoundedRectangleGeometry,
    /// The lights on the icons, by which one.
    lit: Vec<(usize, ContainerVisual)>,
    /// The number beside the pointer, and what it says.
    count: Option<(usize, Number)>,
    /// The top left of all screens.
    origin: (i32, i32),
    corner: (f32, f32),
    scale: f32,
    /// The primary screen, while the wallpaper draws the sheet there.
    silk: Option<RECT>,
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
            rgba(206, 220, 255, 36),
            None,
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
            lit: Vec::new(),
            count: None,
            origin: (left, top),
            corner: ((at.x - left) as f32, (at.y - top) as f32),
            scale: scale_at(at),
            silk: system::primary_monitor()
                .map(|monitor| monitor.screen)
                .filter(|screen| glass_board::draws() && holds(screen, at)),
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
        // Past the primary screen's edge there is no silk to draw on.
        let silk = self.silk.filter(|screen| holds(screen, at));
        self.sheet.SetOpacity(if silk.is_some() { 0.0 } else { 1.0 })?;
        glass_board::set(
            Slot::Choice,
            silk.filter(|_| width > 3.0 && height > 3.0).map(|screen| Shape {
                left: x + (self.origin.0 - screen.left) as f32,
                top: y + (self.origin.1 - screen.top) as f32,
                width,
                height,
                radius: round,
                frost: 0.0,
                black: -1.0,
                springs: 0.0,
            }),
        );
        self.sheet.SetOffset(Vector3::new(x, y, 0.0))?;
        self.sheet.SetSize(Vector2::new(width, height))?;
        // The line lies on whole pixels, inside the sheet.
        self.outline
            .SetSize(Vector2::new((width - 1.0).max(0.0), (height - 1.0).max(0.0)))?;
        self.outline.SetCornerRadius(Vector2::new(round, round))?;
        self.tell(gfx, to, icons)
    }

    /// An icon lights up, softly and by itself.
    pub fn take(&mut self, gfx: &Gfx, icon: usize, area: RECT) -> Result<()> {
        if self.ending || self.lit.iter().any(|(known, _)| *known == icon) {
            return Ok(());
        }
        let c = &gfx.compositor;
        let around = (AROUND * self.scale).round();
        let (width, height) = (
            (area.right - area.left) as f32 + around * 2.0,
            (area.bottom - area.top) as f32 + around * 2.0,
        );
        let round = (HALO * self.scale).min(width / 2.0).min(height / 2.0);
        let whole = c.CreateContainerVisual()?;
        whole.SetSize(Vector2::new(width, height))?;
        whole.SetOffset(Vector3::new(
            (area.left - self.origin.0) as f32 - around,
            (area.top - self.origin.1) as f32 - around,
            0.0,
        ))?;
        whole.SetCenterPoint(Vector3::new(width / 2.0, height / 2.0, 0.0))?;
        // The light it gives, and the light in it: from above, fading down.
        let shadow = c.CreateDropShadow()?;
        let mask = c.CreateNineGridBrush()?;
        mask.SetSource(&gfx.rounded_mask(round)?)?;
        mask.SetInsets(round.ceil() + 1.0)?;
        shadow.SetMask(&mask)?;
        shadow.SetBlurRadius((20.0 * self.scale).round())?;
        shadow.SetColor(rgba(150, 176, 255, 96))?;
        let glow = c.CreateSpriteVisual()?;
        glow.SetSize(Vector2::new(width, height))?;
        glow.SetShadow(&shadow)?;
        whole.Children()?.InsertAtTop(&glow)?;
        let light = c.CreateLinearGradientBrush()?;
        light.SetStartPoint(Vector2::new(0.0, 0.0))?;
        light.SetEndPoint(Vector2::new(0.0, 1.0))?;
        for (at, color) in [(0.0, rgba(226, 234, 255, 84)), (1.0, rgba(196, 210, 255, 34))] {
            light
                .ColorStops()?
                .Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
        }
        let shape = c.CreateRoundedRectangleGeometry()?;
        shape.SetSize(Vector2::new(width, height))?;
        shape.SetCornerRadius(Vector2::new(round, round))?;
        let filled = c.CreateSpriteShapeWithGeometry(&shape)?;
        filled.SetFillBrush(&light)?;
        let bed = c.CreateShapeVisual()?;
        bed.SetSize(Vector2::new(width, height))?;
        bed.Shapes()?.Append(&filled)?;
        whole.Children()?.InsertAtTop(&bed)?;
        self.root.Children()?.InsertAbove(&whole, &self.sheet)?;
        if system::animations_enabled() {
            let grow = crate::motion::curve(0.38, 0.58).vector(
                c,
                Vector3::new(0.80, 0.80, 1.0),
                Vector3::new(1.0, 1.0, 1.0),
            )?;
            whole.StartAnimation(h!("Scale"), &grow)?;
            let come = c.CreateScalarKeyFrameAnimation()?;
            come.InsertKeyFrame(0.0, 0.0)?;
            come.InsertKeyFrame(1.0, 1.0)?;
            come.SetDuration(TimeSpan { Duration: 130 * 10_000 })?;
            whole.StartAnimation(h!("Opacity"), &come)?;
        }
        self.lit.push((icon, whole));
        Ok(())
    }

    /// The light left it.
    pub fn leave(&mut self, gfx: &Gfx, icon: usize) -> Result<()> {
        let Some(at) = self.lit.iter().position(|(known, _)| *known == icon) else {
            return Ok(());
        };
        let (_, whole) = self.lit.swap_remove(at);
        let children = self.root.Children()?;
        if !system::animations_enabled() {
            children.Remove(&whole)?;
            crate::weather::close_tree(&whole);
            return Ok(());
        }
        let c = &gfx.compositor;
        let batch = c.CreateScopedBatch(CompositionBatchTypes::Animation)?;
        let go = c.CreateScalarKeyFrameAnimation()?;
        go.InsertKeyFrame(1.0, 0.0)?;
        go.SetDuration(TimeSpan { Duration: 170 * 10_000 })?;
        whole.StartAnimation(h!("Opacity"), &go)?;
        let shrink = crate::motion::curve(0.3, 1.0).vector(
            c,
            Vector3::new(1.0, 1.0, 1.0),
            Vector3::new(0.9, 0.9, 1.0),
        )?;
        whole.StartAnimation(h!("Scale"), &shrink)?;
        batch.End()?;
        // Taken off once nobody sees it.
        batch.Completed(&TypedEventHandler::new(move |_, _| {
            let _ = children.Remove(&whole);
            crate::weather::close_tree(&whole);
            Ok(())
        }))?;
        Ok(())
    }

    /// The number of icons stands beside the pointer, outside the sheet: over
    /// it, it would lie on the names that are being chosen.
    fn tell(&mut self, gfx: &Gfx, at: (f32, f32), icons: usize) -> Result<()> {
        if self.count.as_ref().is_none_or(|(told, _)| *told != icons) {
            if let Some((_, old)) = self.count.take() {
                self.root.Children()?.Remove(&old.whole)?;
                crate::weather::close_tree(&old.whole);
            }
            if icons >= TELLS {
                let number = self.number(gfx, icons)?;
                if system::animations_enabled() {
                    // Each icon more is felt.
                    number.whole.SetCenterPoint(Vector3::new(
                        number.size.0 / 2.0,
                        number.size.1 / 2.0,
                        0.0,
                    ))?;
                    let pop = crate::motion::curve(0.34, 0.5).vector(
                        &gfx.compositor,
                        Vector3::new(1.22, 1.22, 1.0),
                        Vector3::new(1.0, 1.0, 1.0),
                    )?;
                    number.whole.StartAnimation(h!("Scale"), &pop)?;
                }
                self.count = Some((icons, number));
            }
        }
        if let Some((_, number)) = &self.count {
            let size = self.root.Size()?;
            let away = (18.0 * self.scale).round();
            number.whole.SetOffset(Vector3::new(
                outside(self.corner.0, at.0, number.size.0, away, size.X).round(),
                outside(self.corner.1, at.1, number.size.1, away, size.Y).round(),
                0.0,
            ))?;
        }
        Ok(())
    }

    fn number(&self, gfx: &Gfx, icons: usize) -> Result<Number> {
        let c = &gfx.compositor;
        let label = gfx.text_brush_sized(&icons.to_string(), self.scale, 13.0, true, Ink::Light)?;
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
            rgba(18, 21, 34, 214),
            Some(white(34)),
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
        glass_board::set(Slot::Choice, None);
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

fn holds(screen: &RECT, at: POINT) -> bool {
    (screen.left..screen.right).contains(&at.x) && (screen.top..screen.bottom).contains(&at.y)
}

impl Drop for Frame {
    fn drop(&mut self) {
        glass_board::set(Slot::Choice, None);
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
        assert_eq!(step(4 | 12 << 8), Some(Step::Takes(12)));
        assert_eq!(step(5 | 12 << 8), Some(Step::Leaves(12)));
        // Left, top, width and height of an icon left of the first screen.
        let word = (-300i16 as u16 as u64) | 40 << 16 | 96 << 32 | 88 << 48;
        assert_eq!(place(word as isize), RECT { left: -300, top: 40, right: -204, bottom: 128 });
        assert_eq!(step(0), None);
        assert_eq!(step(9), None);
    }

    #[test]
    fn a_frame_grows_every_way_and_stays_a_rectangle() {
        assert_eq!(between((10.0, 20.0), (4.0, 50.0)), (4.0, 20.0, 6.0, 30.0));
        assert_eq!(between((5.0, 5.0), (5.0, 5.0)), (5.0, 5.0, 0.0, 0.0));
        // The number is past the pointer whichever way it goes.
        assert_eq!(outside(100.0, 200.0, 24.0, 18.0, 1920.0), 218.0);
        assert_eq!(outside(300.0, 200.0, 24.0, 18.0, 1920.0), 158.0);
        assert_eq!(outside(100.0, 1915.0, 24.0, 18.0, 1920.0), 1873.0);
        assert_eq!(outside(300.0, 10.0, 24.0, 18.0, 1920.0), 28.0);
        assert_eq!(radius(200.0, 100.0, 1.0), ROUND);
        assert_eq!(radius(6.0, 100.0, 1.0), 3.0);
    }
}
