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
    gfx::Gfx,
    menubar::paint::rgba,
    overlay::Pen,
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
    /// The music stops and the screen locks.
    Leave,
}

pub(super) const CUP: char = '\u{EC32}';
const PIN: char = '\u{E718}';
const PAGES: char = '\u{E89A}';
const LOCK: char = '\u{E72E}';

/// Soft green: of all colours the easiest on a tired head.
const CALM: (u8, u8, u8) = (126, 214, 176);

/// The breathing scene, and how long a breath in and out takes. Six in a
/// minute is where the heart follows the breath.
pub(super) const BREATH: (f32, f32) = (224.0, 196.0);
const IN_AND_OUT: i64 = 10;
const BREATHS: i32 = 6;

impl Quick {
    pub(super) const ROW: [Self; 5] = [Self::Above, Self::Halves, Self::Awake, Self::Breath, Self::Leave];

    /// Its name and its sign; without one it is drawn.
    pub(super) fn sign(self) -> (IslandWord, Option<char>) {
        match self {
            Self::Above => (IslandWord::Above, Some(PIN)),
            Self::Halves => (IslandWord::Halves, Some(PAGES)),
            Self::Awake => (IslandWord::Awake, Some(CUP)),
            Self::Breath => (IslandWord::Breath, None),
            Self::Leave => (IslandWord::Leave, Some(LOCK)),
        }
    }

    /// Its colours while it is on, from above to below.
    pub(super) fn lit(self) -> (Color, Color) {
        match self {
            Self::Awake => (rgba(255, 198, 112, 255), rgba(255, 141, 64, 255)),
            _ => (rgba(140, 188, 255, 255), rgba(92, 132, 255, 255)),
        }
    }
}

impl LiveIsland {
    pub(super) fn quick(&mut self, gfx: &Gfx, quick: Quick) -> Result<()> {
        match quick {
            Quick::Above => {
                if let Some(window) = arrange::front() {
                    arrange::keep_above(window, !arrange::is_kept_above(window));
                }
                self.draw(gfx, false)?;
                self.bounce(Hit::Quick(quick))
            }
            Quick::Halves => {
                arrange::side_by_side();
                self.rest(gfx)
            }
            Quick::Awake => {
                self.keep_awake(!arrange::awake());
                self.draw(gfx, false)?;
                self.bounce(Hit::Quick(quick))
            }
            Quick::Leave => {
                crate::care::leave();
                self.rest(gfx)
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
        if self.muted {
            let _ = veluna_shell::status::set_microphone(true);
        }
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
