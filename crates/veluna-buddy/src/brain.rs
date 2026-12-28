//! What the buddy does now: which animation plays, for how long, and what
//! comes next. Time comes in from outside, so it can be tested and replayed.

use std::collections::VecDeque;

use crate::{
    clips::{Clip, Group, find, library},
    link::Doing,
    pose::Pose,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Idle,
    /// AIs are at work: what the latest does, and how many there are.
    Work(Doing, usize),
    /// An AI has waited this many seconds for the user.
    Ask(f32),
    Asleep,
    /// In the user's hand; `true` when shaken.
    Held(bool),
    Flying,
    /// To the right, or to the left.
    Walk(bool),
    /// A card of its own is open.
    Listen,
}

pub struct Brain {
    mode: Mode,
    clip: usize,
    /// Seconds into the clip, and into the round of a loop.
    at: f32,
    queue: VecDeque<usize>,
    /// What it has not shown since the bag was last filled: nothing repeats
    /// until everything was seen.
    bag: Vec<usize>,
    /// By place in the library; kept between runs by name.
    seen: Vec<bool>,
    rest: f32,
    seed: u64,
    /// Without movement of its own (energy saver, animations off).
    pub calm: bool,
    /// How long it rests between two acts: shorter is livelier.
    pub pause: (f32, f32),
}

fn clip(name: &str) -> usize {
    find(name).unwrap_or(0)
}

impl Brain {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            mode: Mode::Idle,
            clip: clip("breathe"),
            at: 0.0,
            queue: VecDeque::new(),
            bag: Vec::new(),
            seen: vec![false; library().len()],
            rest: 2.0,
            seed: seed | 1,
            calm: false,
            pause: (3.5, 10.0),
        }
    }

    fn random(&mut self) -> u64 {
        // xorshift64
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }

    fn between(&mut self, (low, high): (f32, f32)) -> f32 {
        low + (high - low) * (self.random() % 1000) as f32 / 1000.0
    }

    fn pick(&mut self, names: &[&str]) -> usize {
        let index = self.random() as usize % names.len().max(1);
        names.get(index).map_or(0, |name| clip(name))
    }

    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    #[must_use]
    pub fn current(&self) -> &'static Clip {
        &library()[self.clip]
    }

    /// How many of the animations the user has seen, and how many there are.
    #[must_use]
    pub fn album(&self) -> (usize, usize) {
        (
            self.seen.iter().filter(|seen| **seen).count(),
            self.seen.len(),
        )
    }

    #[must_use]
    pub fn seen(&self) -> Vec<&'static str> {
        library()
            .iter()
            .zip(&self.seen)
            .filter(|(_, seen)| **seen)
            .map(|(clip, _)| clip.name.as_str())
            .collect()
    }

    pub fn remember<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for name in names {
            if let Some(index) = find(name) {
                self.seen[index] = true;
            }
        }
    }

    fn start(&mut self, index: usize) {
        self.clip = index;
        self.at = 0.0;
        self.seen[index] = true;
    }

    /// Changes what it is about. The same again changes nothing.
    pub fn set_mode(&mut self, mode: Mode) {
        let same = match (self.mode, mode) {
            // It asks more loudly the longer it waits.
            (Mode::Ask(before), Mode::Ask(after)) => urgency(before) == urgency(after),
            (before, after) => before == after,
        };
        self.mode = mode;
        if same {
            return;
        }
        if !matches!(mode, Mode::Idle) {
            self.queue.clear();
        }
        // A cheer goes on to its end before work or rest.
        let answering = self.queue.is_empty() && !self.current().looped;
        let now = matches!(
            mode,
            Mode::Ask(_) | Mode::Held(_) | Mode::Flying | Mode::Walk(_) | Mode::Listen
        );
        if now || !answering {
            self.follow();
        }
    }

    /// Plays an answer now (landing, a cheer, a hello).
    pub fn play(&mut self, name: &str) {
        let index = clip(name);
        self.queue.clear();
        self.start(index);
    }

    /// Plays one of them, after what plays now.
    pub fn then(&mut self, name: &str) {
        self.queue.push_back(clip(name));
    }

    pub fn cheer(&mut self) {
        let index = self.pick(&[
            "cheer-jump",
            "cheer-flip",
            "cheer-trophy",
            "cheer-dance",
            "cheer-flag",
            "cheer-rocket",
        ]);
        self.queue.clear();
        self.start(index);
    }

    /// One nobody has seen yet, or any once all were seen.
    pub fn trick(&mut self) -> &'static str {
        let index = self.draw();
        self.queue.clear();
        self.start(index);
        &library()[index].name
    }

    fn draw(&mut self) -> usize {
        if self.bag.is_empty() {
            let free = |index: &usize| library()[*index].group != Group::Answer;
            let mut bag: Vec<usize> = (0..library().len())
                .filter(free)
                .filter(|&index| !self.seen[index])
                .collect();
            if bag.is_empty() {
                bag = (0..library().len()).filter(free).collect();
            }
            self.bag = bag;
        }
        let at = self.random() as usize % self.bag.len().max(1);
        self.bag.swap_remove(at)
    }

    /// What suits the mode, from its beginning.
    fn follow(&mut self) {
        let index = match self.mode {
            Mode::Idle => {
                self.rest = self.between(self.pause);
                clip("breathe")
            }
            Mode::Asleep => clip("sleep"),
            Mode::Held(true) => clip("held-scared"),
            Mode::Held(false) => clip("held"),
            Mode::Flying => clip("fly"),
            Mode::Walk(_) => clip("walk"),
            Mode::Listen => clip("listen"),
            Mode::Ask(waited) => clip(urgency(waited)),
            Mode::Work(doing, sessions) => self.job(doing, sessions),
        };
        self.start(index);
    }

    fn job(&mut self, doing: Doing, sessions: usize) -> usize {
        const FEELINGS: [&str; 3] = ["focused", "cheerful", "sweating"];
        // A ball in the air for each AI at work.
        let kind = if sessions >= 2 && self.random().is_multiple_of(2) {
            ["juggle2", "juggle3", "juggle4", "juggle5"][sessions.min(5) - 2]
        } else {
            let kinds: &[&str] = match doing {
                Doing::Editing => &["type", "type", "write", "paint"],
                Doing::Running => &["hammer", "fix", "mix"],
                Doing::Reading => &["read"],
                Doing::Searching => &["search"],
                Doing::Browsing => &["browse", "call"],
                Doing::Delegating => &["call", "carry"],
                Doing::Tidying => &["sweep", "carry"],
                Doing::Thinking | Doing::Idle | Doing::Done => &["gaze", "sip", "read"],
            };
            kinds[self.random() as usize % kinds.len()]
        };
        let feeling = FEELINGS[self.random() as usize % FEELINGS.len()];
        clip(&format!("{kind}-{feeling}"))
    }

    /// Moves on by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.at += dt;
        let clip = self.current();
        let over = if clip.looped {
            match self.mode {
                Mode::Idle if clip.group == Group::Answer => {
                    // At rest: something new after a while.
                    if self.at >= self.rest && !self.calm {
                        let next = match self.queue.pop_front() {
                            Some(next) => next,
                            None => self.draw(),
                        };
                        self.start(next);
                    }
                    return;
                }
                // Another way of doing the same, now and then.
                Mode::Work(..) => self.at >= clip.seconds * 3.0,
                Mode::Idle => self.at >= clip.seconds,
                _ => false,
            }
        } else {
            self.at >= clip.seconds
        };
        if over {
            match self.queue.pop_front() {
                Some(next) => self.start(next),
                None => self.follow(),
            }
        }
    }

    #[must_use]
    pub fn pose(&self, reach: f32) -> Pose {
        let clip = self.current();
        // Still, it keeps the part of the act that says what it is about.
        let at = if self.calm && clip.looped {
            clip.seconds * 0.45
        } else {
            self.at
        };
        let mut pose = clip.pose(at, reach);
        if self.mode == Mode::Walk(false) && clip.name == "walk" {
            pose.gaze.0 = -pose.gaze.0;
        }
        pose
    }

    /// Frames a second worth drawing now; none when it stands still.
    #[must_use]
    pub fn frames(&self) -> f32 {
        let clip = self.current();
        if clip.looped && self.calm && !matches!(self.mode, Mode::Held(_) | Mode::Flying) {
            return 0.0;
        }
        match clip.name.as_str() {
            "breathe" | "sleep" => 12.0,
            _ if matches!(self.mode, Mode::Work(..)) && clip.looped => 30.0,
            _ => 60.0,
        }
    }
}

/// Holds up its sign, then hops with it, then knocks on the glass.
fn urgency(waited: f32) -> &'static str {
    if waited < 20.0 {
        "ask-sign"
    } else if waited < 60.0 {
        "ask-hop"
    } else {
        "ask-knock"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn run(brain: &mut Brain, seconds: f32) -> Vec<&'static str> {
        let mut names = vec![brain.current().name.as_str()];
        for _ in 0..(seconds * 20.0) as u32 {
            brain.tick(0.05);
            if names.last() != Some(&brain.current().name.as_str()) {
                names.push(&brain.current().name);
            }
        }
        names
    }

    #[test]
    fn left_alone_it_shows_everything_before_it_repeats_itself() {
        let mut brain = Brain::new(7);
        brain.pause = (0.1, 0.2);
        let shown: Vec<_> = run(&mut brain, 2400.0)
            .into_iter()
            .filter(|name| *name != "breathe")
            .collect();
        let different: HashSet<_> = shown.iter().collect();
        let free = library()
            .iter()
            .filter(|clip| clip.group != Group::Answer)
            .count();
        assert!(
            free > 490 && shown.len() >= free,
            "{} of {free}",
            shown.len()
        );
        assert_eq!(different.len(), free);
        let first: HashSet<_> = shown[..free].iter().collect();
        assert_eq!(first.len(), free);
        assert_eq!(brain.seen().len(), brain.album().0);
    }

    #[test]
    fn it_asks_louder_the_longer_it_waits() {
        let mut brain = Brain::new(1);
        let mut said = Vec::new();
        for waited in [0.0, 5.0, 25.0, 40.0, 70.0] {
            brain.set_mode(Mode::Ask(waited));
            said.push(brain.current().name.as_str());
        }
        assert_eq!(
            said,
            ["ask-sign", "ask-sign", "ask-hop", "ask-hop", "ask-knock"]
        );
    }

    #[test]
    fn a_cheer_is_seen_to_its_end_before_the_next_work() {
        let mut brain = Brain::new(3);
        brain.set_mode(Mode::Work(Doing::Editing, 1));
        assert_eq!(brain.current().group, Group::Work);
        brain.cheer();
        brain.set_mode(Mode::Work(Doing::Running, 1));
        assert!(brain.current().name.starts_with("cheer"));
        run(&mut brain, 5.0);
        assert!(
            ["hammer", "fix", "mix"]
                .iter()
                .any(|kind| brain.current().name.starts_with(kind))
        );
        // The user's hand comes first.
        brain.cheer();
        brain.set_mode(Mode::Held(false));
        assert_eq!(brain.current().name, "held");
    }

    #[test]
    fn it_juggles_a_ball_for_each_ai() {
        let mut brain = Brain::new(9);
        brain.set_mode(Mode::Work(Doing::Reading, 3));
        assert!(
            run(&mut brain, 200.0)
                .iter()
                .any(|name| name.starts_with("juggle3"))
        );
    }

    #[test]
    fn calm_it_neither_moves_nor_wakes_the_computer() {
        let mut brain = Brain::new(5);
        brain.calm = true;
        brain.set_mode(Mode::Work(Doing::Editing, 1));
        brain.set_mode(Mode::Idle);
        assert_eq!(run(&mut brain, 300.0), ["breathe"]);
        assert_eq!(brain.frames(), 0.0);
        assert_eq!(brain.pose(4.0), brain.pose(4.0));
    }
}
