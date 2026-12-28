//! Carried, swung, thrown and landed: where the buddy is on the screen, in
//! pixels, from the middle of its feet.

use std::{collections::VecDeque, f32::consts::PI};

/// Where it may be, and what it can stand on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub floor: f32,
    /// Upper edges of windows: from, to, height on the screen.
    pub ledges: Vec<(f32, f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Standing,
    Held,
    Flying,
}

/// What a step did, for the animation that goes with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Against a wall, the ceiling or the floor, at this speed.
    Bounced(f32),
    /// On its feet, having come down at this speed.
    Landed(f32),
}

#[derive(Clone, Debug)]
pub struct Physics {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Its lean in the hand or its turn in the air, in radians.
    pub turn: f32,
    pub spin: f32,
    pub state: State,
    /// The scale of the display: the same throw goes as far on every one.
    pub scale: f32,
    /// Without weight it stays where it is let go.
    pub weight: bool,
    grip: (f32, f32),
    trail: VecDeque<(f32, f32, f32)>,
    clock: f32,
}

const GRAVITY: f32 = 2600.0;
/// Faster than this it can no longer be followed with the eyes.
const FASTEST: f32 = 3600.0;
const HALF_BODY: f32 = 30.0;

impl Physics {
    #[must_use]
    pub fn new(x: f32, y: f32, scale: f32) -> Self {
        Self {
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            turn: 0.0,
            spin: 0.0,
            state: State::Standing,
            scale,
            weight: true,
            grip: (0.0, 0.0),
            trail: VecDeque::new(),
            clock: 0.0,
        }
    }

    /// Taken by the pointer at (`x`, `y`).
    pub fn grab(&mut self, x: f32, y: f32) {
        self.state = State::Held;
        self.grip = (self.x - x, self.y - y);
        (self.vx, self.vy, self.spin) = (0.0, 0.0, 0.0);
        self.turn = nearest_upright(self.turn);
        self.trail.clear();
        self.trail.push_back((self.clock, x, y));
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        if self.state != State::Held {
            return;
        }
        (self.x, self.y) = (x + self.grip.0, y + self.grip.1);
        self.trail.push_back((self.clock, x, y));
        while self.trail.len() > 2
            && self
                .trail
                .front()
                .is_some_and(|&(at, ..)| self.clock - at > 0.09)
        {
            self.trail.pop_front();
        }
    }

    /// The pointer's speed over the last moments, in pixels a second.
    #[must_use]
    pub fn speed(&self) -> (f32, f32) {
        let (Some(&(from, x0, y0)), Some(&(_, x1, y1))) = (self.trail.front(), self.trail.back())
        else {
            return (0.0, 0.0);
        };
        // A pointer that has stopped no longer throws.
        let time = (self.clock - from).max(1.0 / 60.0);
        ((x1 - x0) / time, (y1 - y0) / time)
    }

    /// Let go: `true` if it was thrown rather than put down.
    pub fn release(&mut self) -> bool {
        if self.state != State::Held {
            return false;
        }
        let (vx, vy) = self.speed();
        let most = FASTEST * self.scale;
        let fast = vx.hypot(vy);
        let calm = if fast > most { most / fast } else { 1.0 };
        let thrown = fast > 420.0 * self.scale;
        if !self.weight && !thrown {
            self.state = State::Standing;
            (self.vx, self.vy, self.spin) = (0.0, 0.0, 0.0);
            return false;
        }
        self.state = State::Flying;
        (self.vx, self.vy) = if thrown {
            (vx * calm, vy * calm)
        } else {
            (0.0, 0.0)
        };
        self.spin = if thrown {
            (self.vx / self.scale * 0.0075).clamp(-14.0, 14.0)
        } else {
            0.0
        };
        thrown
    }

    /// Lets it fall: what it stood on is gone.
    pub fn fall(&mut self) {
        if self.weight && self.state == State::Standing {
            self.state = State::Flying;
            (self.vx, self.vy, self.spin) = (0.0, 0.0, 0.0);
        }
    }

    /// One moment, `dt` seconds long.
    pub fn step(&mut self, dt: f32, room: &Room) -> Option<Event> {
        let dt = dt.clamp(0.0, 0.05);
        self.clock += dt;
        match self.state {
            State::Standing => {
                // Whatever lean is left goes.
                let upright = nearest_upright(self.turn);
                self.turn = upright * (-14.0 * dt).exp();
                None
            }
            State::Held => {
                // It hangs from the hand and swings behind it.
                let (vx, _) = self.speed();
                let lean = (-vx / self.scale * 0.00075).clamp(-1.1, 1.1);
                self.spin += ((lean - self.turn) * 130.0 - self.spin * 9.0) * dt;
                self.turn = (self.turn + self.spin * dt).clamp(-1.4, 1.4);
                None
            }
            State::Flying => self.fly(dt, room),
        }
    }

    fn fly(&mut self, dt: f32, room: &Room) -> Option<Event> {
        let half = HALF_BODY * self.scale;
        if self.weight {
            self.vy += GRAVITY * self.scale * dt;
        } else {
            let slow = (-2.4 * dt).exp();
            (self.vx, self.vy) = (self.vx * slow, self.vy * slow);
        }
        self.vx *= (-0.35 * dt).exp();
        self.turn += self.spin * dt;
        let before = self.y;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        let mut event = None;
        let (left, right) = (room.left + half, (room.right - half).max(room.left + half));
        if self.x < left || self.x > right {
            event = Some(Event::Bounced(self.vx.abs()));
            self.x = self.x.clamp(left, right);
            self.vx *= -0.58;
            self.spin *= -0.7;
        }
        let top = room.top + half * 1.6;
        if self.y < top {
            if self.vy < 0.0 {
                event = Some(Event::Bounced(self.vy.abs()));
                self.vy *= -0.5;
            }
            self.y = top;
        }
        if !self.weight {
            self.y = self.y.min(room.floor);
            if self.vx.hypot(self.vy) < 40.0 * self.scale {
                return Some(self.land(self.y, 0.0));
            }
            return event;
        }
        // The highest ledge it came down through, or the floor.
        let ground = room
            .ledges
            .iter()
            .filter(|&&(from, to, _)| self.x >= from && self.x <= to)
            .map(|&(.., y)| y)
            .chain([room.floor])
            .filter(|&y| (self.vy >= 0.0 && before <= y + 1.0 && self.y >= y) || y == room.floor)
            .fold(f32::MAX, f32::min);
        if self.y >= ground {
            let speed = self.vy;
            if speed > 900.0 * self.scale {
                self.y = ground;
                self.vy = -speed * 0.36;
                self.vx *= 0.7;
                self.spin *= 0.6;
                return Some(Event::Bounced(speed));
            }
            return Some(self.land(ground, speed));
        }
        event
    }

    fn land(&mut self, y: f32, speed: f32) -> Event {
        self.y = y;
        self.state = State::Standing;
        (self.vx, self.vy, self.spin) = (0.0, 0.0, 0.0);
        self.turn = nearest_upright(self.turn);
        Event::Landed(speed)
    }
}

/// The same turn within half a circle of standing upright.
fn nearest_upright(turn: f32) -> f32 {
    let round = 2.0 * PI;
    let turn = turn.rem_euclid(round);
    if turn > PI { turn - round } else { turn }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room() -> Room {
        Room {
            left: 0.0,
            right: 1920.0,
            top: 0.0,
            floor: 1000.0,
            ledges: vec![(300.0, 900.0, 600.0)],
        }
    }

    fn settle(physics: &mut Physics) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..60 * 20 {
            events.extend(physics.step(1.0 / 60.0, &room()));
            if physics.state == State::Standing {
                return events;
            }
        }
        panic!("still in the air: {physics:?}");
    }

    fn thrown(from: (f32, f32), by: (f32, f32)) -> Physics {
        let mut physics = Physics::new(from.0, from.1, 1.0);
        physics.grab(from.0, from.1 - 20.0);
        for n in 1..=6u8 {
            physics.step(1.0 / 60.0, &room());
            let n = f32::from(n);
            physics.drag(from.0 + by.0 * n, from.1 - 20.0 + by.1 * n);
        }
        assert!(physics.release());
        physics
    }

    #[test]
    fn a_throw_flies_bounces_off_the_wall_and_comes_to_rest_on_the_floor() {
        let mut physics = thrown((1500.0, 900.0), (55.0, -20.0));
        assert!(physics.vx > 1000.0 && physics.vy < -500.0);
        let events = settle(&mut physics);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Bounced(_)))
        );
        assert!(matches!(events.last(), Some(Event::Landed(_))));
        // On the floor, or on the window it bounced back over.
        assert!(physics.y == 1000.0 || physics.y == 600.0);
        assert!((30.0..=1890.0).contains(&physics.x));
    }

    #[test]
    fn put_down_over_a_window_it_lands_on_the_window() {
        let mut physics = Physics::new(500.0, 400.0, 1.0);
        physics.grab(500.0, 380.0);
        for _ in 0..30 {
            physics.step(1.0 / 60.0, &room());
        }
        assert!(!physics.release());
        settle(&mut physics);
        assert_eq!((physics.x, physics.y), (500.0, 600.0));
        // The window closes under it.
        physics.fall();
        let bare = Room {
            ledges: Vec::new(),
            ..room()
        };
        for _ in 0..600 {
            physics.step(1.0 / 60.0, &bare);
        }
        assert_eq!(physics.y, 1000.0);
    }

    #[test]
    fn without_weight_it_stays_where_it_is_put() {
        let mut physics = Physics::new(500.0, 400.0, 1.0);
        physics.weight = false;
        physics.grab(500.0, 380.0);
        for _ in 0..30 {
            physics.step(1.0 / 60.0, &room());
        }
        physics.drag(700.0, 300.0);
        for _ in 0..30 {
            physics.step(1.0 / 60.0, &room());
        }
        physics.release();
        for _ in 0..240 {
            physics.step(1.0 / 60.0, &room());
        }
        assert_eq!(physics.state, State::Standing);
        assert!((physics.y - 320.0).abs() < 1.0, "{physics:?}");
    }

    #[test]
    fn the_wildest_throw_never_leaves_the_room() {
        for (x, y) in [
            (400.0, -400.0),
            (-400.0, 300.0),
            (0.0, -900.0),
            (900.0, 0.0),
        ] {
            let mut physics = thrown((960.0, 700.0), (x, y));
            for _ in 0..60 * 12 {
                physics.step(1.0 / 60.0, &room());
                assert!((0.0..=1920.0).contains(&physics.x) && (0.0..=1000.5).contains(&physics.y));
            }
            assert_eq!(physics.state, State::Standing);
        }
    }

    #[test]
    fn it_lands_upright_whatever_the_spin() {
        let mut physics = thrown((400.0, 900.0), (50.0, -40.0));
        settle(&mut physics);
        for _ in 0..90 {
            physics.step(1.0 / 60.0, &room());
        }
        assert!(physics.turn.abs() < 0.01, "{}", physics.turn);
    }
}
