//! Pace's judgement: one loop that ties together what is usually done apart.
//!
//! What is known, and where from:
//! - TMO (ASPLOS '22): do not guess what to take away; measure how long work
//!   *stalls* for want of something, and give or take in proportion.
//! - Acclaim (ATC '20): memory taken from the app in front hurts most, and is
//!   best taken from the others before a launch needs it.
//! - PREPP (UbiComp '13): which app comes next can be told from the last ones.
//! - ProBalance: a hog restrained for a moment frees the rest; never stop it.
//!
//! Here they are one. The stall of the app in front (`Pain`) sets one budget
//! of restraint for each of processor, memory and disk. The budget falls on a
//! process by its part in that very shortage (`blame`), less if the user will
//! likely come back to it (`Habits`), and less if restraining it did not help
//! before (`trust`). So a background job runs at full speed until it is in
//! the way, and again as soon as it is not.
//!
//! Plain arithmetic without Windows, so that it can be tested.

use std::collections::HashMap;

/// Stall that is let be. Above it restraint grows, below it fades.
const TARGET: f32 = 0.08;
/// How much of the way to full restraint one bad look goes.
const RISE: f32 = 0.55;
/// What is left of the restraint after one good look.
const FADE: f32 = 0.86;
/// What is left of a process's blame after a look: restrained, it takes less,
/// and must not be let go just for that.
const MEMORY: f32 = 0.93;
/// Scores from which a process is held at each level.
const STEPS: [f32; 3] = [0.22, 0.45, 0.75];
/// A level is left only this far below where it was entered.
const SLACK: f32 = 0.6;
/// Looks after which it is asked whether the restraint helped.
const VERDICT: u32 = 4;
const LEAST_TRUST: f32 = 0.35;

/// How hard a process is held. Never stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hold {
    #[default]
    Free,
    /// Efficient cores and clock.
    Soft,
    /// Behind the app in front for processor, disk and memory.
    Low,
    /// Only what nobody else wants.
    Last,
}

/// What a process is to the user just now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The app in front, and what it runs.
    Front,
    /// Heard, recording, or part of Windows: never touched.
    Spared,
    /// Another window that can be seen.
    Seen,
    /// A window behind others or minimized.
    Hidden,
    /// No window at all.
    Quiet,
}

impl Role {
    const fn most(self) -> Hold {
        match self {
            Self::Front | Self::Spared => Hold::Free,
            Self::Seen => Hold::Soft,
            Self::Hidden => Hold::Low,
            Self::Quiet => Hold::Last,
        }
    }
}

/// One process, over the time since the last look.
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: (u32, u64),
    /// File name in lower case: what is learned is learned by it.
    pub name: String,
    pub role: Role,
    /// Share of the whole processor, 0 to 1.
    pub cpu: f32,
    /// Bytes a second read and written.
    pub disk: f32,
    /// Share of all memory.
    pub memory: f32,
    /// Pages a second that had to come from the disk.
    pub faults: f32,
    /// Threads ready to run that had no processor.
    pub waiting: u32,
    /// Threads waiting for a page from the disk.
    pub paging: u32,
}

/// The whole PC at that moment.
#[derive(Clone, Copy, Debug)]
pub struct Whole {
    /// Share of the processor in use.
    pub busy: f32,
    /// Share of memory that is free or can be had at once.
    pub free: f32,
}

/// One number for each of the three things there may be too little of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Three {
    pub cpu: f32,
    pub memory: f32,
    pub disk: f32,
}

impl Three {
    fn map(self, other: Self, with: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            cpu: with(self.cpu, other.cpu),
            memory: with(self.memory, other.memory),
            disk: with(self.disk, other.disk),
        }
    }

    #[must_use]
    pub fn most(self) -> f32 {
        self.cpu.max(self.memory).max(self.disk)
    }
}

fn part(value: f32, of: f32) -> f32 {
    (value / of).clamp(0.0, 1.0)
}

/// How much the app in front waits, and for what.
fn pain(whole: Whole, all: &[Seen]) -> Three {
    let front = || all.iter().filter(|p| p.role == Role::Front);
    let others = || all.iter().filter(|p| p.role.most() > Hold::Free);
    let taken: f32 = others().map(|p| p.cpu).sum();
    let written: f32 = others().map(|p| p.disk).sum();
    let faults: f32 = front().map(|p| p.faults).sum();
    let queued = front().any(|p| p.waiting > 0);
    let paging = front().any(|p| p.paging > 0);
    let reading: f32 = front().map(|p| p.disk).sum();
    let scarce = part(0.22 - whole.free, 0.14);
    // A full processor that is only the front app's own doing is no stall
    // that anything here can help.
    let crowded = part(whole.busy - 0.75, 0.25) * part(taken, 0.25);
    Three {
        cpu: crowded.max(if queued { part(taken, 0.15) } else { 0.0 }),
        // Little memory is a stall about to happen: act before the launch.
        memory: scarce * (0.45 + 0.55 * part(faults, 80.0)),
        disk: part(written, 4_000_000.0)
            * part(faults, 40.0)
                .max(if paging { 0.6 } else { 0.0 })
                .max(part(reading, 1_000_000.0) * 0.7),
    }
}

/// Which app the user goes to next, from where they went before. Kept only
/// while Veluna runs; nothing of it is written down.
#[derive(Default)]
pub struct Habits {
    /// From one app to another: how often, fading.
    steps: HashMap<String, HashMap<String, f32>>,
    /// When each was last in front, in seconds.
    last: HashMap<String, f32>,
    front: String,
}

impl Habits {
    pub fn came(&mut self, name: &str, now: f32) {
        // Veluna's own panels are only on the way somewhere.
        if self.front == name || name.is_empty() || name.starts_with("veluna") {
            return;
        }
        if !self.front.is_empty() {
            self.last.insert(self.front.clone(), now);
            let from = self.steps.entry(self.front.clone()).or_default();
            for count in from.values_mut() {
                *count *= 0.9;
            }
            *from.entry(name.to_owned()).or_default() += 1.0;
            from.retain(|_, count| *count > 0.05);
        }
        name.clone_into(&mut self.front);
        self.last.insert(name.to_owned(), now);
    }

    /// How likely the user is to come back to `name` soon, 0 to 1.
    #[must_use]
    pub fn back(&self, name: &str, now: f32) -> f32 {
        let recent = self
            .last
            .get(name)
            .map_or(0.0, |at| (-(now - at).max(0.0) / 240.0).exp());
        let next = self.steps.get(&self.front).map_or(0.0, |from| {
            let all: f32 = from.values().sum();
            // One visit says little; five say a lot.
            from.get(name).map_or(0.0, |count| count / (all + 1.5))
        });
        1.0 - (1.0 - recent * 0.6) * (1.0 - next)
    }
}

/// What is known of one process.
#[derive(Default)]
struct Known {
    blame: Three,
    hold: Hold,
    /// The stall when it was taken hold of, and looks since.
    from: Option<(f32, u32)>,
}

#[derive(Default)]
pub struct Mind {
    budget: Three,
    known: HashMap<(u32, u64), Known>,
    /// How much it helps to hold a program, learned by its name.
    trust: HashMap<String, f32>,
    pub habits: Habits,
}

impl Mind {
    /// The user is about to open something: make room before it stalls.
    pub fn expect(&mut self) {
        self.budget.cpu = self.budget.cpu.max(0.8);
        self.budget.disk = self.budget.disk.max(0.8);
    }

    #[must_use]
    pub fn budget(&self) -> Three {
        self.budget
    }

    /// Whether there is anything to look at often.
    #[must_use]
    pub fn calm(&self) -> bool {
        self.budget.most() < 0.05 && self.known.values().all(|known| known.hold == Hold::Free)
    }

    /// One look; the level of every process whose level changed.
    pub fn look(&mut self, whole: Whole, all: &[Seen], now: f32) -> Vec<((u32, u64), Hold)> {
        let pain = pain(whole, all);
        self.budget = self.budget.map(pain, |budget, pain| {
            if pain > TARGET {
                budget + (1.0 - budget) * RISE * part(pain - TARGET, 1.0 - TARGET).sqrt()
            } else {
                let left = budget * FADE;
                if left < 0.02 { 0.0 } else { left }
            }
        });
        let mut changes = Vec::new();
        self.known.retain(|id, _| all.iter().any(|p| p.id == *id));
        for process in all {
            let known = self.known.entry(process.id).or_default();
            let blame = Three {
                cpu: part(process.cpu, 0.12),
                memory: part(process.memory, 0.05),
                disk: part(process.disk, 4_000_000.0),
            };
            known.blame = known.blame.map(blame, |old, new| new.max(old * MEMORY));
            let trust = self.trust.get(&process.name).copied().unwrap_or(1.0);
            // Restraint costs an app nothing while it does nothing; what
            // matters for one that comes back is its memory.
            let back = self.habits.back(&process.name, now);
            let due = known.blame.map(self.budget, |blame, budget| blame * budget);
            let score = due.cpu.max(due.disk).max(due.memory * (1.0 - back)) * trust;
            let next = step(known.hold, score).min(process.role.most());
            if let Some((before, looks)) = &mut known.from {
                *looks += 1;
                if *looks == VERDICT {
                    let relief = part(*before - pain.most(), before.max(0.01));
                    let trust = self.trust.entry(process.name.clone()).or_insert(1.0);
                    *trust = (*trust * 0.7 + (relief * 1.3 + 0.1) * 0.3).clamp(LEAST_TRUST, 1.0);
                    known.from = None;
                }
            }
            if next != known.hold {
                if known.hold == Hold::Free {
                    known.from = Some((pain.most(), 0));
                } else if next == Hold::Free {
                    known.from = None;
                }
                known.hold = next;
                changes.push((process.id, next));
            }
        }
        changes
    }
}

/// The level for `score`, one step at a time and slow to let go.
fn step(now: Hold, score: f32) -> Hold {
    const ALL: [Hold; 4] = [Hold::Free, Hold::Soft, Hold::Low, Hold::Last];
    let at = now as usize;
    let up = STEPS.iter().filter(|&&from| score >= from).count();
    if up > at {
        ALL[up]
    } else if at > 0 && score < STEPS[at - 1] * SLACK {
        ALL[at - 1]
    } else {
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(id: u32, name: &str, role: Role) -> Seen {
        Seen {
            id: (id, 1),
            name: name.into(),
            role,
            cpu: 0.0,
            disk: 0.0,
            memory: 0.0,
            faults: 0.0,
            waiting: 0,
            paging: 0,
        }
    }

    const FULL: Whole = Whole {
        busy: 1.0,
        free: 0.6,
    };
    const IDLE: Whole = Whole {
        busy: 0.3,
        free: 0.6,
    };

    fn hold(mind: &Mind, id: u32) -> Hold {
        mind.known
            .get(&(id, 1))
            .map_or(Hold::Free, |known| known.hold)
    }

    #[test]
    fn a_hog_is_held_only_while_it_is_in_the_way() {
        let mut mind = Mind::default();
        let mut front = process(1, "game.exe", Role::Front);
        front.waiting = 2;
        let mut hog = process(2, "miner.exe", Role::Quiet);
        hog.cpu = 0.7;
        // Alone on the PC it may do what it likes.
        for now in 0..10 {
            assert!(mind.look(IDLE, &[hog.clone()], now as f32).is_empty());
        }
        for now in 10..13 {
            mind.look(FULL, &[front.clone(), hog.clone()], now as f32);
        }
        assert_eq!(hold(&mind, 2), Hold::Last);
        // Held, it takes little; that is no reason to let it go at once.
        hog.cpu = 0.1;
        mind.look(FULL, &[front.clone(), hog.clone()], 13.0);
        assert!(hold(&mind, 2) > Hold::Soft);
        // Once the user needs nothing, it is free again soon.
        front.waiting = 0;
        for now in 14..40 {
            mind.look(IDLE, &[front.clone(), hog.clone()], now as f32);
        }
        assert_eq!(hold(&mind, 2), Hold::Free);
        assert!(mind.calm());
    }

    #[test]
    fn what_is_in_front_heard_or_seen_is_not_pushed_back() {
        let mut mind = Mind::default();
        let mut all = vec![
            process(1, "front.exe", Role::Front),
            process(2, "music.exe", Role::Spared),
            process(3, "video.exe", Role::Seen),
            process(4, "hidden.exe", Role::Hidden),
        ];
        for one in &mut all {
            one.cpu = 0.25;
            one.waiting = 1;
        }
        for now in 0..12 {
            mind.look(FULL, &all, now as f32);
        }
        assert_eq!(hold(&mind, 1), Hold::Free);
        assert_eq!(hold(&mind, 2), Hold::Free);
        assert!(hold(&mind, 3) <= Hold::Soft);
        assert!(hold(&mind, 4) >= Hold::Soft);
        // Brought to the front, it is free in the same look.
        all[3].role = Role::Front;
        mind.look(FULL, &all, 13.0);
        assert_eq!(hold(&mind, 4), Hold::Free);
    }

    #[test]
    fn a_front_app_that_fills_the_pc_by_itself_blames_nobody() {
        let mut mind = Mind::default();
        let mut build = process(1, "rustc.exe", Role::Front);
        build.cpu = 0.98;
        build.waiting = 9;
        let mut small = process(2, "sync.exe", Role::Quiet);
        small.cpu = 0.005;
        for now in 0..20 {
            assert!(
                mind.look(FULL, &[build.clone(), small.clone()], now as f32)
                    .is_empty()
            );
        }
    }

    #[test]
    fn memory_is_taken_first_from_what_the_user_does_not_come_back_to() {
        let mut mind = Mind::default();
        for turn in 0..8 {
            mind.habits.came("editor.exe", turn as f32 * 20.0);
            mind.habits.came("browser.exe", turn as f32 * 20.0 + 10.0);
        }
        mind.habits.came("editor.exe", 170.0);
        assert!(mind.habits.back("browser.exe", 171.0) > 0.8);
        assert!(mind.habits.back("never.exe", 171.0) < 0.01);
        let mut browser = process(2, "browser.exe", Role::Hidden);
        let mut never = process(3, "never.exe", Role::Hidden);
        browser.memory = 0.2;
        never.memory = 0.2;
        let mut front = process(1, "editor.exe", Role::Front);
        front.faults = 100.0;
        let scarce = Whole {
            busy: 0.4,
            free: 0.05,
        };
        for now in 0..8 {
            mind.look(
                scarce,
                &[front.clone(), browser.clone(), never.clone()],
                171.0 + now as f32,
            );
        }
        assert_eq!(hold(&mind, 2), Hold::Free);
        assert_eq!(hold(&mind, 3), Hold::Low);
    }

    #[test]
    fn a_disk_hog_steps_back_only_while_the_front_app_reads() {
        let mut mind = Mind::default();
        let mut copy = process(2, "copy.exe", Role::Quiet);
        copy.disk = 200_000_000.0;
        let mut front = process(1, "app.exe", Role::Front);
        for now in 0..6 {
            assert!(
                mind.look(IDLE, &[front.clone(), copy.clone()], now as f32)
                    .is_empty()
            );
        }
        front.disk = 3_000_000.0;
        for now in 6..10 {
            mind.look(IDLE, &[front.clone(), copy.clone()], now as f32);
        }
        assert!(hold(&mind, 2) >= Hold::Low);
    }

    #[test]
    fn what_does_not_help_is_held_less_the_next_time() {
        let mut mind = Mind::default();
        let mut front = process(1, "app.exe", Role::Front);
        front.waiting = 1;
        let mut hog = process(2, "job.exe", Role::Quiet);
        hog.cpu = 0.5;
        // The stall stays whatever is done about it.
        for round in 0..6 {
            for now in 0..8 {
                mind.look(
                    FULL,
                    &[front.clone(), hog.clone()],
                    (round * 60 + now) as f32,
                );
            }
            let mut quiet = hog.clone();
            quiet.cpu = 0.0;
            for now in 8..60 {
                mind.look(IDLE, &[quiet.clone()], (round * 60 + now) as f32);
            }
        }
        assert!(mind.trust["job.exe"] < 0.5, "{}", mind.trust["job.exe"]);
    }

    #[test]
    fn room_is_made_before_an_app_opens() {
        let mut mind = Mind::default();
        let mut hog = process(2, "job.exe", Role::Quiet);
        hog.cpu = 0.3;
        mind.look(IDLE, &[hog.clone()], 0.0);
        assert!(mind.calm());
        mind.expect();
        mind.look(IDLE, &[hog.clone()], 1.0);
        assert!(hold(&mind, 2) >= Hold::Low);
        for now in 2..30 {
            mind.look(IDLE, &[hog.clone()], now as f32);
        }
        assert_eq!(hold(&mind, 2), Hold::Free);
    }
}
