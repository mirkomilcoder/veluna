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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    learned: Vec<String>,
}

impl Call {
    /// From what was heard each time it was said. `None` when that says
    /// nothing certain: too short, or every time something else.
    #[must_use]
    pub fn learn(heard: &[String]) -> Option<Self> {
        let forms: Vec<String> = heard
            .iter()
            .map(|text| joined(text))
            .filter(|text| text.chars().count() >= SHORTEST)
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
        learned.sort_unstable();
        learned.dedup();
        (!learned.is_empty() && learned.iter().all(|form| form.chars().count() < 24)).then_some(Self { learned })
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

    fn is_call(&self, text: &str) -> bool {
        if text.chars().count() < SHORTEST {
            return false;
        }
        if self.learned.iter().map(String::as_str).chain(COMMON).any(|form| slip(text, form) <= SLIP) {
            return true;
        }
        // "Salom Veluna", "och Veluna", "Veluna och": the greeting has to be
        // just that, or half of all talk would be one.
        let is_name = |name: &str| {
            name.chars().count() >= SHORTEST - 2 && self.names().any(|own| slip(name, own) <= SLIP * 0.8)
        };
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
