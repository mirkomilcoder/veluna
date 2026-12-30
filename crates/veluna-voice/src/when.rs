//! Moments as they are said: "ertaga ertalab yettida", "yetti yarimda",
//! "o'n minutdan keyin", "juma kuni soat 18:00 da".

use crate::{
    numbers::{self, Case},
    words::{Word, is, stem},
};

/// The clock when a sentence is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub hour: u32,
    pub minute: u32,
    /// Monday is 0.
    pub weekday: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    After {
        seconds: u32,
    },
    At {
        /// Days from today.
        days: u32,
        hour: u32,
        minute: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Morning,
    Noon,
    Evening,
    Night,
}

const DAYS: [&str; 7] = ["dushanba", "seshanba", "chorshanba", "payshanba", "juma", "shanba", "yakshanba"];
const LATER: [&str; 5] = ["keyin", "song", "soong", "otib", "otgach"];

fn part(word: &str) -> Option<Part> {
    Some(match word {
        "ertalab" | "tongda" | "saharda" | "azonda" => Part::Morning,
        "kunduzi" | "tushda" | "peshinda" | "tushdan" => Part::Noon,
        "kechqurun" | "kechki" | "kechasi" | "oqshom" | "shomda" => Part::Evening,
        "tunda" | "yarimtunda" => Part::Night,
        _ => return None,
    })
}

fn unit(word: &str) -> Option<u32> {
    if is(word, &["soat"]) {
        Some(3600)
    } else if is(word, &["minut", "minutga", "daqiqa", "minutli", "daqiqali", "minutlik", "daqiqalik"]) {
        Some(60)
    } else if is(word, &["sekund", "soniya"]) {
        Some(1)
    } else {
        None
    }
}

/// `7:30`, `7.30`, `19:05`.
fn clock(word: &str) -> Option<(u32, u32)> {
    let (hour, minute) = word.split_once([':', '.'])?;
    let (hour, minute) = (hour.parse().ok()?, (minute.len() == 2).then(|| minute.parse().ok())??);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// The moment in a sentence, and which of its words said it.
#[must_use]
pub fn find(words: &[Word], now: Now) -> Option<(When, Vec<usize>)> {
    after(words).or_else(|| at(words, now))
}

/// "bir soat yigirma minutdan keyin", "yarim soatdan so'ng", "5 minutga".
fn after(words: &[Word]) -> Option<(When, Vec<usize>)> {
    for start in 0..words.len() {
        let (mut seconds, mut at) = (0.0, start);
        while let Some(number) = numbers::read(&words[at..]) {
            let Some(size) = words.get(at + number.words).and_then(|w| unit(&w.plain)) else { break };
            seconds += number.value * f64::from(size);
            at += number.words + 1;
        }
        if at == start {
            continue;
        }
        // "soat 7 da" has the unit first and is a time of day.
        let later = words.get(at).is_some_and(|w| LATER.contains(&w.plain.as_str()));
        let long = words[at - 1].plain.ends_with("ga") || words[at - 1].plain.ends_with("li") || words[at - 1].plain.ends_with("lik");
        if (later || long) && (1.0..=7.0 * 86_400.0).contains(&seconds) {
            return Some((
                When::After { seconds: seconds.round() as u32 },
                (start..at + usize::from(later)).collect(),
            ));
        }
    }
    None
}

fn at(words: &[Word], now: Now) -> Option<(When, Vec<usize>)> {
    let mut used = Vec::new();
    let (mut days, mut half) = (None, None);
    for (index, word) in words.iter().enumerate() {
        let text = word.plain.as_str();
        let day = match text {
            "bugun" => Some(0),
            "ertaga" | "ertagalik" => Some(1),
            "indin" | "indinga" => Some(2),
            _ => DAYS.iter().position(|day| *day == text || *day == stem(text)).map(|day| {
                // Said on that day itself, the next one is meant.
                (day as u32 + 6 - now.weekday) % 7 + 1
            }),
        };
        if day.is_some() {
            days = day;
            used.push(index);
            if words.get(index + 1).is_some_and(|w| w.plain == "kuni") {
                used.push(index + 1);
            }
        } else if let Some(part) = part(text) {
            half = Some(part);
            used.push(index);
            if text == "tushdan" && words.get(index + 1).is_some_and(|w| w.plain == "keyin") {
                used.push(index + 1);
            }
        }
    }
    let mut time = None;
    for (index, word) in words.iter().enumerate() {
        let said = index > 0 && is(&words[index - 1].plain, &["soat"]);
        if let Some(found) = clock(&word.plain) {
            time = Some((found, false));
            used.extend(said.then(|| index - 1));
            used.push(index);
            if words.get(index + 1).is_some_and(|w| matches!(w.plain.as_str(), "da" | "ga")) {
                used.push(index + 1);
            }
            break;
        }
        let Some(number) = numbers::read(&words[index..]) else { continue };
        let next = words.get(index + number.words).map(|w| w.plain.as_str());
        // A number is a time after "soat", or with "-da" once a day or a part
        // of it was said: "ertaga yettida".
        let placed = matches!(number.case, Case::At | Case::To) && (days.is_some() || half.is_some());
        if !(said || placed) || next.and_then(unit).is_some() && !said {
            continue;
        }
        let hour = number.value.trunc();
        if !(0.0..24.0).contains(&hour) {
            continue;
        }
        let mut minute = (number.value.fract() * 60.0).round() as u32;
        used.extend(said.then(|| index - 1));
        used.extend(index..index + number.words);
        // "soat yetti-yu o'ttizda", "soat 7 dan 20 minut o'tganda".
        let rest = index + number.words;
        if minute == 0
            && let Some(more) = words.get(rest..).and_then(numbers::read)
            && matches!(more.case, Case::At | Case::To)
            && (1.0..60.0).contains(&more.value)
        {
            minute = more.value as u32;
            used.extend(rest..rest + more.words);
        }
        time = Some(((hour as u32, minute), true));
        break;
    }
    let ((mut hour, minute), open) = match time {
        Some(time) => time,
        // "ertaga ertalab" is a moment too.
        None => {
            let hour = match half? {
                Part::Morning => 8,
                Part::Noon => 13,
                Part::Evening => 19,
                Part::Night => 23,
            };
            ((hour, 0), false)
        }
    };
    match half {
        Some(Part::Morning) | None => {}
        Some(Part::Noon) if hour < 7 => hour += 12,
        Some(Part::Evening) if (4..12).contains(&hour) => hour += 12,
        Some(Part::Evening | Part::Night) if hour == 12 => hour = 0,
        Some(Part::Night) if (9..12).contains(&hour) => hour += 12,
        Some(_) => {}
    }
    let past = |hour: u32| (hour, minute) <= (now.hour, now.minute);
    let days = if let Some(days) = days {
        if open && half.is_none() {
            // Nobody says five in the morning without saying so.
            if days == 0 && past(hour) && hour < 12 || (1..6).contains(&hour) {
                hour += 12;
            }
        }
        days
    } else {
        // The next time the clock shows it: seven is this evening or
        // tomorrow morning, whichever comes first.
        if open && half.is_none() && hour < 12 && past(hour) && !past(hour + 12) {
            hour += 12;
        }
        u32::from(past(hour))
    };
    used.sort_unstable();
    used.dedup();
    Some((When::At { days, hour, minute }, used))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::split;

    /// Wednesday, a quarter past three in the afternoon.
    const NOW: Now = Now { hour: 15, minute: 15, weekday: 2 };

    fn when(text: &str) -> Option<When> {
        find(&split(text), NOW).map(|(when, _)| when)
    }

    fn at(days: u32, hour: u32, minute: u32) -> Option<When> {
        Some(When::At { days, hour, minute })
    }

    #[test]
    fn times_of_day_are_the_next_ones_meant() {
        for (text, meant) in [
            ("soat 7 da uyg'ot", at(0, 19, 0)),
            ("soat uchda", at(1, 3, 0)),
            ("ertaga soat 7 da", at(1, 7, 0)),
            ("ertaga ertalab yettida", at(1, 7, 0)),
            ("ertaga yetti yarimda", at(1, 7, 30)),
            ("kechqurun sakkizda", at(0, 20, 0)),
            ("kechqurun soat 9 yarimda", at(0, 21, 30)),
            ("ertaga soat 3 da uchrashuv", at(1, 15, 0)),
            ("bugun soat 18:30 da", at(0, 18, 30)),
            ("7:30 da uyg'ot", at(1, 7, 30)),
            ("juma kuni soat o'nda", at(2, 10, 0)),
            ("chorshanba kuni soat o'nda", at(7, 10, 0)),
            ("soat o'n sakkizda", at(0, 18, 0)),
            ("soat yetti o'ttizda", at(0, 19, 30)),
            ("ertaga ertalab", at(1, 8, 0)),
            ("tunda soat 12 da", at(1, 0, 0)),
        ] {
            assert_eq!(when(text), meant, "{text}");
        }
    }

    #[test]
    fn a_while_is_counted_from_now() {
        for (text, seconds) in [
            ("o'n minutdan keyin eslat", 600),
            ("yarim soatdan keyin", 1800),
            ("bir soat yigirma daqiqadan so'ng", 4800),
            ("5 minutga taymer qo'y", 300),
            ("ikki yarim soatdan keyin", 9000),
            ("30 soniyadan keyin", 30),
        ] {
            assert_eq!(when(text), Some(When::After { seconds }), "{text}");
        }
    }

    #[test]
    fn numbers_that_are_no_time_are_left_alone() {
        for text in ["ovozni 50 ga qo'y", "beshga oltini qo'sh", "azizga yoz", "soat necha"] {
            assert_eq!(when(text), None, "{text}");
        }
    }

    #[test]
    fn the_words_of_the_moment_are_told_apart_from_the_rest() {
        let words = split("ertaga soat 9 da onamga telefon qilishni eslat");
        let used = find(&words, NOW).map(|(_, used)| used);
        assert_eq!(used, Some(vec![0, 1, 2, 3]));
    }
}
