//! Numbers as they are said: "bir ming uch yuz qirq ikki", "yetti yarim",
//! "2,5", "yuzga".

use crate::words::Word;

/// A number in a sentence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub value: f64,
    /// How many words it took.
    pub words: usize,
    /// What its ending says of its part in the sentence.
    pub case: Case,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Case {
    #[default]
    Bare,
    /// `-ga`: to it, by it.
    To,
    /// `-ni`: it.
    It,
    /// `-dan`: from it.
    From,
    /// `-ning`: of it.
    Of,
    /// `-da`: at it.
    At,
}

const SMALL: [(&str, u32); 19] = [
    ("nol", 0), ("bir", 1), ("ikki", 2), ("uch", 3), ("tort", 4), ("besh", 5), ("olti", 6),
    ("yetti", 7), ("sakkiz", 8), ("toqqiz", 9), ("on", 10), ("yigirma", 20), ("ottiz", 30),
    ("qirq", 40), ("ellik", 50), ("oltmish", 60), ("yetmish", 70), ("sakson", 80), ("toqson", 90),
];
const LARGE: [(&str, f64); 6] = [
    ("yuz", 1e2), ("ming", 1e3), ("million", 1e6), ("milion", 1e6), ("mln", 1e6), ("milliard", 1e9),
];
const CASES: [(&str, Case); 12] = [
    ("tadan", Case::From), ("taga", Case::To), ("tani", Case::It), ("tasi", Case::Bare),
    ("ning", Case::Of), ("dan", Case::From), ("ga", Case::To), ("ka", Case::To), ("qa", Case::To),
    ("ni", Case::It), ("da", Case::At), ("ta", Case::Bare),
];

#[derive(Clone, Copy)]
enum Piece {
    Small(u32),
    Large(f64),
    Digits(f64),
    Half,
}

fn bare(word: &str) -> Option<Piece> {
    if let Some((_, value)) = SMALL.iter().find(|(name, _)| *name == word) {
        return Some(Piece::Small(*value));
    }
    if let Some((_, value)) = LARGE.iter().find(|(name, _)| *name == word) {
        return Some(Piece::Large(*value));
    }
    if word == "yarim" {
        return Some(Piece::Half);
    }
    let digits = word.starts_with(|c: char| c.is_ascii_digit())
        && word.bytes().all(|b| b.is_ascii_digit() || matches!(b, b',' | b'.'));
    // `7.30` is a time and `1.000.000` a style of its own: not guessed at.
    (digits && word.matches([',', '.']).count() < 2)
        .then(|| word.replace(',', ".").parse().ok().map(Piece::Digits))
        .flatten()
}

/// A word that is a number or part of one, and what its ending says.
fn piece(word: &str) -> Option<(Piece, Case)> {
    if let Some(piece) = bare(word) {
        return Some((piece, Case::Bare));
    }
    CASES.iter().find_map(|(ending, case)| {
        let rest = word.strip_suffix(ending)?;
        bare(rest).map(|piece| (piece, *case))
    })
}

/// The number `words` begins with.
#[must_use]
pub fn read(words: &[Word]) -> Option<Number> {
    let (mut whole, mut part, mut used) = (0.0, 0.0f64, 0);
    let mut case = Case::Bare;
    // The size of what was said last: "yigirma besh" goes down, "besh
    // yigirma" is two numbers.
    let mut last = f64::INFINITY;
    for word in words {
        let Some((piece, ending)) = piece(&word.plain) else { break };
        match piece {
            Piece::Small(value) => {
                let value = f64::from(value);
                let fits = if value >= 10.0 { last >= 100.0 } else { last >= 10.0 };
                if !fits || used > 0 && value == 0.0 {
                    break;
                }
                part += value;
                last = if value >= 10.0 { 10.0 } else { 1.0 };
            }
            Piece::Large(size) => {
                if size == 100.0 {
                    // "yuz" alone is a hundred, "uch yuz" three.
                    let ones = part % 10.0;
                    let tens = part - ones;
                    if tens > 0.0 {
                        break;
                    }
                    part = if ones == 0.0 { 100.0 } else { ones * 100.0 };
                    last = 100.0;
                } else {
                    whole += if part == 0.0 { size } else { part * size };
                    part = 0.0;
                    last = f64::INFINITY;
                }
            }
            Piece::Digits(value) => {
                if part != 0.0 || used > 0 && last.is_finite() {
                    break;
                }
                part = value;
                // Only a large word may follow: "5 ming".
                last = 0.0;
            }
            Piece::Half => {
                // "yetti yarim"; "yarim" alone is half of what follows.
                whole += part + 0.5;
                part = 0.0;
                used += 1;
                case = ending;
                break;
            }
        }
        used += 1;
        case = ending;
        if ending != Case::Bare {
            break;
        }
    }
    if used == 0 {
        return None;
    }
    // "5 ga" with the ending apart.
    if case == Case::Bare
        && let Some(next) = words.get(used)
        && let Some((_, apart)) = CASES.iter().find(|(ending, _)| *ending == next.plain)
    {
        return Some(Number { value: whole + part, words: used + 1, case: *apart });
    }
    Some(Number { value: whole + part, words: used, case })
}

/// As it is shown: no more digits than there are, thousands apart.
#[must_use]
pub fn show(value: f64) -> String {
    let rounded = (value * 1e6).round() / 1e6;
    let text = format!("{}", rounded.abs());
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let mut spaced = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 && whole.len() > 4 {
            spaced.push('\u{a0}');
        }
        spaced.push(digit);
    }
    let sign = if rounded < 0.0 { "-" } else { "" };
    if rest.is_empty() { format!("{sign}{spaced}") } else { format!("{sign}{spaced},{rest}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::split;

    fn number(text: &str) -> Option<(f64, usize)> {
        read(&split(text)).map(|n| (n.value, n.words))
    }

    #[test]
    fn numbers_are_read_as_they_are_said() {
        for (text, value, words) in [
            ("besh", 5.0, 1),
            ("yigirma besh", 25.0, 2),
            ("yuz", 100.0, 1),
            ("uch yuz qirq ikki", 342.0, 4),
            ("ming", 1000.0, 1),
            ("bir ming to'qqiz yuz to'qson bir", 1991.0, 6),
            ("ikki yuz ellik ming", 250_000.0, 4),
            ("ikki million uch yuz ming besh", 2_300_005.0, 6),
            ("yetti yarim", 7.5, 2),
            ("5 ming", 5000.0, 2),
            ("2,5", 2.5, 1),
            ("besh yigirma", 5.0, 1),
            ("o'n o'n", 10.0, 1),
        ] {
            assert_eq!(number(text), Some((value, words)), "{text}");
        }
        for text in ["olma", "", "onam", "uchun", "birga olib kel"] {
            let read = number(text);
            assert!(read.is_none() || text.starts_with("birga"), "{text}: {read:?}");
        }
    }

    #[test]
    fn the_ending_tells_its_part() {
        for (text, value, case) in [
            ("yigirma beshga", 25.0, Case::To),
            ("yuzdan", 100.0, Case::From),
            ("12 ni", 12.0, Case::It),
            ("ikki yuzning", 200.0, Case::Of),
            ("yettida", 7.0, Case::At),
            ("beshta", 5.0, Case::Bare),
        ] {
            let read = read(&split(text)).map(|n| (n.value, n.case));
            assert_eq!(read, Some((value, case)), "{text}");
        }
    }

    #[test]
    fn shown_numbers_are_easy_to_read() {
        assert_eq!(show(1000.0), "1000");
        assert_eq!(show(1_250_000.0), "1\u{a0}250\u{a0}000");
        assert_eq!(show(-2.5), "-2,5");
        assert_eq!(show(0.1 + 0.2), "0,3");
    }
}
