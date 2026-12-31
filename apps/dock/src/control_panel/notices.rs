//! The calendar and the notifications, in place of Windows' own notification
//! center: a tile with the month, and one with a card for every notification.

use std::{cell::RefCell, collections::{HashMap, HashSet}, rc::Rc};

use anyhow::Result;
use veluna_config::Language;
use veluna_core::frame::DockEdge;
use veluna_shell::{
    icons::{IconImage, load_icon},
    notices::{self, Notice},
    system,
};
use windows::{UI::Composition::VisualCollection, core::Interface};
use windows_numerics::{Vector2, Vector3};

use super::{
    Act, ControlPanel, Entrance, GEAR, List, PAD, Painter, SPACE, Side, content_size, glyph, text,
};
use crate::{
    gfx::{Gfx, Ink},
    menubar::{date_in_words, days_from_civil, paint::add_visual, today},
    strings::language,
};

pub(super) const WIDTH: f32 = super::WIDTH;
const TALLEST: f32 = 780.0;
const LEAST: f32 = 440.0;

const HEAD: f32 = 58.0;
const SHEET_HEAD: f32 = 48.0;
const WEEKDAYS: f32 = 26.0;
const DAY: f32 = 34.0;
const CALENDAR: f32 = HEAD + WEEKDAYS + DAY * 6.0 + 12.0;

const EDGE: f32 = 10.0;
/// From the glass to the days.
const SIDE: f32 = 16.0;
const BETWEEN: f32 = 8.0;
const ICON: f32 = 34.0;
/// Where a card's text starts, and how wide it may be.
const TEXT: f32 = 58.0;
const ROOM: f32 = WIDTH - EDGE * 2.0 - TEXT - 14.0;
const BODY_TOP: f32 = 48.0;
const BODY_SIZE: f32 = 12.5;
const BODY_LINES: u32 = 4;
const EMPTY: f32 = 62.0;

/// The size of the panel where there are `room` logical units of height.
pub fn size(room: f32) -> (f32, f32) {
    (WIDTH, room.min(TALLEST).max(LEAST).floor())
}

struct Card {
    notice: Notice,
    icon: Option<Rc<IconImage>>,
    height: f32,
}

pub(super) struct Notices {
    cards: Vec<Card>,
    /// Taken away here; Windows' list may take a moment to follow.
    gone: HashSet<u32>,
    /// The month shown.
    month: (i32, u32),
}

impl Notices {
    pub(super) fn new() -> Self {
        let (year, month, _) = today();
        Self { cards: Vec::new(), gone: HashSet::new(), month: (year, month) }
    }

    fn list_height(&self) -> f32 {
        self.cards.iter().map(|card| card.height + BETWEEN).sum()
    }
}

/// `month` moved by whole months.
fn moved((year, month): (i32, u32), by: i32) -> (i32, u32) {
    let months = year * 12 + month as i32 - 1 + by;
    (months.div_euclid(12), months.rem_euclid(12) as u32 + 1)
}

fn days_in((year, month): (i32, u32)) -> i64 {
    let (next_year, next) = moved((year, month), 1);
    days_from_civil(next_year.into(), next, 1) - days_from_civil(year.into(), month, 1)
}

/// The 42 days of a month's page, which starts on `first` (0 is Monday): the
/// day's number and whether it is of this month.
fn page(month: (i32, u32), first: u32) -> [(u32, bool); 42] {
    // 1 January 1970 was a Thursday.
    let weekday = (days_from_civil(month.0.into(), month.1, 1) + 3).rem_euclid(7);
    let before = (weekday - i64::from(first)).rem_euclid(7);
    let (days, last) = (days_in(month), days_in(moved(month, -1)));
    std::array::from_fn(|index| {
        let day = index as i64 - before + 1;
        if day < 1 {
            ((last + day) as u32, false)
        } else if day > days {
            ((day - days) as u32, false)
        } else {
            (day as u32, true)
        }
    })
}

/// An app's picture, kept for the next time the panel opens.
fn icon(app: &str, side: u32) -> Option<Rc<IconImage>> {
    thread_local! {
        static ICONS: RefCell<HashMap<(String, u32), Option<Rc<IconImage>>>> = RefCell::default();
    }
    ICONS.with_borrow_mut(|icons| {
        if icons.len() > 64 {
            icons.clear();
        }
        icons
            .entry((app.to_owned(), side))
            .or_insert_with(|| {
                load_icon(&notices::app_path(app), side)
                    .ok()
                    .or_else(|| {
                        let bytes = std::fs::read(notices::registered_icon(app)?).ok()?;
                        veluna_shell::imagery::decode(&bytes, side, 4_000_000)
                    })
                    .map(Rc::new)
            })
            .clone()
    })
}

/// "12:43" today, "Yesterday", or the day.
fn when(at: i64) -> String {
    let Some(came) = notices::came(at) else {
        return String::new();
    };
    let (year, month, day) = today();
    match days_from_civil(year.into(), month, day) - came.day {
        ..=0 => came.time,
        1 => text::YESTERDAY().to_owned(),
        _ => short_day((came.year, came.month), came.date),
    }
}

const MONTHS: [&str; 12] = [
    "Yanvar", "Fevral", "Mart", "Aprel", "May", "Iyun", "Iyul", "Avgust", "Sentabr", "Oktabr",
    "Noyabr", "Dekabr",
];
const DAYS: [&str; 7] = ["Du", "Se", "Cho", "Pa", "Ju", "Sha", "Ya"];

/// Names of days and months are in the panel's language, not in the one of
/// Windows' regional format. Windows' own Uzbek names are not used: they are
/// missing or in another alphabet on many PCs.
fn in_words((year, month): (i32, u32), day: u32, template: &'static str) -> String {
    let locale = match language() {
        Language::Ru => Some("ru-RU"),
        _ => Some("en-US"),
    };
    date_in_words(locale, year, month, day, template).unwrap_or_default()
}

/// "December 2026".
fn month_title((year, month): (i32, u32)) -> String {
    if language() == Language::Uz {
        return format!("{} {year}", MONTHS[(month as usize - 1) % 12]);
    }
    let title = in_words((year, month), 1, "month.full year");
    let mut letters = title.chars();
    letters
        .next()
        .map(|letter| letter.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// "Mo"; 0 is Monday.
fn weekday(day: u32) -> String {
    if language() == Language::Uz {
        return DAYS[(day % 7) as usize].to_owned();
    }
    // 1 June 2026 was a Monday.
    in_words((2026, 6), 1 + day % 7, "dayofweek.abbreviated")
}

/// "25 Dec".
fn short_day(month: (i32, u32), day: u32) -> String {
    if language() == Language::Uz {
        let name = MONTHS[(month.1 as usize - 1) % 12].to_lowercase();
        return format!("{day}-{}", &name[..3]);
    }
    in_words(month, day, "month.abbreviated day")
}

impl ControlPanel {
    /// Reads the notifications again.
    pub(super) fn load_notices(&mut self, gfx: &Gfx) -> Result<()> {
        self.set_notices(gfx, notices::list())
    }

    pub(super) fn set_notices(&mut self, gfx: &Gfx, list: Vec<Notice>) -> Result<()> {
        let scale = self.place.scale;
        let side = (ICON * scale).round() as u32;
        let mut cards = Vec::new();
        for notice in list {
            if self.notices.gone.contains(&notice.id) {
                continue;
            }
            let body = if notice.body.is_empty() {
                0.0
            } else {
                gfx.text_block_height(&notice.body, scale, BODY_SIZE, ROOM * scale, BODY_LINES)?
                    / scale
            };
            cards.push(Card {
                icon: icon(&notice.app, side),
                height: (BODY_TOP + body + 12.0).ceil().max(ICON + 24.0),
                notice,
            });
        }
        self.notices.cards = cards;
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn notices_shown(&self) -> usize {
        self.notices.cards.len()
    }

    /// Something came or went while the panel is open.
    pub fn notices_changed(&mut self, gfx: &Gfx) -> Result<()> {
        if self.page != super::Page::Notices {
            return Ok(());
        }
        self.load_notices(gfx)?;
        self.build(gfx, Entrance::None)
    }

    /// The sheet of notifications is as tall as what is in it.
    fn sheet_height(&self) -> f32 {
        let room = self.place.size.1 - CALENDAR - SPACE;
        if self.notices.cards.is_empty() {
            SHEET_HEAD + EMPTY
        } else {
            (SHEET_HEAD + self.notices.list_height() + 2.0).min(room)
        }
    }

    /// Over a dock at the bottom the panel stands on it, not on air.
    fn base(&self) -> f32 {
        if self.place.side == Side::Dock(DockEdge::Bottom) {
            (self.place.size.1 - CALENDAR - SPACE - self.sheet_height()).max(0.0)
        } else {
            0.0
        }
    }

    pub(super) fn notice_tiles(&self) -> Vec<(f32, f32, f32, f32, f32)> {
        let base = self.base();
        vec![
            (0.0, base, WIDTH, CALENDAR, 30.0),
            (0.0, base + CALENDAR + SPACE, WIDTH, self.sheet_height(), 26.0),
        ]
    }

    /// What a click on this page does; `true` closes the panel.
    pub(super) fn act_notices(&mut self, gfx: &Gfx, act: &Act) -> Result<bool> {
        match act {
            Act::Month(by) => self.notices.month = moved(self.notices.month, *by),
            Act::Today => {
                let (year, month, _) = today();
                self.notices.month = (year, month);
            }
            Act::Notice(id) => {
                if let Some(card) = self.notices.cards.iter().find(|card| card.notice.id == *id) {
                    notices::open(card.notice.clone());
                }
                return Ok(true);
            }
            Act::Dismiss(id) => {
                notices::remove(*id);
                self.notices.gone.insert(*id);
                self.notices.cards.retain(|card| card.notice.id != *id);
                self.focus = None;
            }
            Act::ClearAll => {
                notices::clear();
                let cards = std::mem::take(&mut self.notices.cards);
                self.notices.gone.extend(cards.iter().map(|card| card.notice.id));
                self.focus = None;
            }
            _ => return Ok(false),
        }
        self.build(gfx, Entrance::None)?;
        Ok(false)
    }

    pub(super) fn draw_notices(&mut self, p: &mut Painter) -> Result<()> {
        let base = self.base();
        self.draw_calendar(p, base)?;
        p.on(1);
        let top = base + CALENDAR + SPACE;
        let middle = top + SHEET_HEAD / 2.0 + 1.0;
        let gear = WIDTH - PAD - 13.0;
        p.hit(Act::NoticeSettings, gear - 13.0, middle - 13.0, 26.0, 26.0, 13.0)?;
        if let Some(hit) = p.hits.last_mut() {
            hit.name = Some(text::SETTINGS().into());
        }
        p.symbol(GEAR, gear, middle, 14.0, p.ink(), 0.9)?;
        let mut room = gear - 20.0 - PAD;
        if self.notices.cards.is_empty() {
            p.centered(text::NO_NOTICES(), WIDTH / 2.0, top + SHEET_HEAD + 20.0, 13.0, WIDTH - PAD * 2.0)?;
        } else {
            let label = text::CLEAR();
            let width = p.gfx.text_width(label, p.scale, 12.0)? / p.scale + 24.0;
            let left = gear - 21.0 - width;
            p.rounded(left, middle - 13.0, width, 26.0, 13.0, p.wash(40))?;
            p.hit(Act::ClearAll, left, middle - 13.0, width, 26.0, 13.0)?;
            p.centered(label, left + width / 2.0, middle, 12.0, width)?;
            room = left - 8.0 - PAD;
            self.draw_cards(p, top + SHEET_HEAD, top + self.sheet_height())?;
        }
        p.label(text::NOTICES(), PAD, middle, 15.0, true, room)
    }

    fn draw_cards(&mut self, p: &mut Painter, top: f32, bottom: f32) -> Result<()> {
        let c = &p.gfx.compositor;
        let height = bottom - top;
        let window = c.CreateContainerVisual()?;
        window.SetSize(Vector2::new(p.px(WIDTH), p.px(height)))?;
        window.SetOffset(Vector3::new(0.0, p.px(top), 0.0))?;
        // Straight at the top, under the title.
        window.SetClip(&c.CreateInsetClip()?)?;
        let sheet = c.CreateContainerVisual()?;
        sheet.SetSize(Vector2::new(p.px(WIDTH), p.px(height)))?;
        // The sheet's own round corners cut the last card.
        let shape = c.CreateRoundedRectangleGeometry()?;
        shape.SetOffset(Vector2::new(0.0, -p.px(60.0)))?;
        shape.SetSize(Vector2::new(p.px(WIDTH), p.px(height) + p.px(60.0)))?;
        shape.SetCornerRadius(Vector2::new(p.px(26.0), p.px(26.0)))?;
        sheet.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        let content = c.CreateContainerVisual()?;
        sheet.Children()?.InsertAtTop(&content)?;
        window.Children()?.InsertAtTop(&sheet)?;
        p.layers.InsertAtTop(&window)?;

        let outer: VisualCollection = std::mem::replace(&mut p.layers, content.Children()?);
        p.listed = true;
        let list_top = p.px(top);
        let first = p.hits.len();
        let mut y = 0.0;
        for card in &self.notices.cards {
            card.draw(p, y)?;
            y += card.height + BETWEEN;
        }
        for hit in &mut p.hits[first..] {
            hit.top += list_top;
            hit.bottom += list_top;
        }
        p.listed = false;
        p.layers = outer;
        let list = List {
            content,
            top: p.origin + list_top,
            height: p.px(height),
            full: p.px(y + 2.0),
        };
        self.scroll = self.scroll.clamp(0.0, list.limit());
        list.content
            .SetOffset(Vector3::new(0.0, -self.scroll.round(), 0.0))?;
        content_size(&list)?;
        self.list = Some(list);
        Ok(())
    }

    fn draw_calendar(&self, p: &mut Painter, top: f32) -> Result<()> {
        let (year, month) = self.notices.month;
        let (this_year, this_month, this_day) = today();
        let middle = top + HEAD / 2.0 + 3.0;
        p.label(&month_title((year, month)), 20.0, middle, 21.0, true, WIDTH - PAD * 2.0 - 104.0)?;
        // Previous, today, next.
        for (offset, act) in [(70.0, Act::Month(-1)), (41.0, Act::Today), (13.0, Act::Month(1))] {
            let x = WIDTH - PAD - offset;
            p.hit(act.clone(), x - 13.0, middle - 13.0, 26.0, 26.0, 13.0)?;
            match act {
                Act::Today => p.rounded(x - 3.0, middle - 3.0, 6.0, 6.0, 3.0, p.wash(210))?,
                Act::Month(by) => {
                    let arrow = if by < 0 { '\u{E76B}' } else { '\u{E76C}' };
                    p.symbol(arrow, x, middle, 12.0, p.ink(), 0.9)?;
                }
                _ => {}
            }
        }
        let first = system::first_weekday();
        let cell = (WIDTH - SIDE * 2.0) / 7.0;
        let center = |column: usize| SIDE + cell * (column as f32 + 0.5);
        for column in 0..7 {
            let name = weekday(first + column as u32);
            let label = p.gfx.text_brush_sized(&name, p.scale, 13.0, false, p.ink())?;
            p.brush(&label, center(column) - label.width / p.scale / 2.0, top + HEAD + WEEKDAYS / 2.0 - 1.0)?
                .SetOpacity(0.72)?;
        }
        for (index, (day, ours)) in page((year, month), first).into_iter().enumerate() {
            let column = index % 7;
            let x = center(column);
            let y = top + HEAD + WEEKDAYS + DAY * ((index / 7) as f32 + 0.5);
            let now = ours && (year, month, day) == (this_year, this_month, this_day);
            if now {
                p.rounded(x - 16.0, y - 16.0, 32.0, 32.0, 16.0, super::rgba(217, 224, 239, 255))?;
            }
            let ink = if now { Ink::Dark } else { p.ink() };
            let label = p.gfx.text_brush_sized(&day.to_string(), p.scale, 14.0, now, ink)?;
            let weekend = (first + column as u32) % 7 >= 5;
            let opacity = match (now, ours, weekend) {
                (true, ..) => 1.0,
                (_, false, _) => 0.34,
                (.., true) => 0.70,
                _ => 0.98,
            };
            p.brush(&label, x - label.width / p.scale / 2.0, y)?.SetOpacity(opacity)?;
        }
        Ok(())
    }
}

impl Card {
    fn draw(&self, p: &mut Painter, y: f32) -> Result<()> {
        let notice = &self.notice;
        let width = WIDTH - EDGE * 2.0;
        p.rounded(EDGE, y, width, self.height, 18.0, p.wash(30))?;
        p.hit(Act::Notice(notice.id), EDGE, y, width, self.height, 18.0)?;
        let (x, top) = (EDGE + 12.0, y + 12.0);
        if let Some(icon) = &self.icon {
            let side = p.px(ICON);
            let brush = p.gfx.icon_brush(icon, side as u32)?;
            add_visual(&p.gfx.compositor, &p.layers, &brush.cast()?, p.px(x), p.px(top), side, side)?;
        } else {
            p.rounded(x, top, ICON, ICON, 9.0, p.wash(44))?;
            p.symbol(glyph::NOTIFICATIONS, x + ICON / 2.0, top + ICON / 2.0, 16.0, p.ink(), 1.0)?;
        }
        let left = EDGE + TEXT;
        let cross = WIDTH - EDGE - 17.0;
        let end = cross - 14.0;
        let came = when(notice.at);
        let taken = p.soft_right(&came, end, y + 17.0)?;
        p.soft(&notice.name, left, y + 17.0, end - taken - 8.0 - left)?;
        p.label(&notice.title, left, y + 36.0, 13.5, true, ROOM)?;
        if !notice.body.is_empty() {
            let label = p.gfx.text_block(
                &notice.body,
                p.scale,
                BODY_SIZE,
                p.ink(),
                ROOM * p.scale,
                BODY_LINES,
            )?;
            let middle = y + BODY_TOP + label.height / p.scale / 2.0;
            p.brush(&label, left, middle)?.SetOpacity(0.88)?;
        }
        p.hit(Act::Dismiss(notice.id), cross - 11.0, y + 6.0, 22.0, 22.0, 11.0)?;
        p.symbol('\u{E711}', cross, y + 17.0, 9.0, p.ink(), 0.75)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_page_starts_on_the_first_day_of_the_week() {
        // December 2026 begins on a Tuesday and has 31 days.
        let monday = page((2026, 12), 0);
        assert_eq!(monday[..3], [(30, false), (1, true), (2, true)]);
        assert_eq!(monday[31], (31, true));
        assert_eq!(monday[32], (1, false));
        let sunday = page((2026, 12), 6);
        assert_eq!(sunday[..3], [(29, false), (30, false), (1, true)]);
        // February of a leap year.
        assert_eq!(page((2028, 2), 0).iter().filter(|day| day.1).count(), 29);
        assert_eq!(moved((2026, 12), 1), (2027, 1));
        assert_eq!(moved((2026, 1), -1), (2025, 12));
    }

    #[test]
    fn the_panel_fits_small_and_large_screens() {
        assert_eq!(size(2000.0).1, TALLEST);
        assert_eq!(size(600.4).1, 600.0);
        assert!(size(200.0).1 - CALENDAR - SPACE > SHEET_HEAD + EMPTY);
    }
}
