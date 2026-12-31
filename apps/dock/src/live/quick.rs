//! The island's row of things Windows has no single button for, and the
//! minute of slow breathing one of them opens.

use anyhow::Result;
use veluna_shell::{arrange, system};
use windows::{
    Foundation::TimeSpan,
    UI::Color,
    UI::Composition::{AnimationIterationBehavior, ContainerVisual, Visual},
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use super::{BREATHED, Hit, LiveIsland, Scene};
use crate::{
    gfx::{Gfx, Ink},
    menubar::paint::rgba,
    overlay::{Pen, white},
    strings::{self, IslandWord},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Quick {
    /// The window in front stays above the others.
    Above,
    /// The two windows in front share the screen.
    Halves,
    /// The computer does not go to sleep.
    Awake,
    Breath,
}

const ROW: [Quick; 4] = [Quick::Above, Quick::Halves, Quick::Awake, Quick::Breath];

pub(super) const CUP: char = '\u{EC32}';
const PIN: char = '\u{E718}';
const PAGES: char = '\u{E89A}';

/// What is on, dark enough for the small white word on it.
const LIT: Color = rgba(12, 104, 214, 255);
/// Soft green: of all colours the easiest on a tired head.
const CALM: (u8, u8, u8) = (126, 214, 176);

/// The breathing scene, and how long a breath in and out takes. Six in a
/// minute is where the heart follows the breath.
pub(super) const BREATH: (f32, f32) = (224.0, 196.0);
const IN_AND_OUT: i64 = 10;
const BREATHS: i32 = 6;

impl LiveIsland {
    pub(super) fn draw_quick(&mut self, pen: &Pen, width: f32) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let (left, gap, top, height) = (px(24.0), px(8.0), px(142.0), px(50.0));
        let side = ((px(width - 24.0) - left - gap * 3.0) / 4.0).floor();
        let kept = arrange::front().is_some_and(arrange::is_kept_above);
        for (index, quick) in ROW.into_iter().enumerate() {
            let area = (left + index as f32 * (side + gap), top, side, height);
            let fill = match quick {
                Quick::Above if kept => LIT,
                Quick::Awake if arrange::awake() => LIT,
                _ => white(26),
            };
            pen.boxed(area, px(15.0), fill, None)?;
            let (middle, upper, lower) = (area.0 + side / 2.0, top + px(18.0), top + px(37.0));
            let (word, glyph) = match quick {
                Quick::Above => (IslandWord::Above, Some(PIN)),
                Quick::Halves => (IslandWord::Halves, Some(PAGES)),
                Quick::Awake => (IslandWord::Awake, Some(CUP)),
                Quick::Breath => (IslandWord::Breath, None),
            };
            match glyph {
                Some(glyph) => {
                    let icon = pen
                        .gfx
                        .glyph_brush(&[(glyph, 1.0)], pen.scale, Ink::Light)?;
                    pen.put(&icon, (middle - icon.width / 2.0).round(), upper)?;
                }
                None => {
                    // A circle within a circle, as the scene it opens.
                    let ring = px(16.0);
                    let at = ((middle - ring / 2.0).round(), (upper - ring / 2.0).round());
                    pen.ring((at.0, at.1, ring, ring), ring / 2.0, px(1.5).max(1.0))?;
                    let dot = px(6.0);
                    let inset = ((ring - dot) / 2.0).round();
                    pen.boxed(
                        (at.0 + inset, at.1 + inset, dot, dot),
                        dot / 2.0,
                        white(255),
                        None,
                    )?;
                }
            }
            let room = side / pen.scale - 6.0;
            let label = pen.text(strings::island(word), 10.5, false, room)?;
            pen.put(&label, (middle - label.width / 2.0).round(), lower)?;
            self.hits.push((Hit::Quick(quick), area));
        }
        Ok(())
    }

    pub(super) fn quick(&mut self, gfx: &Gfx, quick: Quick) -> Result<()> {
        match quick {
            Quick::Above => {
                if let Some(window) = arrange::front() {
                    arrange::keep_above(window, !arrange::is_kept_above(window));
                }
                self.draw(gfx, false)
            }
            Quick::Halves => {
                arrange::side_by_side();
                self.rest(gfx)
            }
            Quick::Awake => {
                self.keep_awake(!arrange::awake());
                self.draw(gfx, false)
            }
            Quick::Breath => {
                self.timer(BREATHED, (IN_AND_OUT * i64::from(BREATHS) * 1000) as u32);
                self.show(gfx, Scene::Breath)
            }
        }
    }

    pub(super) fn keep_awake(&mut self, awake: bool) {
        let _ = arrange::stay_awake(awake);
    }
}

impl Drop for LiveIsland {
    fn drop(&mut self) {
        // Whoever asked for it can no longer see it or take it back.
        if arrange::awake() {
            arrange::stay_awake(false);
        }
    }
}

/// Circles that open and close with the breath. The compositor plays the
/// whole minute; the program only hears its end.
pub(super) fn draw_breath(pen: &Pen, (width, height): (f32, f32)) -> Result<()> {
    let px = |value: f32| pen.px(value);
    let c = &pen.gfx.compositor;
    let moves = system::animations_enabled();
    let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.37, 0.0), Vector2::new(0.63, 1.0))?;
    let whole = TimeSpan {
        Duration: IN_AND_OUT * 10_000_000,
    };
    let side = px(112.0);
    let bloom: ContainerVisual = c.CreateContainerVisual()?;
    bloom.SetSize(Vector2::new(side, side))?;
    bloom.SetOffset(Vector3::new(((px(width) - side) / 2.0).round(), px(20.0), 0.0))?;
    bloom.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
    let petals = Pen {
        gfx: pen.gfx,
        layers: bloom.Children()?,
        scale: pen.scale,
    };
    let (r, g, b) = CALM;
    for (part, alpha) in [(1.0, 46), (0.76, 74), (0.5, 220)] {
        let own = (side * part).round();
        let inset = ((side - own) / 2.0).round();
        petals.boxed((inset, inset, own, own), own / 2.0, rgba(r, g, b, alpha), None)?;
    }
    pen.layers.InsertAtTop(&bloom)?;
    if moves {
        let open = c.CreateVector3KeyFrameAnimation()?;
        for (at, size) in [(0.0, 0.46), (0.5, 1.0), (1.0, 0.46)] {
            open.InsertKeyFrameWithEasingFunction(at, Vector3::new(size, size, 1.0), &ease)?;
        }
        open.SetDuration(whole)?;
        open.SetIterationBehavior(AnimationIterationBehavior::Count)?;
        open.SetIterationCount(BREATHS)?;
        bloom.cast::<Visual>()?.StartAnimation(h!("Scale"), &open)?;
    }
    // One word for each half of the breath, in the same place.
    for (word, shown) in [
        (IslandWord::BreatheIn, [(0.0, 0.0), (0.06, 1.0), (0.44, 1.0), (0.5, 0.0), (1.0, 0.0)]),
        (IslandWord::BreatheOut, [(0.0, 0.0), (0.5, 0.0), (0.56, 1.0), (0.94, 1.0), (1.0, 0.0)]),
    ] {
        // Without motion there is nothing to follow but the first word.
        if !moves && word == IslandWord::BreatheOut {
            continue;
        }
        let label = pen.text(strings::island(word), 15.0, true, width - 32.0)?;
        let put = pen.put(
            &label,
            ((px(width) - label.width) / 2.0).round(),
            px(height - 30.0),
        )?;
        if moves {
            let fade = c.CreateScalarKeyFrameAnimation()?;
            for (at, opacity) in shown {
                fade.InsertKeyFrame(at, opacity)?;
            }
            fade.SetDuration(whole)?;
            fade.SetIterationBehavior(AnimationIterationBehavior::Count)?;
            fade.SetIterationCount(BREATHS)?;
            put.StartAnimation(h!("Opacity"), &fade)?;
        }
    }
    Ok(())
}
