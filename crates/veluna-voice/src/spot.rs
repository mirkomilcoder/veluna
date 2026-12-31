//! Hears "Veluna" by its sound.
//!
//! No recognizer has the name in its dictionary, and what each writes instead
//! is another ordinary word every time. This knows nothing but the name: it
//! looks at the last 1.3 seconds and says how surely the name has just ended.
//!
//! Google's small speech model (`speech_embedding`, Apache 2.0, as openWakeWord
//! publishes it) turns the sound into what matters in speech; the few layers
//! after it were taught the name with `tools/ism/`, by synthetic voices only:
//! nobody was recorded for it.

use std::{collections::VecDeque, f32::consts::PI, sync::OnceLock};

const WINDOW: usize = 400;
const HOP: usize = 160;
const FFT: usize = 512;
const BINS: usize = FFT / 2 + 1;
const BANDS: usize = 32;
/// What the speech model sees at once, in frames of 10 ms, and its steps.
const SEEN: usize = 76;
const STEP: usize = 8;
const SIZE: usize = 96;
/// So many of its looks are judged together.
const LOOKS: usize = 8;
const FRAMES: usize = SEEN + STEP * (LOOKS - 1);
/// The layers of the speech model: how many channels come out, the kernel's
/// height in time and width in bands; then what the pooling after it joins.
const LAYERS: [(usize, usize, usize, (usize, usize)); 20] = [
    (24, 3, 3, (1, 1)), (24, 1, 3, (1, 1)), (24, 3, 1, (2, 2)),
    (48, 1, 3, (1, 1)), (48, 3, 1, (1, 1)), (48, 1, 3, (1, 1)), (48, 3, 1, (1, 2)),
    (72, 1, 3, (1, 1)), (72, 3, 1, (1, 1)), (72, 1, 3, (1, 1)), (72, 3, 1, (2, 2)),
    (96, 1, 3, (1, 1)), (96, 3, 1, (1, 1)), (96, 1, 3, (1, 1)), (96, 3, 1, (1, 2)),
    (96, 1, 3, (1, 1)), (96, 3, 1, (1, 1)), (96, 1, 3, (1, 1)), (96, 3, 1, (2, 2)),
    (96, 3, 1, (1, 1)),
];
/// Of the layers that know the name.
const HEAD: (usize, usize, usize) = (128, 96, 96);
static WEIGHTS: &[u8] = include_bytes!("veluna.f32");

/// This sure, it was called.
pub const SURE: f32 = 0.62;
/// So sure it has to be in the middle of a sentence, where nobody calls.
pub const CERTAIN: f32 = 0.96;
/// Called first, the name has ended by then, with a greeting before it and the
/// quiet that is kept from before the voice.
pub const SOON: usize = 35_000;
/// In a lesson, where it is known that the name is said, less will do.
pub const LIKELY: f32 = 0.20;
/// The name is found this long after it ended, about, in samples.
pub const LATE: usize = 2400;
/// And lasts no longer than this.
pub const LONG: usize = 12_000;

type Frame = [f32; BANDS];

fn weights() -> &'static [f32] {
    static ALL: OnceLock<Vec<f32>> = OnceLock::new();
    ALL.get_or_init(|| WEIGHTS.as_chunks::<4>().0.iter().map(|four| f32::from_le_bytes(*four)).collect())
}

/// `out += share * seen`, which is nearly all of the work.
fn add(out: &mut [f32], seen: &[f32], share: f32) {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2,fma")]
        fn wide(out: &mut [f32], seen: &[f32], share: f32) {
            for (out, seen) in out.iter_mut().zip(seen) {
                *out = share.mul_add(*seen, *out);
            }
        }
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: The processor was just asked whether it can.
            return unsafe { wide(out, seen, share) };
        }
    }
    for (out, seen) in out.iter_mut().zip(seen) {
        *out += share * seen;
    }
}

/// In place; the length is a power of two.
fn fourier(real: &mut [f32], imaginary: &mut [f32]) {
    let count = real.len();
    let mut other = 0;
    for at in 1..count {
        let mut bit = count >> 1;
        while other & bit != 0 {
            other ^= bit;
            bit >>= 1;
        }
        other |= bit;
        if at < other {
            real.swap(at, other);
            imaginary.swap(at, other);
        }
    }
    let mut size = 2;
    while size <= count {
        let half = size / 2;
        for near in 0..half {
            let angle = -2.0 * PI * near as f32 / size as f32;
            let (sine, cosine) = angle.sin_cos();
            for start in (0..count).step_by(size) {
                let (a, b) = (start + near, start + near + half);
                let re = real[b] * cosine - imaginary[b] * sine;
                let im = real[b] * sine + imaginary[b] * cosine;
                (real[b], imaginary[b]) = (real[a] - re, imaginary[a] - im);
                real[a] += re;
                imaginary[a] += im;
            }
        }
        size *= 2;
    }
}

/// Loudness in each band, in decibels.
fn frame(samples: &[f32]) -> Frame {
    static HANN: OnceLock<[f32; WINDOW]> = OnceLock::new();
    let hann = HANN.get_or_init(|| std::array::from_fn(|at| 0.5 - 0.5 * (2.0 * PI * at as f32 / WINDOW as f32).cos()));
    let (mut real, mut imaginary) = ([0.0; FFT], [0.0; FFT]);
    for ((out, sample), hann) in real.iter_mut().zip(samples).zip(hann) {
        *out = sample * hann;
    }
    fourier(&mut real, &mut imaginary);
    let mut bands = [0.0; BANDS];
    for (bin, shares) in weights()[..BINS * BANDS].chunks_exact(BANDS).enumerate() {
        add(&mut bands, shares, real[bin] * real[bin] + imaginary[bin] * imaginary[bin]);
    }
    bands.map(|power| 10.0 * power.max(1e-10).log10())
}

/// Channels one after another, each `time` rows of `bands`.
struct Plane {
    values: Vec<f32>,
    time: usize,
    bands: usize,
}

impl Plane {
    fn mixed(&self, (out, high, wide): (usize, usize, usize), rest: &mut &[f32], bias: bool) -> Self {
        let area = self.time * self.bands;
        let channels = self.values.len() / area;
        let time = self.time - (high - 1);
        let (shares, after) = rest.split_at(out * channels * high * wide);
        let (biases, after) = after.split_at(if bias { out } else { 0 });
        *rest = after;
        let mut values = vec![0.0; out * time * self.bands];
        for (plane, bias) in values.chunks_exact_mut(time * self.bands).zip(biases) {
            plane.fill(*bias);
        }
        let mut moved = vec![0.0; area];
        for (channel, source) in self.values.chunks_exact(area).enumerate() {
            for across in 0..wide {
                // The neighbour band of every one; there is nothing past the last.
                let seen = match across as isize - (wide / 2) as isize {
                    0 => source,
                    by => {
                        for (to, from) in moved.chunks_exact_mut(self.bands).zip(source.chunks_exact(self.bands)) {
                            if by < 0 {
                                to[0] = 0.0;
                                to[1..].copy_from_slice(&from[..self.bands - 1]);
                            } else {
                                to[..self.bands - 1].copy_from_slice(&from[1..]);
                                to[self.bands - 1] = 0.0;
                            }
                        }
                        &moved
                    }
                };
                for (to, plane) in values.chunks_exact_mut(time * self.bands).enumerate() {
                    for down in 0..high {
                        let share = shares[((to * channels + channel) * high + down) * wide + across];
                        add(plane, &seen[down * self.bands..], share);
                    }
                }
            }
        }
        Self { values, time, bands: self.bands }
    }

    fn lit(mut self) -> Self {
        for value in &mut self.values {
            *value = value.max(*value * 0.2).max(-0.4);
        }
        self
    }

    /// The largest of each few.
    fn pooled(self, (high, wide): (usize, usize)) -> Self {
        if (high, wide) == (1, 1) {
            return self;
        }
        let (time, bands) = (self.time / high, self.bands / wide);
        let mut values = Vec::with_capacity(self.values.len() / (high * wide));
        for plane in self.values.chunks_exact(self.time * self.bands) {
            for row in 0..time {
                for band in 0..bands {
                    let mut most = f32::NEG_INFINITY;
                    for down in 0..high {
                        for across in 0..wide {
                            most = most.max(plane[(row * high + down) * self.bands + band * wide + across]);
                        }
                    }
                    values.push(most);
                }
            }
        }
        Self { values, time, bands }
    }
}

type Look = [f32; SIZE];

/// What the speech model makes of these frames, once for every [`STEP`].
fn looks<'a>(frames: impl ExactSizeIterator<Item = &'a Frame>, loudest: f32) -> Vec<Look> {
    let time = frames.len();
    let values = frames.flatten().map(|value| value.max(loudest - 80.0) / 10.0 + 2.0).collect();
    let mut plane = Plane { values, time, bands: BANDS };
    let mut rest = &weights()[BINS * BANDS..];
    for (at, (out, high, wide, pool)) in LAYERS.into_iter().enumerate() {
        let last = at + 1 == LAYERS.len();
        plane = plane.mixed((out, high, wide), &mut rest, !last);
        if !last {
            plane = plane.lit().pooled(pool);
        }
    }
    (0..plane.time).map(|time| std::array::from_fn(|channel| plane.values[channel * plane.time + time])).collect()
}

/// How surely the name has just ended.
fn judge(looks: &VecDeque<Look>) -> f32 {
    let all = weights();
    let count = 2 * SIZE + (SIZE * 3 + 1) * HEAD.0 + (HEAD.0 * 3 + 1) * HEAD.1 + (HEAD.1 * (LOOKS - 4) + 1) * HEAD.2 + HEAD.2 + 1;
    let mut rest = &all[all.len() - count..];
    let mut take = |count: usize| {
        let (now, after) = rest.split_at(count);
        rest = after;
        now
    };
    let (usual, spread) = (take(SIZE), take(SIZE));
    let mut values = vec![0.0; SIZE * LOOKS];
    for (at, look) in looks.iter().enumerate() {
        for channel in 0..SIZE {
            values[channel * LOOKS + at] = (look[channel] - usual[channel]) * spread[channel];
        }
    }
    let mut length = LOOKS;
    for out in [HEAD.0, HEAD.1] {
        let channels = values.len() / length;
        let (shares, biases) = (take(out * channels * 3), take(out));
        let mut next = vec![0.0; out * (length - 2)];
        for (to, line) in next.chunks_exact_mut(length - 2).enumerate() {
            line.fill(biases[to]);
            for (channel, source) in values.chunks_exact(length).enumerate() {
                for tap in 0..3 {
                    add(line, &source[tap..], shares[(to * channels + channel) * 3 + tap]);
                }
            }
            line.iter_mut().for_each(|value| *value = value.max(0.0));
        }
        (values, length) = (next, length - 2);
    }
    for (out, last) in [(HEAD.2, false), (1, true)] {
        let (shares, biases) = (take(out * values.len()), take(out));
        values = shares
            .chunks_exact(values.len())
            .zip(biases)
            .map(|(shares, bias)| {
                let sum = shares.iter().zip(&values).map(|(share, value)| share * value).sum::<f32>() + bias;
                if last { sum } else { sum.max(0.0) }
            })
            .collect();
    }
    1.0 / (1.0 + (-values[0]).exp())
}

/// Follows the microphone.
#[derive(Default)]
pub struct Spotter {
    /// Not a whole frame yet.
    rest: Vec<f32>,
    frames: VecDeque<Frame>,
    fresh: usize,
    /// Of the frames that were looked at; none after a quiet moment.
    looks: VecDeque<Look>,
}

impl Spotter {
    /// Hears more. With `look`, how surely the name has just ended, at its
    /// surest; a quiet room is only remembered, which costs next to nothing.
    pub fn hear(&mut self, samples: &[i16], look: bool) -> f32 {
        self.rest.extend(samples.iter().map(|sample| f32::from(*sample)));
        let mut best = 0.0f32;
        let mut from = 0;
        while from + WINDOW <= self.rest.len() {
            let new = frame(&self.rest[from..from + WINDOW]);
            from += HOP;
            if self.frames.is_empty() {
                self.frames.resize(FRAMES, new);
            }
            self.frames.pop_front();
            self.frames.push_back(new);
            self.fresh += 1;
            if self.fresh < STEP {
                continue;
            }
            self.fresh = 0;
            if !look {
                self.looks.clear();
                continue;
            }
            let loudest = self.frames.iter().flatten().copied().fold(f32::MIN, f32::max);
            if self.looks.is_empty() {
                self.looks = looks(self.frames.iter(), loudest).into();
            } else {
                self.looks.pop_front();
                self.looks.extend(looks(self.frames.range(FRAMES - SEEN..), loudest));
            }
            best = best.max(judge(&self.looks));
        }
        self.rest.drain(..from);
        best
    }

    /// What was heard is not heard again.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weights_are_all_used() {
        let head = 2 * SIZE + (SIZE * 3 + 1) * HEAD.0 + (HEAD.0 * 3 + 1) * HEAD.1 + (HEAD.1 * 4 + 1) * HEAD.2 + HEAD.2 + 1;
        let mut channels = 1;
        let mut speech = 0;
        for (at, (out, high, wide, _)) in LAYERS.into_iter().enumerate() {
            speech += out * channels * high * wide + if at + 1 < LAYERS.len() { out } else { 0 };
            channels = out;
        }
        assert_eq!(weights().len(), BINS * BANDS + speech + head);
    }

    #[test]
    fn a_room_a_hum_and_a_knock_are_not_its_name() {
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 32768.0 - 1.0
        };
        let second = 16_000;
        let room: Vec<i16> = (0..second * 3).map(|_| (noise() * 60.0) as i16).collect();
        let hum: Vec<i16> = (0..second * 3).map(|at| ((at as f32 * 0.08).sin() * 9000.0) as i16).collect();
        let knock: Vec<i16> =
            (0..second * 3).map(|at| (noise() * 20000.0 * (-((at % 9000) as f32) / 400.0).exp()) as i16).collect();
        for (what, sound) in [("room", room), ("hum", hum), ("knock", knock)] {
            let mut spotter = Spotter::default();
            let best = sound.chunks(1000).map(|piece| spotter.hear(piece, true)).fold(0.0, f32::max);
            assert!(best < SURE, "{what}: {best}");
        }
    }
}
