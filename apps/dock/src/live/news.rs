//! What just happened, told by the island in two short lines: it comes down
//! with a sign in its own colour, lights the silk with it, and goes by itself.
//! A click opens what it tells of.

use std::path::{Path, PathBuf};

use anyhow::Result;
use veluna_shell::{happenings::Happening, notices::Notice, system};
use windows::{
    Foundation::TimeSpan,
    UI::Color,
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use super::card::lit_round;
use crate::{
    gfx::{Gfx, Ink},
    menubar::paint::rgba,
    motion::curve,
    overlay::Pen,
    strings::{self, NewsWord},
};

pub(super) const HEIGHT: f32 = 64.0;
const ROUND: f32 = 40.0;
const LEFT: f32 = 12.0;
const TEXT: f32 = LEFT + ROUND + 13.0;

/// What a click on it does.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A file, shown in its folder.
    File(PathBuf),
    Folder(PathBuf),
    /// Windows' own page.
    Page(&'static str),
    Message(Box<Notice>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct News {
    glyph: char,
    kind: Kind,
    title: String,
    line: String,
    pub(super) opens: Option<Target>,
    pub(super) seconds: f32,
    pub(super) width: f32,
}

/// Its colours: few, so that each means something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Something is kept: copied, saved.
    Kept,
    /// Something came: a file, a drive, a message.
    Came,
    /// Good for the battery or the eyes.
    Calm,
    /// Somebody listens or looks.
    Watched,
    /// It is over, or off.
    Off,
}

impl Kind {
    fn colors(self) -> (Color, Color) {
        match self {
            Self::Kept => (rgba(150, 190, 255, 255), rgba(94, 128, 255, 255)),
            Self::Came => (rgba(206, 170, 255, 255), rgba(140, 104, 255, 255)),
            Self::Calm => (rgba(150, 240, 184, 255), rgba(64, 190, 120, 255)),
            Self::Watched => (rgba(255, 200, 120, 255), rgba(255, 140, 60, 255)),
            Self::Off => (rgba(176, 182, 198, 255), rgba(120, 126, 144, 255)),
        }
    }

    fn glow(self) -> [f32; 4] {
        match self {
            Self::Kept => [0.42, 0.56, 1.0, 0.8],
            Self::Came => [0.66, 0.48, 1.0, 0.85],
            Self::Calm => [0.30, 0.95, 0.55, 0.75],
            Self::Watched => [1.0, 0.60, 0.25, 0.8],
            Self::Off => [0.0; 4],
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

impl News {
    fn new(glyph: char, kind: Kind, word: NewsWord, line: String) -> Self {
        Self {
            glyph,
            kind,
            title: strings::news(word).to_owned(),
            line,
            opens: None,
            seconds: 2.6,
            width: 0.0,
        }
    }

    fn opening(mut self, target: Target, seconds: f32) -> Self {
        self.opens = Some(target);
        self.seconds = seconds;
        self
    }

    /// `None` for what is not told in words (a download that goes on).
    pub fn of(happening: Happening) -> Option<Self> {
        Some(match happening {
            Happening::Copied(words) => Self::new('\u{E8C8}', Kind::Kept, NewsWord::Copied, words),
            Happening::CopiedPicture => {
                Self::new('\u{EB9F}', Kind::Kept, NewsWord::PictureCopied, String::new())
            }
            Happening::CopiedFiles(first, count) => {
                let line = if count > 1 { format!("{first} +{}", count - 1) } else { first };
                Self::new('\u{E8C8}', Kind::Kept, NewsWord::Copied, line)
            }
            Happening::Downloaded(file) => {
                Self::new('\u{E896}', Kind::Came, NewsWord::Downloaded, name(&file))
                    .opening(Target::File(file), 6.0)
            }
            Happening::Downloading(_) => return None,
            Happening::Screenshot(file) => {
                Self::new('\u{E722}', Kind::Kept, NewsWord::Screenshot, name(&file))
                    .opening(Target::File(file), 5.0)
            }
            Happening::Drive(named, root) => {
                let letter = root.display().to_string();
                let letter = letter.trim_end_matches('\\');
                let line = if named.is_empty() { letter.to_owned() } else { format!("{named} ({letter})") };
                Self::new('\u{E88E}', Kind::Came, NewsWord::DriveCame, line)
                    .opening(Target::Folder(root), 6.0)
            }
            Happening::DriveGone(root) => {
                let letter = root.display().to_string();
                Self::new('\u{E88E}', Kind::Off, NewsWord::DriveGone, letter.trim_end_matches('\\').to_owned())
            }
            Happening::Message(notice) => {
                // The words themselves come first; the app is told by the line.
                let body = notice.body.split_whitespace().collect::<Vec<_>>().join(" ");
                let line = if body.is_empty() { notice.name.clone() } else { body };
                let mut news = Self::new('\u{E8BD}', Kind::Came, NewsWord::Copied, line);
                news.title = if notice.title.is_empty() { notice.name.clone() } else { notice.title.clone() };
                news.opening(Target::Message(notice), 5.5)
            }
        })
    }

    pub fn caps(on: bool) -> Self {
        let (kind, word) = if on { (Kind::Kept, NewsWord::On) } else { (Kind::Off, NewsWord::Off) };
        let mut news = Self::new('\u{E84A}', kind, word, strings::news(word).to_owned());
        news.title = "Caps Lock".into();
        news.seconds = 1.5;
        news
    }

    pub fn saver(on: bool) -> Self {
        let word = if on { NewsWord::On } else { NewsWord::Off };
        let kind = if on { Kind::Calm } else { Kind::Off };
        Self::new('\u{EC0A}', kind, NewsWord::Saver, strings::news(word).to_owned())
            .opening(Target::Page("ms-settings:batterysaver"), 2.6)
    }

    /// Somebody began to listen or to look; by the names of the programs.
    pub fn watched(camera: bool, by: &[String]) -> Self {
        let (glyph, word, page) = if camera {
            ('\u{E714}', NewsWord::Camera, "ms-settings:privacy-webcam")
        } else {
            ('\u{E720}', NewsWord::Microphone, "ms-settings:privacy-microphone")
        };
        let by = by.first().map_or_else(String::new, |program| {
            let plain = program.trim_end_matches(".exe");
            let mut letters = plain.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(letters).collect()
            })
        });
        Self::new(glyph, Kind::Watched, word, by).opening(Target::Page(page), 3.4)
    }

    /// As wide as its words, between what still looks like the island and what
    /// fits its canvas.
    pub(super) fn measured(mut self, gfx: &Gfx) -> Result<Self> {
        let title = gfx.text_width(&self.title, 1.0, 14.5)? * 1.06;
        let line = gfx.text_width(&self.line, 1.0, 13.0)?;
        let mark = if self.opens.is_some() { 30.0 } else { 0.0 };
        self.width = (TEXT + title.max(line) + 24.0 + mark).clamp(196.0, 420.0);
        Ok(self)
    }

    pub(super) fn glow(&self) -> [f32; 4] {
        self.kind.glow()
    }

    pub(super) fn draw(&self, pen: &Pen, arrives: bool) -> Result<()> {
        let c = &pen.gfx.compositor;
        let px = |value: f32| pen.px(value);
        let middle = px(HEIGHT / 2.0);
        let side = px(ROUND);
        let badge = c.CreateContainerVisual()?;
        badge.SetSize(Vector2::new(side, side))?;
        badge.SetOffset(Vector3::new(px(LEFT), (middle - side / 2.0).round(), 0.0))?;
        badge.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
        pen.layers.InsertAtTop(&badge)?;
        let inside = Pen { gfx: pen.gfx, layers: badge.Children()?, scale: pen.scale };
        lit_round(&inside, side, Some(self.kind.colors()))?;
        let sign = pen.gfx.glyph_brush(&[(self.glyph, 1.0)], pen.scale * 1.05, Ink::Dark)?;
        inside.put(&sign, (side - sign.width) / 2.0, side / 2.0)?;

        let words = c.CreateContainerVisual()?;
        words.SetSize(Vector2::new(px(self.width), px(HEIGHT)))?;
        pen.layers.InsertAtTop(&words)?;
        let lines = Pen { gfx: pen.gfx, layers: words.Children()?, scale: pen.scale };
        let mark = if self.opens.is_some() { 30.0 } else { 0.0 };
        let room = self.width - TEXT - 18.0 - mark;
        let alone = self.line.is_empty();
        let title = lines.text(&self.title, 14.5, true, room)?;
        lines.put(&title, px(TEXT), if alone { middle } else { px(23.0) })?;
        if !alone {
            let line = lines.text(&self.line, 13.0, false, room)?;
            lines.put(&line, px(TEXT), px(42.0))?.SetOpacity(0.72)?;
        }
        if self.opens.is_some() {
            let go = pen.gfx.glyph_brush(&[('\u{E76C}', 1.0)], pen.scale * 0.72, Ink::Light)?;
            lines.put(&go, px(self.width - 20.0) - go.width, middle)?.SetOpacity(0.55)?;
        }
        if arrives && system::animations_enabled() {
            let pop = curve(0.46, 0.50).vector(
                c,
                Vector3::new(0.40, 0.40, 1.0),
                Vector3::new(1.0, 1.0, 1.0),
            )?;
            badge.StartAnimation(h!("Scale"), &pop)?;
            let slide = curve(0.48, 0.80).vector(
                c,
                Vector3::new(px(-18.0), 0.0, 0.0),
                Vector3::new(0.0, 0.0, 0.0),
            )?;
            words.StartAnimation(h!("Offset"), &slide)?;
            let come = c.CreateScalarKeyFrameAnimation()?;
            come.InsertKeyFrame(0.0, 0.0)?;
            come.InsertKeyFrame(0.25, 0.0)?;
            come.InsertKeyFrame(1.0, 1.0)?;
            come.SetDuration(TimeSpan { Duration: 280 * 10_000 })?;
            words
                .cast::<windows::UI::Composition::Visual>()?
                .StartAnimation(h!("Opacity"), &come)?;
        }
        Ok(())
    }
}

/// Opens what a piece of news tells of.
pub fn open(target: Target) {
    match target {
        Target::File(file) => drop(veluna_shell::launcher::reveal(&file.display().to_string())),
        Target::Folder(folder) => drop(veluna_shell::launcher::open(&folder.display().to_string())),
        Target::Page(page) => drop(veluna_shell::launcher::open(page)),
        Target::Message(notice) => veluna_shell::notices::open(*notice),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_and_a_drive_can_be_opened_and_a_copy_cannot() {
        let file = News::of(Happening::Downloaded(PathBuf::from("hisobot.pdf")));
        assert!(file.as_ref().is_some_and(|news| news.line == "hisobot.pdf" && news.opens.is_some()));
        let copy = News::of(Happening::CopiedFiles("a.txt".into(), 3));
        assert!(copy.as_ref().is_some_and(|news| news.line == "a.txt +2" && news.opens.is_none()));
        // What looks like a password is told without a word of it.
        let hidden = News::of(Happening::Copied(String::new()));
        assert!(hidden.is_some_and(|news| news.line.is_empty() && !news.title.is_empty()));
        assert_eq!(News::of(Happening::Downloading(true)), None);
        assert_eq!(News::watched(false, &["chrome.exe".into()]).line, "Chrome");
    }
}
