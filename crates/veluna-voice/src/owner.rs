//! Whether the voice is its owner's.
//!
//! A recognizer turns a stretch of speech into a voiceprint: a list of
//! numbers that is close for one person and far for two. The owner's is the
//! mean of a few sentences said when the voice is set up. It stays on the PC.
//!
//! This keeps others from giving orders by chance. It is no lock: a recording
//! of the owner passes, so nothing that cannot be undone hangs on it.

use serde::{Deserialize, Serialize};

/// Sentences the voice is learned from, at least.
pub const LEAST: usize = 4;
/// How alike the owner's own sentences have to be, or the room is too loud.
const STEADY: f32 = 0.16;
/// Never surer or less sure than this, whatever the sentences were like. On
/// sixty recordings (`tools/ega_sinovi.py`) others come to 0.24 in one of a
/// hundred, and the voice's own sentences are under 0.34 in one of twenty.
const BAR: (f32, f32) = (0.24, 0.38);
/// Its name alone is a second of speech: its print is rougher, and more is
/// heard before anything is done.
const BRIEF: u32 = 170;
const ROUGH: f32 = 0.05;
/// So much surer than needed, a sentence teaches it more of the voice.
const SURE: f32 = 0.18;
/// Shorter speech says too little of a voice (frames of 10 ms).
const SHORT: u32 = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Owner {
    print: Vec<f32>,
    /// From this likeness on it is the owner.
    bar: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Owner,
    Other,
    /// Too little was said to know.
    Unsure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// So many more sentences are needed.
    More(usize),
    /// They do not sound like one person: noise, or two people.
    Uneven,
}

fn even(print: &[f32]) -> Option<Vec<f32>> {
    let size = print.iter().map(|v| v * v).sum::<f32>().sqrt();
    (size.is_finite() && size > 1e-6).then(|| print.iter().map(|v| v / size).collect())
}

fn alike(a: &[f32], b: &[f32]) -> f32 {
    if a.len() == b.len() { a.iter().zip(b).map(|(a, b)| a * b).sum() } else { -1.0 }
}

fn mean(prints: &[&Vec<f32>]) -> Option<Vec<f32>> {
    let length = prints.first()?.len();
    let mut sum = vec![0.0; length];
    for print in prints {
        for (total, value) in sum.iter_mut().zip(*print) {
            *total += value;
        }
    }
    even(&sum)
}

impl Owner {
    /// Learns the voice from the prints of a few sentences. One that is unlike
    /// the others (a cough, somebody else) is left out.
    pub fn learn(prints: &[Vec<f32>]) -> Result<Self, Trouble> {
        let prints: Vec<Vec<f32>> = prints.iter().filter_map(|print| even(print)).collect();
        if prints.len() < LEAST {
            return Err(Trouble::More(LEAST - prints.len()));
        }
        let whole = mean(&prints.iter().collect::<Vec<_>>()).ok_or(Trouble::Uneven)?;
        let mut kept: Vec<&Vec<f32>> = prints.iter().collect();
        if kept.len() > LEAST {
            kept.sort_by(|a, b| alike(b, &whole).total_cmp(&alike(a, &whole)));
            kept.truncate((prints.len() * 4).div_ceil(5).max(LEAST));
        }
        let print = mean(&kept).ok_or(Trouble::Uneven)?;
        // Each one against the mean of the rest, as a new sentence will be.
        let mut worst = 1.0f32;
        for at in 0..kept.len() {
            let rest: Vec<&Vec<f32>> = kept.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, p)| *p).collect();
            worst = worst.min(alike(kept[at], &mean(&rest).ok_or(Trouble::Uneven)?));
        }
        if worst < STEADY {
            return Err(Trouble::Uneven);
        }
        // A tired or a distant voice is a little less like itself.
        Ok(Self { print, bar: (worst - 0.2).clamp(BAR.0, BAR.1) })
    }

    /// How alike it is, 1 for the very same.
    #[must_use]
    pub fn likeness(&self, print: &[f32]) -> f32 {
        even(print).map_or(-1.0, |print| alike(&print, &self.print))
    }

    /// Whose voice `print` is, taken from `frames` hundredths of a second.
    #[must_use]
    pub fn whose(&self, print: &[f32], frames: u32) -> Voice {
        let Some(print) = even(print).filter(|_| frames >= SHORT) else {
            return Voice::Unsure;
        };
        let bar = if frames < BRIEF { self.bar - ROUGH } else { self.bar };
        if alike(&print, &self.print) >= bar { Voice::Owner } else { Voice::Other }
    }

    /// Gets to know the voice better from what is surely its owner's: the
    /// first few times were short, and said on one day. Whether it did.
    pub fn hear(&mut self, print: &[f32], frames: u32) -> bool {
        let Some(new) = even(print).filter(|_| frames >= BRIEF) else {
            return false;
        };
        if alike(&new, &self.print) < self.bar + SURE {
            return false;
        }
        let mixed: Vec<f32> = self.print.iter().zip(&new).map(|(old, new)| old * 0.9 + new * 0.1).collect();
        even(&mixed).is_some_and(|print| {
            self.print = print;
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A voice of 128 numbers, said a little differently each time.
    fn voice(who: u32, time: u32, loose: f32) -> Vec<f32> {
        let noise = |seed: u32| {
            let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(0x9E37_79B9);
            x ^= x >> 15;
            x = x.wrapping_mul(2_246_822_519);
            x ^= x >> 13;
            f64::from(x) as f32 / u32::MAX as f32 - 0.5
        };
        (0..128u32).map(|at| noise(who * 1000 + at) + loose * noise(who * 77_000 + time * 500 + at)).collect()
    }

    fn said(who: u32, times: std::ops::Range<u32>) -> Vec<Vec<f32>> {
        times.map(|time| voice(who, time, 0.6)).collect()
    }

    #[test]
    fn the_owner_is_known_and_others_are_not() {
        let owner = Owner::learn(&said(1, 0..6)).expect("six even sentences");
        for time in 10..60 {
            assert_eq!(owner.whose(&voice(1, time, 0.6), 200), Voice::Owner, "{time}");
        }
        for who in 2..60 {
            assert_eq!(owner.whose(&voice(who, 3, 0.6), 200), Voice::Other, "{who}");
        }
        assert_eq!(owner.whose(&voice(1, 3, 0.6), 20), Voice::Unsure, "too short");
        assert_eq!(owner.whose(&[], 200), Voice::Unsure);
        assert_eq!(owner.whose(&[1.0; 5], 200), Voice::Other, "another model's print");
    }

    #[test]
    fn a_stranger_in_the_lessons_is_left_out_or_refused() {
        let mut lessons = said(1, 0..6);
        lessons.push(voice(9, 1, 0.6));
        let owner = Owner::learn(&lessons).expect("one stranger of seven");
        assert_eq!(owner.whose(&voice(1, 40, 0.6), 200), Voice::Owner);
        assert_eq!(owner.whose(&voice(9, 2, 0.6), 200), Voice::Other);
        let two: Vec<_> = said(1, 0..3).into_iter().chain(said(2, 0..3)).collect();
        assert_eq!(Owner::learn(&two), Err(Trouble::Uneven));
        assert_eq!(Owner::learn(&said(1, 0..1)), Err(Trouble::More(3)));
        assert_eq!(Owner::learn(&[vec![0.0; 128], vec![f32::NAN; 128]]), Err(Trouble::More(4)));
    }

    #[test]
    fn it_learns_from_its_owner_only() {
        let mut owner = Owner::learn(&said(1, 0..4)).expect("four even sentences");
        let before = owner.clone();
        for who in 2..30 {
            assert!(!owner.hear(&voice(who, 1, 0.6), 300), "{who}");
        }
        assert!(!owner.hear(&voice(1, 9, 0.6), 80), "too short to learn from");
        assert_eq!(owner, before);
        assert!(owner.hear(&voice(1, 9, 0.6), 300));
        assert_ne!(owner, before);
        assert_eq!(owner.whose(&voice(1, 50, 0.6), 300), Voice::Owner);
    }

    #[test]
    fn a_learned_voice_survives_its_file() {
        let owner = Owner::learn(&said(1, 0..5)).expect("five even sentences");
        let file = serde_json::to_string(&owner).expect("numbers");
        assert_eq!(serde_json::from_str::<Owner>(&file).ok(), Some(owner));
    }
}
