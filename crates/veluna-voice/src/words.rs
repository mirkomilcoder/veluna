//! Uzbek words evened out, so that one spelling is compared with one.
//!
//! The same word arrives as `qo'shiq`, `qoʻshiq`, `qo‘shiq`, `qoshiq` or
//! `қўшиқ`, and with endings that say its place in the sentence. What the
//! user meant as text (a message, a song) is kept as it came.

/// A word as it was heard, and as it is compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub raw: String,
    pub plain: String,
}

/// Endings that only place a word in the sentence, the longest first.
const ENDINGS: [&str; 22] = [
    "laringizdan", "laringizni", "ingizdan", "ingizni", "larning", "lardan", "larga", "larni",
    "imning", "imdan", "imga", "imni", "ning", "dagi", "dan", "ini", "iga", "ida", "ni", "ga",
    "da", "ka",
];

fn latin(letter: char) -> Option<&'static str> {
    Some(match letter {
        'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'ғ' => "g", 'д' => "d", 'е' => "e",
        'ё' => "yo", 'ж' => "j", 'з' => "z", 'и' => "i", 'й' => "y", 'к' => "k", 'қ' => "q",
        'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s",
        'т' => "t", 'у' => "u", 'ў' => "o", 'ф' => "f", 'х' => "x", 'ҳ' => "h", 'ц' => "ts",
        'ч' => "ch", 'ш' => "sh", 'щ' => "sh", 'ъ' | 'ь' => "", 'ы' => "i", 'э' => "e",
        'ю' => "yu", 'я' => "ya",
        _ => return None,
    })
}

/// Lowercase Latin without apostrophes.
#[must_use]
pub fn plain(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for letter in word.chars().flat_map(char::to_lowercase) {
        if let Some(latin) = latin(letter) {
            out.push_str(latin);
        } else if letter.is_alphanumeric() && !('\u{2b0}'..='\u{2ff}').contains(&letter) || matches!(letter, '+' | '*' | '/' | '%') {
            out.push(letter);
        }
    }
    out
}

/// The words of a sentence. A time or a number keeps its inside: `7:30`,
/// `2,5`; `5-ga` is two.
#[must_use]
pub fn split(sentence: &str) -> Vec<Word> {
    let mut words = Vec::new();
    for part in sentence.split(|c: char| c.is_whitespace() || matches!(c, '?' | '!' | ';' | '"' | '«' | '»')) {
        let part = part.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | '(' | ')'));
        let digits = part.starts_with(|c: char| c.is_ascii_digit());
        if digits && part.contains([':', '.', ',']) {
            // `7:30da`: the ending comes off, the number stays whole.
            let end = part
                .find(|c: char| !(c.is_ascii_digit() || matches!(c, ':' | '.' | ',')))
                .unwrap_or(part.len());
            words.push(Word { raw: part.to_owned(), plain: part[..end].to_owned() });
            continue;
        }
        if part == "-" {
            words.push(Word { raw: part.to_owned(), plain: "-".into() });
            continue;
        }
        for piece in part.split('-') {
            let even = plain(piece);
            if !even.is_empty() {
                words.push(Word { raw: piece.to_owned(), plain: even });
            }
        }
    }
    words
}

/// `word` without its ending, if what is left can still be a word.
#[must_use]
pub fn stem(word: &str) -> &str {
    ENDINGS
        .iter()
        .find_map(|ending| word.strip_suffix(ending).filter(|rest| rest.len() > 2))
        .unwrap_or(word)
}

/// How many letters have to change to get from one word to the other.
#[must_use]
pub fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = i;
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(corner + usize::from(x != y));
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// The same word, give or take what a recognizer mishears in a long one.
#[must_use]
pub fn alike(heard: &str, meant: &str) -> bool {
    let slip = match meant.chars().count() {
        0..=4 => 0,
        5..=7 => 1,
        _ => 2,
    };
    heard == meant || heard.len().abs_diff(meant.len()) <= slip && apart(heard, meant) <= slip
}

/// `word`, bare or with an ending, is one of `known`.
#[must_use]
pub fn is(word: &str, known: &[&str]) -> bool {
    known.iter().any(|known| *known == word || *known == stem(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_of_a_word_is_the_same_word() {
        for word in ["qo'shiq", "qo‘shiq", "qoʻshiq", "qoshiq", "QO’SHIQ", "қўшиқ"] {
            assert_eq!(plain(word), "qoshiq", "{word}");
        }
        assert_eq!(plain("Юлдуз"), "yulduz");
    }

    #[test]
    fn a_sentence_keeps_its_times_and_loses_its_marks() {
        let plain: Vec<_> = split("Ertaga, 7:30da «uyg'ot»! 5-ga").into_iter().map(|w| w.plain).collect();
        assert_eq!(plain, ["ertaga", "7:30", "uygot", "5", "ga"]);
        assert_eq!(split("Aziz'ga yoz")[0].raw, "Aziz'ga");
    }

    #[test]
    fn endings_come_off_and_short_words_stay() {
        assert_eq!(stem("telegramda"), "telegram");
        assert_eq!(stem("onamga"), "onam");
        assert_eq!(stem("ovozni"), "ovoz");
        assert_eq!(stem("uni"), "uni");
        assert!(is("youtubeda", &["youtube"]) && !is("yoz", &["youtube"]));
    }

    #[test]
    fn a_slip_is_forgiven_in_a_long_word_only() {
        assert!(alike("telegram", "telegram") && alike("teligram", "telegram"));
        assert!(alike("yutub", "yutub") && !alike("ot", "och"));
        assert_eq!(apart("", "abc"), 3);
        assert_eq!(apart("kitten", "sitting"), 3);
    }
}
