//! How the glass over the silk moves: every piece on its own spring, the
//! island's light coming and fading, drops reaching for each other. Numbers
//! only, like `scene`.

use crate::glass_board::{Glass, SLOTS, Shape};

/// As the shader reads it (`Panes` in `ipak.hlsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Constants {
    pub place: [[f32; 4]; SLOTS],
    pub look: [[f32; 4]; SLOTS],
    pub glow: [f32; 4],
    pub state: [f32; 4],
    pub lamp: [f32; 4],
}

/// The design's own curve for the island: there in half a second, a little
/// past it on the way.
const STIFF: f32 = 210.0;
const LOSES: f32 = 20.5;
/// How far drops reach for each other when something opens, in the design's
/// pixels, and how fast they let go.
const REACH: f32 = 26.0;
const LETS_GO: f32 = 6.5;
/// How far glass changes the silk around it: its shadow, and the light.
const SHADOW: f32 = 74.0;
const LIGHT: f32 = 132.0;

#[derive(Clone, Copy, Debug, Default)]
struct Piece {
    /// Middle and half size, roundness, in the design's pixels.
    now: [f32; 5],
    speed: [f32; 5],
    shown: f32,
    frost: f32,
    black: f32,
}

#[derive(Default)]
pub struct Panes {
    pieces: [Piece; SLOTS],
    glow: [f32; 4],
    reach: f32,
    bursts: Option<u32>,
    unit: f32,
    time: f32,
}

fn wanted(shape: &Shape, unit: f32) -> [f32; 5] {
    let half = [shape.width / 2.0 / unit, shape.height / 2.0 / unit];
    [
        shape.left / unit + half[0],
        shape.top / unit + half[1],
        half[0],
        half[1],
        (shape.radius / unit).min(half[0]).min(half[1]),
    ]
}

impl Panes {
    /// `step` seconds on the way to `glass`; whether anything still moves.
    pub fn go(&mut self, step: f32, glass: &Glass) -> bool {
        let unit = glass.unit.max(0.5);
        if self.unit != unit {
            // Another scale: nothing glides across it.
            *self = Self {
                unit,
                bursts: self.bursts,
                time: self.time,
                ..Self::default()
            };
        }
        self.time += step;
        let mut moves = false;
        if self.bursts.replace(glass.bursts).is_some_and(|last| last != glass.bursts) {
            self.reach = REACH;
        }
        self.reach *= (-step * LETS_GO).exp();
        if self.reach > 0.3 {
            moves = true;
        } else {
            self.reach = 0.0;
        }
        for (piece, shape) in self.pieces.iter_mut().zip(&glass.shapes) {
            let there = shape.width > 0.0 && shape.height > 0.0;
            if there {
                let to = wanted(shape, unit);
                piece.frost = shape.frost;
                piece.black = shape.black;
                if piece.shown <= 0.0 || shape.springs == 0.0 {
                    piece.now = to;
                    piece.speed = [0.0; 5];
                } else {
                    let steps = (step / 0.004).ceil().max(1.0);
                    let small = step / steps;
                    for _ in 0..steps as u32 {
                        for ((now, speed), to) in piece.now.iter_mut().zip(&mut piece.speed).zip(to) {
                            *speed += ((to - *now) * STIFF - *speed * LOSES) * small;
                            *now += *speed * small;
                        }
                    }
                    let far = piece
                        .now
                        .iter()
                        .zip(to)
                        .map(|(now, to)| (now - to).abs())
                        .chain(piece.speed.iter().map(|speed| speed.abs() * 0.05))
                        .fold(0.0, f32::max);
                    if far < 0.05 {
                        piece.now = to;
                        piece.speed = [0.0; 5];
                    } else {
                        moves = true;
                    }
                }
            }
            let to = f32::from(u8::from(there));
            piece.shown += (to - piece.shown) * (1.0 - (-step * 16.0).exp());
            if (to - piece.shown).abs() < 0.01 {
                piece.shown = to;
            } else {
                moves = true;
            }
        }
        let follow = 1.0 - (-step * 7.0).exp();
        for (now, to) in self.glow.iter_mut().zip(glass.glow) {
            *now += (to - *now) * follow;
        }
        if (self.glow[3] - glass.glow[3]).abs() > 0.004 {
            moves = true;
        }
        moves
    }

    pub fn any(&self) -> bool {
        self.pieces.iter().any(|piece| piece.shown > 0.0)
    }

    /// `pointer` in pixels of the screen; `density`, how many pixels of the
    /// picture under the glass make one of the screen, and whether that
    /// picture is the finished one.
    pub fn constants(&self, pointer: [f32; 2], (density, finished): (f32, bool)) -> Constants {
        let unit = self.unit.max(0.5);
        Constants {
            place: self.pieces.map(|piece| {
                let [x, y, wide, tall, _] = piece.now;
                [x, y, wide.max(0.0), tall.max(0.0)]
            }),
            look: self.pieces.map(|piece| {
                let [.., wide, tall, round] = piece.now;
                [round.min(wide).min(tall).max(0.0), piece.frost, piece.black, piece.shown]
            }),
            glow: self.glow,
            state: [unit, self.time, self.reach, SLOTS as f32],
            lamp: [
                pointer[0] / unit,
                pointer[1] / unit,
                density,
                f32::from(u8::from(finished)),
            ],
        }
    }

    /// The parts of the screen the glass changes, `size` pixels large, as
    /// left, top, right and bottom. Parts that meet are one, so that no pixel
    /// is drawn twice.
    pub fn regions(&self, size: (u32, u32)) -> Vec<[i32; 4]> {
        let unit = self.unit.max(0.5);
        let mut regions: Vec<[i32; 4]> = Vec::new();
        for (slot, piece) in self.pieces.iter().enumerate() {
            if piece.shown <= 0.0 {
                continue;
            }
            let around = if slot < 2 && self.glow[3] > 0.004 { LIGHT } else { SHADOW };
            let [x, y, wide, tall, _] = piece.now;
            let mut own = [
                ((x - wide - around) * unit).floor().max(0.0) as i32,
                ((y - tall - around) * unit).floor().max(0.0) as i32,
                ((x + wide + around) * unit).ceil().min(size.0 as f32) as i32,
                ((y + tall + around) * unit).ceil().min(size.1 as f32) as i32,
            ];
            if own[0] >= own[2] || own[1] >= own[3] {
                continue;
            }
            // Joined with every one it meets, and with those the joined one
            // meets then.
            while let Some(at) = regions.iter().position(|other| {
                own[0] < other[2] && other[0] < own[2] && own[1] < other[3] && other[1] < own[3]
            }) {
                let other = regions.swap_remove(at);
                own = [
                    own[0].min(other[0]),
                    own[1].min(other[1]),
                    own[2].max(other[2]),
                    own[3].max(other[3]),
                ];
            }
            regions.push(own);
        }
        regions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass_board::Slot;

    fn capsule(left: f32, width: f32) -> Shape {
        Shape {
            left,
            top: 5.0,
            width,
            height: 42.5,
            radius: 100.0,
            frost: 2.0,
            springs: 1.0,
            ..Shape::default()
        }
    }

    fn settle(panes: &mut Panes, glass: &Glass) -> f32 {
        let mut time = 0.0;
        while panes.go(1.0 / 60.0, glass) {
            time += 1.0 / 60.0;
            assert!(time < 3.0, "it never comes to rest");
        }
        time
    }

    #[test]
    fn glass_springs_to_its_place_and_rests_there() {
        let mut glass = Glass { unit: 1.25, ..Glass::default() };
        glass.shapes[Slot::Status as usize] = capsule(1000.0, 200.0);
        let mut panes = Panes::default();
        assert!(!panes.any());
        settle(&mut panes, &glass);
        glass.shapes[Slot::Status as usize] = capsule(900.0, 300.0);
        glass.bursts = 1;
        assert!(panes.go(1.0 / 60.0, &glass));
        assert!(panes.constants([0.0; 2], (1.0, false)).state[2] > 20.0, "drops reach for each other");
        let time = settle(&mut panes, &glass);
        assert!((0.3..1.4).contains(&time), "{time}");
        let constants = panes.constants([0.0; 2], (1.0, false));
        let slot = Slot::Status as usize;
        assert_eq!(constants.place[slot], [840.0, 21.0, 120.0, 17.0]);
        // As round as it can be, whatever was asked.
        assert_eq!(constants.look[slot], [17.0, 2.0, 0.0, 1.0]);
        // Late frames do not throw it off.
        glass.shapes[slot] = capsule(500.0, 100.0);
        for _ in 0..30 {
            panes.go(0.1, &glass);
        }
        assert_eq!(panes.constants([0.0; 2], (1.0, false)).place[slot][2], 40.0);
    }

    #[test]
    fn the_dock_is_where_it_says_at_once() {
        let mut glass = Glass { unit: 1.0, ..Glass::default() };
        let mut panes = Panes::default();
        for width in [600.0, 640.0, 610.0] {
            glass.shapes[Slot::Dock as usize] = Shape { springs: 0.0, ..capsule(300.0, width) };
            panes.go(1.0 / 60.0, &glass);
            assert_eq!(panes.constants([0.0; 2], (1.0, false)).place[Slot::Dock as usize][2], width / 2.0);
        }
    }

    #[test]
    fn parts_of_the_screen_never_overlap() {
        let mut glass = Glass { unit: 1.0, ..Glass::default() };
        for (slot, left) in [(Slot::App, 10.0), (Slot::Status, 1500.0), (Slot::Clock, 1720.0), (Slot::Island, 880.0)] {
            glass.shapes[slot as usize] = capsule(left, 150.0);
        }
        glass.shapes[Slot::Dock as usize] = Shape { top: 980.0, height: 90.0, ..capsule(400.0, 1100.0) };
        let mut panes = Panes::default();
        settle(&mut panes, &glass);
        let regions = panes.regions((1920, 1080));
        assert_eq!(regions.len(), 4, "{regions:?}");
        for (at, a) in regions.iter().enumerate() {
            assert!(a[0] >= 0 && a[1] >= 0 && a[2] <= 1920 && a[3] <= 1080);
            for b in &regions[at + 1..] {
                assert!(a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3]);
            }
        }
        glass.shapes = Default::default();
        settle(&mut panes, &glass);
        assert!(panes.regions((1920, 1080)).is_empty() && !panes.any());
    }

    #[test]
    fn the_shader_reads_the_numbers_as_they_are_written() {
        assert_eq!(size_of::<Constants>(), 16 * (SLOTS * 2 + 3));
    }
}
