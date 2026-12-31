//! What a spoken name stands for: an app as Windows calls it, or a site.
//!
//! A recognizer writes names by ear ("xrom", "yutub", "vatsap"), and the app
//! is called something else again ("Visual Studio Code" for "vs kod").

use crate::words::{apart, plain, split, stem};

/// Said, and what the app's name has in it.
const SPOKEN: [(&str, &str); 62] = [
    ("xrom", "chrome"), ("krom", "chrome"), ("hrom", "chrome"), ("xrum", "chrome"),
    ("brauzer", "chrome"), ("faerfoks", "firefox"), ("fayrfoks", "firefox"), ("ej", "edge"),
    ("yandeks", "yandex"), ("telegramm", "telegram"), ("teligram", "telegram"),
    ("vatsap", "whatsapp"), ("vatsapp", "whatsapp"), ("vacap", "whatsapp"), ("diskord", "discord"),
    ("vs kod", "visualstudiocode"), ("vsa kod", "visualstudiocode"), ("vi es kod", "visualstudiocode"),
    ("vs code", "visualstudiocode"), ("kod", "visualstudiocode"), ("vskod", "visualstudiocode"),
    ("vskode", "visualstudiocode"), ("vscode", "visualstudiocode"), ("paycharm", "pycharm"),
    ("paycharim", "pycharm"), ("vord", "word"), ("eksel", "excel"), ("ekzel", "excel"),
    ("pauer poynt", "powerpoint"), ("poverpoint", "powerpoint"), ("prezentatsiya", "powerpoint"),
    ("kalkulyator", "calculator"), ("kalkulator", "calculator"), ("hisoblagich", "calculator"),
    ("bloknot", "notepad"), ("daftar", "notepad"), ("sozlamalar", "settings"), ("sozlama", "settings"),
    ("provodnik", "fileexplorer"), ("fayllar", "fileexplorer"), ("papkalar", "fileexplorer"),
    ("mening kompyuterim", "fileexplorer"), ("kompyuterim", "fileexplorer"), ("kamera", "camera"),
    ("rasmlar", "photos"), ("suratlar", "photos"), ("taqvim", "calendar"), ("kalendar", "calendar"),
    ("soat", "clock"), ("budilnik", "clock"), ("terminal", "terminal"), ("stim", "steam"),
    ("spotifay", "spotify"), ("chizish", "paint"), ("peynt", "paint"), ("fotoshop", "photoshop"),
    ("ob havo", "weather"), ("dokon", "microsoftstore"), ("dispetcher", "taskmanager"),
    ("vazifalar menejeri", "taskmanager"), ("figma", "figma"), ("zum", "zoom"),
];

/// Sites people name as if they were apps.
const SITES: [(&[&str], &str); 13] = [
    (&["youtube", "yutub", "yutup", "yutyub", "utub"], "https://www.youtube.com/"),
    (&["google", "gugl", "gugul"], "https://www.google.com/"),
    (&["instagram", "insta", "instagramm"], "https://www.instagram.com/"),
    (&["facebook", "feysbuk"], "https://www.facebook.com/"),
    (&["github", "githab", "gitxab"], "https://github.com/"),
    (&["gmail", "jimeyl", "pochta"], "https://mail.google.com/"),
    (&["telegram"], "https://web.telegram.org/"),
    (&["whatsapp", "vatsap"], "https://web.whatsapp.com/"),
    (&["chatgpt", "chatjipiti", "jipiti"], "https://chatgpt.com/"),
    (&["claude", "klod"], "https://claude.ai/"),
    (&["gemini", "jemini"], "https://gemini.google.com/"),
    (&["tiktok", "tiktak"], "https://www.tiktok.com/"),
    (&["maps", "xarita", "karta"], "https://www.google.com/maps"),
];

/// Without its endings, without only the last of them ("fayllarni" is also
/// "fayllar"), and as it was said.
fn forms(said: &str) -> [String; 3] {
    let words: Vec<String> = split(said).into_iter().map(|word| word.plain).collect();
    let with = |last: &dyn Fn(&str) -> String| {
        let mut words = words.clone();
        if let Some(word) = words.last_mut() {
            *word = last(word);
        }
        words.join(" ")
    };
    let short = |word: &str| {
        ["ni", "ga", "da"]
            .iter()
            .find_map(|ending| word.strip_suffix(ending).filter(|rest| rest.len() > 2))
            .unwrap_or(word)
            .to_owned()
    };
    [with(&|word| stem(word).to_owned()), with(&short), words.join(" ")]
}

fn letters(name: &str) -> String {
    plain(name).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The one of `names` that was said, if one of them surely was.
#[must_use]
pub fn app<'a>(said: &str, names: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let forms = forms(said);
    let meant = SPOKEN
        .iter()
        .find(|(spoken, _)| forms.iter().any(|form| form == spoken))
        .map(|(_, name)| *name);
    let wanted: Vec<String> = match meant {
        Some(name) => vec![name.to_owned()],
        None => forms.iter().map(|form| letters(form)).collect(),
    };
    let mut best: Option<(usize, usize)> = None;
    for (index, name) in names.into_iter().enumerate() {
        let whole = letters(name);
        let first = name.split_whitespace().next().map(letters).unwrap_or_default();
        for wanted in wanted.iter().filter(|wanted| wanted.chars().count() > 1) {
            // The lower, the surer; what the name has besides counts against it.
            let more = whole.len().saturating_sub(wanted.len()).min(60);
            let long = wanted.chars().count();
            let score = if whole == *wanted {
                0
            } else if name.split_whitespace().any(|word| letters(word) == *wanted) {
                100 + more
            } else if whole.starts_with(wanted.as_str()) {
                200 + more
            } else if long > 3 && whole.contains(wanted.as_str()) {
                300 + more
            } else if long > 4 && apart(&whole, wanted).min(apart(&first, wanted)) <= long / 4 {
                400 + more
            } else {
                continue;
            };
            if best.is_none_or(|(least, _)| score < least) {
                best = Some((score, index));
            }
        }
    }
    best.map(|(_, index)| index)
}

/// The site that was said.
#[must_use]
pub fn site(said: &str) -> Option<&'static str> {
    let forms = forms(said).map(|form| letters(&form));
    SITES
        .iter()
        .find(|(names, _)| {
            names.iter().any(|name| {
                forms.iter().any(|form| form == name || name.len() > 5 && apart(form, name) <= 1)
            })
        })
        .map(|(_, address)| *address)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 14] = [
        "Google Chrome", "Telegram Desktop", "Visual Studio Code", "Visual Studio Installer", "Microsoft Word",
        "WordPad", "Excel", "Notepad", "Calculator", "File Explorer", "Steam", "WhatsApp", "PyCharm Community", "Settings",
    ];

    fn named(said: &str) -> Option<&'static str> {
        app(said, APPS).map(|index| APPS[index])
    }

    #[test]
    fn apps_are_found_as_they_are_said() {
        for (said, name) in [
            ("telegramni", "Telegram Desktop"),
            ("teligramni", "Telegram Desktop"),
            ("xromni", "Google Chrome"),
            ("chrome", "Google Chrome"),
            ("google chrome", "Google Chrome"),
            ("vs kodni", "Visual Studio Code"),
            ("vordni", "Microsoft Word"),
            ("word", "Microsoft Word"),
            ("eksel", "Excel"),
            ("bloknotni", "Notepad"),
            ("kalkulyatorni", "Calculator"),
            ("fayllarni", "File Explorer"),
            ("stimni", "Steam"),
            ("paycharmni", "PyCharm Community"),
            ("sozlamalarni", "Settings"),
        ] {
            assert_eq!(named(said), Some(name), "{said}");
        }
    }

    #[test]
    fn what_is_not_there_is_not_guessed() {
        for said in ["photoshop", "obs", "", "a", "blender", "minecraft"] {
            assert_eq!(named(said), None, "{said}");
        }
    }

    #[test]
    fn sites_have_an_address() {
        assert_eq!(site("yutubni"), Some("https://www.youtube.com/"));
        assert_eq!(site("youtube"), Some("https://www.youtube.com/"));
        assert_eq!(site("instagramni"), Some("https://www.instagram.com/"));
        assert_eq!(site("githubni"), Some("https://github.com/"));
        assert_eq!(site("telegramni"), Some("https://web.telegram.org/"));
        assert_eq!(site("bank"), None);
    }
}
