//! Veluna's ear: the microphone and the recognizer, in a process of their own
//! (`veluna.exe --ear <pid>`), so that the hundred megabytes a language takes
//! are there only while somebody speaks, and a fault in the recognizer never
//! takes the dock with it.
//!
//! It is told what to do in lines on its input and tells what it hears in
//! lines of JSON on its output. Nothing it hears is written to a file or
//! leaves the PC. It goes when it has had nothing to hear for a while, or
//! when the dock goes.

mod mic;
pub mod pack;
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
    time::Duration,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

pub const FLAG: &str = "--ear";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Nothing to hear for this long: the memory is given back.
const RESTS: Duration = Duration::from_secs(150);
pub const RATE: usize = 16_000;
/// Not a word for this long.
const SILENT: usize = RATE * 7;
/// Longer than anybody speaks to a machine in one breath.
const LONGEST: usize = RATE * 18;
/// The words have stood still for this long: the sentence is over.
const STEADY: usize = RATE * 11 / 10;

/// What the ear tells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "e", rename_all = "lowercase")]
pub enum Heard {
    /// The microphone is open: one can speak.
    Open,
    /// How loud it is now, 0 to 1.
    Level { v: f32 },
    /// The words so far.
    Part { t: String },
    /// The whole sentence.
    Said { t: String },
    /// Nobody said anything.
    Silent,
    /// How much of the language is here, 0 to 1.
    Fetched { v: f32 },
    /// The language is here.
    Ready,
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

    pub fn fetch(&mut self) -> bool {
        self.tell("fetch")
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

enum Order {
    Listen,
    Stop,
    Fetch,
    Quit,
}

pub fn run() -> Result<()> {
    let (sender, orders) = mpsc::channel();
    std::thread::Builder::new().name("veluna-orders".into()).spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let order = match line.trim() {
                "listen" => Order::Listen,
                "stop" => Order::Stop,
                "fetch" => Order::Fetch,
                "quit" => break,
                _ => continue,
            };
            if sender.send(order).is_err() {
                return;
            }
        }
        // The dock is gone, or wants this one to go.
        let _ = sender.send(Order::Quit);
    })?;
    let mut model = None;
    loop {
        match orders.recv_timeout(RESTS) {
            Ok(Order::Listen) => {
                if !listen(&mut model, &orders) {
                    return Ok(());
                }
            }
            Ok(Order::Fetch) => match pack::fetch(&|share| say(&Heard::Fetched { v: share })) {
                Ok(()) => say(&Heard::Ready),
                Err(why) => say(&Heard::Failed { why }),
            },
            Ok(Order::Stop) => {}
            Ok(Order::Quit) | Err(_) => return Ok(()),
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

/// One sentence. `false` when the process has to end.
fn listen(model: &mut Option<vosk::Model>, orders: &Receiver<Order>) -> bool {
    let open = Arc::new(AtomicBool::new(true));
    let (sender, sound) = mpsc::channel::<Result<Vec<i16>, Why>>();
    let going = open.clone();
    // The microphone opens first: what is said while the language is still
    // being read waits, and is not lost.
    let mic = std::thread::spawn(move || {
        if let Err(why) = mic::capture(&going, &sender) {
            let _ = sender.send(Err(why));
        }
    });
    let stays = hear(model, orders, &sound);
    open.store(false, Ordering::Release);
    drop(sound);
    let _ = mic.join();
    stays
}

fn hear(
    model: &mut Option<vosk::Model>,
    orders: &Receiver<Order>,
    sound: &Receiver<Result<Vec<i16>, Why>>,
) -> bool {
    // Tells it is open as soon as the first sound comes.
    let first = match sound.recv_timeout(Duration::from_secs(4)) {
        Ok(Ok(first)) => first,
        Ok(Err(why)) => {
            say(&Heard::Failed { why });
            return true;
        }
        Err(_) => {
            say(&Heard::Failed { why: Why::NoMicrophone });
            return true;
        }
    };
    say(&Heard::Open);
    if model.is_none() {
        match vosk::Model::load() {
            Ok(loaded) => *model = Some(loaded),
            Err(error) => {
                veluna_shell::log::line(&format!("ear: {error:#}"));
                say(&Heard::Failed { why: Why::Broken });
                return true;
            }
        }
    }
    let Some(mut listener) = model.as_ref().and_then(vosk::Model::listener) else {
        say(&Heard::Failed { why: Why::Broken });
        return true;
    };
    let (mut heard, mut moved) = (0usize, 0usize);
    let mut words = String::new();
    let mut next = Some(first);
    let last = loop {
        let samples = match next.take() {
            Some(samples) => samples,
            None => match sound.recv_timeout(Duration::from_millis(400)) {
                Ok(Ok(samples)) => samples,
                Ok(Err(why)) => {
                    say(&Heard::Failed { why });
                    return true;
                }
                Err(RecvTimeoutError::Timeout) => Vec::new(),
                // Unplugged: what was heard until then counts.
                Err(RecvTimeoutError::Disconnected) => break listener.last(),
            },
        };
        match orders.try_recv() {
            Ok(Order::Stop) => return true,
            Ok(Order::Quit) | Err(mpsc::TryRecvError::Disconnected) => return false,
            _ => {}
        }
        if samples.is_empty() {
            continue;
        }
        say(&Heard::Level { v: loudness(&samples) });
        heard += samples.len();
        if listener.accept(&samples) {
            let whole = listener.result();
            if !whole.is_empty() {
                break whole;
            }
            words.clear();
        } else {
            let now = listener.partial();
            if now != words {
                words = now;
                moved = heard;
                say(&Heard::Part { t: words.clone() });
            }
        }
        if !words.is_empty() && heard - moved > STEADY || heard > LONGEST {
            break listener.last();
        }
        if words.is_empty() && heard - moved > SILENT {
            break String::new();
        }
    };
    say(&if last.is_empty() { Heard::Silent } else { Heard::Said { t: last } });
    true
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
        ] {
            assert_eq!(serde_json::from_str::<Heard>(&serde_json::to_string(&one)?)?, one);
        }
        Ok(())
    }

    #[test]
    fn a_whisper_is_seen_and_a_shout_is_whole() {
        assert_eq!(loudness(&[0; 100]), 0.0);
        assert_eq!(loudness(&[30_000; 100]), 1.0);
        assert!((0.1..0.6).contains(&loudness(&[400; 100])));
    }
}
