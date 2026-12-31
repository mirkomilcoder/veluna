//! The island speaks and waits for an answer: a kind word about a pause or
//! the hour, a warning that one begins, what was open before the PC was off,
//! and whether the user has left.

use std::time::{Duration, Instant};

use anyhow::Result;
use veluna_core::care::Reason;
use veluna_shell::system;
use windows::UI::Color;

use super::{Hit, LiveIsland, Outcome, Scene, card, orb};
use crate::{
    gfx::{Gfx, Ink},
    menubar::paint::rgba,
    overlay::{Pen, white},
};

pub(super) const WIDTH: f32 = 420.0;
/// The most it grows to: its rows, all of them.
pub(super) const TALLEST: f32 = 366.0;
const ROWS: usize = 6;
const ROW: f32 = 34.0;
const SIDE: f32 = 16.0;
const TEXT: f32 = 76.0;
const LINE: f32 = 18.0;
const BUTTON: f32 = 38.0;
const AMBER: Color = rgba(255, 179, 71, 255);
const MINT: Color = rgba(111, 227, 154, 255);
/// A click on its way to what was there before is no answer.
const NOT_YET: Duration = Duration::from_millis(450);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Advice(Reason),
    /// It begins when the seconds are over.
    Warning(Reason),
    /// What was open before.
    Reopen,
    /// Nobody seems to be here.
    Away,
    /// Asked for by the user: an alarm or a reminder.
    Reminder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    Later,
    /// Something that cannot wait.
    Urgent,
    No,
    /// Show the list to pick from.
    Choose,
    /// One of the list, on or off.
    Row(usize),
    /// The seconds are over.
    Silence,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Care {
    pub subject: Subject,
    pub title: String,
    pub line: String,
    /// The first one stands out.
    pub buttons: Vec<(Answer, String)>,
    /// Seconds until it goes, or, for what counts down aloud, acts.
    pub seconds: u32,
    pub rows: Vec<(String, bool)>,
    /// What the first button is called once the rows are shown.
    pub pick: String,
    /// Its rows are shown.
    pub(super) picks: bool,
    pub(super) lines: Vec<String>,
}

impl Care {
    pub fn new(subject: Subject, title: String, line: String, seconds: u32) -> Self {
        Self {
            subject,
            title,
            line,
            buttons: Vec::new(),
            seconds,
            rows: Vec::new(),
            pick: String::new(),
            picks: false,
            lines: Vec::new(),
        }
    }

    pub fn answer(mut self, answer: Answer, word: &str) -> Self {
        self.buttons.push((answer, word.to_owned()));
        self
    }

    pub(super) fn counts(&self) -> bool {
        matches!(self.subject, Subject::Warning(_) | Subject::Away)
    }

    fn shown_rows(&self) -> usize {
        if self.picks { self.rows.len().min(ROWS) } else { 0 }
    }

    /// Down to where its rows begin.
    fn head(&self) -> f32 {
        54.0 + LINE * self.lines.len().saturating_sub(1) as f32 + 24.0
    }

    pub(super) fn height(&self) -> f32 {
        let rows = self.shown_rows() as f32 * ROW;
        let gap = if self.picks { 8.0 } else { 0.0 };
        self.head() + rows + gap + BUTTON + SIDE - 2.0
    }

    pub(super) fn glow(&self) -> [f32; 4] {
        match self.subject {
            Subject::Advice(Reason::Long | Reason::Limit) => [0.34, 0.92, 0.68, 0.8],
            Subject::Advice(Reason::Night) => [0.42, 0.50, 1.0, 0.85],
            Subject::Warning(_) => [1.0, 0.62, 0.24, 0.9],
            Subject::Reopen => [0.62, 0.52, 1.0, 0.9],
            Subject::Away => [0.42, 0.62, 1.0, 0.8],
            Subject::Reminder => [1.0, 0.74, 0.36, 0.9],
        }
    }

    fn color(&self) -> Color {
        if matches!(self.subject, Subject::Warning(_)) { AMBER } else { MINT }
    }
}

/// `text` in at most two lines no wider than `room`, broken between words.
fn broken(gfx: &Gfx, text: &str, size: f32, room: f32) -> Result<Vec<String>> {
    if gfx.text_width(text, 1.0, size)? <= room {
        return Ok(vec![text.to_owned()]);
    }
    let words: Vec<&str> = text.split(' ').collect();
    let mut first = String::new();
    let mut at = 0;
    while at < words.len() {
        let next = if first.is_empty() { words[at].to_owned() } else { format!("{first} {}", words[at]) };
        if at > 0 && gfx.text_width(&next, 1.0, size)? > room {
            break;
        }
        first = next;
        at += 1;
    }
    let rest = words[at..].join(" ");
    Ok(if rest.is_empty() { vec![first] } else { vec![first, rest] })
}

impl LiveIsland {
    /// Says it, whatever fills the screen: it is asked for in Settings.
    pub fn say_care(&mut self, gfx: &Gfx, mut care: Care) -> Result<()> {
        care.lines = broken(gfx, &care.line, 13.5, WIDTH - TEXT - SIDE)?;
        self.waiting = None;
        self.told = Some(Instant::now());
        self.stop(super::BACK);
        self.stop(super::LEAVE);
        self.stop(super::BREATHED);
        self.answers_by = Some(Instant::now() + Duration::from_secs(care.seconds.into()));
        self.timer(super::ANSWER, if care.counts() { 1000 } else { care.seconds * 1000 });
        crate::glass_board::burst();
        self.show(gfx, Scene::Care(Box::new(care)))
    }

    /// The user is back, or it is over: nothing more to ask.
    pub fn hush(&mut self, gfx: &Gfx, about: impl Fn(Subject) -> bool) -> Result<()> {
        if let Scene::Care(care) = &self.scene
            && about(care.subject)
        {
            self.stop(super::ANSWER);
            self.rest(gfx)?;
        }
        Ok(())
    }

    pub fn is_asking(&self) -> bool {
        matches!(self.scene, Scene::Care(_))
    }

    /// Its time is up, or a second of it is.
    pub(super) fn care_tick(&mut self, gfx: &Gfx) -> Result<Outcome> {
        let Scene::Care(care) = &self.scene else {
            self.stop(super::ANSWER);
            return Ok(Outcome::Stay);
        };
        let over = self.answers_by.is_none_or(|by| by <= Instant::now() + Duration::from_millis(200));
        if care.subject == Subject::Away && veluna_shell::activity::idle() < Duration::from_millis(1100) {
            // The hand is back on the mouse: they are here.
            self.stop(super::ANSWER);
            self.rest(gfx)?;
            return Ok(Outcome::Stay);
        }
        if care.counts() && !over {
            self.draw(gfx, false)?;
            return Ok(Outcome::Stay);
        }
        let care = care.clone();
        self.stop(super::ANSWER);
        let subject = care.subject;
        if matches!(subject, Subject::Reopen | Subject::Reminder) {
            // Waits in the island, for whoever did not see it.
            self.waiting = Some(*care);
            self.rest(gfx)?;
            return Ok(if subject == Subject::Reminder {
                Outcome::Care(subject, Answer::Silence, Vec::new())
            } else {
                Outcome::Stay
            });
        }
        self.rest(gfx)?;
        Ok(Outcome::Care(subject, Answer::Silence, Vec::new()))
    }

    /// Under the pointer it waits; what counts down does not.
    pub(super) fn care_held(&self, held: bool) {
        if let Scene::Care(care) = &self.scene
            && !care.counts()
        {
            if held {
                self.stop(super::ANSWER);
            } else {
                self.timer(super::ANSWER, 6000);
            }
        }
    }

    pub(super) fn care_click(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<Outcome> {
        let Some(Hit::Answer(answer)) = self.hit(x, y) else {
            return Ok(Outcome::Stay);
        };
        if self.told.is_some_and(|told| told.elapsed() < NOT_YET) {
            return Ok(Outcome::Stay);
        }
        let Scene::Care(care) = &mut self.scene else {
            return Ok(Outcome::Stay);
        };
        match answer {
            Answer::Choose => {
                let mut next = care.as_ref().clone();
                next.picks = true;
                // The list has its own word for it, and is not hurried.
                next.buttons.retain(|(own, _)| *own != Answer::Choose);
                if let Some((_, word)) = next.buttons.first_mut()
                    && !next.pick.is_empty()
                {
                    word.clone_from(&next.pick);
                }
                self.timer(super::ANSWER, 60_000);
                self.show(gfx, Scene::Care(Box::new(next)))?;
                Ok(Outcome::Stay)
            }
            Answer::Row(index) => {
                if let Some((_, on)) = care.rows.get_mut(index) {
                    *on = !*on;
                }
                self.draw(gfx, false)?;
                Ok(Outcome::Stay)
            }
            _ => {
                let picked = care
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, on))| *on)
                    .map(|(index, _)| index)
                    .collect();
                let subject = care.subject;
                self.stop(super::ANSWER);
                self.rest(gfx)?;
                Ok(Outcome::Care(subject, answer, picked))
            }
        }
    }

    pub(super) fn draw_care(&mut self, pen: &Pen, care: &Care, arrives: bool) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let at = (px(42.0), px(43.0));
        if care.counts() {
            let left = self
                .answers_by
                .map_or(0.0, |by| by.saturating_duration_since(Instant::now()).as_secs_f32());
            let share = (left / care.seconds.max(1) as f32).clamp(0.0, 1.0);
            card::ring(pen, at, 20.0, 3.4, share, care.color(), None)?;
            let number = pen.text(&format!("{}", left.round() as u32), 15.5, true, 40.0)?;
            pen.put(&number, at.0 - number.width / 2.0, at.1)?;
        } else {
            let ball = orb::put(pen, 34.0, at)?;
            if arrives && system::animations_enabled() {
                orb::breathe(pen, &ball)?;
            }
        }
        let room = WIDTH - TEXT - SIDE;
        let title = pen.text(&care.title, 17.0, true, room)?;
        pen.put(&title, px(TEXT), px(31.0))?;
        for (index, line) in care.lines.iter().enumerate() {
            let label = pen.text(line, 13.5, false, room)?;
            pen.put(&label, px(TEXT), px(54.0 + LINE * index as f32))?.SetOpacity(0.76)?;
        }
        let mut hits = Vec::new();
        for (index, (name, on)) in care.rows.iter().take(care.shown_rows()).enumerate() {
            let top = px(care.head() + ROW * index as f32);
            let area = (px(SIDE), top, px(WIDTH - SIDE * 2.0), px(ROW));
            let middle = top + area.3 / 2.0;
            let dot = px(20.0);
            let round = (px(TEXT) - px(34.0), (middle - dot / 2.0).round(), dot, dot);
            if *on {
                pen.boxed(round, dot / 2.0, MINT, None)?;
                let tick = pen.gfx.glyph_brush(&[('\u{E73E}', 1.0)], pen.scale * 0.66, Ink::Dark)?;
                pen.put(&tick, round.0 + (dot - tick.width) / 2.0, middle)?;
            } else {
                pen.boxed(round, dot / 2.0, white(14), Some(white(84)))?;
            }
            let label = pen.text(name, 14.0, false, room)?;
            pen.put(&label, px(TEXT), middle)?.SetOpacity(if *on { 1.0 } else { 0.62 })?;
            hits.push((Hit::Answer(Answer::Row(index)), area));
        }
        let gap = px(8.0);
        let count = care.buttons.len().max(1) as f32;
        let side = ((px(WIDTH - SIDE * 2.0) - gap * (count - 1.0)) / count).floor();
        let top = px(care.height() - BUTTON - SIDE + 2.0);
        self.hits = hits;
        for (index, (answer, word)) in care.buttons.iter().enumerate() {
            let area = (px(SIDE) + index as f32 * (side + gap), top, side, px(BUTTON));
            let own = self.button(pen, Hit::Answer(*answer), area)?;
            let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
            let first = index == 0;
            inside.boxed(
                (0.0, 0.0, area.2, area.3),
                area.3 / 2.0,
                if first { white(238) } else { white(34) },
                None,
            )?;
            let ink = if first { Ink::Dark } else { Ink::Light };
            let label = pen.gfx.text_brush_fitted(word, pen.scale, 13.5, true, ink, side / pen.scale - 14.0)?;
            inside.put(&label, (area.2 - label.width) / 2.0, area.3 / 2.0)?;
        }
        Ok(())
    }
}
