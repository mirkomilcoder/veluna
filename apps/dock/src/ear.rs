//! Veluna's ear: the microphone and the recognizer, in a process of their own
//! (`veluna.exe --ear <pid>`), so that the hundred megabytes a language takes
//! are there only while somebody speaks, and a fault in the recognizer never
//! takes the dock with it.
//!
//! It is told what to do in lines on its input and tells what it hears in
//! lines of JSON on its output. Nothing it hears is written to a file or
//! leaves the PC. It goes when it has had nothing to hear for a while, or
//! when the dock goes.
//!
//! With "Veluna" on it stays. A quiet room costs next to nothing then:
//! the recognizer is only given what is louder than the room.

mod gate;
mod mic;
pub mod pack;
mod strong;
mod vosk;

use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

use gate::{Gate, Passed, Room};
use veluna_voice::{spot, wake::LESSONS};

pub const FLAG: &str = "--ear";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Nothing to hear for this long: the memory is given back.
const RESTS: Duration = Duration::from_secs(150);
pub const RATE: usize = 16_000;
/// Not a word for this long.
const SILENT: usize = RATE * 7;
/// Longer than anybody speaks to a machine in one breath.
const LONGEST: usize = RATE * 28;
/// The words have stood still for this long: whatever it is, it is over.
const STEADY: usize = RATE * 17 / 10;
/// And it has been quiet for so long: somebody who still speaks is not cut off
/// because the recognizer is behind.
const HUSH: usize = RATE * 8 / 10;
/// A room that is never quiet ends it at last.
const STUCK: usize = RATE * 4;
/// A plain command that is whole need not wait that long.
const CLEAR: usize = RATE * 6 / 10;

/// What the ear tells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "e", rename_all = "lowercase")]
pub enum Heard {
    /// The microphone is open: one can speak.
    Open,
    /// Its name was called; what follows is for it.
    Called,
    /// The whole sentence is here and is being written down better.
    Weighing,
    /// Its name was heard for the `n`th time while it learns.
    Taught { n: u8 },
    /// That was not what it had to be: once more, `n` are done. `name`: its
    /// name was in it at least.
    Again { n: u8, name: bool },
    /// It knows how it is called, and by whom.
    Learned { owner: bool },
    /// It was called, but not by its owner.
    Stranger,
    /// How loud it is now, 0 to 1.
    Level { v: f32 },
    /// The words so far.
    Part { t: String },
    /// The whole sentence.
    Said { t: String },
    /// Nobody said anything.
    Silent,
    /// How much of the language is here, 0 to 1.
    Fetched { v: f32, strong: bool },
    /// The language is here.
    Ready { strong: bool },
    Failed { why: Why },
    /// The process has ended.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// Windows does not let apps hear.
    Denied,
    /// There is no microphone.
    NoMicrophone,
    /// The language could not be fetched.
    Network,
    /// Its files are not what they have to be.
    Broken,
    /// No room on the disk, or it cannot be written.
    Disk,
}

// ---- In the dock ----

pub struct Ear {
    child: Child,
    input: ChildStdin,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Ear {
    /// Posts `message` to `window` whenever there is something to [`take`].
    ///
    /// [`take`]: Self::take
    pub fn start(window: HWND, message: u32) -> Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .args([FLAG, &std::process::id().to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("the ear did not start")?;
        let input = child.stdin.take().context("no input")?;
        let output = child.stdout.take().context("no output")?;
        let heard = Arc::<Mutex<Vec<Heard>>>::default();
        let (mine, window) = (heard.clone(), window.0 as isize);
        std::thread::Builder::new().name("veluna-ear".into()).spawn(move || {
            let tell = |one: Heard| {
                let mut all = mine.lock().unwrap_or_else(PoisonError::into_inner);
                // Only the last loudness counts.
                if matches!((&one, all.last()), (Heard::Level { .. }, Some(Heard::Level { .. }))) {
                    all.pop();
                }
                all.push(one);
                drop(all);
                // SAFETY: A message without data to the dock's own window.
                unsafe {
                    let _ = PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0));
                }
            };
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(one) = serde_json::from_str(&line) {
                    tell(one);
                }
            }
            tell(Heard::Gone);
        })?;
        Ok(Self { child, input, heard })
    }

    pub fn take(&self) -> Vec<Heard> {
        std::mem::take(&mut *self.heard.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn tell(&mut self, word: &str) -> bool {
        writeln!(self.input, "{word}").and_then(|()| self.input.flush()).is_ok()
    }

    /// Hears one sentence. `false` when the process is no more.
    pub fn listen(&mut self) -> bool {
        self.tell("listen")
    }

    pub fn stop(&mut self) -> bool {
        self.tell("stop")
    }

    pub fn fetch(&mut self, strong: bool) -> bool {
        self.tell(if strong { "fetch strong" } else { "fetch" })
    }

    /// Learns how its owner calls it.
    pub fn teach(&mut self) -> bool {
        self.tell("teach")
    }

    /// Whether it listens for its name, and writes with the large recognizer.
    /// `owner`: called by its name, it answers its owner only.
    pub fn settle(&mut self, wake: bool, owner: bool, strong: bool) -> bool {
        self.tell(if owner { "owner on" } else { "owner off" })
            && self.tell(if wake { "wake on" } else { "wake off" })
            && self.tell(if strong { "strong on" } else { "strong off" })
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.tell("quit");
        // It ends by itself with its input; a stuck one is not left behind.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---- In the ear's own process ----

fn say(one: &Heard) {
    if let Ok(line) = serde_json::to_string(one) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Listen,
    Stop,
    Teach,
    Fetch { strong: bool },
    Wake(bool),
    Owner(bool),
    Strong(bool),
    Quit,
}

fn order(line: &str) -> Option<Order> {
    Some(match line {
        "listen" => Order::Listen,
        "stop" => Order::Stop,
        "teach" => Order::Teach,
        "fetch" => Order::Fetch { strong: false },
        "fetch strong" => Order::Fetch { strong: true },
        "owner on" => Order::Owner(true),
        "owner off" => Order::Owner(false),
        "wake on" => Order::Wake(true),
        "wake off" => Order::Wake(false),
        "strong on" => Order::Strong(true),
        "strong off" => Order::Strong(false),
        "quit" => Order::Quit,
        _ => return None,
    })
}

/// A breath within what it is told is not longer.
const BREATH: usize = RATE;
/// After the microphone could not be opened, it is tried again this much
/// later: it may have been unplugged.
const AGAIN: Duration = Duration::from_secs(30);

pub fn run() -> Result<()> {
    let (sender, orders) = mpsc::channel();
    std::thread::Builder::new().name("veluna-orders".into()).spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(order) = order(line.trim())
                && (sender.send(order).is_err() || order == Order::Quit)
            {
                return;
            }
        }
        // The dock is gone.
        let _ = sender.send(Order::Quit);
    })?;
    let mut mind = Mind::default();
    let mut failed: Option<Instant> = None;
    loop {
        let watches = mind.wakes && pack::is_here() && failed.is_none_or(|at| at.elapsed() > AGAIN);
        let next = if watches {
            Ok(None)
        } else {
            orders.recv_timeout(if mind.wakes { Duration::from_secs(5) } else { RESTS }).map(Some)
        };
        let mode = match next {
            Ok(None) => Mode::Waits,
            Ok(Some(Order::Listen)) => Mode::Hears(Sentence::default()),
            Ok(Some(Order::Teach)) => Mode::Learns(Lessons::default()),
            Ok(Some(Order::Quit)) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Some(other)) => {
                mind.take(other);
                continue;
            }
            Err(RecvTimeoutError::Timeout) if mind.wakes || mind.fetching.load(Ordering::Acquire) => continue,
            Err(RecvTimeoutError::Timeout) => return Ok(()),
        };
        match mind.listen(mode, &orders) {
            Ends::Over => failed = None,
            Ends::Failed => failed = Some(Instant::now()),
            Ends::Quit => return Ok(()),
        }
    }
}

/// Loudness as the ear feels it, 0 to 1.
fn loudness(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|one| f64::from(*one).powi(2)).sum();
    let level = (sum / samples.len() as f64).sqrt() / 32768.0;
    ((20.0 * level.max(1e-6).log10() + 52.0) / 40.0).clamp(0.0, 1.0) as f32
}

enum Ends {
    Over,
    Failed,
    Quit,
}

/// What is being said to it.
#[derive(Default)]
struct Sentence {
    sound: Vec<i16>,
    heard: usize,
    /// Where the words last changed.
    moved: usize,
    /// How long it has been quiet.
    hush: usize,
    room: Room,
    words: String,
    /// What came before a pause, already settled.
    before: String,
    /// It was called by its name, not by a click: then whose voice it is
    /// matters. The call itself, as it sounded.
    call: Vec<i16>,
    /// What was said before its name, "YouTube'ni och, Veluna", and how it
    /// sounded.
    earlier: String,
    earlier_sound: Vec<i16>,
}

impl Sentence {
    /// The words without the end of its name, if it was called by it.
    fn own<'a>(&self, words: &'a str) -> &'a str {
        if self.call.is_empty() || !self.before.is_empty() { words } else { veluna_voice::wake::after_name(words) }
    }
}

enum Mode {
    /// For its name.
    Waits,
    Hears(Sentence),
    /// Its name, as its owner says it.
    Learns(Lessons),
}

/// What its owner has said of the lessons.
#[derive(Default)]
struct Lessons {
    /// How surely its name was heard in each.
    names: Vec<f32>,
    prints: Vec<Vec<f32>>,
    /// Of the one that is being said.
    sound: Vec<i16>,
    /// How surely its name is in it, and where it ends.
    name: (f32, usize),
    missed: u8,
}

impl Lessons {
    fn listen(&mut self, sound: &[i16], sure: f32) {
        self.sound.extend_from_slice(sound);
        if sure > self.name.0 {
            self.name = (sure, self.sound.len().saturating_sub(spot::LATE));
        }
    }

    /// Whether what was said so far is the lesson. `ended`: nothing follows.
    fn judge(&mut self, model: &vosk::Model, ended: bool) {
        // Shorter is a cough, or the lesson's own bell.
        let Some(lesson) = LESSONS.get(self.names.len()).filter(|_| self.sound.len() > RATE) else {
            if ended {
                self.sound.clear();
                self.name = Default::default();
            }
            return;
        };
        let named = self.name.0 >= spot::LIKELY;
        let right = named && {
            let (before, after) = self.sound.split_at(self.name.1);
            let before = &before[..before.len().saturating_sub(spot::LONG)];
            let (before, after) = (model.words(before), model.words(after));
            let fits = lesson.fits(&before, &after, self.missed > 0);
            if !fits {
                veluna_shell::log::line(&format!("ear: instead of {:?}: {before:?}, its name, {after:?}", lesson.say));
            }
            // Its name is there; the rest may be heard badly again and again.
            fits || ended && self.missed >= 2
        };
        if !right && !ended {
            return;
        }
        let (sound, name) = (std::mem::take(&mut self.sound), std::mem::take(&mut self.name));
        if right {
            self.missed = 0;
            self.names.push(name.0);
            self.prints.extend(model.print(&sound).map(|(print, _)| print));
            say(&Heard::Taught { n: self.names.len() as u8 });
        } else {
            self.missed += 1;
            say(&Heard::Again { n: self.names.len() as u8, name: named });
        }
    }

    fn are_over(&self) -> bool {
        self.names.len() >= LESSONS.len()
    }
}

#[derive(Default)]
struct Mind {
    model: Option<vosk::Model>,
    strong: Option<strong::Strong>,
    call: veluna_voice::wake::Call,
    owner: Option<veluna_voice::owner::Owner>,
    only_owner: bool,
    wakes: bool,
    writes_strong: bool,
    fetching: Arc<AtomicBool>,
}

impl Mind {
    /// What changes how it works, and nothing it has to do now.
    fn take(&mut self, order: Order) {
        match order {
            Order::Wake(on) => {
                self.wakes = on;
                self.call = pack::call().unwrap_or_default();
                self.owner = pack::owner();
            }
            Order::Owner(only) => self.only_owner = only,
            Order::Strong(on) => {
                self.writes_strong = on;
                if !on {
                    self.strong = None;
                }
            }
            Order::Fetch { strong } if !self.fetching.swap(true, Ordering::AcqRel) => {
                let fetching = self.fetching.clone();
                std::thread::spawn(move || {
                    let done = pack::fetch(strong, &|share| say(&Heard::Fetched { v: share, strong }));
                    fetching.store(false, Ordering::Release);
                    match done {
                        Ok(()) => say(&Heard::Ready { strong }),
                        Err(why) => say(&Heard::Failed { why }),
                    }
                });
            }
            _ => {}
        }
    }

    /// Starts the large recognizer if it is wanted: it has time to open while
    /// one speaks.
    fn ready_strong(&mut self) {
        if !self.writes_strong || !pack::is_strong_here() {
            self.strong = None;
        } else if !self.strong.as_mut().is_some_and(strong::Strong::is_alive) {
            self.strong = strong::Strong::start()
                .inspect_err(|error| veluna_shell::log::line(&format!("ear: {error:#}")))
                .ok();
        }
    }

    fn listen(&mut self, mode: Mode, orders: &Receiver<Order>) -> Ends {
        let open = Arc::new(AtomicBool::new(true));
        let (sender, sound) = mpsc::channel::<Result<Vec<i16>, Why>>();
        let going = open.clone();
        // The microphone opens first: what is said while the language is
        // still being read waits, and is not lost.
        let mic = std::thread::spawn(move || {
            if let Err(why) = mic::capture(&going, &sender) {
                let _ = sender.send(Err(why));
            }
        });
        let ends = self.hear(mode, orders, &sound);
        open.store(false, Ordering::Release);
        drop(sound);
        let _ = mic.join();
        ends
    }

    fn hear(&mut self, mut mode: Mode, orders: &Receiver<Order>, sound: &Receiver<Result<Vec<i16>, Why>>) -> Ends {
        // Nobody asked for anything while it waits: no word of its troubles.
        let quiet = matches!(mode, Mode::Waits);
        let failed = |why| {
            if !quiet {
                say(&Heard::Failed { why });
            }
            Ends::Failed
        };
        let first = match sound.recv_timeout(Duration::from_secs(4)) {
            Ok(Ok(first)) => first,
            Ok(Err(why)) => return failed(why),
            Err(_) => return failed(Why::NoMicrophone),
        };
        if !quiet {
            say(&Heard::Open);
        }
        // What tells voices apart may have come after the model was opened.
        if self.model.as_ref().is_some_and(|model| !model.knows_voices()) && pack::knows_voices() {
            self.model = None;
        }
        if self.model.is_none() {
            match vosk::Model::load() {
                Ok(loaded) => self.model = Some(loaded),
                Err(error) => {
                    veluna_shell::log::line(&format!("ear: {error:#}"));
                    return failed(Why::Broken);
                }
            }
        }
        // Taken out for as long as it listens: the rest of the mind is still
        // told things meanwhile.
        let Some(model) = self.model.take() else {
            return failed(Why::Broken);
        };
        let ends = match model.listener() {
            Some(mut listener) => self.follow(&mut mode, &model, &mut listener, first, orders, sound),
            None => failed(Why::Broken),
        };
        self.model = Some(model);
        ends
    }

    fn follow(
        &mut self,
        mode: &mut Mode,
        model: &vosk::Model,
        listener: &mut vosk::Listener<'_>,
        first: Vec<i16>,
        orders: &Receiver<Order>,
        sound: &Receiver<Result<Vec<i16>, Why>>,
    ) -> Ends {
        let mut gate = Gate::default();
        let mut next = Some(first);
        let mut silence = 0usize;
        let mut spotter = spot::Spotter::default();
        // What was said just before a breath: its name may follow.
        let mut held: Vec<i16> = Vec::new();
        // Where in this talk its name was heard, if it was not at its start.
        let mut last_name: Option<usize> = None;
        if matches!(mode, Mode::Hears(_)) {
            self.ready_strong();
        }
        loop {
            let samples = match next.take() {
                Some(samples) => samples,
                None => match sound.recv_timeout(Duration::from_millis(400)) {
                    Ok(Ok(samples)) => samples,
                    Ok(Err(why)) => {
                        if !matches!(mode, Mode::Waits) {
                            say(&Heard::Failed { why });
                        }
                        return Ends::Failed;
                    }
                    Err(RecvTimeoutError::Timeout) => Vec::new(),
                    // Unplugged, or the recording is over.
                    Err(RecvTimeoutError::Disconnected) => {
                        if let Mode::Hears(sentence) = mode {
                            let mut last = std::mem::take(&mut sentence.before);
                            join(&mut last, &listener.last());
                            let by_name = !sentence.call.is_empty();
                            self.told(std::mem::take(sentence), &last, by_name);
                        }
                        return Ends::Failed;
                    }
                },
            };
            match orders.try_recv() {
                Ok(Order::Listen) => {
                    listener.reset();
                    self.ready_strong();
                    say(&Heard::Open);
                    *mode = Mode::Hears(Sentence::default());
                }
                Ok(Order::Teach) => {
                    listener.reset();
                    gate = Gate::default();
                    spotter.forget();
                    silence = 0;
                    say(&Heard::Open);
                    *mode = Mode::Learns(Lessons::default());
                }
                Ok(Order::Stop) if !matches!(mode, Mode::Waits) => {
                    if !self.wakes {
                        return Ends::Over;
                    }
                    listener.reset();
                    gate = Gate::default();
                    *mode = Mode::Waits;
                }
                Ok(Order::Stop) => {}
                Ok(Order::Quit) | Err(mpsc::TryRecvError::Disconnected) => return Ends::Quit,
                Ok(order) => {
                    self.take(order);
                    if !self.wakes && matches!(mode, Mode::Waits) {
                        return Ends::Over;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            if samples.is_empty() {
                continue;
            }
            let level = loudness(&samples);
            match mode {
                Mode::Waits | Mode::Learns(..) => {
                    if matches!(mode, Mode::Learns(..)) {
                        say(&Heard::Level { v: level });
                    }
                    let heard = samples.clone();
                    let passed = gate.pass(samples, level);
                    // The quiet before a word belongs to how it sounds.
                    let mut called: Option<(Vec<i16>, bool)> = None;
                    let sure = spotter.hear(&heard, !matches!(passed, Passed::Nothing));
                    match (passed, &mut *mode) {
                        (Passed::Nothing, _) => {
                            silence += heard.len();
                            if silence > BREATH {
                                held.clear();
                                if let Mode::Learns(lessons) = mode {
                                    lessons.judge(model, true);
                                }
                            }
                            if matches!(mode, Mode::Learns(..)) && silence > SILENT * 2 {
                                say(&Heard::Silent);
                                *mode = Mode::Waits;
                                if !self.wakes {
                                    return Ends::Over;
                                }
                            }
                        }
                        (Passed::Sound(fed), Mode::Learns(lessons)) => {
                            silence = 0;
                            lessons.listen(&fed, sure);
                        }
                        (Passed::End, Mode::Learns(lessons)) => {
                            silence = 0;
                            lessons.judge(model, false);
                        }
                        (Passed::Sound(_), _) => {
                            silence = 0;
                            let begun = gate.length();
                            if sure >= self.call.bar && begun > spot::SOON && sure < spot::CERTAIN {
                                // In the middle of talk. It may be the last
                                // word of a command: that is seen at its end.
                                last_name = Some(begun);
                            } else if sure >= self.call.bar {
                                let mut sound = std::mem::take(&mut held);
                                sound.extend(gate.take());
                                last_name = None;
                                called = Some((sound, true));
                            }
                        }
                        (Passed::End, _) => {
                            silence = 0;
                            let sound = gate.take();
                            match last_name.take() {
                                // The quiet that ended it is in there too.
                                Some(at) if sound.len() < at + RATE * 13 / 10 => {
                                    called = Some((sound[..at.min(sound.len())].to_vec(), false));
                                }
                                _ => held = sound,
                            }
                        }
                    }
                    if let Some((sound, first)) = called
                        && !self.is_stranger(model, &sound)
                    {
                        let after = sound.len().saturating_sub(spot::LATE);
                        // A command may stand before the name.
                        let before = &sound[..after.saturating_sub(spot::LONG)];
                        let earlier = if before.len() > RATE { model.words(before) } else { String::new() };
                        let is_command = is_whole(&earlier);
                        gate = Gate::default();
                        spotter.forget();
                        if first || is_command {
                            say(&Heard::Called);
                            self.ready_strong();
                            let mut sentence = Sentence { sound: sound[after..].to_vec(), ..Sentence::default() };
                            // A greeting is one word; it is nothing to do.
                            if is_command || earlier.split_whitespace().count() > 1 {
                                say(&Heard::Part { t: earlier.clone() });
                                sentence.earlier = earlier;
                                sentence.earlier_sound = before.to_vec();
                            }
                            listener.reset();
                            listener.accept(&sound[after..]);
                            sentence.call = sound;
                            *mode = Mode::Hears(sentence);
                        }
                    }
                    if let Mode::Learns(lessons) = mode
                        && lessons.are_over()
                    {
                        self.learned(lessons);
                        if !self.wakes {
                            return Ends::Over;
                        }
                        gate = Gate::default();
                        spotter.forget();
                        *mode = Mode::Waits;
                    }
                }
                Mode::Hears(sentence) => {
                    say(&Heard::Level { v: level });
                    sentence.heard += samples.len();
                    sentence.hush = if sentence.room.is_loud(level) { 0 } else { sentence.hush + samples.len() };
                    sentence.sound.extend_from_slice(&samples);
                    // The recognizer ends a sentence at every breath; people
                    // breathe in the middle of theirs.
                    if listener.accept(&samples) {
                        let part = listener.result();
                        let part = sentence.own(&part);
                        if part.is_empty() && sentence.before.is_empty() {
                            // Only the end of its name so far, or a cough.
                            sentence.sound.clear();
                        }
                        join(&mut sentence.before, part);
                    }
                    let mut now = sentence.before.clone();
                    join(&mut now, sentence.own(&listener.partial()));
                    if now != sentence.words {
                        sentence.words = now;
                        sentence.moved = sentence.heard;
                        say(&Heard::Part { t: sentence.words.clone() });
                    }
                    let still = sentence.heard - sentence.moved;
                    let over = if sentence.words.is_empty() {
                        // A command was there before the name: nothing more is waited for long.
                        still > if sentence.earlier.is_empty() { SILENT } else { RATE }
                    } else {
                        still > STUCK
                            || still > STEADY && sentence.hush > HUSH
                            || still > CLEAR && sentence.hush > CLEAR / 2 && is_whole(&sentence.words)
                    };
                    if !over && sentence.heard <= LONGEST {
                        continue;
                    }
                    let mut last = std::mem::take(&mut sentence.before);
                    join(&mut last, sentence.own(&listener.last()));
                    let mut sentence = std::mem::take(sentence);
                    if last.is_empty() && !sentence.earlier.is_empty() {
                        last = std::mem::take(&mut sentence.earlier);
                        // The large recognizer may know it better.
                        sentence.sound = std::mem::take(&mut sentence.earlier_sound);
                    }
                    let mut whole = std::mem::take(&mut sentence.call);
                    let by_name = !whole.is_empty();
                    whole.extend_from_slice(&sentence.sound);
                    if by_name && !last.is_empty() && self.is_stranger(model, &whole) {
                        say(&Heard::Stranger);
                    } else {
                        self.told(sentence, &last, by_name);
                    }
                    if !self.wakes {
                        return Ends::Over;
                    }
                    // What was said while it thought was not for it.
                    while sound.try_recv().is_ok() {}
                    listener.reset();
                    gate = Gate::default();
                    spotter.forget();
                    *mode = Mode::Waits;
                }
            }
        }
    }

    /// The lessons are over: how it is called, and by whom.
    fn learned(&mut self, lessons: &Lessons) {
        let call = veluna_voice::wake::Call::learn(&lessons.names);
        veluna_shell::log::line(&format!("ear: its name was heard this surely: {:?}", lessons.names));
        if pack::keep_call(&call).is_err() {
            return say(&Heard::Failed { why: Why::Disk });
        }
        self.call = call;
        self.owner = veluna_voice::owner::Owner::learn(&lessons.prints)
            .inspect_err(|why| veluna_shell::log::line(&format!("ear: its owner's voice: {why:?}")))
            .ok();
        let _ = pack::keep_owner(self.owner.as_ref());
        say(&Heard::Learned { owner: self.owner.is_some() });
    }

    /// Surely not its owner's voice. What is too short to tell passes: more
    /// is said after the name.
    fn is_stranger(&mut self, model: &vosk::Model, sound: &[i16]) -> bool {
        use veluna_voice::owner::Voice;
        let Some(owner) = self.owner.as_mut().filter(|_| self.only_owner) else {
            return false;
        };
        let Some((print, frames)) = model.print(sound) else {
            return false;
        };
        if owner.whose(&print, frames) == Voice::Other {
            veluna_shell::log::line(&format!("ear: another voice, {:.2} alike", owner.likeness(&print)));
            return true;
        }
        if owner.hear(&print, frames) {
            let _ = pack::keep_owner(Some(owner));
        }
        false
    }

    /// Says what was said, written again by the large recognizer when the
    /// small one's words are not surely a command.
    fn told(&mut self, sentence: Sentence, last: &str, by_name: bool) {
        if last.is_empty() {
            say(&Heard::Silent);
            return;
        }
        let mut words = last.to_owned();
        if sentence.sound.len() > RATE / 2
            && needs_care(last)
        {
            // Asked for in the settings, or no recording leaves this PC.
            let config = veluna_config::load(&veluna_config::default_path()).ok().flatten().unwrap_or_default();
            let far = config.voice_cloud && crate::wise::hears(&config);
            if far || self.strong.is_some() {
                say(&Heard::Weighing);
            }
            let from_far = far
                .then(|| crate::wise::heard(&config, &strong::wav(&sentence.sound)))
                .and_then(|heard| {
                    heard.inspect_err(|error| veluna_shell::log::line(&format!("ear: from afar: {error:#}"))).ok()
                })
                .filter(|heard| !heard.is_empty());
            let better = from_far.or_else(|| {
                let strong = self.strong.as_mut()?;
                match strong.hear(&sentence.sound) {
                    Ok(better) => Some(better),
                    Err(error) => {
                        veluna_shell::log::line(&format!("ear: the large recognizer: {error:#}"));
                        self.strong = None;
                        None
                    }
                }
            });
            if let Some(better) = better.filter(|better| !better.is_empty()) {
                words = if by_name { veluna_voice::wake::after_name(&better).to_owned() } else { better };
            }
        }
        say(&if words.is_empty() { Heard::Silent } else { Heard::Said { t: words } });
    }
}

fn join(all: &mut String, more: &str) {
    if !all.is_empty() && !more.is_empty() {
        all.push(' ');
    }
    all.push_str(more);
}

/// Nothing more has to come: it is a command, and it has its verb.
fn is_whole(words: &str) -> bool {
    use veluna_voice::{
        mind::{Intent, understand},
        when::Now,
    };
    // A long sentence only happens to have a command's words in it.
    if words.split_whitespace().count() > 6 {
        return false;
    }
    match understand(words, Now { hour: 12, minute: 0, weekday: 0 }) {
        Intent::Open { what } | Intent::Close { what } => !what.is_empty(),
        _ => !needs_care(words),
    }
}

/// A plain command is done at once. What carries somebody's own words, or is
/// not understood, is worth the seconds the large recognizer takes.
fn needs_care(words: &str) -> bool {
    use veluna_voice::{
        mind::{Intent, understand},
        when::Now,
    };
    let now = Now { hour: 12, minute: 0, weekday: 0 };
    match understand(words, now) {
        Intent::Unknown
        | Intent::Find { .. }
        | Intent::Note { .. }
        | Intent::Message { .. }
        | Intent::Remind { .. }
        | Intent::AskWhen { .. }
        | Intent::Close { .. }
        | Intent::Open { .. } => true,
        Intent::Play { query } => !query.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_tells_is_read_back() -> Result<()> {
        for one in [
            Heard::Open,
            Heard::Level { v: 0.5 },
            Heard::Said { t: "telegramni och".into() },
            Heard::Failed { why: Why::NoMicrophone },
            Heard::Fetched { v: 0.5, strong: true },
        ] {
            assert_eq!(serde_json::from_str::<Heard>(&serde_json::to_string(&one)?)?, one);
        }
        Ok(())
    }

    #[test]
    fn a_plain_command_does_not_wait() {
        for words in ["ovozni pasaytir", "soat necha bo'ldi", "keyingi qo'shiq", "ha"] {
            assert!(!needs_care(words), "{words}");
        }
        for words in ["yulduz usmonova qo'shig'ini qo'y", "eng baland tog' qaysi", "azizga salom deb yoz"] {
            assert!(needs_care(words), "{words}");
        }
    }

    #[test]
    fn what_may_go_on_is_waited_for() {
        for words in ["telegramni och", "ovozni pasaytir", "xromni yop"] {
            assert!(is_whole(words), "{words}");
        }
        for words in ["telegramni", "azizga", "yozib qo'y", "bugun men seni aytganingdek ovozni pasaytir desam ham"] {
            assert!(!is_whole(words), "{words}");
        }
    }

    #[test]
    fn every_order_is_understood() {
        for (line, meant) in [
            ("fetch strong", Order::Fetch { strong: true }),
            ("wake off", Order::Wake(false)),
            ("teach", Order::Teach),
        ] {
            assert_eq!(order(line), Some(meant));
        }
        assert_eq!(order("rm"), None);
    }

    #[test]
    fn a_whisper_is_seen_and_a_shout_is_whole() {
        assert_eq!(loudness(&[0; 100]), 0.0);
        assert_eq!(loudness(&[30_000; 100]), 1.0);
        assert!((0.1..0.6).contains(&loudness(&[400; 100])));
    }
}
