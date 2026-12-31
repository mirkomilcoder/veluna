//! Lets through only what is louder than the room, with a little of what came
//! before it, so that a quiet room costs no work and a word loses none of its
//! beginning.

use std::collections::VecDeque;

use super::RATE;

/// Kept from before it got loud.
const BEFORE: usize = RATE / 2;
/// Quiet for this long: whatever was said is over.
const AFTER: usize = RATE * 7 / 10;

pub enum Passed {
    /// Only the room.
    Nothing,
    /// To be listened to.
    Sound(Vec<i16>),
    /// Quiet again.
    End,
}

/// How loud the room is by itself.
pub struct Room(f32);

impl Default for Room {
    fn default() -> Self {
        Self(0.25)
    }
}

impl Room {
    /// Whether this is more than the room, which it gets to know meanwhile:
    /// down at once, up slowly, so a sentence is not taken for the room.
    pub fn is_loud(&mut self, level: f32) -> bool {
        self.0 = if level < self.0 { self.0 * 0.7 + level * 0.3 } else { self.0 + (level - self.0) * 0.004 };
        level > (self.0 + 0.13).max(0.17)
    }
}

pub struct Gate {
    room: Room,
    open: bool,
    quiet: usize,
    before: VecDeque<i16>,
    /// All it let through since it opened.
    whole: Vec<i16>,
}

impl Default for Gate {
    fn default() -> Self {
        Self { room: Room::default(), open: false, quiet: 0, before: VecDeque::new(), whole: Vec::new() }
    }
}

impl Gate {
    pub fn pass(&mut self, samples: Vec<i16>, level: f32) -> Passed {
        let loud = self.room.is_loud(level);
        if !self.open {
            if !loud {
                self.before.extend(&samples);
                let extra = self.before.len().saturating_sub(BEFORE);
                self.before.drain(..extra);
                return Passed::Nothing;
            }
            self.open = true;
            self.quiet = 0;
            let mut whole: Vec<i16> = std::mem::take(&mut self.before).into();
            whole.extend_from_slice(&samples);
            self.whole.clone_from(&whole);
            return Passed::Sound(whole);
        }
        self.quiet = if loud { 0 } else { self.quiet + samples.len() };
        if self.quiet > AFTER {
            // What it was is kept until the next one.
            self.open = false;
            return Passed::End;
        }
        // Nobody's name is a minute long.
        if self.whole.len() < RATE * 12 {
            self.whole.extend_from_slice(&samples);
        }
        Passed::Sound(samples)
    }

    /// How much it has let through since it opened.
    pub fn length(&self) -> usize {
        self.whole.len()
    }

    /// What it has let through since it opened.
    pub fn take(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECE: usize = RATE / 16;

    #[test]
    fn a_quiet_room_passes_nothing_and_a_word_is_whole() {
        let mut gate = Gate::default();
        for _ in 0..80 {
            assert!(matches!(gate.pass(vec![1; PIECE], 0.05), Passed::Nothing));
        }
        let Passed::Sound(first) = gate.pass(vec![9; PIECE], 0.6) else {
            panic!("a word did not open it");
        };
        // Half a second from before it came along.
        assert_eq!(first.len(), BEFORE + PIECE);
        for _ in 0..16 {
            assert!(matches!(gate.pass(vec![9; PIECE], 0.6), Passed::Sound(_)));
        }
        let ended = (0..20).position(|_| matches!(gate.pass(vec![1; PIECE], 0.05), Passed::End));
        assert!(ended.is_some_and(|at| at > 8), "{ended:?}");
        assert!(matches!(gate.pass(vec![1; PIECE], 0.05), Passed::Nothing));
    }

    #[test]
    fn a_fan_becomes_the_room() {
        let mut gate = Gate::default();
        let passed = (0..4000).filter(|_| matches!(gate.pass(vec![5; PIECE], 0.42), Passed::Sound(_))).count();
        assert!(passed < 400, "{passed}");
    }
}
