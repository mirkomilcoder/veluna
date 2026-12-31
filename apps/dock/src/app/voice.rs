//! Hey Veluna: the island is pressed, listens, does what was said and says
//! what it did. The words are understood on this PC (`veluna_voice`); only
//! what that does not know goes to the AI the user connected, as text.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::Result;
use chrono::{Datelike, Local, TimeZone, Timelike};
use veluna_config::WallpaperWorld;
use veluna_shell::{launcher, quick_controls, session, status, system, talks::Talks};
use veluna_voice::{
    due::{Due, LATE, List},
    mind::{Change, Fact, Intent, Media, Messenger, Moment, Radio, Site, understand},
    place,
    reply::{self, Line},
    when::Now,
};
use windows::{
    Win32::{
        Foundation::{LPARAM, WPARAM},
        Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_LWIN, VK_SNAPSHOT,
            },
            WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP},
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::App;
use crate::{
    care::{self, Player},
    ear::{self, Ear, Heard, Why},
    live::{
        care::{Answer, Care, Subject},
        voice::{Act, Stage, Voice},
    },
    wise::{self, Talk, Wisdom},
};

/// The ear or the AI has something to say.
pub(super) const HEARD: u32 = WM_APP + 72;
pub(super) const DUE_TIMER: usize = 41;
/// A question that is not answered goes away.
const PATIENCE: f32 = 14.0;
/// How long it stays after an answer that may be answered.
const STAYS: f32 = 7.0;
/// Of what was said before, this much goes with a question.
const RECALLS: usize = 6;

/// What came back from a thread.
enum Late {
    Apps(Vec<(String, String)>),
    /// The number of the question it answers.
    Wise(u32, String, Wisdom),
}

#[derive(Default)]
pub(super) struct State {
    ear: Option<Ear>,
    late: Arc<Mutex<Vec<Late>>>,
    apps: Vec<(String, String)>,
    /// Asked about, waiting for a yes, a time or the words to write.
    pending: Option<Intent>,
    controls: Option<quick_controls::QuickControls>,
    /// It answered and still listens: more may be said without its name.
    follows: bool,
    /// Which question is the last one: an older answer comes too late.
    turn: u32,
    /// The island shows what comes, and then goes on with learning its owner.
    after_fetch: bool,
    list: List,
    ringing: Option<Due>,
    /// A question with buttons is on the island, and heard as well.
    asks: bool,
    /// The screen is locked: it does not listen.
    locked: bool,
    /// When the ear was started last; one that ends at once is not started
    /// again and again.
    started: Option<Instant>,
}

/// The last questions with their answers.
fn recalled(talk: &veluna_shell::talks::Talk) -> Talk {
    let mut pairs: Talk = talk
        .lines
        .windows(2)
        .filter(|two| two[0].role == "user" && two[1].role == "assistant")
        .map(|two| (two[0].text.clone(), two[1].text.clone()))
        .collect();
    let extra = pairs.len().saturating_sub(RECALLS);
    pairs.drain(..extra);
    pairs
}

fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna").join(name))
}

fn now() -> Now {
    let now = Local::now();
    Now {
        hour: now.hour(),
        minute: now.minute(),
        weekday: now.weekday().num_days_from_monday(),
    }
}

/// When that is, in seconds since 1970.
fn at(moment: Moment) -> i64 {
    let now = Local::now();
    match moment {
        Moment::After { seconds } => now.timestamp() + i64::from(seconds),
        Moment::At { days, hour, minute } => now
            .date_naive()
            .checked_add_days(chrono::Days::new(days.into()))
            .and_then(|day| day.and_hms_opt(hour, minute, 0))
            .and_then(|time| Local.from_local_datetime(&time).earliest())
            .map_or(now.timestamp() + 60, |time| time.timestamp()),
    }
}

fn date() -> String {
    const DAYS: [&str; 7] = ["dushanba", "seshanba", "chorshanba", "payshanba", "juma", "shanba", "yakshanba"];
    const MONTHS: [&str; 12] = [
        "yanvar", "fevral", "mart", "aprel", "may", "iyun", "iyul", "avgust", "sentabr", "oktabr", "noyabr", "dekabr",
    ];
    let now = Local::now();
    format!(
        "Bugun {}-{}, {}",
        now.day(),
        MONTHS[now.month0() as usize],
        DAYS[now.weekday().num_days_from_monday() as usize],
    )
}

/// How long it takes to read, in seconds.
fn reading(text: &str) -> f32 {
    (1.9 + text.chars().count() as f32 * 0.055).clamp(2.6, 14.0)
}

fn changed(from: u8, change: Change) -> u8 {
    match change {
        Change::Up => from.saturating_add(12).min(100),
        Change::Down => from.saturating_sub(12),
        Change::To(share) => share.min(100) as u8,
        Change::Off => 0,
        Change::On => from.max(30),
    }
}

fn next_world(world: WallpaperWorld) -> &'static str {
    use WallpaperWorld as W;
    match world {
        W::Day => "dawn",
        W::Dawn => "noon",
        W::Noon => "dusk",
        W::Dusk => "evening",
        W::Evening => "night",
        W::Night => "ocean",
        W::Ocean => "emerald",
        W::Emerald => "violet",
        W::Violet => "silver",
        W::Silver => "rest",
        W::Rest => "day",
    }
}

/// Folders people name.
fn folder(said: &str) -> Option<String> {
    let said = veluna_voice::words::plain(&said.replace(' ', ""));
    let home = std::env::var("USERPROFILE").ok()?;
    let own = |names: &[&str]| names.iter().any(|name| said.starts_with(name));
    if own(&["yuklama", "yuklangan", "downloads", "zagruzk"]) {
        system::downloads_folder()
    } else if own(&["hujjat", "documents", "dokument"]) {
        Some(format!("{home}\\Documents"))
    } else {
        None
    }
}

/// Windows' own picture of the screen, once the island is out of it.
fn screenshot() {
    let _ = std::thread::Builder::new().name("veluna-screenshot".into()).spawn(|| {
        std::thread::sleep(Duration::from_millis(900));
        let key = |key, up| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                    ..Default::default()
                },
            },
        };
        let keys = [key(VK_LWIN, false), key(VK_SNAPSHOT, false), key(VK_SNAPSHOT, true), key(VK_LWIN, true)];
        // SAFETY: Whole, initialised key events.
        unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    });
}

/// Rings until [`hush`], or once.
fn ring(on: bool) {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let sound = format!("{system}\\Media\\{}.wav", if on { "Alarm01" } else { "Windows Notify Calendar" });
    let kind = SND_FILENAME | SND_ASYNC | SND_NODEFAULT;
    // SAFETY: The name is read before the call returns.
    unsafe {
        let _ = PlaySoundW(&HSTRING::from(sound), None, if on { kind | SND_LOOP } else { kind });
    }
}

/// Windows' own small sound for "I am listening".
fn chime() {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    // SAFETY: The name is read before the call returns.
    unsafe {
        let sound = HSTRING::from(format!("{system}\\Media\\Speech On.wav"));
        let _ = PlaySoundW(&sound, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
    }
}

fn hush() {
    // SAFETY: Stops what this process plays that way.
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC);
    }
}

fn note(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let home = std::env::var_os("USERPROFILE").ok_or_else(|| std::io::Error::other("no home"))?;
    let documents = PathBuf::from(home).join("Documents");
    std::fs::create_dir_all(&documents)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(documents.join("Veluna eslatmalar.txt"))?;
    writeln!(file, "{}  {text}", Local::now().format("%d.%m.%Y %H:%M"))
}

impl App {
    fn voice_say(&mut self, voice: Voice, seconds: Option<f32>) -> Result<()> {
        let gfx = self.gfx.clone();
        match &mut self.live {
            Some(live) => live.voice_say(&gfx, voice, seconds),
            None => Ok(()),
        }
    }

    fn voice_rest(&mut self) -> Result<()> {
        let gfx = self.gfx.clone();
        match &mut self.live {
            Some(live) => live.voice_over(&gfx),
            None => Ok(()),
        }
    }

    pub(super) fn voice_act(&mut self, act: Act) -> Result<()> {
        match act {
            Act::Start => self.voice_start(),
            Act::Stop => {
                self.voice.pending = None;
                self.voice.turn += 1;
                if let Some(ear) = &mut self.voice.ear {
                    ear.stop();
                }
                self.voice_rest()
            }
            Act::Over => {
                // Nobody answered: it is not done.
                self.voice.pending = None;
                if let Some(ear) = &mut self.voice.ear {
                    ear.stop();
                }
                self.voice_rest()
            }
            Act::Type => {
                self.voice_rest()?;
                crate::search_worker::open_under_island();
                Ok(())
            }
            Act::Enable => self.voice_setup(),
            Act::Fetch => {
                self.voice.after_fetch = true;
                if self.with_ear(|ear| ear.fetch(false)) {
                    self.voice_say(fetching(0.0), None)
                } else {
                    self.voice_failed(Why::Disk)
                }
            }
            Act::Teach => self.voice_teach(),
            Act::Yes => self.voice_said("ha"),
            Act::No => self.voice_said("yoʻq"),
        }
    }

    /// Tells the ear, starting it if it went to rest.
    fn with_ear(&mut self, told: impl Fn(&mut Ear) -> bool) -> bool {
        if self.voice.ear.as_mut().is_some_and(&told) {
            return true;
        }
        self.voice.started = Some(Instant::now());
        match Ear::start(super::lifecycle::main_window(), HEARD) {
            Ok(mut ear) => {
                ear.settle(self.voice_wakes(), self.config.voice_owner, self.config.voice_strong);
                let heard = told(&mut ear);
                self.voice.ear = Some(ear);
                heard
            }
            Err(error) => {
                veluna_shell::log::line(&format!("voice: {error:#}"));
                false
            }
        }
    }

    /// Whether it should listen for its name now.
    fn voice_wakes(&self) -> bool {
        self.config.voice_on && self.config.voice_wake && !self.voice.locked && ear::pack::is_here()
    }

    /// As the settings and the lock are now.
    pub(super) fn sync_voice(&mut self) {
        let (wakes, owner, strong) = (self.voice_wakes(), self.config.voice_owner, self.config.voice_strong);
        match &mut self.voice.ear {
            Some(ear) => {
                ear.settle(wakes, owner, strong);
            }
            None if wakes => {
                self.with_ear(|_| true);
            }
            None => {}
        }
    }

    pub(super) fn voice_locked(&mut self, locked: bool) {
        self.voice.locked = locked;
        if locked {
            let _ = self.voice_act(Act::Stop);
        }
        self.sync_voice();
    }

    /// From the settings: `strong` for the large recognizer.
    pub(super) fn voice_fetch(&mut self, strong: bool) -> Result<()> {
        if self.with_ear(|ear| ear.fetch(strong)) { Ok(()) } else { self.voice_failed(Why::Disk) }
    }

    /// From off to ready, step by step: what is there already is passed over.
    pub(super) fn voice_setup(&mut self) -> Result<()> {
        self.voice_keep("voiceOn", true)?;
        self.config.voice_on = true;
        if ear::pack::is_here() && ear::pack::call().is_some() {
            self.sync_voice();
            return self.voice_say(ready(self.config.voice_wake), Some(6.0));
        }
        self.voice_teach()
    }

    pub(super) fn voice_teach(&mut self) -> Result<()> {
        if !ear::pack::is_here() || !ear::pack::knows_voices() {
            return self.voice_act(Act::Fetch);
        }
        self.voice.pending = None;
        if !self.with_ear(Ear::teach) {
            return self.voice_failed(Why::Broken);
        }
        self.voice_say(teaching(0, false), None)
    }

    /// It is spoken to: whatever it asked or rang for gives way.
    fn voice_takes_over(&mut self) {
        self.voice.pending = None;
        self.voice.asks = false;
        self.voice.follows = false;
        if self.config.voice_new_chat {
            Talks::here().begin();
        }
        if self.voice.ringing.is_some() {
            self.reminder_answered(Answer::Yes);
        }
        self.voice_apps();
    }

    pub(super) fn voice_start(&mut self) -> Result<()> {
        self.voice_takes_over();
        if !self.config.voice_on || !ear::pack::is_here() {
            let offer = Voice::new(Stage::Telling, "Veluna AI hali yoqilmagan")
                .line("Yoqsangiz, o‘zbekcha tinglashni yuklaydi (80 MB), keyin 5 ta qisqa gapingizdan ovozingizni tanib oladi. Keyin faqat sizga javob beradi.")
                .button(Act::Enable, "Yoqish")
                .button(Act::Over, "Hozir emas");
            return self.voice_say(offer, Some(40.0));
        }
        self.voice_listen(Line::Listening.text(), "")
    }

    fn voice_listen(&mut self, title: &str, heard: &str) -> Result<()> {
        self.voice.asks = false;
        if !self.with_ear(Ear::listen) {
            return self.voice_failed(Why::Broken);
        }
        self.voice_say(Voice::new(Stage::Listening, title).heard(heard), None)
    }

    /// Keeps a choice made by voice, as the settings would.
    fn voice_keep(&self, name: &str, on: bool) -> Result<()> {
        let patch = serde_json::Map::from_iter([(name.to_owned(), on.into())]);
        veluna_config::update_preferences(&veluna_config::default_path(), patch)?;
        veluna_shell::dock_link::notify_config_changed();
        Ok(())
    }

    /// The list of apps, read again each time: one may have been installed.
    fn voice_apps(&mut self) {
        let late = self.voice.late.clone();
        let window = super::lifecycle::main_window().0 as isize;
        if self.voice.controls.is_none() {
            self.voice.controls = quick_controls::QuickControls::start(window, 0).ok();
        }
        let _ = std::thread::Builder::new().name("veluna-apps".into()).spawn(move || {
            // SAFETY: The thread is this function's own.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            tell(&late, window, Late::Apps(veluna_search::installed_apps()));
        });
    }

    fn voice_failed(&mut self, why: Why) -> Result<()> {
        self.voice.after_fetch = false;
        self.voice.asks = false;
        self.voice.pending = None;
        let (title, line) = match why {
            Why::Denied => (
                "Mikrofonga ruxsat yo‘q",
                "Windows sozlamalarida Maxfiylik, Mikrofon bo‘limidan yoqing.",
            ),
            Why::NoMicrophone => ("Mikrofon topilmadi", "Ulanganini tekshirib, qayta bosing."),
            Why::Network => ("Yuklab bo‘lmadi", "Internetni tekshirib, qayta urinib ko‘ring."),
            Why::Broken => ("Tinglash ishga tushmadi", "Qayta yuklab ko‘ring."),
            Why::Disk => ("Diskka yozib bo‘lmadi", "Joy borligini tekshiring."),
            Why::Unlike => (
                "Har safar boshqacha eshitildi",
                "Jimroq joyda, mikrofonga yaqinroq turib, qayta urinib ko‘ring.",
            ),
        };
        if why == Why::Broken {
            // The next press fetches it again instead of failing again.
            self.voice.ear = None;
            ear::pack::remove_light();
        }
        if why == Why::Unlike {
            let again = Voice::new(Stage::Telling, title).line(line).button(Act::Teach, "Qayta").button(Act::Over, "Keyin");
            return self.voice_say(again, Some(20.0));
        }
        self.voice_say(Voice::new(Stage::Telling, title).line(line), Some(6.0))
    }

    /// What the ear or a thread has told since the last time.
    pub(super) fn voice_heard(&mut self) -> Result<()> {
        let late = std::mem::take(&mut *self.voice.late.lock().unwrap_or_else(PoisonError::into_inner));
        for one in late {
            match one {
                Late::Apps(apps) if !apps.is_empty() => self.voice.apps = apps,
                Late::Apps(_) => {}
                Late::Wise(turn, words, wisdom) if turn == self.voice.turn => self.voice_wise(&words, wisdom)?,
                Late::Wise(..) => {}
            }
        }
        let heard = self.voice.ear.as_ref().map(Ear::take).unwrap_or_default();
        for one in heard {
            let listens = self.live.as_ref().is_some_and(crate::live::LiveIsland::is_voice);
            match one {
                Heard::Gone => {
                    self.voice.ear = None;
                    self.voice.controls = None;
                    if listens {
                        self.voice_rest()?;
                    }
                    if self.voice_wakes() {
                        if self.voice.started.is_some_and(|at| at.elapsed() > Duration::from_secs(60)) {
                            self.sync_voice();
                        } else {
                            veluna_shell::log::line("voice: the ear ended at once; not started again");
                        }
                    }
                }
                // The first time it is what the user waits for. Later it is
                // seen in the settings, and the island is not kept by it.
                Heard::Fetched { v, .. } => {
                    if self.voice.after_fetch {
                        self.voice_say(fetching(v), None)?;
                    }
                }
                Heard::Ready { strong: true } => {
                    self.voice_keep("voiceStrong", true)?;
                    self.voice_say(
                        Voice::new(Stage::Telling, "Kuchli tinglash tayyor").line("Endi gaplaringizni aniqroq tushunaman."),
                        Some(5.0),
                    )?;
                }
                Heard::Ready { strong: false } => {
                    if std::mem::take(&mut self.voice.after_fetch) {
                        self.voice_teach()?;
                    }
                }
                Heard::Taught { n } if listens => {
                    ring(false);
                    self.voice_say(teaching(n, false), None)?;
                }
                Heard::Again { n } if listens => self.voice_say(teaching(n, true), None)?,
                Heard::Learned { owner } => {
                    self.voice_keep("voiceWake", true)?;
                    let told = if owner {
                        ready(true)
                    } else {
                        // It is called by anybody then, and says so.
                        Voice::new(Stage::Telling, "Ismimni eslab qoldim")
                            .line("Ovozingizni esa ajrata olmadim, joy shovqinli bo‘ldi shekilli. Hozircha hammaga javob beraman.")
                            .button(Act::Teach, "Qayta o‘rgatish")
                            .button(Act::Over, "Mayli")
                    };
                    self.voice_say(told, Some(if owner { 7.0 } else { 20.0 }))?;
                }
                Heard::Stranger => {
                    self.voice.pending = None;
                    self.voice_say(Voice::new(Stage::Telling, "Kechirasiz, men faqat egamga javob beraman"), Some(3.0))?;
                }
                Heard::Called if !self.voice.locked => {
                    // Whatever it was asking is not what was called for.
                    self.voice_takes_over();
                    chime();
                    self.voice_say(Voice::new(Stage::Listening, Line::Listening.text()), None)?;
                }
                Heard::Weighing if listens && !self.voice.asks => {
                    self.voice_say(Voice::new(Stage::Thinking, "Tushunyapman…"), None)?;
                }
                Heard::Failed { why } => self.voice_failed(why)?,
                // Whatever is still said after the island was closed.
                _ if !listens => {}
                Heard::Open | Heard::Called | Heard::Weighing | Heard::Taught { .. } | Heard::Again { .. } => {}
                // A question keeps its buttons while its answer is spoken.
                Heard::Part { .. } | Heard::Silent if self.voice.asks => {}
                // Nothing more to say: the answer stays its time.
                Heard::Silent if self.voice.follows => self.voice.follows = false,
                Heard::Level { v } => {
                    if let Some(live) = &mut self.live {
                        live.voice_level(v)?;
                    }
                }
                Heard::Part { t } => self.voice_say(Voice::new(Stage::Listening, t), None)?,
                Heard::Silent => {
                    self.voice.pending = None;
                    self.voice_say(Voice::new(Stage::Telling, "Eshitmadim").line("Bosib, qayta ayting."), Some(2.4))?;
                }
                Heard::Said { t } => self.voice_said(&t)?,
            }
        }
        Ok(())
    }

    fn voice_said(&mut self, words: &str) -> Result<()> {
        self.voice.turn += 1;
        self.voice.follows = false;
        self.voice.asks = false;
        if let Some(ear) = &mut self.voice.ear {
            ear.stop();
        }
        let mut intent = understand(words, now());
        if let Some(pending) = self.voice.pending.take() {
            match (pending, intent) {
                (_, Intent::No | Intent::Cancel) => return self.voice_tell("", Line::Cancelled.text()),
                (Intent::Message { app, who, text }, _) if text.is_empty() => {
                    intent = Intent::Message { app, who, text: words.to_owned() };
                }
                (Intent::AskWhen { what }, _) => {
                    // The time alone says nothing: what for was said before.
                    intent = understand(&format!("{words} {what} eslat"), now());
                }
                (pending, Intent::Yes) => return self.voice_do(words, pending),
                // Something else was asked instead of an answer.
                (_, other) => intent = other,
            }
        }
        self.voice_intent(words, intent)
    }

    /// Asks first, or does it.
    fn voice_intent(&mut self, words: &str, intent: Intent) -> Result<()> {
        if intent == Intent::Unknown && wise::is_connected(&self.config) {
            return self.voice_think(words);
        }
        let Some(question) = reply::question(&intent) else {
            return self.voice_do(words, intent);
        };
        let answers = matches!(&intent, Intent::Message { text, .. } if text.is_empty())
            || matches!(intent, Intent::AskWhen { .. });
        self.voice.pending = Some(intent);
        if answers {
            // It is answered in words.
            return self.voice_listen(&question.text, words);
        }
        self.voice_ask(&question.text)
    }

    /// Answered by a click or by a word, whichever comes first.
    fn voice_ask(&mut self, question: &str) -> Result<()> {
        self.voice.asks = self.with_ear(Ear::listen);
        self.voice_say(
            Voice::new(Stage::Telling, question)
                .button(Act::Yes, "Ha")
                .button(Act::No, "Yo‘q"),
            Some(PATIENCE),
        )
    }

    fn voice_tell(&mut self, heard: &str, text: &str) -> Result<()> {
        self.voice_say(Voice::new(Stage::Telling, text).heard(heard), Some(reading(text)))
    }

    /// Says it and listens on, if that is wanted: a talk needs its name once.
    fn voice_answer(&mut self, heard: &str, text: &str) -> Result<()> {
        self.voice.follows = self.config.voice_follow && self.with_ear(Ear::listen);
        let stays = if self.voice.follows { reading(text).max(STAYS) } else { reading(text) };
        self.voice_say(Voice::new(Stage::Telling, text).heard(heard), Some(stays))
    }

    fn voice_think(&mut self, words: &str) -> Result<()> {
        let (config, talk) = (self.config.clone(), recalled(&Talks::here().current()));
        let (turn, words) = (self.voice.turn, words.to_owned());
        let (late, window) = (self.voice.late.clone(), super::lifecycle::main_window().0 as isize);
        self.voice_say(Voice::new(Stage::Thinking, "O‘ylayapman…").heard(&words), None)?;
        let clock = format!("{}, {}", Local::now().format("%Y-%m-%d %H:%M"), date());
        let started = std::thread::Builder::new().name("veluna-wise".into()).spawn(move || {
            let wisdom = wise::ask(&config, &talk, &words, &clock);
            tell(&late, window, Late::Wise(turn, words, wisdom));
        });
        if started.is_err() {
            return self.voice_tell("", Line::AskAgain.text());
        }
        Ok(())
    }

    fn voice_wise(&mut self, words: &str, wisdom: Wisdom) -> Result<()> {
        match wisdom {
            Wisdom::Said(text) => {
                Talks::here().add(words, &text);
                self.voice_answer(words, &text)
            }
            // Its own words must not send it round in circles.
            Wisdom::Wants(Intent::Unknown) => self.voice_tell(words, Line::AskAgain.text()),
            // A guess of an AI closes nothing without a yes.
            Wisdom::Wants(intent @ Intent::Close { .. }) => {
                let Intent::Close { what } = &intent else { return Ok(()) };
                let question = format!("{what} yopilsinmi?");
                self.voice.pending = Some(intent);
                self.voice_ask(&question)
            }
            Wisdom::Wants(intent) => self.voice_intent(words, intent),
            Wisdom::Offline => self.voice_tell(words, Line::Offline.text()),
            Wisdom::Refused => self.voice_tell(words, "AI javob bermadi. Birozdan keyin qayta so‘rang."),
        }
    }

    /// Does it, and says what was really done.
    fn voice_do(&mut self, words: &str, intent: Intent) -> Result<()> {
        let said = reply::answer(&intent, wise::is_connected(&self.config)).text;
        // Music and films would be taken for more words.
        let goes_on = matches!(
            intent,
            Intent::Tell { .. }
                | Intent::Sum { .. }
                | Intent::NoAnswer
                | Intent::Hello
                | Intent::NewTalk
                | Intent::Unknown
                | Intent::Volume { .. }
                | Intent::Brightness { .. }
                | Intent::Switch { .. }
                | Intent::Note { .. }
                | Intent::Alarm { .. }
                | Intent::Remind { .. }
                | Intent::Wallpaper
        );
        let text = match self.voice_done(intent)? {
            Told::Nothing => return self.voice_rest(),
            Told::Usual => said,
            Told::Own(text) => text,
        };
        if goes_on { self.voice_answer(words, &text) } else { self.voice_tell(words, &text) }
    }

    fn voice_done(&mut self, intent: Intent) -> Result<Told> {
        let none = || Told::Own(Line::NotFound.text().to_owned());
        Ok(match intent {
            Intent::Open { what } => {
                if let Some(folder) = folder(&what) {
                    veluna_search::open(folder);
                    return Ok(Told::Usual);
                }
                if let Some(index) = place::app(&what, self.voice.apps.iter().map(|(name, _)| name.as_str())) {
                    let (name, target) = self.voice.apps[index].clone();
                    if !veluna_search::focus_existing_app(&target) {
                        veluna_search::open(target);
                    }
                    Told::Own(format!("{name} ochilyapti"))
                } else if let Some(site) = place::site(&what) {
                    veluna_search::open(site.to_owned());
                    Told::Usual
                } else {
                    Told::Own(format!("“{what}” degan ilovani topolmadim"))
                }
            }
            Intent::Close { what } => {
                let open: Vec<(isize, String)> =
                    self.windows.iter().map(|window| (window.hwnd, window.app_id.clone())).collect();
                let named: Vec<(isize, String, String)> = open
                    .into_iter()
                    .map(|(hwnd, id)| {
                        let name = self.name_of(&id);
                        (hwnd, id, name)
                    })
                    .collect();
                let Some(index) = place::app(&what, named.iter().map(|(_, _, name)| name.as_str())) else {
                    return Ok(Told::Own(format!("“{what}” ochiq emas")));
                };
                let (_, id, name) = named[index].clone();
                let own: Vec<isize> = named.iter().filter(|(_, own, _)| *own == id).map(|(hwnd, ..)| *hwnd).collect();
                launcher::close(&own);
                Told::Own(format!("{name} yopilyapti"))
            }
            Intent::Find { site, query } => {
                let query = wise::encoded(&query);
                veluna_search::open(match site {
                    Site::Google => format!("https://www.google.com/search?q={query}"),
                    Site::Youtube => format!("https://www.youtube.com/results?search_query={query}"),
                    Site::Wikipedia => format!("https://uz.wikipedia.org/w/index.php?search={query}"),
                    Site::Maps => format!("https://www.google.com/maps/search/{query}"),
                });
                Told::Usual
            }
            Intent::Play { query } if query.is_empty() => {
                care::player(Player::Resume);
                Told::Usual
            }
            Intent::Play { query } => {
                let _ = std::thread::Builder::new()
                    .name("veluna-song".into())
                    .spawn(move || veluna_search::open(wise::song(&query)));
                Told::Usual
            }
            Intent::Media { act } => {
                care::player(match act {
                    Media::Pause => Player::Pause,
                    Media::Resume => Player::Resume,
                    Media::Next => Player::Next,
                    Media::Previous => Player::Previous,
                });
                Told::Usual
            }
            Intent::Volume { change } => {
                let window = super::lifecycle::main_window().0 as isize;
                let Some(mut speaker) = status::AudioWatch::new(window, 0) else {
                    return Ok(none());
                };
                let Some(now) = speaker.volume() else {
                    return Ok(none());
                };
                match change {
                    Change::Off if !now.muted => speaker.toggle_mute()?,
                    Change::On if now.muted => speaker.toggle_mute()?,
                    Change::Off => {}
                    change => speaker.set_percent(changed(now.percent, change))?,
                }
                Told::Usual
            }
            Intent::Brightness { change } => {
                let Some(controls) = &self.voice.controls else {
                    return Ok(none());
                };
                let Some(now) = controls.snapshot().brightness else {
                    return Ok(Told::Own("Bu ekran yorug‘ligini Windows boshqara olmaydi".into()));
                };
                // Never dark: nothing could be read any more.
                controls.send(quick_controls::Command::Brightness(changed(now, change).max(5)));
                Told::Usual
            }
            Intent::Switch { what, on } => {
                let command = match what {
                    Radio::Wifi => quick_controls::Command::Wifi(on),
                    Radio::Bluetooth => quick_controls::Command::Bluetooth(on),
                    Radio::Airplane => quick_controls::Command::Airplane(on),
                    Radio::NightLight => {
                        veluna_shell::warmth::set(on);
                        return Ok(Told::Usual);
                    }
                    Radio::Focus => {
                        veluna_search::open("ms-settings:quiethours".into());
                        return Ok(Told::Own("Bezovta qilma sahifasini ochdim".into()));
                    }
                };
                let Some(controls) = &self.voice.controls else {
                    return Ok(none());
                };
                controls.send(command);
                Told::Usual
            }
            Intent::Alarm { at: moment } => {
                if let Moment::After { seconds } = moment
                    && seconds <= 3 * 3600
                    && self.live.as_mut().is_some_and(|live| live.count(seconds))
                {
                    return Ok(Told::Own(format!("Taymer: {}", reply::moment(moment))));
                }
                self.promise(Due { at: at(moment), what: String::new(), alarm: true });
                Told::Usual
            }
            Intent::Remind { at: moment, what } => {
                self.promise(Due { at: at(moment), what, alarm: false });
                Told::Usual
            }
            Intent::Note { text } => match note(&text) {
                Ok(()) => Told::Own("Yozib qo‘ydim: Hujjatlar, “Veluna eslatmalar”".into()),
                Err(_) => Told::Own("Yozib bo‘lmadi".into()),
            },
            Intent::Message { app, text, .. } => {
                let (name, address) = match app {
                    Messenger::Telegram => ("Telegram", format!("tg://msg_url?url={}", wise::encoded(&text))),
                    Messenger::Whatsapp => ("WhatsApp", format!("whatsapp://send?text={}", wise::encoded(&text))),
                };
                if place::app(name, self.voice.apps.iter().map(|(name, _)| name.as_str())).is_none() {
                    return Ok(Told::Own(format!("{name} o‘rnatilmagan ekan")));
                }
                veluna_search::open(address);
                Told::Own(format!("{name} ochildi. Kimga ekanini tanlab, yuboring."))
            }
            Intent::Call { app, who } => {
                let name = if app == Messenger::Telegram { "telegram" } else { "whatsapp" };
                self.voice_done(Intent::Open { what: name.into() })?;
                Told::Own(format!("Ilovani ochdim. {who} ga qo‘ng‘iroqni o‘zingiz bosasiz."))
            }
            Intent::Tell { what } => Told::Own(match what {
                Fact::Time => format!("Soat {}", Local::now().format("%H:%M")),
                Fact::Date => date(),
                Fact::Weather => match self.weather_words() {
                    Some(words) => words,
                    None => "Ob-havo hali yoqilmagan. Uni Veluna sozlamasidan yoqing.".into(),
                },
                Fact::Battery => match system::battery() {
                    Some(battery) => format!(
                        "Zaryad {} foiz{}",
                        battery.percent,
                        if battery.charging { ", quvvatlanyapti" } else { "" },
                    ),
                    None => "Bu kompyuterda batareya yo‘q".into(),
                },
                Fact::Self_ => return Ok(Told::Usual),
            }),
            Intent::Screenshot => {
                screenshot();
                Told::Nothing
            }
            Intent::Lock => {
                session::lock()?;
                Told::Nothing
            }
            Intent::Sleep => {
                session::sleep()?;
                Told::Nothing
            }
            Intent::Power { restart } => {
                if restart {
                    session::restart()?;
                } else {
                    session::shut_down()?;
                }
                Told::Usual
            }
            Intent::Launchpad => {
                crate::search_worker::open_launchpad();
                Told::Nothing
            }
            Intent::Desktop => {
                launcher::show_desktop();
                Told::Nothing
            }
            Intent::Wallpaper => {
                let patch = serde_json::Map::from_iter([
                    ("liveWallpaper".to_owned(), true.into()),
                    ("liveWallpaperWorld".to_owned(), next_world(self.config.live_wallpaper_world).into()),
                ]);
                veluna_config::update_preferences(&veluna_config::default_path(), patch)?;
                veluna_shell::dock_link::notify_config_changed();
                Told::Own("Fon almashdi".into())
            }
            Intent::Cancel | Intent::No | Intent::Yes => Told::Nothing,
            Intent::NewTalk => {
                Talks::here().begin();
                Told::Usual
            }
            Intent::Sum { .. }
            | Intent::NoAnswer
            | Intent::Bye
            | Intent::AskWhen { .. }
            | Intent::Thanks
            | Intent::Hello
            | Intent::Unknown => Told::Usual,
        })
    }

    // ---- What was promised for later ----

    /// As the dock starts: what was promised is still there.
    pub(super) fn recall_promises(&mut self) {
        self.voice.list = file("reminders.json")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        self.wait_for_promises();
    }

    fn promise(&mut self, due: Due) {
        self.voice.list.add(due);
        self.keep_promises();
    }

    fn keep_promises(&mut self) {
        if let Some(path) = file("reminders.json")
            && let Ok(text) = serde_json::to_vec(&self.voice.list)
        {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            if let Err(error) = std::fs::write(path, text) {
                veluna_shell::log::line(&format!("reminders: {error}"));
            }
        }
        self.wait_for_promises();
    }

    fn wait_for_promises(&self) {
        // SAFETY: A timer on our own window.
        unsafe {
            match self.voice.list.next(Local::now().timestamp()) {
                // The clock may be set and the PC may sleep: it looks again
                // at least twice a minute.
                Some(seconds) => {
                    SetTimer(Some(self.input), DUE_TIMER, seconds.min(30) as u32 * 1000, None);
                }
                None => {
                    let _ = KillTimer(Some(self.input), DUE_TIMER);
                }
            }
        }
    }

    pub(super) fn promises_tick(&mut self) -> Result<()> {
        let busy = self
            .live
            .as_ref()
            .is_none_or(|live| live.is_asking() || live.is_voice());
        if self.voice.ringing.is_some() || busy {
            // One after another, and not over an answer.
            // SAFETY: A timer on our own window.
            unsafe { SetTimer(Some(self.input), DUE_TIMER, 5000, None) };
            return Ok(());
        }
        let now = Local::now().timestamp();
        let Some(due) = self.voice.list.take(now) else {
            self.wait_for_promises();
            return Ok(());
        };
        self.keep_promises();
        let late = now - due.at > LATE;
        let clock = Local
            .timestamp_opt(due.at, 0)
            .earliest()
            .map(|at| at.format("%H:%M").to_string())
            .unwrap_or_default();
        let title = match (due.alarm, due.what.is_empty()) {
            (true, _) => "Budilnik".to_owned(),
            (false, true) => "Eslatma".to_owned(),
            (false, false) => due.what.clone(),
        };
        let line = if late {
            format!("Soat {clock} da eslatmoqchi edim, kompyuter o‘chiq ekan")
        } else {
            format!("Soat {clock}")
        };
        let asks = Care::new(Subject::Reminder, title, line, 60)
            .answer(Answer::Yes, "Bo‘ldi")
            .answer(Answer::Later, "10 daqiqadan keyin");
        ring(due.alarm && !late);
        self.voice.ringing = Some(due);
        self.ask(asks)?;
        Ok(())
    }

    pub(super) fn reminder_answered(&mut self, answer: Answer) {
        hush();
        let ringing = self.voice.ringing.take();
        if answer == Answer::Later
            && let Some(due) = ringing
        {
            self.promise(Due { at: Local::now().timestamp() + 600, ..due });
        }
    }
}

enum Told {
    /// What is always said for it.
    Usual,
    Own(String),
    /// It is seen by itself.
    Nothing,
}

fn fetching(share: f32) -> Voice {
    Voice::new(Stage::Fetching, "O‘zbekcha tinglash yuklanyapti")
        .line("Bir marta, 80 MB. Tayyor bo‘lsa, o‘zim davom etaman.")
        .share(share)
}

fn ready(wakes: bool) -> Voice {
    let line = if wakes {
        "Istalgan payt “Hey Veluna” yoki “YouTube’ni och, Veluna” deng. Orolchani bossangiz ham eshitaman."
    } else {
        "Orolchani bosing va gapiring."
    };
    Voice::new(Stage::Telling, "Tayyor! Endi sizni taniyman").line(line)
}

/// What is to be said next, after `done` of them.
fn teaching(done: u8, again: bool) -> Voice {
    use veluna_voice::wake::LESSONS;
    // The last one is done: it only thinks now.
    let Some(lesson) = LESSONS.get(usize::from(done)) else {
        return Voice::new(Stage::Thinking, "Ovozingizni eslab qolyapman…");
    };
    let how = match (again, done) {
        (true, _) => "Yaxshi eshitmadim, yana bir marta.",
        (false, 0) => "Odatdagi ovozingizda ayting.",
        (false, _) => "Yaxshi! Endi buni ayting.",
    };
    Voice::new(Stage::Listening, format!("“{}”", lesson.say)).line(format!("{} / {}. {how}", done + 1, LESSONS.len()))
}

fn tell(late: &Mutex<Vec<Late>>, window: isize, one: Late) {
    late.lock().unwrap_or_else(PoisonError::into_inner).push(one);
    // SAFETY: A message without data to the dock's own window.
    unsafe {
        let window = windows::Win32::Foundation::HWND(window as *mut _);
        let _ = PostMessageW(Some(window), HEARD, WPARAM(0), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_stays_inside_the_scale() {
        assert_eq!(changed(95, Change::Up), 100);
        assert_eq!(changed(5, Change::Down), 0);
        assert_eq!(changed(40, Change::To(300)), 100);
    }

    #[test]
    fn a_moment_is_in_the_future() {
        let now = Local::now().timestamp();
        assert!((595..=605).contains(&(at(Moment::After { seconds: 600 }) - now)));
        assert!(at(Moment::At { days: 1, hour: 0, minute: 5 }) > now);
    }

    #[test]
    fn every_wallpaper_is_reached_and_none_twice() {
        let mut seen = vec!["day"];
        let mut world = WallpaperWorld::Day;
        for _ in 0..10 {
            let next = next_world(world);
            assert!(!seen.contains(&next), "{next}");
            seen.push(next);
            world = serde_json::from_value(next.into()).unwrap_or_default();
        }
        assert_eq!(next_world(world), "day");
    }
}
