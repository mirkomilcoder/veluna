//! From a sentence to what is wanted.
//!
//! Every kind of wish is looked for in turn, the most particular first. A
//! sentence nothing fits is [`Intent::Unknown`]: doing nothing and saying so
//! is better than doing something else.

use serde::{Deserialize, Serialize};

use crate::{
    numbers::{self, Case},
    when::{self, Now, When},
    words::{Word, alike, is, split, stem},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Intent {
    /// An app, a folder or a site, by the name it was given.
    Open { what: String },
    Close { what: String },
    /// A search on a site.
    Find { site: Site, query: String },
    /// A song or a singer; empty is whatever was playing.
    Play { query: String },
    Media { act: Media },
    Volume { change: Change },
    Brightness { change: Change },
    Switch { what: Radio, on: bool },
    Sum { shown: String, answer: String },
    /// Dividing by nothing.
    NoAnswer,
    Alarm { at: Moment },
    Remind { at: Moment, what: String },
    /// Something to remember without a time: when is asked back.
    AskWhen { what: String },
    Note { text: String },
    Message { app: Messenger, who: String, text: String },
    Call { app: Messenger, who: String },
    Tell { what: Fact },
    Screenshot,
    Lock,
    Sleep,
    /// Turning the PC off or starting it again.
    Power { restart: bool },
    Launchpad,
    Desktop,
    Wallpaper,
    Cancel,
    Yes,
    No,
    Thanks,
    Hello,
    Bye,
    /// What is said next has nothing to do with what was.
    NewTalk,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Site { Google, Youtube, Wikipedia, Maps }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Media { Pause, Resume, Next, Previous }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change { Up, Down, Off, On, To(u32) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Radio { Wifi, Bluetooth, Airplane, NightLight, Focus }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Messenger { Telegram, Whatsapp }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fact { Time, Date, Weather, Battery, Self_ }

/// [`When`] as tools write it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    After { seconds: u32 },
    At { days: u32, hour: u32, minute: u32 },
}

impl From<When> for Moment {
    fn from(when: When) -> Self {
        match when {
            When::After { seconds } => Self::After { seconds },
            When::At { days, hour, minute } => Self::At { days, hour, minute },
        }
    }
}

const OPEN: [&str; 9] = ["och", "ochib", "ochgin", "oching", "kir", "kirib", "kirgin", "ochvor", "ochvorgin"];
const CLOSE: [&str; 6] = ["yop", "yopib", "yopgin", "yoping", "chiq", "yopvor"];
const PUT: [&str; 8] = ["qoy", "qoyib", "qoygin", "qoying", "qoyvor", "chal", "eshittir", "ijro"];
const SEEK: [&str; 9] = ["qidir", "qidirib", "qidirgin", "izla", "izlab", "top", "topib", "topgin", "qidiring"];
const WRITE: [&str; 9] = ["yoz", "yozib", "yozgin", "yozing", "yubor", "yuborgin", "jonat", "jonatgin", "yozvor"];
/// What helps a verb and says nothing by itself.
const HELPERS: [&str; 24] = [
    "ber", "bergin", "bering", "menga", "iltimos", "qil", "qilib", "qilgin", "qiling", "tur", "hey", "veluna",
    "endi", "bitta", "ham", "shu", "mana", "yubor", "tashla", "kerak", "edi", "mumkinmi", "bersang", "u",
];
const SONG: [&str; 9] = ["qoshiq", "qoshigi", "qoshigini", "qoshiqni", "qoshiqlarini", "musiqa", "musiqani", "ashula", "trek"];

/// A sentence with words crossed off as they are understood.
struct Sentence {
    words: Vec<Word>,
    used: Vec<bool>,
}

impl Sentence {
    fn new(words: Vec<Word>) -> Self {
        let used = vec![false; words.len()];
        Self { words, used }
    }

    fn at(&self, known: &[&str]) -> Option<usize> {
        self.words.iter().position(|word| is(&word.plain, known))
    }

    fn has(&self, known: &[&str]) -> bool {
        self.at(known).is_some()
    }

    /// Two words in a row.
    fn pair(&self, first: &[&str], second: &[&str]) -> Option<usize> {
        self.words
            .windows(2)
            .position(|two| is(&two[0].plain, first) && is(&two[1].plain, second))
    }

    /// Crosses off every one of `known`.
    fn cross(&mut self, known: &[&str]) {
        for (word, used) in self.words.iter().zip(&mut self.used) {
            *used |= is(&word.plain, known);
        }
    }

    fn cross_at(&mut self, places: impl IntoIterator<Item = usize>) {
        for place in places {
            if let Some(used) = self.used.get_mut(place) {
                *used = true;
            }
        }
    }

    /// What is left, as it was heard.
    fn rest(&self) -> String {
        let left: Vec<&str> = self
            .words
            .iter()
            .zip(&self.used)
            .filter(|(_, used)| !**used)
            .map(|(word, _)| word.raw.as_str())
            .collect();
        left.join(" ")
    }
}

/// `raw` without an ending of place: the name in "Azizga", the song in
/// "Yulduzni".
fn name(raw: &str) -> String {
    let mut letters: Vec<char> = raw.chars().collect();
    for ending in ["ning", "ga", "ka", "qa", "ni"] {
        let tail: String = letters.iter().rev().take(ending.len()).rev().collect();
        if letters.len() > ending.len() + 1 && tail.to_lowercase() == ending {
            letters.truncate(letters.len() - ending.len());
            break;
        }
    }
    while letters.last().is_some_and(|c| "'’‘ʻʼ`-".contains(*c)) {
        letters.pop();
    }
    letters.into_iter().collect()
}

#[must_use]
pub fn understand(sentence: &str, now: Now) -> Intent {
    let words = split(sentence);
    if words.is_empty() {
        return Intent::Unknown;
    }
    let mut said = Sentence::new(words);
    short(&said)
        .or_else(|| sum(&said.words))
        .or_else(|| person(&mut said))
        .or_else(|| later(&mut said, now))
        // What is dictated or looked for may name anything the rest listens
        // for: "yozib qo'y wifi paroli o'zgardi".
        .or_else(|| note(&mut said))
        .or_else(|| seek(&mut said))
        .or_else(|| fact(&said))
        .or_else(|| level(&said))
        .or_else(|| switch(&said))
        .or_else(|| machine(&said))
        .or_else(|| music(&mut said))
        .or_else(|| open(&mut said))
        .unwrap_or(Intent::Unknown)
}

/// Answers and politeness, only when they are all that is said.
fn short(said: &Sentence) -> Option<Intent> {
    let words: Vec<&str> = said
        .words
        .iter()
        .map(|word| word.plain.as_str())
        .filter(|word| !matches!(*word, "hey" | "ey" | "veluna"))
        .collect();
    Some(match words.as_slice() {
        ["ha"] | ["ha", "mayli"] | ["mayli"] | ["xop"] | ["hop"] | ["albatta"] | ["yubor"] | ["ha", "yubor"] | ["boldi", "yubor"] => Intent::Yes,
        ["yoq"] | ["kerakmas"] | ["kerak", "emas"] | ["yoq", "kerak", "emas"] => Intent::No,
        ["bekor"] | ["bekor", "qil"] | ["toxta"] | ["boldi"] | ["jim"] | ["bas"] => Intent::Cancel,
        ["rahmat"] | ["katta", "rahmat"] | ["raxmat"] | ["rahmat", "senga"] => Intent::Thanks,
        ["salom"] | ["assalomu", "alaykum"] | ["assalom"] | ["qalaysan"] | ["salom", "qalaysan"] => Intent::Hello,
        ["xayr"] | ["hayr"] | ["xayr", "sogbol"] | ["korishguncha"] | ["xayrli", "tun"] | ["boldi", "rahmat"] | ["boldi", "xayr"] => Intent::Bye,
        ["yangi", "chat"] | ["yangi", "suhbat"] | ["yangi", "chat", "och"] | ["yangi", "suhbat", "och"] | ["yangi", "suhbat", "boshla"] | ["yangi", "suhbat", "boshlaymiz"] => Intent::NewTalk,
        [] => Intent::Hello,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op { Add, Take, Times, Over }

fn op(word: &str) -> Option<Op> {
    Some(match word {
        "qoshuv" | "plyus" | "plus" | "+" => Op::Add,
        "ayiruv" | "minus" | "-" => Op::Take,
        "karra" | "kopaytiruv" | "kopaytirilgan" | "x" | "*" => Op::Times,
        "boluv" | "bolingan" | "/" => Op::Over,
        _ => return None,
    })
}

/// A verb at the end: "beshga uchni qo'sh".
fn deed(word: &str) -> Option<Op> {
    Some(match word {
        "qosh" | "qoshgin" | "qoshib" | "qoshsa" | "qoshsak" | "qoshilsa" => Op::Add,
        "ayir" | "ayirgin" | "ayirib" | "ayirsa" | "ayirsak" => Op::Take,
        "kopaytir" | "kopaytirgin" | "kopaytirib" | "kopaytirsa" | "kopaytirsak" => Op::Times,
        "bol" | "bolgin" | "bolib" | "bolsa" | "bolsak" | "bolinsa" => Op::Over,
        _ => return None,
    })
}

fn answer(shown: String, value: f64) -> Intent {
    if value.is_finite() {
        Intent::Sum { shown, answer: numbers::show(value) }
    } else {
        Intent::NoAnswer
    }
}

fn sum(words: &[Word]) -> Option<Intent> {
    let (mut values, mut ops, mut verb) = (Vec::<(f64, Case)>::new(), Vec::new(), None);
    let (mut percent, mut at) = (false, 0);
    while at < words.len() {
        let word = words[at].plain.as_str();
        // "125*8" comes as one word from the keyboard.
        if values.is_empty() && word.starts_with(|c: char| c.is_ascii_digit()) && word.contains(['*', '/', '+', '%']) {
            return typed(word);
        }
        if let Some(number) = numbers::read(&words[at..]) {
            values.push((number.value, number.case));
            at += number.words;
            continue;
        }
        if let Some(op) = op(word) {
            ops.push((op, values.len()));
        } else if let Some(op) = deed(word) {
            verb = Some(op);
        } else if matches!(word, "foiz" | "foizi" | "foizini" | "protsenti" | "protsent" | "%") {
            percent = true;
        }
        at += 1;
    }
    if percent && let [(whole, _), (part, _)] = values[..] {
        let shown = format!("{} dan {}%", numbers::show(whole), numbers::show(part));
        return Some(answer(shown, whole * part / 100.0));
    }
    let sign = |op| match op {
        Op::Add => "+",
        Op::Take => "−",
        Op::Times => "×",
        Op::Over => "÷",
    };
    // Between every two numbers one sign, and nothing more.
    let between = !ops.is_empty()
        && values.len() == ops.len() + 1
        && ops.iter().enumerate().all(|(index, (_, before))| *before == index + 1);
    if between {
        let mut shown = numbers::show(values[0].0);
        // Multiplying and dividing come first.
        let (mut total, mut term) = (0.0, values[0].0);
        for ((op, _), (value, _)) in ops.iter().zip(&values[1..]) {
            shown += &format!(" {} {}", sign(*op), numbers::show(*value));
            match op {
                Op::Add => (total, term) = (total + term, *value),
                Op::Take => (total, term) = (total + term, -value),
                Op::Times => term *= value,
                Op::Over => term /= value,
            }
        }
        return Some(answer(shown, total + term));
    }
    let (op, [first, second]) = (verb?, <[_; 2]>::try_from(values).ok()?);
    // "o'ndan uchni ayir" and "uchni o'ndan ayir" are the same; so are
    // "yuzni to'rtga bo'l" and "to'rtga yuzni bo'l".
    let turned = match op {
        Op::Take => second.1 == Case::From,
        Op::Over => first.1 == Case::To && second.1 != Case::To,
        Op::Add | Op::Times => false,
    };
    let (a, b) = if turned { (second.0, first.0) } else { (first.0, second.0) };
    let value = match op {
        Op::Add => a + b,
        Op::Take => a - b,
        Op::Times => a * b,
        Op::Over => a / b,
    };
    Some(answer(format!("{} {} {}", numbers::show(a), sign(op), numbers::show(b)), value))
}

fn typed(text: &str) -> Option<Intent> {
    let mut apart = String::new();
    for letter in text.chars() {
        if matches!(letter, '*' | '/' | '+') {
            apart.extend([' ', letter, ' ']);
        } else {
            apart.push(letter);
        }
    }
    let words: Vec<Word> = apart
        .split_whitespace()
        .map(|part| Word { raw: part.to_owned(), plain: part.to_owned() })
        .collect();
    (words.len() > 1).then(|| sum(&words)).flatten()
}

fn messenger(said: &mut Sentence) -> Messenger {
    let whatsapp = said.words.iter().position(|w| {
        ["whatsapp", "vatsap", "votsap", "vatsapp"].iter().any(|n| alike(stem(&w.plain), n))
    });
    let telegram = said.words.iter().position(|w| {
        ["telegram", "telegramm", "tg"].iter().any(|n| alike(stem(&w.plain), n))
    });
    said.cross_at(whatsapp.into_iter().chain(telegram));
    if whatsapp.is_some() { Messenger::Whatsapp } else { Messenger::Telegram }
}

/// Writing to somebody and calling them.
fn person(said: &mut Sentence) -> Option<Intent> {
    const PHONE: [&str; 5] = ["telefon", "tel", "qongiroq", "qongiroqni", "videoqongiroq"];
    const DO: [&str; 9] = ["qil", "qilib", "qilgin", "qiling", "qilvor", "boshla", "och", "ber", "ur"];
    let call = said.pair(&PHONE, &DO);
    let write = said.words.iter().rposition(|w| WRITE.contains(&w.plain.as_str()));
    if call.is_none() && write.is_none() {
        return None;
    }
    let app = messenger(said);
    // A notebook is not a person, and neither is a site.
    const THINGS: [&str; 16] = [
        "bloknot", "notepad", "eslatma", "kalendar", "taqvim", "google", "youtube", "yutub", "menga", "qoshiqqa",
        "fayl", "papka", "word", "excel", "daftar", "internet",
    ];
    let who = said.words.iter().enumerate().position(|(index, word)| {
        !said.used[index]
            && ["ga", "ka", "qa"].iter().any(|ending| word.plain.len() > 4 && word.plain.ends_with(ending))
            && !is(&word.plain, &THINGS)
            && !["ertaga", "indinga", "birga", "nega", "boshqa", "qanaqa", "bunaqa", "shunaqa"].contains(&word.plain.as_str())
            && numbers::read(&said.words[index..]).is_none()
    })?;
    // "Dilshod akaga", "Aziz ukamga": the name before the kinship is his too.
    const KIN: [&str; 14] = [
        "akaga", "akamga", "ukaga", "ukamga", "opaga", "opamga", "singlimga", "amakiga", "togaga", "xolaga",
        "ustozga", "domlaga", "bobomga", "buvimga",
    ];
    let alone = |index: usize| {
        let word = said.words[index].plain.as_str();
        !said.used[index] && !WRITE.contains(&word) && !HELPERS.contains(&word) && !["deb", "xabar"].contains(&word)
    };
    let from = if KIN.contains(&said.words[who].plain.as_str()) && who > 0 && alone(who - 1) { who - 1 } else { who };
    let mut full: Vec<String> = said.words[from..who].iter().map(|w| w.raw.clone()).collect();
    full.push(name(&said.words[who].raw));
    let full = full.join(" ");
    if let Some(call) = call {
        said.cross_at([call, call + 1]);
        return Some(Intent::Call { app, who: full });
    }
    said.cross_at(from..=who);
    let write = write?;
    said.cross_at([write]);
    // "yozib yubor": the verb has a part before it.
    if write > 0 && ["yozib", "xabar", "sms"].contains(&said.words[write - 1].plain.as_str()) {
        said.cross_at([write - 1]);
    }
    // "X deb yoz": everything before "deb" is the message.
    if let Some(deb) = said.words[..write].iter().rposition(|w| ["deb", "degin"].contains(&w.plain.as_str())) {
        said.cross_at([deb]);
        said.cross_at(deb + 1..write);
    }
    if let Some(next) = said.words.get(write + 1)
        && ["ber", "bergin", "qoy", "deb", "yubor"].contains(&next.plain.as_str())
    {
        said.cross_at([write + 1]);
    }
    let first_free = said.used.iter().position(|used| !used);
    if let Some(first) = first_free
        && ["xabar", "sms", "hey", "veluna"].contains(&said.words[first].plain.as_str())
    {
        said.cross_at([first]);
    }
    Some(Intent::Message { app, who: full, text: said.rest() })
}

/// Alarms, timers and reminders.
fn later(said: &mut Sentence, now: Now) -> Option<Intent> {
    const RING: [&str; 7] = ["budilnik", "budunlik", "budilnikni", "uygot", "uygotgin", "taymer", "uygotib"];
    const MIND: [&str; 9] = ["eslat", "eslatgin", "eslatib", "eslatma", "kalendar", "kalendarga", "taqvim", "eslatmaga", "esla"];
    let (ring, mind) = (said.has(&RING), said.has(&MIND));
    if !ring && !mind {
        return None;
    }
    let moment = when::find(&said.words, now);
    let written = said.has(&WRITE) || said.has(&PUT);
    said.cross(&RING);
    said.cross(&MIND);
    said.cross(&PUT);
    said.cross(&WRITE);
    said.cross(&HELPERS);
    said.cross(&["qosh", "qoshib", "belgila", "belgilab", "deb", "meni", "yoq", "soat"]);
    if let Some((when, used)) = moment {
        said.cross_at(used);
        let (at, what) = (when.into(), said.rest());
        return Some(if ring && (what.is_empty() || !mind) {
            Intent::Alarm { at }
        } else {
            Intent::Remind { at, what }
        });
    }
    let what = said.rest();
    if ring || !what.is_empty() || written {
        return Some(Intent::AskWhen { what });
    }
    None
}

fn fact(said: &Sentence) -> Option<Intent> {
    let asks = said.has(&[
        "necha", "nechchi", "nechi", "qancha", "qanday", "qanaqa", "nima", "nechanchi", "qaysi", "ayt", "aytib", "qalay", "kimsan", "boladimi", "yogadimi",
    ]);
    let what = if said.has(&["obhavo", "obhavoni", "havo", "yomgir", "qor"]) || said.pair(&["ob"], &["havo", "havoni", "havosi"]).is_some() {
        Fact::Weather
    } else if !asks {
        return None;
    } else if said.has(&["batareya", "zaryad", "zaryadi", "quvvat"]) {
        Fact::Battery
    } else if said.has(&["sana", "kun", "chislo", "oy", "nechanchi"]) {
        Fact::Date
    } else if said.has(&["soat", "vaqt"]) {
        Fact::Time
    } else if said.has(&["kimsan", "isming", "ismingiz"]) || said.pair(&["nima"], &["qila", "qilolasan", "bilasan"]).is_some() {
        Fact::Self_
    } else {
        return None;
    };
    // "soat yettida qanday uyg'ot" was an alarm before it came here.
    Some(Intent::Tell { what })
}

/// Louder, brighter, or just so much.
fn level(said: &Sentence) -> Option<Intent> {
    let sound = said.has(&["ovoz", "ovozi", "tovush", "ovozini", "gromkost"]);
    let light = said.has(&["yoruglik", "yorugligi", "yorugligini", "yarkost", "yoruqlik"]);
    if !sound && !light {
        return None;
    }
    let number = (0..said.words.len()).find_map(|at| numbers::read(&said.words[at..]));
    let change = if let Some(number) = number {
        Change::To(number.value.clamp(0.0, 100.0) as u32)
    } else if said.has(&["ochir", "ochirib", "ochirgin", "oldir"]) {
        Change::Off
    } else if said.has(&["yoq", "yoqib", "yoqgin"]) {
        Change::On
    } else if said.has(&["pasaytir", "pasay", "tushir", "kamaytir", "sekin", "sekinlat", "past", "pastlat", "xiralashtir"]) {
        Change::Down
    } else if said.has(&["kotar", "balandlat", "baland", "oshir", "kuchaytir", "kopaytir", "balandroq", "qattiqroq", "yorit"]) {
        Change::Up
    } else if said.has(&["maksimal", "oxirgacha", "toliq"]) {
        Change::To(100)
    } else {
        return None;
    };
    Some(if sound { Intent::Volume { change } } else { Intent::Brightness { change } })
}

fn switch(said: &Sentence) -> Option<Intent> {
    let what = if said.has(&["wifi", "vayfay", "vayfayni", "wifini"]) || said.pair(&["wi", "vay"], &["fi", "fay"]).is_some() {
        Radio::Wifi
    } else if said.words.iter().any(|w| alike(stem(&w.plain), "bluetooth") || alike(stem(&w.plain), "blutuz") || alike(stem(&w.plain), "blyutuz")) {
        Radio::Bluetooth
    } else if said.has(&["samolyot"]) {
        Radio::Airplane
    } else if said.pair(&["tungi"], &["rejim", "yoruglik", "nur"]).is_some() {
        Radio::NightLight
    } else if said.has(&["bezovta", "diqqat", "fokus"]) {
        Radio::Focus
    } else {
        return None;
    };
    let off = said.has(&["ochir", "ochirib", "ochirgin", "uz", "uzib", "oldir"]);
    let on = said.has(&["yoq", "yoqib", "yoqgin", "ula", "ulab", "och", "qoy"]) || what == Radio::Focus && said.has(&["qilma"]);
    (on || off).then_some(Intent::Switch { what, on: !off })
}

fn machine(said: &Sentence) -> Option<Intent> {
    let pc = said.has(&["kompyuter", "komp", "kompni", "noutbuk", "tizim", "ekran", "pc"]);
    Some(if said.has(&["skrinshot", "skrinshotni", "screenshot"]) || said.pair(&["ekran", "ekranni"], &["rasmga", "suratga", "surat"]).is_some() {
        Intent::Screenshot
    } else if said.has(&["qulfla", "qulflab", "blokla", "bloklab"]) && (pc || said.words.len() < 3) {
        Intent::Lock
    } else if pc && said.has(&["uxlat", "uyqu", "uyquga", "uxlatib"]) {
        Intent::Sleep
    } else if pc && (said.has(&["perezagruzka"]) || said.has(&["qayta"]) && said.has(&["yoq", "yoqib", "yukla", "yuklab", "ishga"])) {
        Intent::Power { restart: true }
    } else if said.has(&["kompyuter", "komp", "kompni", "noutbuk", "pc"]) && said.has(&["ochir", "ochirib", "ochirgin"]) {
        Intent::Power { restart: false }
    } else if said.has(&["launchpad", "lanchpad"]) || said.has(&["ilovalar", "ilovalarni", "ilovalarim", "ilovalarimni"]) && said.has(&["och", "ochib", "korsat"]) {
        Intent::Launchpad
    } else if said.pair(&["ish"], &["stoli", "stolini", "stol"]).is_some() && said.has(&["korsat", "och", "ochib"]) {
        Intent::Desktop
    } else if said.has(&["fon", "fonni", "oboy", "oboyni"]) && said.has(&["almashtir", "ozgartir", "boshqa", "almashtirib"]) {
        Intent::Wallpaper
    } else {
        return None;
    })
}

fn note(said: &mut Sentence) -> Option<Intent> {
    const BOOK: [&str; 6] = ["bloknot", "notepad", "blaknot", "daftar", "zametka", "qayd"];
    let book = said.has(&BOOK);
    let keep = said.pair(&["yozib"], &["qoy", "qoygin", "ol", "olgin"]);
    if !(book && said.has(&WRITE)) && keep.is_none() {
        return None;
    }
    said.cross(&BOOK);
    if let Some(keep) = keep {
        said.cross_at([keep, keep + 1]);
    }
    let verb = said.words.iter().rposition(|w| WRITE.contains(&w.plain.as_str()));
    said.cross_at(verb);
    said.cross(&["deb", "hey", "veluna", "iltimos"]);
    // "bloknotni ochib yoz": opening is part of writing.
    said.cross(&["och", "ochib", "ber"]);
    Some(Intent::Note { text: said.rest() })
}

fn seek(said: &mut Sentence) -> Option<Intent> {
    const TUBE: [&str; 8] = ["youtube", "yutub", "yutup", "utub", "yutube", "yutubdan", "yutubda", "youtub"];
    let tube = said.words.iter().position(|w| TUBE.iter().any(|name| alike(stem(&w.plain), name)));
    let sought = said.has(&SEEK);
    // "youtube och" opens it; "youtubeda X och" looks for X.
    if !(sought || tube.is_some() && (said.has(&PUT) || said.has(&OPEN))) {
        return None;
    }
    let site = if tube.is_some() {
        Site::Youtube
    } else if said.has(&["vikipediya", "wikipedia", "vikipediyadan"]) {
        Site::Wikipedia
    } else if said.has(&["xarita", "xaritadan", "karta", "kartadan"]) {
        Site::Maps
    } else {
        Site::Google
    };
    let song = said.has(&SONG);
    said.cross_at(tube);
    said.cross(&["google", "gugl", "gugldan", "internet", "vikipediya", "wikipedia", "xarita", "karta", "haqida", "va", "keyin"]);
    said.cross(&SEEK);
    said.cross(&OPEN);
    said.cross(&PUT);
    said.cross(&HELPERS);
    let query = said.rest();
    if query.is_empty() {
        return tube.is_some().then(|| Intent::Open { what: "youtube".into() });
    }
    // A song is played, whatever verb asked for it.
    if song && site == Site::Google {
        said.cross(&SONG);
        return Some(Intent::Play { query: name(&said.rest()) });
    }
    Some(Intent::Find { site, query })
}

fn music(said: &mut Sentence) -> Option<Intent> {
    let song = said.has(&SONG);
    if said.has(&["keyingi", "keyingisi", "keyingisini"]) && (song || said.words.len() < 4) {
        return Some(Intent::Media { act: Media::Next });
    }
    if said.has(&["oldingi", "avvalgi", "oldingisi", "oldingisini"]) && (song || said.words.len() < 4) {
        return Some(Intent::Media { act: Media::Previous });
    }
    if said.has(&["pauza"]) || song && said.has(&["toxtat", "toxtatib", "toxtatgin", "ochir", "ochirib"]) {
        return Some(Intent::Media { act: Media::Pause });
    }
    if said.has(&["davom"]) && said.words.len() < 5 {
        return Some(Intent::Media { act: Media::Resume });
    }
    if !(song && (said.has(&PUT) || said.has(&OPEN) || said.has(&["yoq", "yoqib"]))) {
        return None;
    }
    said.cross(&SONG);
    said.cross(&PUT);
    said.cross(&OPEN);
    said.cross(&HELPERS);
    said.cross(&["yoq", "yoqib", "et"]);
    Some(Intent::Play { query: name(&said.rest()) })
}

fn open(said: &mut Sentence) -> Option<Intent> {
    let start = said.pair(&["ishga"], &["tushir", "tushirib", "tushirgin"]);
    let shut = said.has(&CLOSE) && !said.has(&OPEN);
    if !(said.has(&OPEN) || start.is_some() || shut) {
        return None;
    }
    if let Some(start) = start {
        said.cross_at([start, start + 1]);
    }
    said.cross(&OPEN);
    said.cross(&CLOSE);
    said.cross(&HELPERS);
    said.cross(&["ilova", "ilovasi", "ilovasini", "dastur", "dasturi", "dasturini", "sayti", "saytini", "papkasi", "papkasini"]);
    let what = known(&name(&said.rest()));
    if what.is_empty() {
        return None;
    }
    Some(if shut { Intent::Close { what } } else { Intent::Open { what } })
}

/// The names people give to what Windows calls otherwise.
fn known(heard: &str) -> String {
    const NAMES: [(&str, &[&str]); 17] = [
        ("youtube", &["youtube", "yutub", "yutup"]),
        ("telegram", &["telegram", "telegramm"]),
        ("whatsapp", &["whatsapp", "vatsap", "votsap"]),
        ("instagram", &["instagram", "insta"]),
        ("chrome", &["chrome", "xrom", "brauzer", "googlechrome"]),
        ("google", &["google", "gugl"]),
        ("notepad", &["notepad", "bloknot", "blaknot", "daftar"]),
        ("calculator", &["kalkulyator", "calculator", "hisoblagich"]),
        ("explorer", &["fayllar", "provodnik", "explorer", "papkalar", "kompyuterim"]),
        ("downloads", &["yuklamalar", "zagruzka", "yuklab olinganlar", "downloads"]),
        ("settings", &["sozlamalar", "sozlama", "nastroyka", "nastroyki"]),
        ("camera", &["kamera", "camera"]),
        ("photos", &["rasmlar", "suratlar", "galereya"]),
        ("calendar", &["kalendar", "taqvim", "calendar"]),
        ("word", &["word", "vord"]),
        ("excel", &["excel", "eksel"]),
        ("taskmgr", &["dispetcher", "vazifalar dispetcheri"]),
    ];
    let plain: Vec<String> = split(heard).into_iter().map(|word| word.plain).collect();
    let (whole, joined) = (plain.join(" "), plain.concat());
    NAMES
        .iter()
        .find(|(_, names)| names.iter().any(|name| alike(&whole, name) || alike(&joined, name) || alike(stem(&joined), name)))
        .map_or_else(|| heard.to_owned(), |(name, _)| (*name).to_owned())
}

#[cfg(test)]
#[path = "mind/tests.rs"]
mod tests;
