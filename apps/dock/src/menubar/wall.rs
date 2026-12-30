//! The bar's own glass, made of the wallpaper behind it.
//!
//! Windows' backdrop brush only blurs heavily, which over a wallpaper gives a
//! flat strip. The bar keeps its place free of windows, so what is behind it
//! is known: the top of the wallpaper. It is read once on a worker, bent along
//! the bar's lower edge as every other glass here (see `crate::glass`), and
//! drawn again only when the wallpaper or the bar's layout changes.

use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::SystemTime,
};

use anyhow::Result;
use veluna_shell::{icons::IconImage, imagery};
use windows::{
    UI::Composition::CompositionSurfaceBrush,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        UI::WindowsAndMessaging::PostMessageW,
    },
};

use super::{HEIGHT, WALL_READ};
use crate::{
    gfx::Gfx,
    glass::{Backdrop, Tile},
};

/// How much of the wallpaper under the bar is read too, for the blur and for
/// what the edge bends in.
const BELOW: f32 = 44.0;
/// How far a maximized window's colour goes into the glass: enough to belong
/// to the window, and the wallpaper still shines through.
const STEEPED: f32 = 0.42;

/// How many drawn bars are kept.
const KEPT: usize = 4;

/// What a reading was made for.
#[derive(Clone, Copy, PartialEq)]
struct Asked {
    screen: RECT,
    scale: f32,
    /// When Windows last wrote the wallpaper it shows.
    written: Option<SystemTime>,
}

#[derive(PartialEq)]
struct Drawn {
    generation: u32,
    tint: Option<[u8; 3]>,
    pills: Vec<Tile>,
}

#[derive(Default)]
pub(super) struct Wall {
    asked: Option<Asked>,
    reading: Option<Receiver<Backdrop>>,
    glass: Option<Arc<Backdrop>>,
    /// Counts the wallpapers read, so that the bar sees a new one.
    generation: u32,
    /// The last few, so that going from window to window draws nothing.
    drawn: Vec<(Drawn, CompositionSurfaceBrush)>,
    /// `light` for a wallpaper and a tint, worked out once.
    light: Option<(u32, Option<[u8; 3]>, bool)>,
}

/// When Windows last wrote the wallpaper it shows; it keeps one copy for all
/// displays, or one for each.
fn written() -> Option<SystemTime> {
    let folder =
        std::path::PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes");
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|file| file.file_name().to_string_lossy().starts_with("Transcoded"))
        .filter_map(|file| file.metadata().ok()?.modified().ok())
        .max()
}

/// The top `rows` of `image` laid over a screen of `width` by `height`, as
/// Windows does it: covering all of it, cut evenly on both sides.
fn top_of(image: &IconImage, width: usize, height: usize, rows: usize) -> Vec<u8> {
    let (iw, ih) = (image.width as f32, image.height as f32);
    let by = (width as f32 / iw).max(height as f32 / ih);
    let (left, top) = (
        (iw * by - width as f32) / 2.0,
        (ih * by - height as f32) / 2.0,
    );
    let place = |at: f32, most: u32| at.clamp(0.0, most as f32 - 1.0);
    let mut strip = Vec::with_capacity(width * rows * 4);
    for y in 0..rows {
        let sy = place((y as f32 + 0.5 + top) / by - 0.5, image.height);
        let (above, fy) = (sy as usize, sy.fract());
        let under = (above + 1).min(image.height as usize - 1);
        for x in 0..width {
            let sx = place((x as f32 + 0.5 + left) / by - 0.5, image.width);
            let (before, fx) = (sx as usize, sx.fract());
            let after = (before + 1).min(image.width as usize - 1);
            for channel in 0..4 {
                let at = |x: usize, y: usize| {
                    f32::from(image.bgra[(y * image.width as usize + x) * 4 + channel])
                };
                let upper = at(before, above) + (at(after, above) - at(before, above)) * fx;
                let lower = at(before, under) + (at(after, under) - at(before, under)) * fx;
                strip.push((upper + (lower - upper) * fy + 0.5) as u8);
            }
        }
    }
    strip
}

impl Wall {
    /// Reads the wallpaper of `screen` if it was not yet, or with `again` if
    /// it changed since. `WALL_READ` comes to the bar's window once it is
    /// there; the old glass stays until then.
    pub(super) fn want(&mut self, bar: HWND, screen: RECT, scale: f32, again: bool) {
        if !again
            && self
                .asked
                .is_some_and(|old| old.screen == screen && old.scale == scale)
        {
            return;
        }
        let asked = Asked {
            screen,
            scale,
            written: written(),
        };
        if self.asked == Some(asked) {
            return;
        }
        if self
            .asked
            .is_some_and(|old| old.screen != screen || old.scale != scale)
        {
            self.drop_glass();
        }
        self.asked = Some(asked);
        let (width, height) = (
            (screen.right - screen.left) as usize,
            (screen.bottom - screen.top) as usize,
        );
        let rows = (((HEIGHT + BELOW) * scale) as usize).min(height);
        let (sender, reading) = mpsc::channel();
        let bar = bar.0 as isize;
        let started = std::thread::Builder::new()
            .name("veluna-bar-glass".into())
            .spawn(move || {
                veluna_shell::power::set_thread_efficiency(true);
                let side = width.max(height) as u32;
                let glass = imagery::wallpaper(bar, side)
                    .filter(|image| image.width > 0 && image.height > 0)
                    .map(|image| {
                        Backdrop::new(&top_of(&image, width, height, rows), width, rows, scale)
                    });
                if let Some(glass) = glass {
                    let _ = sender.send(glass);
                }
                // SAFETY: Posting to a window that has closed fails harmlessly.
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(bar as *mut _)), WALL_READ, WPARAM(0), LPARAM(0));
                }
            });
        self.reading = started.ok().map(|_| reading);
    }

    /// Plain colour is wanted: nothing is read or kept.
    pub(super) fn forget(&mut self) {
        self.asked = None;
        self.reading = None;
        self.drop_glass();
    }

    fn drop_glass(&mut self) {
        if self.glass.take().is_some() {
            self.drawn.clear();
            self.generation += 1;
        }
    }

    /// Takes what the worker has read; `true` when the glass changed.
    pub(super) fn take(&mut self) -> bool {
        let Some(reading) = &self.reading else {
            return false;
        };
        let glass = match reading.try_recv() {
            Ok(glass) => Some(glass),
            Err(TryRecvError::Empty) => return false,
            // No picture on this desktop.
            Err(TryRecvError::Disconnected) => None,
        };
        self.reading = None;
        if glass.is_none() && self.glass.is_none() {
            return false;
        }
        self.glass = glass.map(Arc::new);
        self.drawn.clear();
        self.generation += 1;
        true
    }

    /// Which wallpaper the bar is made of now; 0 for none.
    pub(super) fn generation(&self) -> u32 {
        if self.glass.is_some() {
            self.generation
        } else {
            0
        }
    }

    fn steeped(&self, tint: Option<[u8; 3]>) -> Option<Backdrop> {
        let glass = self.glass.as_ref()?;
        let mut glass = tint.map_or_else(
            || Backdrop::clone(glass),
            |color| glass.steeped(color, STEEPED),
        );
        let (width, rows) = glass.size();
        glass.adapt(&[Tile {
            left: 0.0,
            top: 0.0,
            width: width as f32,
            // Only what the bar itself covers.
            height: rows as f32 * HEIGHT / (HEIGHT + BELOW),
            radius: 0.0,
        }]);
        Some(glass)
    }

    /// Whether what is on the bar has to be dark; `None` without own glass.
    pub(super) fn light(&mut self, tint: Option<[u8; 3]>) -> Option<bool> {
        self.glass.as_ref()?;
        if let Some((generation, known, light)) = self.light
            && (generation, known) == (self.generation, tint)
        {
            return Some(light);
        }
        let light = self.steeped(tint)?.light();
        self.light = Some((self.generation, tint, light));
        Some(light)
    }

    /// The capsules of glass at `pills` over the bare wallpaper, `height`
    /// pixels tall; over a maximized window's colour, a whole bar of glass
    /// with the capsules standing out of it.
    pub(super) fn draw(
        &mut self,
        gfx: &Gfx,
        height: f32,
        scale: f32,
        tint: Option<[u8; 3]>,
        pills: &[Tile],
    ) -> Result<Option<CompositionSurfaceBrush>> {
        let wanted = Drawn {
            generation: self.generation,
            tint,
            pills: pills.to_vec(),
        };
        if let Some((_, brush)) = self.drawn.iter().find(|(drawn, _)| *drawn == wanted) {
            return Ok(Some(brush.clone()));
        }
        let Some(glass) = self.steeped(tint) else {
            return Ok(None);
        };
        let (width, _) = glass.size();
        let mut image = if tint.is_none() {
            glass.render(pills, scale)
        } else {
            self.strip(&glass, height, scale, pills)
        };
        image.bgra.truncate(width * height as usize * 4);
        image.height = height as u32;
        let surface = gfx.image_surface(&image)?;
        let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        if self.drawn.len() == KEPT {
            self.drawn.remove(0);
        }
        self.drawn.push((wanted, brush.clone()));
        Ok(Some(brush))
    }

    fn strip(&self, glass: &Backdrop, height: f32, scale: f32, pills: &[Tile]) -> IconImage {
        let (width, _) = glass.size();
        // Only the lower edge is in sight: it bends and catches the light.
        let hidden = 60.0 * scale;
        let bar = Tile {
            left: -hidden,
            top: -hidden,
            width: width as f32 + hidden * 2.0,
            height: height + hidden,
            radius: 0.0,
        };
        let mut image = glass.render(&[bar], scale);
        glass.raise(pills, scale, &mut image);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_is_the_top_of_a_covering_picture() {
        // Twice as wide as the screen: the sides are cut, the top is kept.
        let mut bgra = Vec::new();
        for y in 0..10u8 {
            for x in 0..40u8 {
                bgra.extend([x * 6, y * 20, 0, 255]);
            }
        }
        let image = IconImage {
            width: 40,
            height: 10,
            bgra,
        };
        let strip = top_of(&image, 20, 10, 2);
        assert_eq!(strip.len(), 20 * 2 * 4);
        assert_eq!(strip[..2], [60, 0]);
        assert_eq!(strip[20 * 4 + 1], 20);
        // Taller than the screen: the picture is centred.
        let tall = top_of(&image, 40, 6, 1);
        assert_eq!(tall[1], 40);
    }
}
