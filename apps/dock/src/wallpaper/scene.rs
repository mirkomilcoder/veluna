//! What the living wallpaper shows at a moment: the colours of the hour, the
//! noise the silk folds by, and how the glass V hangs. Numbers only, so it is
//! the same on every machine and can be tested on any.

use veluna_config::WallpaperWorld as World;

type Rgb = [f32; 3];

const fn rgb(hex: u32) -> Rgb {
    [
        (hex >> 16 & 255) as f32 / 255.0,
        (hex >> 8 & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    ]
}

/// The silk from its deepest shade to its lightest, the light that falls on it
/// from the side, and how bright it all is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub ramp: [Rgb; 6],
    pub warm: Rgb,
    pub bright: f32,
}

const fn palette(ramp: [u32; 6], warm: u32, bright: f32) -> Palette {
    Palette {
        ramp: [
            rgb(ramp[0]),
            rgb(ramp[1]),
            rgb(ramp[2]),
            rgb(ramp[3]),
            rgb(ramp[4]),
            rgb(ramp[5]),
        ],
        warm: rgb(warm),
        bright,
    }
}

const NIGHT: Palette = palette(
    [0x04060f, 0x0a1530, 0x18305f, 0x3c639f, 0x9db7dd, 0xf3f7ff],
    0x8a4a86,
    0.86,
);
/// The day's looks, each at its hour; between two they flow into each other.
const DAY: [(f32, Palette); 7] = [
    (0.0, NIGHT),
    (
        5.5,
        palette(
            [0x070718, 0x1a1a4c, 0x3c3a8c, 0x7f74c4, 0xe0b9d2, 0xfff4ec],
            0xff8a6e,
            1.02,
        ),
    ),
    (
        8.0,
        palette(
            [0x0c1c3c, 0x1f4a86, 0x4684cc, 0x86b8ee, 0xd0e6fb, 0xffffff],
            0xffc08a,
            1.2,
        ),
    ),
    (
        13.0,
        palette(
            [0x123258, 0x2a66a8, 0x5799dc, 0x97c8f4, 0xd8ecfd, 0xffffff],
            0xffe0b8,
            1.25,
        ),
    ),
    (
        17.5,
        palette(
            [0x0a1230, 0x1c3676, 0x4469b8, 0x8c9ade, 0xf0c4bc, 0xfff6e8],
            0xff7a48,
            1.12,
        ),
    ),
    (
        20.0,
        palette(
            [0x050816, 0x0c1a44, 0x1c4290, 0x4c80d2, 0xaeccf4, 0xfbfdff],
            0xff7f52,
            1.08,
        ),
    ),
    (24.0, NIGHT),
];
const OCEAN: Palette = palette(
    [0x03111c, 0x08344a, 0x0d6480, 0x3aa6b8, 0xb2e6e6, 0xfcfffe],
    0xff9d78,
    0.0,
);
const EMERALD: Palette = palette(
    [0x04100e, 0x0b2f28, 0x155c4b, 0x4aa287, 0xc3e8d2, 0xfffef4],
    0xf2b866,
    0.0,
);
const VIOLET: Palette = palette(
    [0x0d0a1c, 0x2a1f52, 0x54429a, 0x9384d6, 0xdccff6, 0xfffcff],
    0xff9c8c,
    0.0,
);
const SILVER: Palette = palette(
    [0x07080b, 0x1c1f28, 0x474d5e, 0x8d96ab, 0xdbe1ee, 0xffffff],
    0x7f9cff,
    0.0,
);

const REST: Palette = palette(
    [0x050908, 0x0e1a17, 0x1c312b, 0x3b5b50, 0x7c9d8e, 0xcfddd4],
    0x6f8d74,
    0.74,
);

impl Palette {
    /// `hour` counts from midnight. `World::Day` takes its colours from it,
    /// a held hour from its own, and the other worlds just grow brighter by
    /// day.
    pub fn of(world: World, hour: f32) -> Self {
        let hour = match world {
            World::Dawn => 5.8,
            World::Noon => 13.0,
            World::Dusk => 17.8,
            World::Evening => 20.5,
            World::Night => 0.0,
            _ => hour.rem_euclid(24.0),
        };
        let next = DAY
            .iter()
            .position(|(at, _)| *at > hour)
            .unwrap_or(DAY.len() - 1);
        let ((from, a), (to, b)) = (DAY[next - 1], DAY[next]);
        let part = (hour - from) / (to - from);
        let now = a.toward(&b, part * part * (3.0 - 2.0 * part));
        let own = match world {
            World::Day
            | World::Dawn
            | World::Noon
            | World::Dusk
            | World::Evening
            | World::Night => return now,
            World::Rest => return REST,
            World::Ocean => OCEAN,
            World::Emerald => EMERALD,
            World::Violet => VIOLET,
            World::Silver => SILVER,
        };
        Self {
            bright: 0.72 + now.bright * 0.34,
            ..own
        }
    }

    pub fn toward(&self, to: &Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let blend = |a: Rgb, b: Rgb| std::array::from_fn(|i| mix(a[i], b[i]));
        Self {
            ramp: std::array::from_fn(|i| blend(self.ramp[i], to.ramp[i])),
            warm: blend(self.warm, to.warm),
            bright: mix(self.bright, to.bright),
        }
    }
}

/// The directions the noise starts from; chosen so that the folds leave a calm
/// place at the left, where the icons are.
const BROAD: [f32; 16] = [
    1.219, 1.277, 1.578, 4.482, 2.453, 0.308, 1.215, 1.193, 5.014, 1.365, 2.035, 2.088, 2.391,
    3.776, 0.583, 2.672,
];
const FINE: [f32; 25] = [
    0.693, 4.086, 4.860, 1.708, 0.041, 5.957, 5.022, 1.835, 3.899, 6.001, 3.377, 3.261, 0.284,
    2.550, 5.408, 1.132, 4.250, 5.356, 5.390, 1.684, 5.833, 3.170, 2.471, 6.101, 2.534,
];

/// Width of the screen on the silk.
const SPAN: f32 = 1.28;
/// Seconds the rings of a click last.
const RINGS: f32 = 3.0;

/// As the shader reads it (`Scene` in `ipak.hlsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Constants {
    pub frame: [f32; 4],
    pub ramp: [[f32; 4]; 6],
    pub warm: [f32; 4],
    pub pointer: [f32; 4],
    pub ring: [[f32; 4]; 4],
    pub turn: [[f32; 4]; 3],
    pub mark: [f32; 4],
    pub lattice: [[f32; 4]; 41],
}

/// The wallpaper between one frame and the next.
pub struct Scene {
    time: f32,
    colors: Palette,
    /// Where the pointer is taken to be, from 0 to 1 across the screen; it
    /// follows the real one gently.
    pointer: [f32; 2],
    /// Where the clicks were and how long ago.
    rings: [([f32; 2], f32); 4],
    next: usize,
    /// How far the V is turned from facing the room, and how fast it turns.
    turn: [f32; 2],
    speed: [f32; 2],
    age: f32,
}

impl Scene {
    pub fn new(colors: Palette) -> Self {
        Self {
            time: 0.0,
            colors,
            pointer: [0.5, 0.5],
            rings: [([0.0; 2], 9.0); 4],
            next: 0,
            turn: [-2.4, -0.5],
            speed: [0.0; 2],
            age: 0.0,
        }
    }

    /// The V at rest, as in a still picture.
    #[cfg(test)]
    pub fn settled(colors: Palette, time: f32) -> Self {
        Self {
            time,
            turn: [0.0; 2],
            age: 9.0,
            ..Self::new(colors)
        }
    }

    /// The silk before the V has come.
    #[cfg(test)]
    pub fn bare(colors: Palette, time: f32) -> Self {
        Self {
            time,
            ..Self::new(colors)
        }
    }

    /// `step` seconds pass while the colours and the pointer are wanted there.
    pub fn go(&mut self, step: f32, colors: &Palette, pointer: [f32; 2]) {
        self.time += step;
        self.age += step;
        self.colors = self.colors.toward(colors, 1.0 - (-step * 1.6).exp());
        let follow = 1.0 - (-step * 4.0).exp();
        for (now, to) in self.pointer.iter_mut().zip(pointer) {
            *now += (to - *now) * follow;
        }
        for (_, since) in &mut self.rings {
            *since = (*since + step).min(9.0);
        }
        // In small steps, so a late frame cannot throw the spring off.
        let steps = (step / 0.008).ceil().max(1.0);
        let small = step / steps;
        for _ in 0..steps as u32 {
            for (turn, speed) in self.turn.iter_mut().zip(&mut self.speed) {
                *speed += (-*turn * 9.0 - *speed * 2.6) * small;
                *turn += *speed * small;
            }
        }
    }

    /// A click on the desktop, from 0 to 1 across the screen.
    pub fn touch(&mut self, at: [f32; 2]) {
        self.rings[self.next] = (at, 0.0);
        self.next = (self.next + 1) % self.rings.len();
    }

    /// For a silk of `cloth` pixels on a screen of `screen` pixels.
    pub fn constants(&self, screen: [f32; 2], cloth: [f32; 2]) -> Constants {
        let [width, height] = screen;
        let time = self.time;
        let place = |[x, y]: [f32; 2]| [(x - 0.5) * SPAN, (y - 0.5) * SPAN * height / width];
        let wide = |c: Rgb, w: f32| [c[0], c[1], c[2], w];
        let mut lattice = [[0.0; 4]; 41];
        let broad = BROAD
            .iter()
            .enumerate()
            .map(|(i, a)| a + 0.85 * (time * 0.11 + i as f32 * 1.7).sin());
        let fine = FINE
            .iter()
            .enumerate()
            .map(|(i, a)| a + 0.7 * (time * 0.083 + i as f32 * 2.3).sin());
        for (slot, angle) in lattice.iter_mut().zip(broad.chain(fine)) {
            *slot = [angle.cos(), angle.sin(), 0.0, 0.0];
        }
        let appear = (self.age / 1.9).min(1.0);
        let grown = 1.0 - (1.0 - appear).powi(4);
        let [x, y] = self.pointer;
        let yaw = self.turn[0] + (time * 0.31).sin() * 0.16 + (x - 0.5) * 0.55;
        let pitch = self.turn[1] + (time * 0.23 + 1.0).sin() * 0.07 + (y - 0.5) * 0.34;
        let ((sy, cy), (sx, cx)) = (yaw.sin_cos(), pitch.sin_cos());
        let [px, py] = place(self.pointer);
        Constants {
            frame: [cloth[0], cloth[1], time, self.colors.bright],
            ramp: self.colors.ramp.map(|c| wide(c, 0.0)),
            warm: wide(self.colors.warm, 0.0),
            pointer: [px, py, (appear * 2.2).min(1.0), width / 1440.0],
            ring: self.rings.map(|(at, since)| {
                let [x, y] = place(at);
                [x, y, if since < RINGS { since } else { 9.0 }, 0.0]
            }),
            turn: [
                [cy, sy * sx, sy * cx, 0.0],
                [0.0, cx, -sx, 0.0],
                [-sy, cy * sx, cy * cx, 0.0],
            ],
            mark: [
                width * 0.5,
                height * 0.55,
                (width * 0.185).min(height * 0.30) * (0.72 + 0.28 * grown),
                cloth[0] / width,
            ],
            lattice,
        }
    }
}

type Curve = [(f32, f32); 3];
type Outline = ((f32, f32), &'static [Curve]);

const fn line(from: (f32, f32), to: (f32, f32)) -> Curve {
    [from, to, to]
}

/// The ribbon in front, from the upper left down and through the turn.
const FRONT: Outline = (
    (17.0, 20.5),
    &[
        line((17.0, 20.5), (45.0, 20.5)),
        [(50.0, 21.0), (53.0, 24.0), (56.0, 28.0)],
        line((56.0, 28.0), (69.0, 45.5)),
        [(73.0, 52.0), (76.0, 57.5), (80.0, 57.8)],
        line((80.0, 57.8), (89.0, 57.8)),
        [(86.0, 62.0), (78.0, 70.8), (69.0, 70.8)],
        [(62.0, 70.8), (56.0, 66.0), (52.0, 61.0)],
        line((52.0, 61.0), (28.0, 29.0)),
        [(25.0, 25.0), (22.0, 22.0), (17.0, 20.5)],
    ],
);
/// Its end, on the right.
const REAR: Outline = (
    (69.0, 45.8),
    &[
        line((69.0, 45.8), (87.0, 27.0)),
        [(92.0, 22.0), (97.0, 20.5), (103.0, 20.5)],
        [(108.0, 20.5), (113.0, 22.0), (117.0, 24.5)],
        [(114.0, 26.0), (112.0, 28.0), (110.0, 30.5)],
        line((110.0, 30.5), (90.0, 57.0)),
        [(86.0, 58.5), (78.0, 60.0), (74.0, 55.0)],
        [(72.0, 52.0), (70.5, 49.0), (69.0, 45.8)],
    ],
);
/// The middle of the mark and what counts as one, in the outline's units.
const MIDDLE: (f32, f32) = (67.0, 45.6);
const UNIT: f32 = 50.0;

pub const OUTLINE: (usize, usize) = (320, 256);
/// The farthest distance kept, as the shader multiplies it back.
const FAR: f32 = 0.8;

/// The mark's outline as straight pieces, facing up as the shader sees it.
fn pieces((start, curves): Outline) -> Vec<[(f32, f32); 2]> {
    const EACH: usize = 14;
    let at = |(x, y): (f32, f32)| ((x - MIDDLE.0) / UNIT, (MIDDLE.1 - y) / UNIT);
    let mut from = start;
    let mut pieces = Vec::with_capacity(curves.len() * EACH);
    for [a, b, end] in curves {
        let mut last = from;
        for step in 1..=EACH {
            let t = step as f32 / EACH as f32;
            let g = 1.0 - t;
            let mix = |p0: f32, p1: f32, p2: f32, p3: f32| {
                g * g * g * p0 + 3.0 * g * g * t * p1 + 3.0 * g * t * t * p2 + t * t * t * p3
            };
            let next = (mix(from.0, a.0, b.0, end.0), mix(from.1, a.1, b.1, end.1));
            if next != last {
                pieces.push([at(last), at(next)]);
            }
            last = next;
        }
        from = *end;
    }
    pieces
}

/// How far `p` is from the outline: below zero inside.
fn distance(pieces: &[[(f32, f32); 2]], p: (f32, f32)) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    for [a, b] in pieces {
        let (ex, ey, px, py) = (b.0 - a.0, b.1 - a.1, p.0 - a.0, p.1 - a.1);
        let t = ((px * ex + py * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        nearest = nearest.min((px - ex * t).powi(2) + (py - ey * t).powi(2));
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < ex * (p.1 - a.1) / ey + a.0 {
            inside = !inside;
        }
    }
    let nearest = nearest.sqrt();
    if inside { -nearest } else { nearest }
}

/// The distances to both halves of the mark over its square, softened by a
/// pixel so light slides over the edges, as signed 16 bit parts of `FAR`.
pub fn outline() -> Vec<[i16; 2]> {
    let (width, height) = OUTLINE;
    let halves = [pieces(FRONT), pieces(REAR)];
    let raw: Vec<[f32; 2]> = (0..width * height)
        .map(|index| {
            let x = ((index % width) as f32 + 0.5) / width as f32;
            let y = ((index / width) as f32 + 0.5) / height as f32;
            let p = ((x - 0.5) / 0.4, (0.5 - y) / 0.5);
            [distance(&halves[0], p), distance(&halves[1], p)]
        })
        .collect();
    let blur = |from: &[[f32; 2]]| -> Vec<[f32; 2]> {
        (0..width * height)
            .map(|index| {
                let (x, y) = (index % width, index / width);
                let mut sum = [0.0; 2];
                for (dy, tall) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                    for (dx, long) in [(0, 1.0), (1, 2.0), (2, 1.0)] {
                        let nx = (x + dx).saturating_sub(1).min(width - 1);
                        let ny = (y + dy).saturating_sub(1).min(height - 1);
                        let value = from[ny * width + nx];
                        sum[0] += value[0] * tall * long / 16.0;
                        sum[1] += value[1] * tall * long / 16.0;
                    }
                }
                sum
            })
            .collect()
    };
    blur(&blur(&raw))
        .iter()
        .map(|both| both.map(|d| ((d / FAR).clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLDS: [World; 11] = [
        World::Day,
        World::Dawn,
        World::Noon,
        World::Dusk,
        World::Evening,
        World::Night,
        World::Rest,
        World::Ocean,
        World::Emerald,
        World::Violet,
        World::Silver,
    ];

    #[test]
    fn the_colours_flow_through_the_whole_day_without_a_jump() {
        for world in WORLDS {
            let mut last = Palette::of(world, 0.0);
            for minute in 1..=24 * 60 {
                let now = Palette::of(world, minute as f32 / 60.0);
                for (a, b) in last.ramp.iter().flatten().zip(now.ramp.iter().flatten()) {
                    assert!((a - b).abs() < 0.006, "{world:?} at minute {minute}");
                }
                assert!((last.bright - now.bright).abs() < 0.006);
                last = now;
            }
            assert_eq!(last, Palette::of(world, 0.0));
        }
    }

    #[test]
    fn the_mark_swings_in_and_comes_to_rest_even_with_late_frames() {
        for step in [1.0 / 144.0, 1.0 / 30.0, 0.1] {
            let colors = Palette::of(World::Day, 20.5);
            let mut scene = Scene::new(colors);
            let mut most = 0.0f32;
            for _ in 0..(8.0 / step) as u32 {
                scene.go(step, &colors, [0.5, 0.5]);
                most = most.max(scene.turn[0].abs());
            }
            assert!(most < 2.41, "it never swings wider than it starts");
            assert!(scene.turn[0].abs() < 0.01 && scene.turn[1].abs() < 0.01);
        }
    }

    #[test]
    fn the_turn_is_a_rotation() {
        let mut scene = Scene::new(Palette::of(World::Day, 9.0));
        scene.go(0.4, &Palette::of(World::Day, 9.0), [0.9, 0.1]);
        let rows = scene.constants([1920.0, 1080.0], [1920.0, 1080.0]).turn;
        for (i, a) in rows.iter().enumerate() {
            for (j, b) in rows.iter().enumerate() {
                let dot: f32 = a.iter().zip(b).map(|(a, b)| a * b).sum();
                assert!((dot - f32::from(u8::from(i == j))).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn a_click_leaves_rings_that_go_away_and_a_fifth_takes_the_oldest_place() {
        let colors = Palette::of(World::Day, 9.0);
        let mut scene = Scene::new(colors);
        for index in 0..5 {
            scene.touch([index as f32 / 10.0, 0.5]);
            scene.go(0.1, &colors, [0.5, 0.5]);
        }
        let rings = scene.constants([1920.0, 1080.0], [1920.0, 1080.0]).ring;
        assert!(rings.iter().all(|ring| ring[2] < 0.6));
        for _ in 0..40 {
            scene.go(0.1, &colors, [0.5, 0.5]);
        }
        let rings = scene.constants([1920.0, 1080.0], [1920.0, 1080.0]).ring;
        assert!(rings.iter().all(|ring| ring[2] == 9.0));
    }

    #[test]
    fn the_outline_knows_what_is_inside_the_mark() {
        let front = pieces(FRONT);
        let rear = pieces(REAR);
        // The front ribbon's middle, the rear's middle, and between their tops.
        let at = |x: f32, y: f32| ((x - MIDDLE.0) / UNIT, (MIDDLE.1 - y) / UNIT);
        assert!(distance(&front, at(45.0, 40.0)) < -0.1);
        assert!(distance(&rear, at(94.0, 36.0)) < -0.1);
        assert!(distance(&front, at(68.0, 25.0)) > 0.1);
        assert!(distance(&rear, at(68.0, 25.0)) > 0.1);
        let map = outline();
        assert_eq!(map.len(), OUTLINE.0 * OUTLINE.1);
        assert!(map.iter().any(|both| both[0] < 0) && map.iter().any(|both| both[1] < 0));
    }

    #[test]
    fn the_shader_reads_the_numbers_as_they_are_written() {
        assert_eq!(
            size_of::<Constants>(),
            16 * (1 + 6 + 1 + 1 + 4 + 3 + 1 + 41)
        );
        // The noise's slopes are directions: as long as one.
        let scene = Scene::settled(Palette::of(World::Day, 20.5), 80.0);
        for [x, y, ..] in scene.constants([2560.0, 1440.0], [1920.0, 1080.0]).lattice {
            assert!((x.hypot(y) - 1.0).abs() < 1e-5);
        }
    }
}
