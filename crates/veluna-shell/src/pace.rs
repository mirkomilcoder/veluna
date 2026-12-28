//! Keeps the app the user is in fast while others work behind it.
//!
//! [`mind`] judges; this file is its eyes and hands. One question to Windows
//! (`NtQuerySystemInformation`) tells of every process at once: its time on
//! the processor, its pages from the disk, and which threads wait. That takes
//! a millisecond or two, four times a second under load and every other second
//! when nothing is wrong.
//!
//! What is done to a process is only what Windows' own Task Manager does in
//! its efficiency mode, plus its memory and disk priority. Nothing is ever
//! stopped or closed, and all of it is taken back: when the user turns to the
//! app, when the PC is calm, when Veluna ends, and by the guard if it crashes
//! (what is held is written down, see [`restore`]).

pub mod mind;
mod windows_side;

use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use mind::{Hold, Mind, Role};
use windows_side::{Hands, Look};

/// Looks while something is in the way, and while nothing is.
const BUSY: Duration = Duration::from_millis(250);
const CALM: Duration = Duration::from_millis(2000);
/// What windows are seen and who is heard changes slower than that.
const SCENE: Duration = Duration::from_millis(1000);
/// A process is asked for its idle memory once in so long, if at all.
const TRIM_AGAIN: Duration = Duration::from_secs(300);
/// Memory is asked for only from budget on, and one process a second.
const TRIM_FROM: f32 = 0.5;

enum Word {
    /// Another app came to the front.
    Turned,
    /// Something is about to open.
    Expect,
    Stop(Sender<()>),
}

static TALK: OnceLock<Mutex<Option<Sender<Word>>>> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);

fn say(word: Word) {
    if ON.load(Ordering::Relaxed)
        && let Some(Ok(talk)) = TALK.get().map(Mutex::lock)
        && let Some(talk) = talk.as_ref()
    {
        let _ = talk.send(word);
    }
}

/// Another window came to the front: whatever held it is let go at once.
pub fn turned() {
    say(Word::Turned);
}

/// The user is opening an app: room is made before it needs it.
pub fn expect() {
    say(Word::Expect);
}

/// Turns it on or off. Off, everything is as Windows had it when this returns.
pub fn set(on: bool) {
    let talk = TALK.get_or_init(Mutex::default);
    let Ok(mut talk) = talk.lock() else { return };
    if on == talk.is_some() {
        return;
    }
    if !on {
        ON.store(false, Ordering::Relaxed);
        if let Some(talk) = talk.take() {
            let (done, wait) = mpsc::channel();
            if talk.send(Word::Stop(done)).is_ok() {
                let _ = wait.recv_timeout(Duration::from_secs(2));
            }
        }
        return;
    }
    // Left behind by a Veluna that was ended.
    restore();
    let (sender, receiver) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("veluna-pace".into())
        .spawn(move || {
            crate::power::set_thread_efficiency(true);
            let mut pace = Pace::new(None);
            let mut wait = CALM;
            loop {
                match receiver.recv_timeout(wait) {
                    Ok(Word::Expect) => pace.mind.expect(),
                    Ok(Word::Turned) => pace.scene = None,
                    Ok(Word::Stop(done)) => {
                        drop(pace);
                        let _ = done.send(());
                        return;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                wait = pace.look();
            }
        });
    if started.is_ok() {
        *talk = Some(sender);
        ON.store(true, Ordering::Relaxed);
    }
}

/// Gives back what a Veluna that did not end by itself still held.
pub fn restore() {
    windows_side::restore();
}

/// The loop's state: [`mind`], and what it last saw.
pub struct Pace {
    mind: Mind,
    hands: Hands,
    last: Option<Look>,
    scene: Option<(Instant, windows_side::Scene)>,
    trimmed: Vec<((u32, u64), Instant)>,
    trimmed_at: Option<Instant>,
    started: Instant,
    /// Stands for the window in front, for measuring.
    front: Option<u32>,
}

impl Pace {
    #[must_use]
    pub fn new(front: Option<u32>) -> Self {
        Self {
            mind: Mind::default(),
            hands: Hands::default(),
            last: None,
            scene: None,
            trimmed: Vec::new(),
            trimmed_at: None,
            started: Instant::now(),
            front,
        }
    }

    /// One look at the PC; how long to wait for the next.
    pub fn look(&mut self) -> Duration {
        let now = Instant::now();
        let Some(look) = windows_side::look() else {
            return CALM;
        };
        let turned = self.scene.as_ref().is_none_or(|(at, _)| now - *at >= SCENE);
        if turned {
            let scene = windows_side::scene(&look, self.front);
            self.scene = Some((now, scene));
        }
        let Some((_, scene)) = &self.scene else {
            return CALM;
        };
        let seconds = (now - self.started).as_secs_f32();
        self.mind.habits.came(&scene.front_name, seconds);
        let Some(last) = &self.last else {
            self.last = Some(look);
            return BUSY;
        };
        // Too soon after the last look its numbers say nothing.
        if look.at - last.at < Duration::from_millis(100) {
            for id in self.hands.held() {
                if scene.role(id.0) == Role::Front {
                    self.hands.hold(id, Hold::Free);
                }
            }
            return Duration::from_millis(110);
        }
        self.hands.free_children(&look, last);
        let (whole, all) = look.since(last, scene);
        for (id, hold) in self.mind.look(whole, &all, seconds) {
            self.hands.hold(id, hold);
        }
        if self.mind.budget().memory >= TRIM_FROM
            && self
                .trimmed_at
                .is_none_or(|at| now - at >= Duration::from_secs(1))
        {
            self.trim(&all, now, seconds);
        }
        self.hands.write_down();
        self.last = Some(look);
        if self.mind.calm() { CALM } else { BUSY }
    }

    /// Memory of the largest idle app the user is least likely to come back
    /// to goes to the end of Windows' own queue: it stays in memory, and comes
    /// back without the disk unless something else really needed the room.
    fn trim(&mut self, all: &[mind::Seen], now: Instant, seconds: f32) {
        self.trimmed.retain(|(_, at)| now - *at < TRIM_AGAIN);
        let worth = |process: &mind::Seen| {
            process.memory * (1.0 - self.mind.habits.back(&process.name, seconds))
        };
        let chosen = all
            .iter()
            .filter(|p| matches!(p.role, Role::Hidden | Role::Quiet))
            .filter(|p| p.cpu < 0.01 && worth(p) > 0.01)
            .filter(|p| !self.trimmed.iter().any(|(id, _)| *id == p.id))
            .max_by(|a, b| worth(a).total_cmp(&worth(b)));
        if let Some(process) = chosen {
            windows_side::trim(process.id);
            self.trimmed.push((process.id, now));
            self.trimmed_at = Some(now);
        }
    }

    /// How many processes are held now, for measuring.
    #[must_use]
    pub fn held(&self) -> usize {
        self.hands.held().len()
    }

    /// See [`expect`].
    pub fn make_room(&mut self) {
        self.mind.expect();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test ends there")]
mod tests;
