//! The buddy's small services, without the parts that touch Windows: links
//! without trackers, who took the keyboard, downloads still coming, and
//! what happened while the user was away.

use std::time::Duration;

/// Parameters that only follow the user from page to page. Not `ref` or
/// `id`: shops and forums need them to find the page.
const TRACKERS: [&str; 24] = [
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "yclid",
    "ysclid",
    "twclid",
    "ttclid",
    "igshid",
    "igsh",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "oly_enc_id",
    "oly_anon_id",
    "srsltid",
    "ref_src",
    "si",
];

/// A single web link without its trackers, or `None` if it has none (or is
/// not one link). `si` goes only from the sites that use it for this.
#[must_use]
pub fn clean_link(text: &str) -> Option<String> {
    let link = text.trim();
    let rest = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"))?;
    if link.len() > 8192 || link.chars().any(char::is_whitespace) {
        return None;
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let shares = ["youtube.com", "youtu.be", "spotify.com"]
        .iter()
        .any(|site| host == *site || host.ends_with(&format!(".{site}")));
    let (before, fragment) = match link.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (link, None),
    };
    let (page, query) = before.split_once('?')?;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let name = pair
                .split('=')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let tracker = name.starts_with("utm_")
                || (TRACKERS.contains(&name.as_str()) && (name != "si" || shares));
            !tracker
        })
        .collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mut clean = page.to_owned();
    if !kept.is_empty() {
        clean.push('?');
        clean.push_str(&kept.join("&"));
    }
    if let Some(fragment) = fragment {
        clean.push('#');
        clean.push_str(fragment);
    }
    Some(clean)
}

/// Whether another window coming to the front interrupted the user's typing.
/// `typed` and `input` are how long ago a letter was typed, and anything at
/// all was pressed, moved or clicked.
#[must_use]
pub fn interrupted(typed: Duration, input: Duration, steady: bool) -> bool {
    // A click, Alt+Tab or Enter just before means the user asked for it:
    // then the last input is newer than the last letter.
    steady
        && typed < Duration::from_millis(900)
        && typed.saturating_sub(input) < Duration::from_millis(40)
}

/// Whether a file's name is that of a download still coming.
#[must_use]
pub fn unfinished(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        ".crdownload",
        ".part",
        ".partial",
        ".opdownload",
        ".download",
        ".!ut",
        ".!qb",
        ".aria2",
    ]
    .iter()
    .any(|ending| name.ends_with(ending))
}

/// What to do once everything is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finally {
    Sleep,
    ShutDown,
}

/// Waits for the downloads and the AIs, then lets the user stop it.
#[derive(Clone, Copy, Debug)]
pub struct Errand {
    pub then: Finally,
    /// Nothing was going on since.
    quiet_ms: Option<u64>,
    /// Something was going on at least once.
    seen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// Seconds left to call it off.
    Countdown(u64),
    Go,
}

impl Errand {
    /// Between two files of a list a browser may write none for a moment.
    const QUIET_MS: u64 = 20_000;
    const NOTICE_MS: u64 = 60_000;

    #[must_use]
    pub const fn new(then: Finally) -> Self {
        Self {
            then,
            quiet_ms: None,
            seen: false,
        }
    }

    pub fn look(&mut self, busy: bool, now: u64) -> Step {
        if busy {
            self.seen = true;
            self.quiet_ms = None;
            return Step::Wait;
        }
        // With nothing going on yet, it does not turn the PC off at once.
        if !self.seen {
            return Step::Wait;
        }
        let quiet = now.saturating_sub(*self.quiet_ms.get_or_insert(now));
        if quiet < Self::QUIET_MS {
            Step::Wait
        } else if quiet < Self::QUIET_MS + Self::NOTICE_MS {
            Step::Countdown((Self::QUIET_MS + Self::NOTICE_MS - quiet).div_ceil(1000))
        } else {
            Step::Go
        }
    }
}

/// "3 min 12 s", with the user's words for the units.
#[must_use]
pub fn length(time: Duration, units: [&str; 3]) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let [h, m, s] = units;
    match (hours, minutes) {
        (0, 0) => format!("{rest} {s}"),
        (0, minutes) if rest == 0 || minutes >= 10 => format!("{minutes} {m}"),
        (0, minutes) => format!("{minutes} {m} {rest} {s}"),
        (hours, 0) => format!("{hours} {h}"),
        (hours, minutes) => format!("{hours} {h} {minutes} {m}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_loses_its_trackers_and_nothing_else() {
        for (link, clean) in [
            (
                "https://a.uz/p?utm_source=x&id=5&fbclid=9#top",
                Some("https://a.uz/p?id=5#top"),
            ),
            ("https://a.uz/p?utm_source=x", Some("https://a.uz/p")),
            (
                " https://youtu.be/abc?si=xyz&t=30\n",
                Some("https://youtu.be/abc?t=30"),
            ),
            // Elsewhere `si` may mean something.
            ("https://shop.uz/p?si=5", None),
            ("https://notyoutube.com/p?si=5", None),
            ("https://a.uz/p?id=5&ref=home", None),
            ("https://a.uz/login?next=/x?utm_source=1", None),
            ("https://a.uz", None),
            ("read https://a.uz/?utm_source=x now", None),
            ("utm_source=x", None),
        ] {
            assert_eq!(clean_link(link).as_deref(), clean, "{link}");
        }
    }

    #[test]
    fn only_a_window_the_user_did_not_ask_for_is_a_thief() {
        let ms = Duration::from_millis;
        assert!(interrupted(ms(200), ms(190), true));
        // Typed, then clicked or pressed Alt+Tab.
        assert!(!interrupted(ms(600), ms(20), true));
        assert!(!interrupted(ms(5000), ms(5000), true));
        // Windows was just switched by hand.
        assert!(!interrupted(ms(200), ms(190), false));
    }

    #[test]
    fn it_turns_the_pc_off_only_after_work_quiet_and_a_warning() {
        let mut errand = Errand::new(Finally::Sleep);
        assert_eq!(errand.look(false, 0), Step::Wait);
        assert_eq!(errand.look(false, 900_000), Step::Wait);
        assert_eq!(errand.look(true, 900_000), Step::Wait);
        assert_eq!(errand.look(false, 1_000_000), Step::Wait);
        // The next file of the list.
        assert_eq!(errand.look(true, 1_010_000), Step::Wait);
        assert_eq!(errand.look(false, 1_020_000), Step::Wait);
        assert_eq!(errand.look(false, 1_040_000), Step::Countdown(60));
        assert_eq!(errand.look(false, 1_099_500), Step::Countdown(1));
        assert_eq!(errand.look(false, 1_100_000), Step::Go);
    }

    #[test]
    fn lengths_read_as_people_say_them() {
        let units = ["soat", "daq", "s"];
        for (seconds, text) in [
            (9, "9 s"),
            (192, "3 daq 12 s"),
            (180, "3 daq"),
            (1505, "25 daq"),
            (7200, "2 soat"),
            (7500, "2 soat 5 daq"),
        ] {
            assert_eq!(length(Duration::from_secs(seconds), units), text);
        }
    }

    #[test]
    fn downloads_are_known_by_their_endings() {
        assert!(unfinished("Film.mkv.crdownload") && unfinished("a.zip.PART"));
        assert!(!unfinished("party.zip") && !unfinished("download"));
    }
}
