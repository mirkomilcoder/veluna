//! How Veluna is called, and what is said when that is set up.
//!
//! Its name is known by its sound ([`crate::spot`]); what stands around the
//! name comes from the recognizer, in words.

use serde::{Deserialize, Serialize};

use crate::{
    spot::{LIKELY, SURE},
    words::{apart, split},
};

/// What was learned of its owner's way to say the name.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// This sure, it is called.
    pub bar: f32,
}

impl Default for Call {
    fn default() -> Self {
        Self { bar: SURE }
    }
}

impl Call {
    /// From how surely the name was heard in each lesson: somebody who says
    /// it in a way of their own is listened to more willingly.
    #[must_use]
    pub fn learn(heard: &[f32]) -> Self {
        let mut heard = heard.to_vec();
        heard.sort_unstable_by(f32::total_cmp);
        // The worst one may have been a cough.
        let usual = heard.get(1).or(heard.first()).copied().unwrap_or(SURE);
        Self { bar: (usual * 0.85).clamp(LIKELY + 0.15, SURE) }
    }
}

/// What is said when the voice is set up: never the same twice, as it will be
/// called later.
#[derive(Clone, Copy, Debug)]
pub struct Lesson {
    pub say: &'static str,
    before: &'static str,
    after: &'static str,
}

pub const LESSONS: [Lesson; 5] = [
    Lesson { say: "Veluna", before: "", after: "" },
    Lesson { say: "Salom Veluna", before: "salom", after: "" },
    Lesson { say: "Veluna, soat necha?", before: "", after: "soatnecha" },
    Lesson { say: "Veluna, YouTube’ni och", before: "", after: "yutubnioch" },
    Lesson { say: "YouTube’ni och, Veluna", before: "yutubnioch", after: "" },
];

impl Lesson {
    /// Whether this is what was said before the name and after it. Said a
    /// second time (`again`), about as much is enough: some voices are written
    /// down badly every time, and it is the voice that is learned.
    #[must_use]
    pub fn fits(&self, before: &str, after: &str, again: bool) -> bool {
        let near = |heard: &str, wanted: &str| {
            let heard = joined(heard);
            if wanted.is_empty() {
                // A word heard into the room's noise is no other sentence.
                return heard.chars().count() < 9 && !is_greeting(&heard);
            }
            if again && (wanted.len()..wanted.len() * 2).contains(&(heard.chars().count() * 5 / 3)) {
                return true;
            }
            // Somewhere in it: a breath and the end of the name are around it.
            let letters: Vec<char> = heard.chars().collect();
            let width = wanted.chars().count().min(letters.len());
            (0..=letters.len() - width)
                .map(|at| apart(&letters[at..at + width].iter().collect::<String>(), wanted))
                .min()
                // Longer ones are heard worse, and are less like anything else.
                .is_some_and(|slips| slips * 10 <= wanted.chars().count() * if wanted.len() > 6 { 7 } else { 6 })
        };
        near(before, self.before) && near(after, self.after)
    }
}

fn is_greeting(heard: &str) -> bool {
    heard.contains("salom")
}

fn joined(text: &str) -> String {
    split(text).iter().map(|word| word.plain.as_str()).collect()
}

/// The words after the name, without the end of the name itself, which is
/// heard as a word of its own: "na telegramni och".
#[must_use]
pub fn after_name(words: &str) -> &str {
    let words = words.trim();
    match words.split_once(' ') {
        Some((first, rest)) if first.chars().count() <= 2 => rest,
        None if words.chars().filter(|letter| letter.is_alphabetic()).count() < 4 => "",
        _ => words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_is_told_from_another_sentence() {
        let [name, salom, time, first, last] = LESSONS;
        assert!(name.fits("", "", false) && name.fits("hey", "na", false));
        assert!(!name.fits("salom", "", false), "another greeting");
        assert!(!name.fits("", "telegramni och", false), "more than was asked for");
        assert!(salom.fits("salom", "", false) && salom.fits("assalom", "", false) && salom.fits("salon", "", false));
        assert!(!salom.fits("hey", "", false) && !salom.fits("", "", false));
        assert!(time.fits("", "soat necha", false) && time.fits("", "na soat nechi", false));
        assert!(!time.fits("", "", false) && !time.fits("", "yutubni och", false));
        assert!(first.fits("xebey", "yutuqni och", false) && first.fits("", "na yutub ni och", false));
        assert!(!first.fits("", "", false) && !first.fits("", "bugun havo qanday", false));
        assert!(!first.fits("", "to'pni rivoj", false) && first.fits("", "to'pni rivoj", true), "heard badly");
        assert!(!first.fits("", "", true) && !salom.fits("", "", true));
        assert!(last.fits("yutuqning ochish", "", false) && last.fits("yutubni och", "la", false));
        assert!(!last.fits("ertaga boraman", "", false) && !last.fits("", "", false));
    }

    #[test]
    fn an_own_way_to_say_it_lowers_the_bar_a_little() {
        assert_eq!(Call::learn(&[0.99, 0.98, 0.97, 0.99, 0.2]).bar, SURE);
        let odd = Call::learn(&[0.6, 0.7, 0.8, 0.65, 0.9]).bar;
        assert!((0.5..0.6).contains(&odd), "{odd}");
        assert_eq!(Call::learn(&[0.36, 0.36]).bar, LIKELY + 0.15);
        assert_eq!(Call::learn(&[]).bar, Call::default().bar.min(SURE * 0.85));
    }

    #[test]
    fn the_end_of_the_name_is_no_word() {
        for (heard, rest) in [
            ("na telegramni och", "telegramni och"),
            ("telegramni och", "telegramni och"),
            ("och", ""),
            ("na", ""),
            ("", ""),
            ("soat necha", "soat necha"),
        ] {
            assert_eq!(after_name(heard), rest, "{heard}");
        }
    }
}
