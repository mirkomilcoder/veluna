//! Round corners for the pictures of the windows in Win+Tab.
//!
//! DWM draws those pictures itself, square and over everything in their
//! window. So a second window lies on top, empty but for the little pieces
//! outside each round corner, painted with the wallpaper that is there. The
//! mouse goes through it.

use anyhow::Result;
use veluna_shell::icons::IconImage;
use windows::{
    UI::{
        Color,
        Composition::{
            CompositionDrawingSurface, CompositionStretch, CompositionSurfaceBrush,
            ContainerVisual,
        },
    },
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            GW_HWNDPREV, GWLP_USERDATA, GetWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            SetWindowLongPtrW, SetWindowPos,
        },
    },
    core::{Interface, w},
};
use windows_numerics::{Vector2, Vector3};

use super::Area;
use crate::{
    gfx::Gfx,
    overlay::{Overlay, answering},
};

/// One corner of one window.
struct Piece {
    visual: ContainerVisual,
    /// The wallpaper, moved so that the right part of it shows.
    picture: CompositionSurfaceBrush,
}

pub struct Veil {
    _window: Overlay,
    pub root: ContainerVisual,
    /// Whether it has been faded in where the windows are now.
    pub shown: bool,
    wallpaper: CompositionDrawingSurface,
    /// How the wallpaper lies on the screen: its scale and top left.
    lies: (f32, f32, f32),
    masks: [CompositionSurfaceBrush; 4],
    shade: Color,
    radius: f32,
    windows: Vec<[Piece; 4]>,
}

/// What is outside a round corner, white where the wallpaper goes: the top
/// left one, turned over for the others.
fn outside(radius: u32, right: bool, bottom: bool) -> IconImage {
    let reach = radius as f32;
    let mut bgra = Vec::with_capacity((radius * radius * 4) as usize);
    for y in 0..radius {
        for x in 0..radius {
            let from = |at: u32, turned: bool| {
                let at = at as f32 + 0.5;
                if turned { at } else { reach - at }
            };
            let far = from(x, right).hypot(from(y, bottom));
            let cover = ((far - reach + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            bgra.extend([cover; 4]);
        }
    }
    IconImage {
        width: radius,
        height: radius,
        bgra,
    }
}

/// How a picture that covers a screen lies on it, cut evenly on both sides.
fn covering(picture: (f32, f32), screen: (f32, f32)) -> (f32, f32, f32) {
    let scale = (screen.0 / picture.0).max(screen.1 / picture.1);
    (
        scale,
        (screen.0 - picture.0 * scale) / 2.0,
        (screen.1 - picture.1 * scale) / 2.0,
    )
}

impl Veil {
    /// Unseen until `root` is made opaque. `below` is the window the pictures
    /// are in, `shade` what lies over the wallpaper there.
    pub fn new(
        gfx: &Gfx,
        below: HWND,
        screen: RECT,
        wallpaper: &CompositionDrawingSurface,
        picture: (f32, f32),
        radius: f32,
        shade: Color,
    ) -> Result<Self> {
        let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
        let side = (radius as u32).max(1);
        let mask = |right, bottom| gfx.icon_brush(&outside(side, right, bottom), side);
        let masks = [
            mask(false, false)?,
            mask(true, false)?,
            mask(false, true)?,
            mask(true, true)?,
        ];
        let window = Overlay::new(gfx, w!("Veluna Win+Tab corners"))?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width as f32, height as f32))?;
        root.SetOpacity(0.0)?;
        window.set_root(&root)?;
        // SAFETY: Our own live windows.
        unsafe {
            // No place of it answers the mouse.
            SetWindowLongPtrW(window.hwnd, GWLP_USERDATA, answering(1, 1, 0));
            SetWindowPos(
                window.hwnd,
                // Right over the pictures, under our bar and dock.
                Some(GetWindow(below, GW_HWNDPREV).unwrap_or(HWND_TOPMOST)),
                screen.left,
                screen.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(Self {
            _window: window,
            root,
            shown: false,
            wallpaper: wallpaper.clone(),
            lies: covering(picture, (width as f32, height as f32)),
            masks,
            shade,
            radius: side as f32,
            windows: Vec::new(),
        })
    }

    fn pieces(&self, gfx: &Gfx) -> Result<[Piece; 4]> {
        let c = &gfx.compositor;
        let size = Vector2::new(self.radius, self.radius);
        let shade = c.CreateColorBrushWithColor(self.shade)?;
        let piece = |mask: &CompositionSurfaceBrush| -> Result<Piece> {
            let picture = c.CreateSurfaceBrushWithSurface(&self.wallpaper)?;
            picture.SetStretch(CompositionStretch::None)?;
            picture.SetHorizontalAlignmentRatio(0.0)?;
            picture.SetVerticalAlignmentRatio(0.0)?;
            picture.SetScale(Vector2::new(self.lies.0, self.lies.0))?;
            let visual = c.CreateContainerVisual()?;
            visual.SetSize(size)?;
            for source in [picture.cast()?, shade.cast()?] {
                let brush = c.CreateMaskBrush()?;
                brush.SetMask(mask)?;
                brush.SetSource::<&windows::UI::Composition::CompositionBrush>(&source)?;
                let layer = c.CreateSpriteVisual()?;
                layer.SetSize(size)?;
                layer.SetBrush(&brush)?;
                visual.Children()?.InsertAtTop(&layer)?;
            }
            self.root.Children()?.InsertAtTop(&visual)?;
            Ok(Piece { visual, picture })
        };
        let [a, b, c, d] = &self.masks;
        Ok([piece(a)?, piece(b)?, piece(c)?, piece(d)?])
    }

    /// The pictures are at `areas` now, in whole pixels.
    pub fn place(&mut self, gfx: &Gfx, areas: &[Area]) -> Result<()> {
        while self.windows.len() < areas.len() {
            let pieces = self.pieces(gfx)?;
            self.windows.push(pieces);
        }
        for gone in self.windows.drain(areas.len()..).flatten() {
            self.root.Children()?.Remove(&gone.visual)?;
        }
        let (_, left, top) = self.lies;
        for (pieces, area) in self.windows.iter().zip(areas) {
            let (far_x, far_y) = (area.0 + area.2 - self.radius, area.1 + area.3 - self.radius);
            let corners = [
                (area.0, area.1),
                (far_x, area.1),
                (area.0, far_y),
                (far_x, far_y),
            ];
            for (piece, (x, y)) in pieces.iter().zip(corners) {
                piece.visual.SetOffset(Vector3::new(x, y, 0.0))?;
                piece.picture.SetOffset(Vector2::new(left - x, top - y))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_outside_the_round_corner_is_painted() {
        let at = |image: &IconImage, x: u32, y: u32| image.bgra[((y * 12 + x) * 4) as usize];
        let corner = outside(12, false, false);
        assert_eq!((at(&corner, 0, 0), at(&corner, 11, 11)), (255, 0));
        // It meets both straight edges without a step.
        assert!(at(&corner, 11, 0) < 20 && at(&corner, 0, 11) < 20);
        let across = outside(12, true, true);
        assert_eq!((at(&across, 11, 11), at(&across, 0, 0)), (255, 0));
        assert_eq!(at(&outside(12, true, false), 11, 0), 255);
        assert_eq!(at(&outside(12, false, true), 0, 11), 255);
    }

    #[test]
    fn a_picture_covers_the_screen_evenly() {
        assert_eq!(covering((480.0, 270.0), (1920.0, 1080.0)), (4.0, 0.0, 0.0));
        assert_eq!(
            covering((480.0, 320.0), (1920.0, 1080.0)),
            (4.0, 0.0, -100.0)
        );
    }
}
