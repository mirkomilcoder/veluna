//! What Veluna says back: short, and never as if something was done that was
//! not.
//!
//! Most of it is fixed, so that a person's voice can say it from a recording
//! with a clean accent and no delay; only numbers, names and times change.

use crate::{
    mind::{Change, Fact, Intent, Messenger, Moment, Radio, Site},
    numbers,
};

/// A fixed line, by the name of its recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    Listening,
    Hello,
    Done,
    Opening,
    Closing,
    Searching,
    Playing,
    Thanks,
    Cancelled,
    /// The offer of an AI comes with it, while there is none.
    NotUnderstood,
    AskAgain,
    WhenAsked,
    WhatToWrite,
    NoAnswer,
    NotFound,
    NoPermission,
    Offline,
    AlarmSet,
    ReminderSet,
    Noted,
    AboutMe,
    SureToTurnOff,
    SureToRestart,
}

impl Line {
    pub const ALL: [Self; 23] = [
        Self::Listening, Self::Hello, Self::Done, Self::Opening, Self::Closing, Self::Searching, Self::Playing,
        Self::Thanks, Self::Cancelled, Self::NotUnderstood, Self::AskAgain, Self::WhenAsked, Self::WhatToWrite,
        Self::NoAnswer, Self::NotFound, Self::NoPermission, Self::Offline, Self::AlarmSet, Self::ReminderSet,
        Self::Noted, Self::AboutMe, Self::SureToTurnOff, Self::SureToRestart,
    ];

    /// The recording's file name, which is also what is read to a speaker.
    #[must_use]
    pub fn file(self) -> &'static str {
        match self {
            Self::Listening => "labbay",
            Self::Hello => "salom",
            Self::Done => "bajarildi",
            Self::Opening => "ochyapman",
            Self::Closing => "yopyapman",
            Self::Searching => "qidiryapman",
            Self::Playing => "qoyyapman",
            Self::Thanks => "arzimaydi",
            Self::Cancelled => "bekor",
            Self::NotUnderstood => "tushunmadim-ai",
            Self::AskAgain => "tushunmadim",
            Self::WhenAsked => "qachon",
            Self::WhatToWrite => "nima-yozay",
            Self::NoAnswer => "nolga",
            Self::NotFound => "topilmadi",
            Self::NoPermission => "ruxsat-yoq",
            Self::Offline => "internet-yoq",
            Self::AlarmSet => "budilnik",
            Self::ReminderSet => "eslatma",
            Self::Noted => "yozildi",
            Self::AboutMe => "men-haqimda",
            Self::SureToTurnOff => "ochiraymi",
            Self::SureToRestart => "qayta-yoqaymi",
        }
    }

    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Listening => "Labbay?",
            Self::Hello => "Salom! Nima qilay?",
            Self::Done => "Bajarildi.",
            Self::Opening => "Ochyapman.",
            Self::Closing => "Yopyapman.",
            Self::Searching => "Qidiryapman.",
            Self::Playing => "Qo‘yyapman.",
            Self::Thanks => "Arzimaydi.",
            Self::Cancelled => "Bekor qildim.",
            Self::NotUnderstood => "Tushunmadim, qayta ayting. AI ulansa, bunday gaplarni ham tushunaman.",
            Self::AskAgain => "Tushunmadim, qayta ayting.",
            Self::WhenAsked => "Qachon?",
            Self::WhatToWrite => "Nima deb yozay?",
            Self::NoAnswer => "Nolga bo‘lib bo‘lmaydi.",
            Self::NotFound => "Topolmadim.",
            Self::NoPermission => "Bunga ruxsat berilmagan.",
            Self::Offline => "Internet yo‘q.",
            Self::AlarmSet => "Budilnik qo‘yildi.",
            Self::ReminderSet => "Eslataman.",
            Self::Noted => "Yozib qo‘ydim.",
            Self::AboutMe => "Men Veluna. Ilova ochaman, qo‘shiq qo‘yaman, hisoblayman, eslataman va xabar yozaman.",
            Self::SureToTurnOff => "Kompyuterni o‘chiraymi?",
            Self::SureToRestart => "Kompyuterni qayta yoqaymi?",
        }
    }
}

/// What is said, and what the island shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The recording to play; without one the text is read out, if anything
    /// can read it.
    pub line: Option<Line>,
    pub text: String,
}

impl From<Line> for Reply {
    fn from(line: Line) -> Self {
        Self { line: Some(line), text: line.text().to_owned() }
    }
}

fn told(line: Line, text: String) -> Reply {
    Reply { line: Some(line), text }
}

/// "ertaga 07:00 da", "10 daqiqadan keyin".
#[must_use]
pub fn moment(at: Moment) -> String {
    match at {
        Moment::After { seconds } => {
            let (hours, minutes, rest) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
            let parts: Vec<String> = [(hours, "soat"), (minutes, "daqiqa"), (rest, "soniya")]
                .iter()
                .filter(|(count, _)| *count > 0)
                .map(|(count, name)| format!("{count} {name}"))
                .collect();
            format!("{}dan keyin", parts.join(" "))
        }
        Moment::At { days, hour, minute } => {
            let clock = format!("{hour:02}:{minute:02} da");
            match days {
                0 => format!("bugun {clock}"),
                1 => format!("ertaga {clock}"),
                2 => format!("indinga {clock}"),
                days => format!("{days} kundan keyin {clock}"),
            }
        }
    }
}

/// What is asked before something others see, or the PC cannot take back.
/// `None` for all that just happens.
#[must_use]
pub fn question(intent: &Intent) -> Option<Reply> {
    let named = |app: Messenger| match app {
        Messenger::Telegram => "Telegram",
        Messenger::Whatsapp => "WhatsApp",
    };
    Some(match intent {
        Intent::Message { text, .. } if text.is_empty() => Line::WhatToWrite.into(),
        Intent::Message { app, who, text } => Reply {
            line: None,
            text: format!("{}: {who} ga “{text}” deb yozaymi?", named(*app)),
        },
        Intent::Call { app, who } => Reply {
            line: None,
            text: format!("{} orqali {who} ga qo‘ng‘iroq qilaymi?", named(*app)),
        },
        Intent::Power { restart: false } => Line::SureToTurnOff.into(),
        Intent::Power { restart: true } => Line::SureToRestart.into(),
        Intent::AskWhen { .. } => Line::WhenAsked.into(),
        _ => return None,
    })
}

/// What is said while it is done. `ai`: one is connected, so there is nothing
/// to offer.
#[must_use]
pub fn answer(intent: &Intent, ai: bool) -> Reply {
    match intent {
        Intent::Open { what } => told(Line::Opening, format!("{what} ochilyapti")),
        Intent::Close { what } => told(Line::Closing, format!("{what} yopilyapti")),
        Intent::Find { site, query } => {
            let place = match site {
                Site::Google => "Google",
                Site::Youtube => "YouTube",
                Site::Wikipedia => "Vikipediya",
                Site::Maps => "Xarita",
            };
            told(Line::Searching, format!("{place}: {query}"))
        }
        Intent::Play { query } if query.is_empty() => Line::Playing.into(),
        Intent::Play { query } => told(Line::Playing, query.clone()),
        Intent::Sum { shown, answer } => Reply { line: None, text: format!("{shown} = {answer}") },
        Intent::NoAnswer => Line::NoAnswer.into(),
        Intent::Alarm { at } => told(Line::AlarmSet, format!("Budilnik: {}", moment(*at))),
        Intent::Remind { at, what } if what.is_empty() => told(Line::ReminderSet, format!("Eslataman: {}", moment(*at))),
        Intent::Remind { at, what } => told(Line::ReminderSet, format!("{what}: {}", moment(*at))),
        Intent::Note { .. } => Line::Noted.into(),
        Intent::Volume { change } => level("Ovoz", *change),
        Intent::Brightness { change } => level("Yorug‘lik", *change),
        Intent::Switch { what, on } => {
            let name = match what {
                Radio::Wifi => "Wi-Fi",
                Radio::Bluetooth => "Bluetooth",
                Radio::Airplane => "Samolyot rejimi",
                Radio::NightLight => "Tungi yorug‘lik",
                Radio::Focus => "Bezovta qilma",
            };
            told(Line::Done, format!("{name} {}", if *on { "yoqildi" } else { "o‘chirildi" }))
        }
        Intent::Tell { what: Fact::Self_ } => Line::AboutMe.into(),
        Intent::Hello => Line::Hello.into(),
        Intent::Bye => Reply { line: None, text: "Xayr, charchamang!".into() },
        Intent::NewTalk => Reply { line: None, text: "Yangi suhbat. Eshityapman.".into() },
        Intent::Thanks => Line::Thanks.into(),
        Intent::Cancel | Intent::No => Line::Cancelled.into(),
        Intent::Unknown => if ai { Line::AskAgain } else { Line::NotUnderstood }.into(),
        _ => Line::Done.into(),
    }
}

fn level(what: &str, change: Change) -> Reply {
    let text = match change {
        Change::Up => format!("{what} oshirildi"),
        Change::Down => format!("{what} pasaytirildi"),
        Change::Off => format!("{what} o‘chirildi"),
        Change::On => format!("{what} yoqildi"),
        Change::To(share) => format!("{what}: {}%", numbers::show(f64::from(share))),
    };
    told(Line::Done, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_has_a_recording_of_its_own() {
        let mut files: Vec<_> = Line::ALL.iter().map(|line| line.file()).collect();
        files.sort_unstable();
        files.dedup();
        assert_eq!(files.len(), Line::ALL.len());
        assert!(files.iter().all(|file| file.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')));
    }

    #[test]
    fn others_are_never_written_to_or_called_without_asking() {
        let who = String::from("Aziz");
        let message = |text: &str| Intent::Message { app: Messenger::Telegram, who: who.clone(), text: text.into() };
        assert_eq!(question(&message("salom")).map(|q| q.text).as_deref(), Some("Telegram: Aziz ga “salom” deb yozaymi?"));
        assert_eq!(question(&message("")).and_then(|q| q.line), Some(Line::WhatToWrite));
        assert!(question(&Intent::Call { app: Messenger::Whatsapp, who }).is_some());
        assert!(question(&Intent::Power { restart: false }).is_some());
        assert_eq!(question(&Intent::Screenshot), None);
        assert_eq!(question(&Intent::Open { what: "telegram".into() }), None);
    }

    #[test]
    fn moments_are_said_as_people_say_them() {
        assert_eq!(moment(Moment::After { seconds: 5400 }), "1 soat 30 daqiqadan keyin");
        assert_eq!(moment(Moment::After { seconds: 30 }), "30 soniyadan keyin");
        assert_eq!(moment(Moment::At { days: 1, hour: 7, minute: 5 }), "ertaga 07:05 da");
    }

    #[test]
    fn an_ai_is_offered_only_while_there_is_none() {
        assert!(answer(&Intent::Unknown, false).text.contains("AI"));
        assert!(!answer(&Intent::Unknown, true).text.contains("AI"));
    }
}
