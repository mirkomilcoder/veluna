//! What is written, as it is said: numbers, times and signs become words, and
//! the words become the sounds a voice was taught with.
//!
//! The table of sounds (`uz.json`) is the one the voice is trained with
//! (`tools/ovoz_orgatish.py`): a letter or two, one sound, the longest first.
//! The numbers of the sounds are Piper's, so that a voice can start from one
//! that already speaks.

use std::{collections::HashMap, sync::OnceLock};

use serde::Deserialize;

#[derive(Deserialize)]
struct Table {
    graphemes: HashMap<String, String>,
}

fn table() -> &'static HashMap<String, String> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str::<Table>(include_str!("uz.json")).map_or_else(|_| HashMap::new(), |table| table.graphemes)
    })
}

/// The number a sound has in a voice.
fn id(sound: char) -> Option<i64> {
    Some(match sound {
        ' ' => 3, '!' => 4, ',' => 8, '.' => 10, ':' => 11, ';' => 12, '?' => 13,
        'a' => 14, 'b' => 15, 'd' => 17, 'e' => 18, 'f' => 19, 'h' => 20, 'j' => 22, 'k' => 23, 'l' => 24,
        'm' => 25, 'n' => 26, 'o' => 27, 'p' => 28, 'q' => 29, 'r' => 30, 's' => 31, 't' => 32, 'u' => 33,
        'v' => 34, 'z' => 38, 'ŋ' => 44, 'ɒ' => 52, 'ɡ' => 66, 'ɪ' => 74, 'ʁ' => 94, 'ʃ' => 96, 'ʒ' => 108,
        'ː' => 122, 'χ' => 127,
        _ => return None,
    })
}

const ONES: [&str; 10] = ["nol", "bir", "ikki", "uch", "to'rt", "besh", "olti", "yetti", "sakkiz", "to'qqiz"];
const TENS: [&str; 10] = ["", "o'n", "yigirma", "o'ttiz", "qirq", "ellik", "oltmish", "yetmish", "sakson", "to'qson"];

/// A whole number in words.
#[must_use]
pub fn number(value: u64) -> String {
    if value == 0 {
        return ONES[0].into();
    }
    let mut words = Vec::new();
    let mut rest = value;
    for (size, name) in [(1_000_000_000, "milliard"), (1_000_000, "million"), (1000, "ming")] {
        let count = rest / size;
        if count > 0 {
            // "ming", not "bir ming".
            if count > 1 || size > 1000 {
                words.push(number(count));
            }
            words.push(name.into());
        }
        rest %= size;
    }
    if rest >= 100 {
        if rest >= 200 {
            words.push(ONES[(rest / 100) as usize].into());
        }
        words.push("yuz".into());
        rest %= 100;
    }
    if rest >= 10 {
        words.push(TENS[(rest / 10) as usize].into());
    }
    if rest % 10 > 0 {
        words.push(ONES[(rest % 10) as usize].into());
    }
    words.join(" ")
}

fn digits(text: &str) -> String {
    // Longer than anybody says as one number: digit by digit.
    if text.len() > 12 || text.len() > 1 && text.starts_with('0') {
        let each: Vec<&str> = text.bytes().map(|digit| ONES[usize::from(digit - b'0')]).collect();
        return each.join(" ");
    }
    text.parse().map_or_else(|_| String::new(), number)
}

/// Said otherwise than it is written.
const NAMES: [(&str, &str); 22] = [
    ("ai", "ey ay"), ("pdf", "pi di ef"), ("usb", "yu es bi"), ("wi-fi", "vay fay"), ("wifi", "vay fay"),
    ("youtube", "yutub"), ("chrome", "xrom"), ("google", "gugl"), ("whatsapp", "vatsap"), ("github", "githab"),
    ("code", "kod"), ("visual", "vijual"), ("studio", "studio"), ("office", "ofis"), ("windows", "vindovs"),
    ("bluetooth", "blutus"), ("excel", "eksel"), ("word", "vord"), ("photoshop", "fotoshop"), ("edge", "ej"),
    ("vs", "vi es"), ("gmail", "jimeyl"),
];

/// The text with nothing in it but words and pauses.
#[must_use]
pub fn spelled(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let even: String = text
        .chars()
        .map(|c| match c {
            '’' | '‘' | 'ʻ' | 'ʼ' | '`' | '´' => '\'',
            '“' | '”' | '"' | '«' | '»' | '(' | ')' | '*' | '_' => ' ',
            '–' | '—' | '…' | '\n' => ',',
            c => c,
        })
        .collect();
    for token in even.split_whitespace() {
        let ends = token.trim_end_matches([',', '.', '!', '?', ':', ';']);
        let pause = token[ends.len()..].chars().next().map(String::from).unwrap_or_default();
        let lower = ends.to_lowercase();
        let known = NAMES.iter().find(|(written, _)| *written == lower).map(|(_, said)| (*said).to_owned());
        let said = known.unwrap_or_else(|| one(&lower));
        if said.is_empty() {
            // A pause that stands alone goes to the word before.
            if let Some(last) = out.last_mut()
                && !pause.is_empty()
                && !last.ends_with([',', '.', '!', '?', ':', ';'])
            {
                last.push_str(&pause);
            }
            continue;
        }
        out.push(said + &pause);
    }
    out.join(" ")
}

/// One word, with what is a number in it said.
fn one(word: &str) -> String {
    // 07:05 is seven, five.
    if let Some((hour, minute)) = word.split_once(':')
        && let (Ok(hour), Ok(minute)) = (hour.parse::<u64>(), minute.parse::<u64>())
        && hour < 24
        && minute < 60
    {
        return if minute == 0 { number(hour) } else { format!("{} {}", number(hour), number(minute)) };
    }
    let mut said: Vec<String> = Vec::new();
    let mut run = String::new();
    let mut counts = false;
    let flush = |run: &mut String, counts: bool, said: &mut Vec<String>| {
        if !run.is_empty() {
            said.push(if counts { digits(run) } else { std::mem::take(run) });
            run.clear();
        }
    };
    let letters: Vec<char> = word.chars().collect();
    for (index, &c) in letters.iter().enumerate() {
        let after = letters.get(index + 1).is_some_and(char::is_ascii_digit);
        let is_digit = c.is_ascii_digit();
        if is_digit || c.is_alphabetic() || c == '\'' {
            if counts != is_digit {
                flush(&mut run, counts, &mut said);
                counts = is_digit;
            }
            run.push(c);
            continue;
        }
        let was = counts && !run.is_empty();
        flush(&mut run, counts, &mut said);
        said.extend(
            match c {
                '%' => Some("foiz"),
                '°' => Some("daraja"),
                '+' => Some("plyus"),
                '-' if after && !was => Some("minus"),
                '=' => Some("teng"),
                '×' => Some("karra"),
                '÷' | '/' if was && after => Some("bo'lingan"),
                ',' | '.' if was && after => Some("butun"),
                '&' => Some("va"),
                '@' => Some("et"),
                _ => None,
            }
            .map(str::to_owned),
        );
    }
    flush(&mut run, counts, &mut said);
    said.join(" ")
}

/// The sounds of a text by their numbers, as a Piper voice takes them.
#[must_use]
pub fn ids(text: &str) -> Vec<i64> {
    let table = table();
    let text = spelled(text);
    let letters: Vec<char> = text.chars().collect();
    // The beginning, and a nothing after every sound.
    let mut ids = vec![1, 0];
    let mut put = |sound: char| {
        if let Some(id) = id(sound) {
            ids.extend([id, 0]);
        }
    };
    let mut at = 0;
    while at < letters.len() {
        let found = (1..=3.min(letters.len() - at)).rev().find_map(|length| {
            let grapheme: String = letters[at..at + length].iter().collect();
            table.get(&grapheme).map(|sounds| (length, sounds))
        });
        match found {
            Some((length, sounds)) => {
                sounds.chars().for_each(&mut put);
                at += length;
            }
            None => {
                put(letters[at]);
                at += 1;
            }
        }
    }
    ids.push(2);
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reply::Line;

    #[test]
    fn numbers_are_said_as_people_say_them() {
        for (value, words) in [
            (0, "nol"), (7, "yetti"), (15, "o'n besh"), (100, "yuz"), (250, "ikki yuz ellik"), (1000, "ming"),
            (1991, "ming to'qqiz yuz to'qson bir"), (2026, "ikki ming yigirma olti"), (3_000_000, "uch million"),
        ] {
            assert_eq!(number(value), words);
        }
    }

    #[test]
    fn signs_and_times_become_words() {
        for (written, said) in [
            ("Soat 07:05", "soat yetti besh"),
            ("Soat 18:00.", "soat o'n sakkiz."),
            ("Ovoz: 40%", "ovoz: qirq foiz"),
            ("Zaryad 78 foiz", "zaryad yetmish sakkiz foiz"),
            ("Hozir -3°, qor", "hozir minus uch daraja, qor"),
            ("5 × 6 = 30", "besh karra olti teng o'ttiz"),
            ("2,5 soat", "ikki butun besh soat"),
            ("Qo‘yyapman…", "qo'yyapman,"),
            ("“Google Chrome” ochilyapti", "gugl xrom ochilyapti"),
            ("5-iyun", "besh iyun"),
        ] {
            assert_eq!(spelled(written), said, "{written}");
        }
    }

    #[test]
    fn the_longest_letter_comes_first() {
        // ^ _ ʃ _ o _ $: "sho'" is two sounds.
        assert_eq!(ids("sho‘"), [1, 0, 96, 0, 27, 0, 2]);
        assert_eq!(ids("tong"), [1, 0, 32, 0, 52, 0, 44, 0, 2]);
        assert_eq!(ids("Is’hoq"), [1, 0, 74, 0, 31, 0, 20, 0, 52, 0, 29, 0, 2]);
    }

    #[test]
    fn everything_it_says_has_sounds() {
        for (_, sounds) in table() {
            assert!(sounds.chars().all(|sound| id(sound).is_some()), "{sounds}");
        }
        for line in Line::ALL {
            let said = spelled(line.text());
            assert!(said.chars().all(|c| c.is_ascii_lowercase() || "' ,.!?:;".contains(c)), "{said}");
            assert!(ids(line.text()).len() > 8, "{said}");
        }
    }
}
