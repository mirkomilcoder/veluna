//! Whether Veluna was called.
//!
//! "Veluna" is in no recognizer's dictionary, so it comes back as whatever
//! ordinary words sound nearest: "bel una", "ve luna". What it comes back as
//! for this person is learned when the voice is set up, by saying it a few
//! times, and compared without the spaces.

use serde::{Deserialize, Serialize};

use crate::words::{apart, plain, split};

/// What everybody's "hey Veluna" may look like before anything is learned.
const COMMON: [&str; 6] = ["heyveluna", "eyveluna", "heyvelina", "heybeluna", "hayveluna", "xeyveluna"];
/// What its name is called with; "hey" is what it is taught with.
const GREETS: [&str; 10] = ["hey", "hay", "xey", "ey", "hoy", "hoo", "salom", "assalom", "och", "xop"];
const NAMES: [&str; 3] = ["veluna", "velina", "beluna"];
/// Share of the letters that may differ. More, and ordinary talk wakes it.
const SLIP: f32 = 0.23;
/// Shorter than this, half of everything said is like it.
const SHORTEST: usize = 7;

/// What is said when the voice is set up: never the same twice, as it will be
/// called later. The name is found between what stands around it.
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    pub say: &'static str,
    before: &'static str,
    after: &'static str,
}

pub const LESSONS: [Lesson; 5] = [
    Lesson { say: "Hey Veluna", before: "hey", after: "" },
    Lesson { say: "Salom Veluna", before: "salom", after: "" },
    Lesson { say: "Veluna, och", before: "", after: "och" },
    Lesson { say: "Hey Veluna, YouTube’ni och", before: "hey", after: "yutubnioch" },
    Lesson { say: "YouTube’ni och, Veluna", before: "yutubnioch", after: "" },
];

/// How much of a lesson was said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// Not all of it yet.
    Part,
    Whole,
    /// Something longer: talk that is not for it.
    Other,
}

impl Lesson {
    #[must_use]
    pub fn told(&self, heard: &str) -> Told {
        let want = self.before.len() + NAMES[0].len() + self.after.len();
        let got = joined(heard).chars().count();
        if got * 10 < want * 7 {
            Told::Part
        } else if got * 10 > want * 18 {
            Told::Other
        } else {
            Told::Whole
        }
    }

    /// What its name was heard as here.
    fn name(&self, heard: &str) -> Option<String> {
        let letters: Vec<char> = joined(heard).chars().collect();
        let text = |from: usize, to: usize| letters[from..to].iter().collect::<String>();
        let from = (0..=letters.len()).min_by_key(|&to| apart(&text(0, to), self.before))?;
        let to = (from..=letters.len()).rev().min_by_key(|&at| apart(&text(at, letters.len()), self.after))?;
        (4..=9).contains(&(to - from)).then(|| text(from, to))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    learned: Vec<String>,
}

impl Call {
    /// From what was heard at each of the [`LESSONS`]. `None` when that says
    /// nothing certain: too short, or every time something else.
    #[must_use]
    pub fn learn(heard: &[String]) -> Option<Self> {
        let forms: Vec<String> = heard
            .iter()
            .map(|text| joined(text))
            .filter(|text| (SHORTEST..24).contains(&text.chars().count()))
            .collect();
        // A form counts when another time sounded like it.
        let mut learned: Vec<String> = forms
            .iter()
            .enumerate()
            .filter(|(at, form)| {
                forms.iter().enumerate().any(|(other, near)| other != *at && slip(form, near) <= SLIP * 1.6)
            })
            .map(|(_, form)| form.clone())
            .collect();
        // Its name counts when it was heard like that twice, or is near to how
        // it is written.
        let names: Vec<String> = LESSONS.iter().zip(heard).filter_map(|(lesson, text)| lesson.name(text)).collect();
        learned.extend(
            names
                .iter()
                .enumerate()
                .filter(|(at, name)| {
                    names.iter().enumerate().any(|(other, near)| other != *at && slip(name, near) <= SLIP * 1.6)
                        || NAMES.iter().any(|near| slip(name, near) <= SLIP * 1.6)
                })
                .map(|(_, name)| format!("hey{name}"))
                .filter(|form| form.chars().count() >= SHORTEST),
        );
        learned.sort_unstable();
        learned.dedup();
        (!learned.is_empty()).then_some(Self { learned })
    }

    /// Where the command begins when the sentence calls Veluna first: the
    /// rest of the words, or nothing yet.
    #[must_use]
    pub fn hear<'a>(&self, sentence: &'a str) -> Option<&'a str> {
        let spans = spans(sentence);
        // The call is the first few words, whatever they were split into.
        (1..=spans.len().min(5)).find_map(|count| {
            let end = spans[count - 1].1;
            let start = joined(&sentence[spans[0].0..end]);
            self.is_call(&start).then(|| sentence[end..].trim_start_matches([' ', ',', '.', '!']))
        })
    }

    /// What was said before its name when the sentence ends with it:
    /// "YouTube'ni och, Veluna".
    #[must_use]
    pub fn hear_last<'a>(&self, sentence: &'a str) -> Option<&'a str> {
        let spans = spans(sentence);
        (1..=spans.len().saturating_sub(1).min(3)).find_map(|count| {
            let start = spans[spans.len() - count].0;
            self.is_name(&joined(&sentence[start..])).then(|| sentence[..start].trim_end_matches([' ', ',', '.', '!']))
        })
    }

    /// Strictly: it is short, and much is like it.
    fn is_name(&self, name: &str) -> bool {
        name.chars().count() >= SHORTEST - 2 && self.names().any(|own| slip(name, own) <= SLIP * 0.8)
    }

    fn is_call(&self, text: &str) -> bool {
        if text.chars().count() < SHORTEST {
            return false;
        }
        if self.learned.iter().map(String::as_str).chain(COMMON).any(|form| slip(text, form) <= SLIP) {
            return true;
        }
        // "Salom Veluna", "och Veluna", "Veluna och": the greeting has to be
        // just that, or half of all talk would be one.
        let is_name = |name: &str| self.is_name(name);
        GREETS.iter().filter_map(|greet| text.strip_prefix(greet)).any(is_name) || text.strip_suffix("och").is_some_and(is_name)
    }

    /// Its name alone, as it is heard from its owner.
    fn names(&self) -> impl Iterator<Item = &str> {
        self.learned
            .iter()
            .filter_map(|form| GREETS[..4].iter().find_map(|greet| form.strip_prefix(greet)))
            .filter(|name| name.chars().count() >= SHORTEST - 2)
            .chain(NAMES)
    }
}

fn joined(text: &str) -> String {
    split(text).iter().map(|word| word.plain.as_str()).collect()
}

fn slip(a: &str, b: &str) -> f32 {
    let longer = a.chars().count().max(b.chars().count()).max(1);
    apart(a, b) as f32 / longer as f32
}

/// The words' places in the sentence, in bytes.
fn spans(sentence: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (at, letter) in sentence.char_indices().chain([(sentence.len(), ' ')]) {
        match (letter.is_whitespace() || letter == ',', start) {
            (false, None) => start = Some(at),
            (true, Some(from)) => {
                if !plain(&sentence[from..at]).is_empty() {
                    spans.push((from, at));
                }
                start = None;
            }
            _ => {}
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_called_however_it_is_written() {
        let call = Call::default();
        for (text, rest) in [
            ("Hey Veluna, telegramni och", "telegramni och"),
            ("hey veluna", ""),
            ("xey veluna ovozni pasaytir", "ovozni pasaytir"),
            ("hey ve luna soat necha", "soat necha"),
            ("hey bel una soat necha", "soat necha"),
            ("salom veluna", ""),
            ("och veluna", ""),
            ("veluna och", ""),
            ("assalom veluna bugun havo qanday", "bugun havo qanday"),
        ] {
            assert_eq!(call.hear(text), Some(rest), "{text}");
        }
    }

    #[test]
    fn ordinary_talk_does_not_wake_it() {
        let call = Call::learn(&["hey bel una".into(), "hay bel una".into(), "hey vel una".into()]).unwrap_or_default();
        for text in [
            "hey aziz bu yoqqa kel", "bugun havo yaxshi ekan", "hey bola nima qilyapsan", "veluna haqida gapirdim",
            "u yerda oluna boshladi", "salom velosipedni och", "och qoldim nonushta bormi", "salom aziz", "telefonni olib kel", "hey", "",
        ] {
            assert_eq!(call.hear(text), None, "{text}");
        }
    }

    #[test]
    fn its_name_may_come_last() {
        let call = Call::default();
        for (text, before) in [
            ("yutubni och veluna", Some("yutubni och")),
            ("YouTube'ni och, Veluna", Some("YouTube'ni och")),
            ("ovozni pasaytir ve luna", Some("ovozni pasaytir")),
            ("veluna", None),
            ("yutubni och", None),
            ("men velunani yozyapman", None),
        ] {
            assert_eq!(call.hear_last(text), before, "{text}");
        }
    }

    #[test]
    fn the_name_is_found_in_every_lesson() {
        let heard = ["hey bel una", "salom bel una", "bel una och", "ey bel una yu tub ni och", "yutub ni och bel una"];
        for (lesson, text) in LESSONS.iter().zip(heard) {
            assert_eq!(lesson.name(text).as_deref(), Some("beluna"), "{text}");
            assert_eq!(lesson.told(text), Told::Whole, "{text}");
            assert_eq!(lesson.told(lesson.say), Told::Whole, "{}", lesson.say);
        }
        // A breath after the name, and after the command.
        assert_eq!(LESSONS[3].told("hey veluna"), Told::Part);
        assert_eq!(LESSONS[4].told("yutubni och"), Told::Part);
        assert_eq!(LESSONS[0].told("bugun ertalab bozorga borib keldim"), Told::Other);
        // A name nobody would guess, heard alike.
        let odd = ["hey bir lola", "salom bir lola", "bir lola och", "hey bir lola yutubni och", "yutubni och bir lola"];
        let call = Call::learn(&odd.map(String::from)).unwrap_or_default();
        assert_eq!(call.hear("salom bir lola"), Some(""));
        assert_eq!(call.hear("hey bir lola musiqa qo'y"), Some("musiqa qo'y"));
        assert_eq!(call.hear_last("musiqa qo'y bir lola"), Some("musiqa qo'y"));
        assert_eq!(call.hear("bugun havo yaxshi ekan"), None);
        // The same words each time do as well.
        assert!(Call::learn(&["hey vel una"; 5].map(String::from)).is_some());
    }

    #[test]
    fn its_owners_way_of_saying_it_is_learned() {
        let heard: Vec<String> = ["hey bir lola", "hey bir lola", "men uyga ketdim"].map(String::from).into();
        let call = Call::learn(&heard).unwrap_or_default();
        assert_eq!(call.learned, ["heybirlola"]);
        assert_eq!(call.hear("hey bir lola musiqa qo'y"), Some("musiqa qo'y"));
        assert_eq!(Call::default().hear("hey bir lola musiqa qo'y"), None);
        // Nothing alike, or nothing at all.
        assert_eq!(Call::learn(&["olma".into(), "bugun".into()]), None);
        assert_eq!(Call::learn(&["kitob olib kel".into(), "ertaga boraman".into()]), None);
        assert_eq!(Call::learn(&[]), None);
    }
}
