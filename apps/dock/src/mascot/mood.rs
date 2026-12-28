//! What the companion shows while something goes on: a sign over its head
//! (beside it in the menu bar) and a movement of its own for each mood, so
//! they read apart without words.
//!
//! Everything loops on the compositor: a mood runs no timer. Only thinking,
//! which walks to and fro, is woken at each turn.

use anyhow::Result;
use veluna_shell::icons::IconImage;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{AnimationIterationBehavior, ContainerVisual, SpriteVisual},
    core::h,
};
use windows_numerics::{Vector2, Vector3};

use super::{
    Character, Face, Gfx,
    art::{cells, outlined, paint, shrink},
    sprite,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "the chat brings the others"))]
pub enum Mood {
    Listening,
    Thinking,
    Working(Job),
    /// Someone waits for the user's answer.
    Question,
    /// Someone waits for the user's yes or no.
    Permission,
    Done,
    Failed,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "the chat brings them"))]
pub enum Job {
    Search,
    Write,
    Load,
}

const IN_MS: i64 = 280;
const OUT_MS: i64 = 130;
/// Rows between its head and the sign.
const GAP: f32 = 1.0;

const QUESTION: &[&str] = &[
    ".zzzzzzz.",
    "zzzbbbzzz",
    "zzbbzbbzz",
    "zzzzzbbzz",
    "zzzzbbzzz",
    "zzzzzzzzz",
    "zzzzbbzzz",
    ".zzzzzzz.",
    "..zz.....",
];
const LOCK: &[&str] = &[
    "..zzzz..", ".zz..zz.", ".zz..zz.", "bbbbbbbb", "bbbzzbbb", "bbbzzbbb", "bbbbbbbb", "bbbbbbbb",
];
const CHECK: &[&str] = &[
    ".......bb",
    "......bbb",
    "bb...bbb.",
    "bbb.bbb..",
    ".bbbbb...",
    "..bbb....",
    "...b.....",
];
const LENS: &[&str] = &[
    ".zzzz...", "zzBBzz..", "zBBBBz..", "zBBBBz..", "zzBBzz..", ".zzzzbb.", ".....bbb", "......bb",
];
const KEYBOARD: &[&str] = &[
    "zzzzzzzzzzz",
    "zbzbzbzbzbz",
    "zzzzzzzzzzz",
    "zzbzbzbzbzz",
    "zzzzzzzzzzz",
    "zzzbbbbbzzz",
    "zzzzzzzzzzz",
];
const BOX: &[&str] = &[
    "....b....",
    "....b....",
    "..bbbbb..",
    "...bbb...",
    "zz..b..zz",
    "zz.....zz",
    "zzzzzzzzz",
    "zzzzzzzzz",
];
const CLOUD: &[&str] = &[
    "....zzz.bb.",
    "..zzzzzbbz.",
    ".zzzzzbbzz.",
    "zzzzzbbzzzz",
    "zzzzbbzzzzz",
    ".zzbbzzzzz.",
    "..bb.......",
];
/// Outlined already.
const TEAR: &[&str] = &[
    "...kk...", "..kbbk..", "..kbbk..", ".kbbbbk.", "kbBbbbbk", "kbBbbbbk", "kbbBbbbk", ".kbbbbk.",
    "..kkkk..",
];
const DOT: &[&str] = &["zz", "zz"];
/// The bars of a voice, tallest in the middle.
const VOICE: [usize; 5] = [3, 5, 8, 5, 3];

impl Mood {
    pub(super) fn face(self) -> Face {
        match self {
            Self::Done => Face::Happy,
            Self::Failed => Face::Sad,
            Self::Offline => Face::Sleep,
            _ => Face::Neutral,
        }
    }

    pub(super) fn hops(self) -> u8 {
        match self {
            Self::Done => 2,
            Self::Question | Self::Permission => 1,
            _ => 0,
        }
    }

    fn sign(self) -> Option<&'static [&'static str]> {
        Some(match self {
            Self::Question => QUESTION,
            Self::Permission => LOCK,
            Self::Done => CHECK,
            Self::Working(Job::Search) => LENS,
            Self::Working(Job::Write) => KEYBOARD,
            Self::Working(Job::Load) => BOX,
            Self::Offline => CLOUD,
            // A tear, or parts that move on their own.
            Self::Failed | Self::Listening | Self::Thinking => return None,
        })
    }

    /// The sign's pieces: each a grid and where it goes, in cells.
    fn pieces(self) -> Vec<(Vec<Vec<u8>>, f32, f32)> {
        let grid = |rows: &[&str]| {
            outlined(
                &rows
                    .iter()
                    .map(|row| row.as_bytes().to_vec())
                    .collect::<Vec<_>>(),
            )
        };
        match self {
            Self::Listening => VOICE
                .iter()
                .enumerate()
                .map(|(place, &tall)| {
                    let bar = outlined(&vec![b"b".to_vec(); tall]);
                    (bar, place as f32 * 2.0, (8 - tall) as f32 / 2.0)
                })
                .collect(),
            Self::Thinking => (0..3)
                .map(|place| (grid(DOT), place as f32 * 4.0, 0.0))
                .collect(),
            Self::Failed => {
                vec![(
                    TEAR.iter().map(|row| row.as_bytes().to_vec()).collect(),
                    0.0,
                    0.0,
                )]
            }
            _ => self
                .sign()
                .map(|rows| (grid(rows), 0.0, 0.0))
                .into_iter()
                .collect(),
        }
    }
}

/// Its arm, raised beside its head, in its own colour.
fn arm(character: Character) -> Vec<Vec<u8>> {
    let skin = match character {
        Character::Crab => b'o',
        Character::Cat => b'O',
        Character::Fox => b'F',
        Character::Capybara => b'A',
        Character::Mochi => b'W',
        Character::Girl => b'K',
        Character::Santa => b'N',
    };
    let mut rows = vec![b".kkkk.".to_vec()];
    rows.extend(std::iter::repeat_n(
        vec![b'k', skin, skin, skin, skin, b'k'],
        3,
    ));
    // The hand is wider than the arm; its foot is lost in the body.
    rows.extend(std::iter::repeat_n(
        vec![b'.', b'k', skin, skin, b'k', b'.'],
        5,
    ));
    rows.extend(std::iter::repeat_n(
        vec![b'k', skin, skin, skin, b'k', b'.'],
        1,
    ));
    rows.push(b"kkkkk.".to_vec());
    rows
}

/// Where the raised arm's top left corner goes, in cells of the body.
fn arm_at(character: Character) -> (f32, f32) {
    let (columns, rows) = cells(character);
    match character {
        // Over the arm it holds out at rest.
        Character::Crab => (columns as f32 - 5.0, -2.0),
        _ => (columns as f32 - 4.0, (rows as f32 * 0.6 - 9.0).round()),
    }
}

/// `grid` at `cell` pixels a cell, which in the menu bar is not whole.
fn image(grid: &[Vec<u8>], cell: f32) -> IconImage {
    if cell.fract() == 0.0 {
        return paint(grid, cell as u32);
    }
    let whole = paint(grid, 8);
    let fit = |pixels: u32| ((pixels as f32 / 8.0 * cell).round() as u32).max(1);
    shrink(&whole, fit(whole.width), fit(whole.height))
}

pub(super) struct Spot {
    pub cell: f32,
    /// Its body's size.
    pub body: (f32, f32),
    /// In the menu bar the sign stands beside it: `Some(true)` on its left.
    pub beside: Option<bool>,
}

pub(super) struct Sign {
    pub root: ContainerVisual,
    pub mood: Mood,
    sign: ContainerVisual,
}

fn time(ms: i64) -> TimeSpan {
    TimeSpan {
        Duration: ms * 10_000,
    }
}

impl Sign {
    /// Not yet in the tree: the companion puts `root` over its poses.
    pub fn new(
        gfx: &Gfx,
        character: Character,
        mood: Mood,
        spot: &Spot,
        moves: bool,
    ) -> Result<Self> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(spot.body.0, spot.body.1))?;
        if mood.face() == Face::Sad {
            let sad = super::pose_image_sized(
                character,
                Face::Sad,
                false,
                (spot.body.0 as u32, spot.body.1 as u32),
            );
            root.Children()?.InsertAtTop(&sprite(gfx, &sad)?)?;
        }
        if mood == Mood::Question {
            let view = sprite(gfx, &image(&arm(character), spot.cell))?;
            let (x, y) = arm_at(character);
            view.SetOffset(Vector3::new(
                (x * spot.cell).round(),
                (y * spot.cell).round(),
                0.0,
            ))?;
            let size = view.Size()?;
            view.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y, 0.0))?;
            if moves {
                wave(gfx, &view)?;
            }
            root.Children()?.InsertAtTop(&view)?;
        }

        let sign = c.CreateContainerVisual()?;
        let (mut width, mut height) = (0.0f32, 0.0f32);
        for (place, (grid, x, y)) in mood.pieces().iter().enumerate() {
            let piece = sprite(gfx, &image(grid, spot.cell))?;
            let size = piece.Size()?;
            let (x, y) = ((x * spot.cell).round(), (y * spot.cell).round());
            piece.SetOffset(Vector3::new(x, y, 0.0))?;
            piece.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
            width = width.max(x + size.X);
            height = height.max(y + size.Y);
            if moves {
                match mood {
                    Mood::Listening => sway(gfx, &piece, place)?,
                    Mood::Thinking => blink(gfx, &piece, place)?,
                    _ => {}
                }
            }
            sign.Children()?.InsertAtTop(&piece)?;
        }
        sign.SetSize(Vector2::new(width, height))?;
        let gap = GAP * spot.cell;
        let (x, y) = match spot.beside {
            None => ((spot.body.0 - width) / 2.0, -height - gap),
            Some(left) => (
                if left {
                    -width - gap
                } else {
                    spot.body.0 + gap
                },
                (spot.body.1 - height) / 2.0,
            ),
        };
        let at = Vector3::new(x.round(), y.round(), 0.0);
        sign.SetOffset(at)?;
        // It grows out of the companion.
        sign.SetCenterPoint(match spot.beside {
            None => Vector3::new(width / 2.0, height, 0.0),
            Some(left) => Vector3::new(if left { width } else { 0.0 }, height / 2.0, 0.0),
        })?;
        root.Children()?.InsertAtTop(&sign)?;
        if moves {
            appear(gfx, &sign)?;
            if let Mood::Working(_) | Mood::Offline | Mood::Permission = mood {
                bob(gfx, &sign, at, spot.cell, mood)?;
            }
        }
        Ok(Self { root, mood, sign })
    }

    /// Folds back into the companion; its owner takes it out of the tree at
    /// the next change.
    pub fn leave(&self, gfx: &Gfx) -> Result<()> {
        let c = &gfx.compositor;
        let fold = c.CreateVector3KeyFrameAnimation()?;
        fold.SetDuration(time(OUT_MS))?;
        fold.InsertKeyFrame(1.0, Vector3::new(0.0, 0.0, 1.0))?;
        self.sign.StartAnimation(h!("Scale"), &fold)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(time(OUT_MS))?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        self.root.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }
}

fn appear(gfx: &Gfx, sign: &ContainerVisual) -> Result<()> {
    let c = &gfx.compositor;
    let out = c.CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.9), Vector2::new(0.3, 1.0))?;
    let grow = c.CreateVector3KeyFrameAnimation()?;
    grow.SetDuration(time(IN_MS))?;
    grow.InsertKeyFrame(0.0, Vector3::new(0.0, 0.0, 1.0))?;
    grow.InsertKeyFrameWithEasingFunction(0.65, Vector3::new(1.12, 1.12, 1.0), &out)?;
    grow.InsertKeyFrame(1.0, Vector3::new(1.0, 1.0, 1.0))?;
    sign.StartAnimation(h!("Scale"), &grow)?;
    Ok(())
}

/// A raised hand waves twice, then waits a moment.
fn wave(gfx: &Gfx, arm: &SpriteVisual) -> Result<()> {
    let turn = gfx.compositor.CreateScalarKeyFrameAnimation()?;
    turn.SetDuration(time(1900))?;
    for (at, angle) in [
        (0.0, 0.0),
        (0.12, 16.0),
        (0.24, -8.0),
        (0.36, 16.0),
        (0.48, 0.0),
        (1.0, 0.0),
    ] {
        turn.InsertKeyFrame(at, angle)?;
    }
    turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    arm.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
    Ok(())
}

/// A bar of the voice, out of step with its neighbours.
fn sway(gfx: &Gfx, bar: &SpriteVisual, place: usize) -> Result<()> {
    let tall = gfx.compositor.CreateVector3KeyFrameAnimation()?;
    tall.SetDuration(time(620 + 70 * (place as i64 % 3)))?;
    let low = 0.45 + 0.15 * (place % 2) as f32;
    for (at, y) in [(0.0, 1.0), (0.5, low), (1.0, 1.0)] {
        tall.InsertKeyFrame(at, Vector3::new(1.0, y, 1.0))?;
    }
    tall.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    bar.StartAnimation(h!("Scale"), &tall)?;
    Ok(())
}

/// Three dots light up one after another.
fn blink(gfx: &Gfx, dot: &SpriteVisual, place: usize) -> Result<()> {
    let light = gfx.compositor.CreateScalarKeyFrameAnimation()?;
    light.SetDuration(time(1200))?;
    let start = place as f32 * 0.2;
    light.InsertKeyFrame(0.0, 0.3)?;
    if start > 0.0 {
        light.InsertKeyFrame(start, 0.3)?;
    }
    light.InsertKeyFrame(start + 0.18, 1.0)?;
    light.InsertKeyFrame(start + 0.4, 0.3)?;
    light.InsertKeyFrame(1.0, 0.3)?;
    light.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    dot.StartAnimation(h!("Opacity"), &light)?;
    Ok(())
}

/// The lens looks from side to side, the keyboard taps, the lock knocks, and
/// the rest breathes.
fn bob(gfx: &Gfx, sign: &ContainerVisual, at: Vector3, cell: f32, mood: Mood) -> Result<()> {
    let (ms, keys): (i64, &[(f32, f32, f32)]) = match mood {
        Mood::Working(Job::Search) => (1600, &[(0.25, -2.0, 0.0), (0.75, 2.0, 0.0)]),
        Mood::Working(Job::Write) => (500, &[(0.5, 0.0, 0.6)]),
        Mood::Working(Job::Load) => (900, &[(0.6, 0.0, 1.2)]),
        Mood::Permission => (
            2200,
            &[
                (0.70, 0.0, 0.0),
                (0.76, 0.8, 0.0),
                (0.82, -0.8, 0.0),
                (0.88, 0.8, 0.0),
                (0.94, 0.0, 0.0),
            ],
        ),
        _ => (3200, &[(0.5, 0.0, 0.8)]),
    };
    let animation = gfx.compositor.CreateVector3KeyFrameAnimation()?;
    animation.SetDuration(time(ms))?;
    animation.InsertKeyFrame(0.0, at)?;
    for &(when, x, y) in keys {
        animation.InsertKeyFrame(when, Vector3::new(at.X + x * cell, at.Y + y * cell, 0.0))?;
    }
    animation.InsertKeyFrame(1.0, at)?;
    animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    sign.StartAnimation(h!("Offset"), &animation)?;
    Ok(())
}

#[cfg(test)]
#[path = "mood/tests.rs"]
pub(super) mod tests;
