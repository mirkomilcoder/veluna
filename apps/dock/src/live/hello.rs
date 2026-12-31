//! The day's first word: once a day the island comes down, greets by name,
//! and a small sun lights the silk around it.

use anyhow::Result;
use veluna_config::Language;
use windows::{Foundation::TimeSpan, core::h};
use windows_numerics::{Vector2, Vector3};

use super::{LiveIsland, Scene, orb};
use crate::{menubar::today, overlay::Pen, strings::language};

pub(super) const HEIGHT: f32 = 78.0;
const SUN: f32 = 34.0;
pub(super) const MS: u32 = 7_200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Morning,
    Day,
    Evening,
    Night,
    NewYear,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hello {
    part: Part,
    title: String,
    line: String,
    pub width: f32,
}

/// The day a moment belongs to: the hours after midnight are still the
/// evening before, except in the first night of a year.
fn day_of((year, month, day): (i32, u32, u32), hour: u32) -> i64 {
    let days = crate::menubar::days_from_civil(year.into(), month, day);
    days - i64::from(hour < 5 && (month, day) != (1, 1))
}

fn part((_, month, day): (i32, u32, u32), hour: u32) -> Part {
    match (month, day, hour) {
        (1, 1, _) => Part::NewYear,
        (_, _, 5..11) => Part::Morning,
        (_, _, 11..17) => Part::Day,
        (_, _, 17..23) => Part::Evening,
        _ => Part::Night,
    }
}

/// Morning, day, evening, late, the year's first day, and what the year's
/// last day is called.
fn words() -> [&'static str; 6] {
    match language() {
        Language::Uz => ["Xayrli tong", "Xayrli kun", "Xayrli oqshom", "Xayrli tun", "Yangi yil muborak", "yilning so‘nggi kuni"],
        Language::Ru => ["Доброе утро", "Добрый день", "Добрый вечер", "Доброй ночи", "С Новым годом", "последний день года"],
        Language::Es => ["Buenos días", "Buenas tardes", "Buenas noches", "Buenas noches", "Feliz año nuevo", "último día del año"],
        Language::Fr => ["Bonjour", "Bonjour", "Bonsoir", "Bonne nuit", "Bonne année", "dernier jour de l’année"],
        Language::De => ["Guten Morgen", "Guten Tag", "Guten Abend", "Gute Nacht", "Frohes neues Jahr", "letzter Tag des Jahres"],
        Language::Pt => ["Bom dia", "Boa tarde", "Boa noite", "Boa noite", "Feliz ano novo", "último dia do ano"],
        Language::Tr => ["Günaydın", "İyi günler", "İyi akşamlar", "İyi geceler", "Mutlu yıllar", "yılın son günü"],
        Language::Zh => ["早上好", "下午好", "晚上好", "夜深了", "新年快乐", "今年最后一天"],
        Language::ZhTw => ["早安", "午安", "晚安", "夜深了", "新年快樂", "今年最後一天"],
        Language::Ko => ["좋은 아침이에요", "안녕하세요", "좋은 저녁이에요", "늦은 밤이에요", "새해 복 많이 받으세요", "올해의 마지막 날"],
        Language::Hi => ["सुप्रभात", "नमस्ते", "शुभ संध्या", "शुभ रात्रि", "नया साल मुबारक", "साल का आख़िरी दिन"],
        Language::Ar => ["صباح الخير", "نهارك سعيد", "مساء الخير", "ليلة سعيدة", "سنة جديدة سعيدة", "آخر يوم في السنة"],
        Language::Fa => ["صبح بخیر", "روز بخیر", "عصر بخیر", "شب بخیر", "سال نو مبارک", "آخرین روز سال"],
        Language::Bn => ["সুপ্রভাত", "শুভ দিন", "শুভ সন্ধ্যা", "শুভ রাত্রি", "শুভ নববর্ষ", "বছরের শেষ দিন"],
        _ => ["Good morning", "Good afternoon", "Good evening", "Good night", "Happy New Year", "the last day of the year"],
    }
}

/// "payshanba, 31-dekabr" in Uzbek, which Windows often cannot write; for the
/// others the user's own long date.
fn date((_, month, day): (i32, u32, u32), weekday: i64) -> String {
    const DAYS: [&str; 7] = ["dushanba", "seshanba", "chorshanba", "payshanba", "juma", "shanba", "yakshanba"];
    const MONTHS: [&str; 12] = [
        "yanvar", "fevral", "mart", "aprel", "may", "iyun", "iyul", "avgust", "sentabr", "oktabr",
        "noyabr", "dekabr",
    ];
    if language() == Language::Uz {
        let month = MONTHS[(month as usize).clamp(1, 12) - 1];
        return format!("{}, {day}-{month}", DAYS[weekday.rem_euclid(7) as usize]);
    }
    crate::menubar::long_date()
}

/// The first name out of an account's: none for one that is no name.
fn first_name(account: &str) -> Option<String> {
    let first = account.split_whitespace().next()?;
    let plain = first.to_lowercase();
    let machine = ["user", "admin", "administrator", "owner", "pc", "home", "guest", "windows"];
    if machine.contains(&plain.as_str())
        || first.chars().count() < 2
        || first.chars().count() > 18
        || first.chars().any(|letter| !letter.is_alphabetic() && !"'’ʻʼ‘-".contains(letter))
    {
        return None;
    }
    let mut letters = first.chars();
    letters
        .next()
        .map(|letter| letter.to_uppercase().chain(letters).collect())
}

impl Hello {
    pub(super) fn now() -> Self {
        // SAFETY: Only reads the clock.
        let hour = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour;
        let day = today();
        let part = part(day, hour.into());
        let words = words();
        let name = veluna_shell::system::account_name().as_deref().and_then(first_name);
        let greeting = words[part as usize];
        let title = name.map_or_else(|| greeting.to_owned(), |name| format!("{greeting}, {name}"));
        // 1 January 1970 was a Thursday.
        let weekday = crate::menubar::days_from_civil(day.0.into(), day.1, day.2) + 3;
        let line = if (day.1, day.2) == (12, 31) {
            format!("{} · {}", date(day, weekday), words[5])
        } else {
            date(day, weekday)
        };
        Self { part, title, line, width: 360.0 }
    }

    /// What it lights the silk with.
    pub(super) fn glow(&self) -> [f32; 4] {
        match self.part {
            Part::Morning => [1.0, 0.62, 0.30, 1.0],
            Part::Day => [0.52, 0.74, 1.0, 0.85],
            Part::Evening => [0.80, 0.50, 1.0, 0.90],
            Part::Night => [0.42, 0.50, 1.0, 0.70],
            Part::NewYear => [1.0, 0.78, 0.34, 1.0],
        }
    }
}

impl LiveIsland {
    /// Greets when the day is new and the island can be seen. Asked after
    /// every event, so it looks at the disk only when the day turns.
    pub(super) fn greet(&mut self, gfx: &crate::gfx::Gfx) -> Result<()> {
        if self.scene != (Scene::Idle { hovered: false }) || self.ends.is_some() {
            return Ok(());
        }
        // SAFETY: Only reads the clock.
        let hour = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }.wHour;
        let day = day_of(today(), hour.into());
        if self.greeted == Some(day) {
            return Ok(());
        }
        self.greeted = Some(day);
        let mut memory = crate::moments::Memory::load();
        if cfg!(test) || memory.hello == Some(day) {
            return Ok(());
        }
        memory.hello = Some(day);
        memory.save();
        self.say(gfx, Hello::now())
    }

    pub(super) fn say(&mut self, gfx: &crate::gfx::Gfx, mut hello: Hello) -> Result<()> {
        let title = gfx.text_width(&hello.title, 1.0, 19.0)? * 1.06;
        let line = gfx.text_width(&hello.line, 1.0, 13.0)?;
        hello.width = (title.max(line) + 26.0 + SUN + 16.0 + 30.0).clamp(250.0, super::CANVAS - 12.0);
        crate::glass_board::burst();
        self.timer(super::BACK, MS);
        self.show(gfx, Scene::Hello(hello))
    }
}

pub(super) fn draw(pen: &Pen, hello: &Hello) -> Result<()> {
    let c = &pen.gfx.compositor;
    let middle = pen.px(HEIGHT / 2.0);
    let side = (pen.px(SUN) * orb::GLOW).round();
    let picture = pen.gfx.icon_brush(&orb::image(side as u32), side as u32)?;
    let sun = c.CreateSpriteVisual()?;
    sun.SetBrush(&picture)?;
    sun.SetSize(Vector2::new(side, side))?;
    sun.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
    let left = pen.px(26.0 + SUN / 2.0) - side / 2.0;
    let place = Vector3::new(left.round(), (middle - side / 2.0).round(), 0.0);
    sun.SetOffset(place)?;
    pen.layers.InsertAtTop(&sun)?;
    let text = pen.px(26.0 + SUN + 16.0);
    let room = hello.width - (26.0 + SUN + 16.0) - 20.0;
    let title = pen.text(&hello.title, 19.0, true, room)?;
    pen.put(&title, text, pen.px(30.0))?;
    let line = pen.text(&hello.line, 13.0, false, room)?;
    let line = pen.put(&line, text, pen.px(52.0))?;
    line.SetOpacity(0.72)?;
    if veluna_shell::system::animations_enabled() {
        // The sun rises, and goes on turning slowly.
        let from = Vector3::new(place.X, place.Y + pen.px(46.0), 0.0);
        sun.StartAnimation(h!("Offset"), &crate::motion::curve(1.1, 0.86).vector(c, from, place)?)?;
        let turn = c.CreateScalarKeyFrameAnimation()?;
        turn.InsertKeyFrameWithEasingFunction(1.0, 300.0, &c.CreateLinearEasingFunction()?)?;
        turn.SetDuration(TimeSpan { Duration: i64::from(MS) * 10_000 })?;
        sun.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_begins_with_the_morning_and_the_year_at_midnight() {
        assert_eq!(day_of((2026, 12, 31), 1) + 1, day_of((2026, 12, 31), 6));
        assert_eq!(day_of((2027, 1, 1), 0), day_of((2026, 12, 31), 23) + 1);
        assert_eq!(part((2026, 12, 31), 8), Part::Morning);
        assert_eq!(part((2026, 12, 31), 23), Part::Night);
        assert_eq!(part((2027, 1, 1), 0), Part::NewYear);
    }

    #[test]
    fn only_a_name_is_called_by() {
        assert_eq!(first_name("mirkomil Noraliyev").as_deref(), Some("Mirkomil"));
        assert_eq!(first_name("O‘tkir").as_deref(), Some("O‘tkir"));
        for no in ["user", "Admin", "DESKTOP-1A2", "a", "me@mail.uz", ""] {
            assert_eq!(first_name(no), None, "{no}");
        }
    }
}
