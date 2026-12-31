//! The island listens and answers: no window opens, the island itself comes
//! down, shows what it hears as it is said, moves with the voice, and says
//! what it did.

use std::time::{Duration, Instant};

use anyhow::Result;
use veluna_shell::system;
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{ContainerVisual, SpriteVisual},
    },
    core::h,
};
use windows_numerics::{Vector2, Vector3};

use super::{Hit, LiveIsland, Outcome, Scene, card, orb};
use crate::{
    gfx::{Gfx, Ink},
    menubar::paint::rgba,
    overlay::{Pen, white},
};

const WIDTH: f32 = 420.0;
const TEXT: f32 = 76.0;
const SIDE: f32 = 18.0;
const EDGE: f32 = 17.0;
const TITLE: f32 = 22.0;
const LINE: f32 = 18.0;
const HEARD: f32 = 20.0;
const BUTTON: f32 = 38.0;
/// Room for the voice's own shape beside the words.
const WAVE: f32 = 58.0;
const ROWS: usize = 3;
/// How far each bar goes with the voice; they are never quite together.
const BARS: [f32; 7] = [0.42, 0.72, 0.56, 1.0, 0.64, 0.86, 0.46];
const TALL: f32 = 30.0;
const SKY: Color = rgba(142, 178, 255, 255);
/// Bold letters are this much wider than what is measured.
const BOLD: f32 = 1.08;
const NOT_YET: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The island was pressed: listen.
    Start,
    /// Pressed again: no more.
    Stop,
    /// Bring the language here.
    Fetch,
    /// Write instead.
    Type,
    /// Learn how it is called.
    Teach,
    /// Turn it on: fetch what it needs, and learn its owner.
    Enable,
    Yes,
    No,
    /// What it said has been there long enough.
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Listening,
    Thinking,
    Telling,
    /// Something comes from the network.
    Fetching,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub stage: Stage,
    /// What it heard, small, over what it says.
    pub heard: String,
    pub title: String,
    pub line: String,
    /// The first one stands out.
    pub buttons: Vec<(Act, String)>,
    /// Of what is fetched, 0 to 1.
    pub share: f32,
    titles: Vec<String>,
    lines: Vec<String>,
}

impl Voice {
    pub fn new(stage: Stage, title: impl Into<String>) -> Self {
        Self {
            stage,
            heard: String::new(),
            title: title.into(),
            line: String::new(),
            buttons: Vec::new(),
            share: 0.0,
            titles: Vec::new(),
            lines: Vec::new(),
        }
    }

    pub fn heard(mut self, words: &str) -> Self {
        words.clone_into(&mut self.heard);
        self
    }

    pub fn line(mut self, line: impl Into<String>) -> Self {
        self.line = line.into();
        self
    }

    pub fn share(mut self, share: f32) -> Self {
        self.share = share;
        self
    }

    pub fn button(mut self, act: Act, word: &str) -> Self {
        self.buttons.push((act, word.to_owned()));
        self
    }

    fn room(&self) -> f32 {
        let wave = if self.stage == Stage::Listening { WAVE } else { 0.0 };
        WIDTH - TEXT - SIDE - wave
    }

    fn block(&self) -> f32 {
        let heard = if self.heard.is_empty() { 0.0 } else { HEARD };
        heard + self.titles.len() as f32 * TITLE + self.lines.len() as f32 * LINE
    }

    fn words_height(&self) -> f32 {
        EDGE * 2.0 + self.block().max(40.0)
    }

    pub(super) fn size(&self) -> (f32, f32) {
        let buttons = if self.buttons.is_empty() { 0.0 } else { BUTTON + 14.0 };
        (WIDTH, self.words_height() + buttons)
    }

    pub(super) fn glow(&self) -> [f32; 4] {
        match self.stage {
            Stage::Listening => [0.52, 0.55, 1.0, 0.95],
            Stage::Thinking => [0.72, 0.50, 1.0, 0.8],
            Stage::Telling => [0.42, 0.72, 1.0, 0.7],
            Stage::Fetching => [0.45, 0.6, 1.0, 0.5],
        }
    }
}

/// `text` between words in lines no wider than `room`.
pub(super) fn wrapped(gfx: &Gfx, text: &str, size: f32, room: f32) -> Result<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(last) = lines.last_mut() {
            let next = format!("{last} {word}");
            if gfx.text_width(&next, 1.0, size)? <= room {
                *last = next;
                continue;
            }
        }
        lines.push(word.to_owned());
    }
    Ok(lines)
}

/// What moves with the voice.
#[derive(Default)]
pub(super) struct Moving {
    pub(super) bars: Vec<ContainerVisual>,
    pub(super) ball: Option<SpriteVisual>,
    pub(super) level: f32,
}

impl LiveIsland {
    pub fn is_voice(&self) -> bool {
        matches!(self.scene, Scene::Voice(_))
    }

    /// Shows it. With `seconds` it goes again after them.
    pub fn voice_say(&mut self, gfx: &Gfx, mut voice: Voice, seconds: Option<f32>) -> Result<()> {
        let room = voice.room();
        voice.titles = wrapped(gfx, &voice.title, 16.5 * BOLD, room)?;
        if voice.titles.len() > ROWS {
            if voice.stage == Stage::Listening {
                // What is being said now matters, not how it began.
                voice.titles.drain(..voice.titles.len() - ROWS);
            } else {
                voice.titles.truncate(ROWS + 2);
            }
        }
        voice.lines = wrapped(gfx, &voice.line, 13.5, room)?;
        voice.lines.truncate(ROWS + 1);
        self.stop(super::BACK);
        self.stop(super::LEAVE);
        self.stop(super::OPEN);
        self.stop(super::BREATHED);
        self.stop(super::ANSWER);
        match seconds {
            Some(seconds) => self.timer(super::SPOKEN, (seconds * 1000.0) as u32),
            None => self.stop(super::SPOKEN),
        }
        if let Scene::Voice(now) = &self.scene
            && now.stage == voice.stage
        {
            // More words: the same scene goes on, and grows if it has to.
            let (before, after) = (now.size(), voice.size());
            self.scene = Scene::Voice(Box::new(voice));
            if before != after {
                self.spring(after)?;
                self.light(after);
                if after.1 > before.1 {
                    self.stop(super::SHRINK);
                    self.fit();
                } else {
                    self.timer(super::SHRINK, 620);
                }
            }
            return self.draw(gfx, false);
        }
        if !self.is_voice() {
            self.told = Some(Instant::now());
            crate::glass_board::burst();
        }
        self.show(gfx, Scene::Voice(Box::new(voice)))
    }

    /// How loud the voice is now.
    pub fn voice_level(&mut self, level: f32) -> Result<()> {
        // Falls slower than it rises, as an eye expects.
        let level = if level > self.moving.level { level } else { self.moving.level * 0.62 + level * 0.38 };
        self.moving.level = level;
        if !system::animations_enabled() {
            return Ok(());
        }
        let Some(ball) = &self.moving.ball else {
            return Ok(());
        };
        let c = ball.Compositor()?;
        let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.3, 0.0), Vector2::new(0.5, 1.0))?;
        let time = TimeSpan { Duration: 110 * 10_000 };
        for (bar, share) in self.moving.bars.iter().zip(BARS) {
            let to = c.CreateScalarKeyFrameAnimation()?;
            to.InsertKeyFrameWithEasingFunction(1.0, (0.13 + level * share).min(1.0), &ease)?;
            to.SetDuration(time)?;
            bar.StartAnimation(h!("Scale.Y"), &to)?;
        }
        let size = 1.0 + level * 0.24;
        let to = c.CreateVector3KeyFrameAnimation()?;
        to.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(size, size, 1.0), &ease)?;
        to.SetDuration(time)?;
        ball.StartAnimation(h!("Scale"), &to)?;
        Ok(())
    }

    /// Back to the small capsule, if it was talking.
    pub fn voice_over(&mut self, gfx: &Gfx) -> Result<()> {
        self.stop(super::SPOKEN);
        if self.is_voice() { self.rest(gfx) } else { Ok(()) }
    }

    /// The focus timer of the card, set by voice.
    pub fn count(&mut self, seconds: u32) -> bool {
        if self.ends.is_some() {
            return false;
        }
        let lasts = Duration::from_secs(seconds.into());
        self.lasts = Some(lasts);
        self.ends = Some(Instant::now() + lasts);
        self.timer(super::SECOND, 1000);
        true
    }

    pub(super) fn voice_click(&mut self, x: f32, y: f32) -> Outcome {
        if self.told.is_some_and(|told| told.elapsed() < NOT_YET) {
            return Outcome::Stay;
        }
        let Scene::Voice(voice) = &self.scene else {
            return Outcome::Stay;
        };
        match self.hit(x, y) {
            Some(Hit::Voice(act)) => Outcome::Voice(act),
            // Beside its buttons a question is not answered by chance.
            _ if !voice.buttons.is_empty() || voice.stage == Stage::Fetching => Outcome::Stay,
            _ => Outcome::Voice(Act::Stop),
        }
    }

    pub(super) fn draw_voice(&mut self, pen: &Pen, voice: &Voice, arrives: bool) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let tall = voice.words_height();
        let at = (px(42.0), px(tall.min(EDGE * 2.0 + TITLE * 2.0) / 2.0));
        let ball = if voice.stage == Stage::Fetching {
            card::ring(pen, at, 20.0, 3.4, voice.share.clamp(0.01, 1.0), SKY, None)?;
            let number = pen.text(&format!("{}", (voice.share * 100.0).floor() as u32), 13.5, true, 40.0)?;
            pen.put(&number, at.0 - number.width / 2.0, at.1)?;
            None
        } else {
            let ball = orb::put(pen, 34.0, at)?;
            if voice.stage != Stage::Listening && system::animations_enabled() {
                orb::breathe(pen, &ball)?;
            }
            Some(ball).filter(|_| voice.stage == Stage::Listening)
        };
        let room = voice.room();
        let mut top = (tall - voice.block()) / 2.0;
        if !voice.heard.is_empty() {
            let label = pen.text(&voice.heard, 13.0, false, room)?;
            pen.put(&label, px(TEXT), px(top + HEARD / 2.0 - 1.0))?.SetOpacity(0.56)?;
            top += HEARD;
        }
        for line in &voice.titles {
            let label = pen.text(line, 16.5, true, room)?;
            pen.put(&label, px(TEXT), px(top + TITLE / 2.0))?;
            top += TITLE;
        }
        for line in &voice.lines {
            let label = pen.text(line, 13.5, false, room)?;
            pen.put(&label, px(TEXT), px(top + LINE / 2.0 + 1.0))?.SetOpacity(0.76)?;
            top += LINE;
        }
        let bars = if voice.stage == Stage::Listening { self.draw_bars(pen, at.1)? } else { Vec::new() };
        self.moving = Moving { bars, ball, level: self.moving.level };
        let gap = px(8.0);
        let count = voice.buttons.len().max(1) as f32;
        let side = ((px(WIDTH - SIDE * 2.0) - gap * (count - 1.0)) / count).floor();
        for (index, (act, word)) in voice.buttons.iter().enumerate() {
            let area = (px(SIDE) + index as f32 * (side + gap), px(tall - 2.0), side, px(BUTTON));
            let own = self.button(pen, Hit::Voice(*act), area)?;
            let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
            let first = index == 0;
            let fill = if first { white(238) } else { white(34) };
            inside.boxed((0.0, 0.0, area.2, area.3), area.3 / 2.0, fill, None)?;
            let ink = if first { Ink::Dark } else { Ink::Light };
            let label = pen.gfx.text_brush_fitted(word, pen.scale, 13.5, true, ink, side - pen.px(14.0))?;
            inside.put(&label, (area.2 - label.width) / 2.0, area.3 / 2.0)?;
        }
        if arrives {
            self.moving.level = 0.0;
        }
        Ok(())
    }

    fn draw_bars(&self, pen: &Pen, middle: f32) -> Result<Vec<ContainerVisual>> {
        let c = &pen.gfx.compositor;
        let (width, height) = (pen.px(3.2).max(2.0), pen.px(TALL));
        let step = pen.px(6.4);
        let left = pen.px(WIDTH - SIDE - 4.0) - step * BARS.len() as f32;
        let mut bars = Vec::with_capacity(BARS.len());
        for (index, share) in BARS.into_iter().enumerate() {
            let bar = c.CreateContainerVisual()?;
            bar.SetSize(Vector2::new(width, height))?;
            bar.SetCenterPoint(Vector3::new(width / 2.0, height / 2.0, 0.0))?;
            bar.SetOffset(Vector3::new((left + step * index as f32).round(), (middle - height / 2.0).round(), 0.0))?;
            bar.SetScale(Vector3::new(1.0, (0.13 + self.moving.level * share).min(1.0), 1.0))?;
            pen.layers.InsertAtTop(&bar)?;
            let inside = Pen { gfx: pen.gfx, layers: bar.Children()?, scale: pen.scale };
            // From the ball's blue to its rose.
            let turn = index as f32 / (BARS.len() - 1) as f32;
            let mix = |from: f32, to: f32| (from + (to - from) * turn) as u8;
            let color = rgba(mix(127.0, 236.0), mix(180.0, 158.0), mix(255.0, 214.0), 255);
            inside.boxed((0.0, 0.0, width, height), width / 2.0, color, None)?;
            bars.push(bar);
        }
        Ok(bars)
    }
}
