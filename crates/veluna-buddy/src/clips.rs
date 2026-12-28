//! The buddy's animations. A clip is a movement written once (`Motion`) with
//! what it wears, holds and feels while it does it; each is a pure function
//! of time that begins and ends at rest, so any can follow any other.
//!
//! `library` lists them all: moods over every movement, meals, things to
//! show, hats, the trades it takes up while an AI works, and its answers to
//! what happens (asking, done, picked up, thrown, asleep).

use std::{f32::consts::PI, sync::OnceLock};

use crate::{
    art::{FOODS, Face, HATS, THINGS},
    pose::{Loose, Pose},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motion {
    LookAround,
    Wave,
    WaveBoth,
    Jump,
    DoubleJump,
    Spin,
    Backflip,
    Frontflip,
    Cartwheel,
    Headstand,
    Bow,
    Shrug,
    Clap,
    Floss,
    Disco,
    Robot,
    Twist,
    Moonwalk,
    Headbang,
    Stretch,
    Yawn,
    Sneeze,
    Shiver,
    Tiptoe,
    Stomp,
    PushUps,
    Squats,
    JumpingJacks,
    Flap,
    Dab,
    Flex,
    Salute,
    Facepalm,
    Point,
    Peekaboo,
    HeartHands,
    Roll,
    Wobble,
    Nod,
    ShakeHead,
    Swim,
    Karate,
    AirGuitar,
    Conduct,
    Think,
    Melt,
    Levitate,
    KickLegs,
    Sway,
    Worm,
    Hula,
    Sprint,
    // With something in its hand.
    Munch,
    TossCatch,
    ShowOff,
    Swing,
    Balance,
    HideBehind,
    // Under a hat.
    Strut,
    Bob,
    Tip,
    Twirl,
    // At work.
    Typing,
    Reading,
    Hammering,
    Searching,
    Browsing,
    Writing,
    Painting,
    Calling,
    Gazing,
    Mixing,
    Sweeping,
    Carrying,
    Sipping,
    Juggle(u8),
    // Answers.
    Breathe,
    Dangle,
    DangleScared,
    DangleHappy,
    Tumble,
    Land,
    LandHard,
    Sleep,
    Wake,
    AskSign,
    AskHop,
    AskKnock,
    Cheer(u8),
    Sorry,
    Alarm,
    Purr,
    Gulp,
    Walk,
    Listen,
    PopIn,
    PopOut,
}

/// What flies around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Air {
    Hearts,
    Sparks,
    Notes,
    Zeds,
    Sweat,
    Confetti,
    Puffs,
    Bubbles,
    Anger,
    Stars,
    Asking,
    Bang,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Shown on its own when nothing happens.
    Mood,
    Meal,
    Thing,
    Hat,
    Work,
    /// Only for the moment it belongs to.
    Answer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub group: Group,
    pub motion: Motion,
    pub seconds: f32,
    pub face: Face,
    pub air: Option<Air>,
    pub item: Option<&'static str>,
    pub hat: Option<&'static str>,
    /// Goes round until something else is due.
    pub looped: bool,
}

const MOVES: [(Motion, f32); 52] = [
    (Motion::LookAround, 3.2),
    (Motion::Wave, 2.4),
    (Motion::WaveBoth, 2.4),
    (Motion::Jump, 1.4),
    (Motion::DoubleJump, 2.0),
    (Motion::Spin, 1.8),
    (Motion::Backflip, 1.6),
    (Motion::Frontflip, 1.6),
    (Motion::Cartwheel, 2.6),
    (Motion::Headstand, 3.4),
    (Motion::Bow, 2.4),
    (Motion::Shrug, 2.0),
    (Motion::Clap, 2.4),
    (Motion::Floss, 3.6),
    (Motion::Disco, 3.6),
    (Motion::Robot, 4.0),
    (Motion::Twist, 3.2),
    (Motion::Moonwalk, 4.0),
    (Motion::Headbang, 2.8),
    (Motion::Stretch, 3.0),
    (Motion::Yawn, 3.0),
    (Motion::Sneeze, 2.4),
    (Motion::Shiver, 2.2),
    (Motion::Tiptoe, 3.6),
    (Motion::Stomp, 2.4),
    (Motion::PushUps, 4.0),
    (Motion::Squats, 3.6),
    (Motion::JumpingJacks, 3.2),
    (Motion::Flap, 2.8),
    (Motion::Dab, 2.0),
    (Motion::Flex, 2.8),
    (Motion::Salute, 2.0),
    (Motion::Facepalm, 2.4),
    (Motion::Point, 2.2),
    (Motion::Peekaboo, 3.0),
    (Motion::HeartHands, 2.6),
    (Motion::Roll, 2.8),
    (Motion::Wobble, 2.4),
    (Motion::Nod, 1.8),
    (Motion::ShakeHead, 1.8),
    (Motion::Swim, 3.6),
    (Motion::Karate, 2.8),
    (Motion::AirGuitar, 3.4),
    (Motion::Conduct, 3.4),
    (Motion::Think, 3.4),
    (Motion::Melt, 3.2),
    (Motion::Levitate, 4.0),
    (Motion::KickLegs, 3.0),
    (Motion::Sway, 3.2),
    (Motion::Worm, 3.4),
    (Motion::Hula, 3.2),
    (Motion::Sprint, 2.8),
];

const MOODS: [(&str, Face, Option<Air>); 4] = [
    ("happy", Face::Happy, None),
    ("starry", Face::Star, Some(Air::Sparks)),
    ("cool", Face::Cool, Some(Air::Notes)),
    ("loving", Face::Love, Some(Air::Hearts)),
];

fn build() -> Vec<Clip> {
    let mut clips = Vec::new();
    let mut add = |name: String, group, motion, seconds, face, air, item, hat, looped| {
        clips.push(Clip {
            name,
            group,
            motion,
            seconds,
            face,
            air,
            item,
            hat,
            looped,
        });
    };
    for (motion, seconds) in MOVES {
        for (mood, face, air) in MOODS {
            let name = format!("{motion:?}-{mood}").to_lowercase();
            add(
                name,
                Group::Mood,
                motion,
                seconds,
                face,
                air,
                None,
                None,
                false,
            );
        }
    }
    for food in FOODS {
        for (how, motion, seconds) in [
            ("eat", Motion::Munch, 4.0),
            ("toss", Motion::TossCatch, 3.2),
        ] {
            let name = format!("{how}-{food}");
            let (face, item) = (Face::Happy, Some(food));
            add(
                name,
                Group::Meal,
                motion,
                seconds,
                face,
                None,
                item,
                None,
                false,
            );
        }
    }
    for thing in THINGS {
        for (how, motion, seconds, face, air) in [
            ("show", Motion::ShowOff, 3.0, Face::Star, Some(Air::Sparks)),
            ("swing", Motion::Swing, 2.8, Face::Happy, None),
            (
                "balance",
                Motion::Balance,
                3.6,
                Face::Focus,
                Some(Air::Sweat),
            ),
            ("hide", Motion::HideBehind, 3.4, Face::Wink, None),
        ] {
            let name = format!("{how}-{thing}");
            add(
                name,
                Group::Thing,
                motion,
                seconds,
                face,
                air,
                Some(thing),
                None,
                false,
            );
        }
    }
    for hat in HATS {
        for (how, motion, seconds, face, air) in [
            ("strut", Motion::Strut, 3.6, Face::Cool, None),
            ("bob", Motion::Bob, 3.2, Face::Happy, Some(Air::Notes)),
            ("tip", Motion::Tip, 2.6, Face::Wink, None),
            ("twirl", Motion::Twirl, 2.4, Face::Star, Some(Air::Sparks)),
        ] {
            let name = format!("{how}-{hat}");
            add(
                name,
                Group::Hat,
                motion,
                seconds,
                face,
                air,
                None,
                Some(hat),
                false,
            );
        }
    }
    for (name, motion, item) in [
        ("type", Motion::Typing, Some("laptop")),
        ("read", Motion::Reading, Some("book")),
        ("hammer", Motion::Hammering, Some("hammer")),
        ("fix", Motion::Hammering, Some("wrench")),
        ("search", Motion::Searching, Some("magnifier")),
        ("browse", Motion::Browsing, Some("globe")),
        ("write", Motion::Writing, Some("pencil")),
        ("paint", Motion::Painting, Some("brush")),
        ("call", Motion::Calling, Some("phone")),
        ("gaze", Motion::Gazing, Some("telescope")),
        ("mix", Motion::Mixing, Some("flask")),
        ("sweep", Motion::Sweeping, Some("broom")),
        ("carry", Motion::Carrying, Some("box")),
        ("sip", Motion::Sipping, Some("coffee")),
        ("juggle2", Motion::Juggle(2), None),
        ("juggle3", Motion::Juggle(3), None),
        ("juggle4", Motion::Juggle(4), None),
        ("juggle5", Motion::Juggle(5), None),
    ] {
        for (mood, face, air, hat) in [
            ("focused", Face::Focus, None, None),
            (
                "cheerful",
                Face::Happy,
                Some(Air::Notes),
                Some("headphones"),
            ),
            ("sweating", Face::Calm, Some(Air::Sweat), Some("helmet")),
        ] {
            let name = format!("{name}-{mood}");
            add(name, Group::Work, motion, 4.0, face, air, item, hat, true);
        }
    }
    for (name, motion, seconds, face, air, item, looped) in [
        (
            "breathe",
            Motion::Breathe,
            4.0,
            Face::Calm,
            None,
            None,
            true,
        ),
        ("held", Motion::Dangle, 2.0, Face::Wide, None, None, true),
        (
            "held-scared",
            Motion::DangleScared,
            1.2,
            Face::Wide,
            Some(Air::Sweat),
            None,
            true,
        ),
        (
            "held-happy",
            Motion::DangleHappy,
            1.6,
            Face::Happy,
            Some(Air::Hearts),
            None,
            true,
        ),
        ("fly", Motion::Tumble, 1.0, Face::Open, None, None, true),
        (
            "land",
            Motion::Land,
            0.6,
            Face::Happy,
            Some(Air::Puffs),
            None,
            false,
        ),
        (
            "land-hard",
            Motion::LandHard,
            2.2,
            Face::Dizzy,
            Some(Air::Stars),
            None,
            false,
        ),
        (
            "sleep",
            Motion::Sleep,
            5.0,
            Face::Sleep,
            Some(Air::Zeds),
            None,
            true,
        ),
        (
            "wake",
            Motion::Wake,
            1.6,
            Face::Wide,
            Some(Air::Bang),
            None,
            false,
        ),
        (
            "ask-sign",
            Motion::AskSign,
            3.0,
            Face::Wide,
            None,
            Some("question"),
            true,
        ),
        (
            "ask-hop",
            Motion::AskHop,
            1.8,
            Face::Open,
            Some(Air::Asking),
            Some("question"),
            true,
        ),
        (
            "ask-knock",
            Motion::AskKnock,
            2.4,
            Face::Angry,
            Some(Air::Bang),
            None,
            true,
        ),
        (
            "cheer-jump",
            Motion::Cheer(0),
            3.6,
            Face::Open,
            Some(Air::Confetti),
            None,
            false,
        ),
        (
            "cheer-flip",
            Motion::Cheer(1),
            3.6,
            Face::Star,
            Some(Air::Confetti),
            None,
            false,
        ),
        (
            "cheer-trophy",
            Motion::Cheer(2),
            3.6,
            Face::Happy,
            Some(Air::Confetti),
            Some("trophy"),
            false,
        ),
        (
            "cheer-dance",
            Motion::Cheer(3),
            4.0,
            Face::Cool,
            Some(Air::Confetti),
            None,
            false,
        ),
        (
            "cheer-flag",
            Motion::Cheer(4),
            3.6,
            Face::Open,
            Some(Air::Confetti),
            Some("flag"),
            false,
        ),
        (
            "cheer-rocket",
            Motion::Cheer(5),
            3.8,
            Face::Star,
            Some(Air::Confetti),
            None,
            false,
        ),
        (
            "sorry",
            Motion::Sorry,
            3.2,
            Face::Sad,
            Some(Air::Sweat),
            None,
            false,
        ),
        (
            "alarm",
            Motion::Alarm,
            2.4,
            Face::Open,
            Some(Air::Bang),
            Some("bell"),
            false,
        ),
        (
            "purr",
            Motion::Purr,
            2.0,
            Face::Love,
            Some(Air::Hearts),
            None,
            false,
        ),
        (
            "gulp",
            Motion::Gulp,
            2.6,
            Face::Chew,
            Some(Air::Hearts),
            Some("paper"),
            false,
        ),
        ("walk", Motion::Walk, 1.0, Face::Calm, None, None, true),
        ("listen", Motion::Listen, 2.4, Face::Focus, None, None, true),
        (
            "pop-in",
            Motion::PopIn,
            0.7,
            Face::Happy,
            Some(Air::Puffs),
            None,
            false,
        ),
        (
            "pop-out",
            Motion::PopOut,
            0.6,
            Face::Wink,
            Some(Air::Puffs),
            None,
            false,
        ),
    ] {
        let group = Group::Answer;
        add(
            name.to_owned(),
            group,
            motion,
            seconds,
            face,
            air,
            item,
            None,
            looped,
        );
    }
    clips
}

/// Every animation.
#[must_use]
pub fn library() -> &'static [Clip] {
    static LIBRARY: OnceLock<Vec<Clip>> = OnceLock::new();
    LIBRARY.get_or_init(build)
}

/// Its place in the library.
#[must_use]
pub fn find(name: &str) -> Option<usize> {
    library().iter().position(|clip| clip.name == name)
}

fn wave(t: f32, hertz: f32) -> f32 {
    (t * hertz * 2.0 * PI).sin()
}

/// 0 at 0 and 1 at 1, slow at both ends.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// From 0 to 1 between `from` and `to`.
fn ramp(t: f32, from: f32, to: f32) -> f32 {
    smooth((t - from) / (to - from).max(1e-3))
}

/// A hop's height at `t` of 1.
fn arc(t: f32) -> f32 {
    if (0.0..=1.0).contains(&t) {
        4.0 * t * (1.0 - t)
    } else {
        0.0
    }
}

impl Clip {
    /// The buddy `t` seconds into it. `reach` is its arm's length at rest.
    #[must_use]
    pub fn pose(&self, t: f32, reach: f32) -> Pose {
        let d = self.seconds;
        let t = if self.looped {
            t.rem_euclid(d)
        } else {
            t.clamp(0.0, d)
        };
        let mut p = Pose::rest(reach);
        p.hat = self.hat;
        // How far into it: in and out within a quarter of a second.
        let k = if self.looped {
            1.0
        } else {
            smooth(t / 0.25).min(smooth((d - t) / 0.25))
        };
        if k > 0.35 {
            p.face = self.face;
        }
        self.act(t, k, reach, &mut p);
        if let Some(air) = self.air {
            fly(air, t, d, self.looped, &mut p);
        }
        p
    }

    #[allow(clippy::too_many_lines)]
    fn act(&self, t: f32, k: f32, reach: f32, p: &mut Pose) {
        let d = self.seconds;
        let u = t / d;
        let long = |more: f32| reach + (more - reach) * k;
        let step = |p: &mut Pose, hertz: f32, height: f32| {
            for (index, leg) in p.legs.iter_mut().enumerate() {
                let phase = if index % 2 == 0 { 0.0 } else { 0.5 };
                *leg = (wave(t + phase / hertz, hertz) * height * k).max(0.0);
            }
        };
        // Lands and takes off soft: squashed on the floor, long in the air.
        let hop = |p: &mut Pose, at: f32, height: f32| {
            p.y -= arc(at) * height;
            if (0.0..=1.0).contains(&at) {
                let edge = (1.0 - (at * 2.0 - 1.0).abs() * 1.0).min(0.3) / 0.3;
                p.height *= 0.86 + 0.2 * edge;
                p.width *= 1.1 - 0.13 * edge;
            }
        };
        match self.motion {
            Motion::LookAround => {
                p.gaze.0 = 2.0 * wave(u, 1.0) * k;
                p.gaze.1 = -0.8 * wave(u, 2.0).abs() * k;
                p.turn = 0.05 * wave(u, 1.0) * k;
            }
            Motion::Wave => {
                p.right.reach = long(8.0);
                p.right.angle = (1.05 + 0.4 * wave(t, 2.6)) * k;
                p.turn = -0.05 * k;
            }
            Motion::WaveBoth => {
                p.arms((1.1 + 0.35 * wave(t, 2.6)) * k, long(8.0));
                p.y = -wave(t, 2.6).abs() * 1.2 * k;
            }
            Motion::Jump => {
                hop(p, ramp(u, 0.15, 0.85), 11.0);
                p.arms(1.0 * arc(u), long(7.0));
            }
            Motion::DoubleJump => {
                hop(p, u * 2.4 - 0.1, 7.0);
                hop(p, u * 2.4 - 1.2, 13.0);
                p.arms(1.2 * arc(u), long(7.0));
            }
            Motion::Spin => {
                let turn = (smooth(u) * 4.0 * PI).cos();
                p.width = if turn.abs() < 0.12 { 0.12 } else { turn };
                p.arms(0.35 * k, long(7.0));
                p.y = -2.0 * arc(u);
            }
            Motion::Backflip | Motion::Frontflip => {
                let air = ramp(u, 0.18, 0.82);
                let way = if self.motion == Motion::Backflip {
                    -1.0
                } else {
                    1.0
                };
                hop(p, (u - 0.18) / 0.64, 15.0);
                p.turn = way * air * 2.0 * PI;
                p.arms(0.8 * arc(u), long(6.0));
            }
            Motion::Cartwheel => {
                let there = smooth(u * 2.0) - smooth(u * 2.0 - 1.0);
                p.x = there * 12.0;
                p.turn = there * 2.0 * PI;
                p.y = -(p.turn).sin().abs() * 3.0;
                p.arms(0.7 * k, long(8.0));
            }
            Motion::Headstand => {
                let over = ramp(u, 0.05, 0.3) - ramp(u, 0.7, 0.95);
                p.turn = over * PI + 0.08 * wave(t, 1.5) * over;
                p.y = -3.0 * arc(over);
                step(p, 1.6, 2.4);
                p.arms(0.9 * over, long(7.0));
            }
            Motion::Bow => {
                let down = ramp(u, 0.1, 0.4) - ramp(u, 0.6, 0.9);
                p.turn = 0.45 * down;
                p.height = 1.0 - 0.1 * down;
                p.right.angle = -0.8 * down;
                p.left.angle = 0.5 * down;
                p.arms_reach(long(7.0));
            }
            Motion::Shrug => {
                let up = ramp(u, 0.1, 0.35) - ramp(u, 0.65, 0.9);
                p.arms(0.55 * up, long(7.0));
                p.y = -up;
                p.turn = 0.1 * up;
                p.gaze.1 = -0.8 * up;
            }
            Motion::Clap => {
                let close = wave(t, 3.2).abs();
                p.arms(-(1.8 + 0.75 * close) * k, long(8.0));
                p.y = -close * k;
            }
            Motion::Floss => {
                let beat = wave(t, 1.4);
                p.x = beat * 1.8 * k;
                p.turn = -beat * 0.12 * k;
                p.left.angle = -0.7 * beat * k;
                p.right.angle = 0.7 * beat * k;
                p.arms_reach(long(8.0));
                step(p, 1.4, 1.0);
            }
            Motion::Disco => {
                let up = wave(t, 1.1);
                p.right.angle = (0.3 + 0.9 * up) * k;
                p.left.angle = (-0.3 - 0.4 * up) * k;
                p.arms_reach(long(8.0));
                p.x = wave(t, 0.55) * 2.5 * k;
                p.height = 1.0 + 0.05 * wave(t, 2.2) * k;
            }
            Motion::Robot => {
                // Moves by steps, as machines do.
                let beat = (t * 2.0).floor();
                let pick = |n: f32| ((beat * 1.7 + n).sin() * 1.4).clamp(-1.0, 1.0);
                p.left.angle = (pick(0.0) * 1.2 * k * 4.0).round() / 4.0;
                p.right.angle = (pick(2.0) * 1.2 * k * 4.0).round() / 4.0;
                p.arms_reach(long(8.0));
                p.turn = (pick(4.0) * 2.0).round() * 0.06 * k;
                p.gaze.0 = (pick(5.0) * 2.0).round() * k;
            }
            Motion::Twist => {
                p.width = 1.0 - 0.28 * wave(t, 1.8).abs() * k;
                p.x = wave(t, 0.9) * 2.0 * k;
                p.height = 1.0 - 0.1 * wave(u, 1.0).abs() * k;
                p.arms(0.3 * wave(t, 1.8) * k, long(6.0));
            }
            Motion::Moonwalk => {
                p.x = -9.0 * wave(u, 1.0) * k;
                p.turn = -0.06 * k;
                step(p, 2.2, 1.0);
                p.right.angle = -0.5 * k;
                p.left.angle = 0.9 * k;
                p.arms_reach(long(6.0));
            }
            Motion::Headbang => {
                let down = wave(t, 2.4).abs();
                p.turn = (0.28 * down - 0.05) * k;
                p.height = 1.0 - 0.1 * down * k;
                p.arms(1.1 * k, long(7.0));
            }
            Motion::Stretch => {
                let up = ramp(u, 0.05, 0.4) - ramp(u, 0.65, 0.95);
                p.height = 1.0 + 0.24 * up;
                p.width = 1.0 - 0.1 * up;
                p.arms(1.4 * up, long(9.0));
                p.turn = 0.12 * wave(u, 1.0) * up;
            }
            Motion::Yawn => {
                let wide = ramp(u, 0.1, 0.4) - ramp(u, 0.6, 0.85);
                p.height = 1.0 + 0.1 * wide;
                p.right.angle = -2.6 * wide;
                p.right.reach = long(8.0);
                if wide > 0.3 {
                    p.face = Face::Open;
                } else if u > 0.5 {
                    p.face = Face::Sleep;
                }
            }
            Motion::Sneeze => {
                let back = ramp(u, 0.05, 0.5) * (1.0 - ramp(u, 0.5, 0.56));
                let out = ramp(u, 0.5, 0.56) * (1.0 - ramp(u, 0.6, 0.9));
                p.turn = -0.22 * back + 0.35 * out;
                p.x = 2.5 * out;
                p.face = if back > 0.1 {
                    Face::Focus
                } else if out > 0.1 {
                    Face::Open
                } else {
                    p.face
                };
                if out > 0.05 {
                    for n in 0..4u8 {
                        let n = f32::from(n);
                        let mut puff =
                            Loose::new("puff", 11.0 + (1.0 - out) * 8.0 + n * 2.0, -9.0 + n * 1.6);
                        puff.alpha = out;
                        p.loose.push(puff);
                    }
                }
            }
            Motion::Shiver => {
                p.x = wave(t, 11.0) * 0.5 * k;
                p.height = 1.0 - 0.07 * k;
                p.arms(-0.5 * k, long(5.0));
            }
            Motion::Tiptoe => {
                p.x = 8.0 * wave(u, 1.0) * k;
                step(p, 1.8, 2.4);
                p.y = -wave(t, 1.8).abs() * 0.8 * k;
                p.arms(0.8 * k, long(5.5));
                p.gaze.0 = 1.6 * wave(u, 2.0) * k;
            }
            Motion::Stomp => {
                step(p, 2.4, 3.0);
                p.y = -wave(t, 2.4).max(0.0) * k;
                p.arms(-0.6 * k, long(6.0));
                p.turn = 0.07 * wave(t, 1.2) * k;
            }
            Motion::PushUps => {
                let down = ramp(u, 0.0, 0.12) - ramp(u, 0.88, 1.0);
                let low = 0.5 - 0.5 * wave(t, 1.0);
                p.turn = 1.25 * down;
                p.y = (2.6 - 2.6 * low) * down;
                p.right.angle = -1.2 * down;
                p.right.reach = long(5.0 + 3.0 * low);
                p.left.angle = -1.2 * down;
                p.face = Face::Focus;
            }
            Motion::Squats => {
                let low = (0.5 - 0.5 * (t * 0.85 * 2.0 * PI).cos()) * k;
                p.height = 1.0 - 0.24 * low;
                p.width = 1.0 + 0.1 * low;
                p.arms(0.1 + 0.2 * low, long(8.0));
            }
            Motion::JumpingJacks => {
                let up = wave(t, 1.6).abs() * k;
                p.y = -5.0 * up;
                p.arms(-0.6 * k + 1.9 * up, long(8.0));
                p.legs = [0.0, up, up, 0.0];
            }
            Motion::Flap => {
                p.arms((0.4 + 0.9 * wave(t, 4.0)) * k, long(9.0));
                p.y = -(6.0 * arc(u) + 0.8 * wave(t, 4.0) * k).max(0.0);
                step(p, 3.0, 1.5);
            }
            Motion::Dab => {
                let hit = ramp(u, 0.15, 0.3) - ramp(u, 0.7, 0.9);
                p.turn = 0.28 * hit;
                p.right.angle = 0.75 * hit;
                p.left.angle = 2.4 * hit;
                p.arms_reach(long(9.0));
            }
            Motion::Flex => {
                let hard = ramp(u, 0.1, 0.3) - ramp(u, 0.75, 0.95);
                p.arms(1.25 * hard, long(7.0));
                p.width = 1.0 + 0.12 * hard + 0.03 * wave(t, 6.0) * hard;
                p.height = 1.0 - 0.04 * hard;
            }
            Motion::Salute => {
                let up = ramp(u, 0.1, 0.25) - ramp(u, 0.75, 0.9);
                p.right.angle = 2.15 * up;
                p.right.reach = long(7.0);
                p.height = 1.0 + 0.06 * up;
            }
            Motion::Facepalm => {
                let up = ramp(u, 0.1, 0.3) - ramp(u, 0.75, 0.95);
                p.right.angle = (3.0 + 0.05 * wave(t, 3.0)) * up;
                p.right.reach = long(10.0);
                p.turn = 0.12 * up + 0.05 * wave(t, 1.6) * up;
                if up > 0.4 {
                    p.face = Face::Sleep;
                }
            }
            Motion::Point => {
                let out = ramp(u, 0.1, 0.25) - ramp(u, 0.75, 0.95);
                p.right.angle = 0.35 * out;
                p.right.reach = long(9.0) + 0.8 * wave(t, 3.0) * out;
                p.turn = 0.08 * out;
                p.gaze.0 = 1.6 * out;
            }
            Motion::Peekaboo => {
                let shut = ramp(u, 0.05, 0.2) - ramp(u, 0.45, 0.55) + ramp(u, 0.65, 0.72)
                    - ramp(u, 0.85, 0.95);
                p.arms(3.05 * shut, long(7.5));
                p.height = 1.0 - 0.06 * shut;
                p.y = -2.5 * arc((u - 0.45) / 0.2);
            }
            Motion::HeartHands => {
                let up = ramp(u, 0.1, 0.3) - ramp(u, 0.8, 0.95);
                p.arms(2.15 * up, long(9.0));
                p.turn = 0.07 * wave(t, 1.0) * up;
                let mut heart = Loose::new("heart", 0.0, -24.0 - wave(t, 1.6) * 0.8);
                heart.size = up * (1.15 + 0.15 * wave(t, 2.0));
                heart.alpha = up;
                p.loose.push(heart);
            }
            Motion::Roll => {
                let there = smooth(u * 2.0) - smooth(u * 2.0 - 1.0);
                p.x = there * 14.0;
                p.turn = there * 4.0 * PI;
                p.height = 1.0 - 0.1 * k;
                p.y = -1.5 * (p.turn * 2.0).sin().abs();
            }
            Motion::Wobble => {
                let fade = (1.0 - u) * k;
                p.width = 1.0 + 0.2 * wave(t, 3.0) * fade;
                p.height = 1.0 - 0.18 * wave(t, 3.0) * fade;
                p.arms(0.4 * wave(t, 3.0) * fade, long(5.0));
            }
            Motion::Nod => {
                p.gaze.1 = 1.2 * wave(t, 2.2) * k;
                p.turn = 0.08 * wave(t, 2.2).max(0.0) * k;
            }
            Motion::ShakeHead => {
                p.gaze.0 = 2.0 * wave(t, 2.2) * k;
                p.turn = 0.05 * wave(t, 2.2) * k;
            }
            Motion::Swim => {
                p.turn = (0.5 + 0.08 * wave(t, 1.0)) * k;
                p.y = -(4.0 + 1.2 * wave(t, 1.0)) * k;
                p.x = 5.0 * wave(u, 1.0) * k;
                p.right.angle = t * 5.0 * k;
                p.left.angle = (t * 5.0 + PI) * k;
                p.arms_reach(long(8.0));
                step(p, 3.4, 1.6);
            }
            Motion::Karate => {
                let hit = (wave(t, 1.8) * 1.6).clamp(-1.0, 1.0) * k;
                p.right.reach = long(5.0 + 5.0 * hit.max(0.0));
                p.left.reach = long(5.0 + 5.0 * (-hit).max(0.0));
                p.right.angle = 0.2 * k;
                p.left.angle = 0.2 * k;
                p.x = hit * 1.6;
                p.legs[3] = 2.0 * hit.max(0.0);
                p.face = Face::Angry;
            }
            Motion::AirGuitar => {
                p.left.angle = 0.75 * k;
                p.left.reach = long(9.0);
                p.right.angle = (-2.5 + 0.5 * wave(t, 5.0)) * k;
                p.right.reach = long(8.0);
                p.turn = -0.12 * k + 0.05 * wave(t, 2.5) * k;
                p.height = 1.0 - 0.05 * wave(t, 2.5).abs() * k;
            }
            Motion::Conduct => {
                p.right.angle = (0.7 + 0.6 * wave(t, 1.2)) * k;
                p.left.angle = (0.7 + 0.6 * wave(t + 0.2, 0.8)) * k;
                p.arms_reach(long(8.5));
                p.turn = 0.07 * wave(t, 0.6) * k;
            }
            Motion::Think => {
                p.right.angle = -2.45 * k;
                p.right.reach = long(7.8);
                p.gaze = (1.4 * k, -1.2 * k);
                p.turn = 0.07 * k;
                for n in 0..3u8 {
                    let n = f32::from(n);
                    let mut puff = Loose::new("bubble", 11.0 + n * 2.5, -19.0 - n * 3.5);
                    puff.size = 0.5 + n * 0.3;
                    puff.alpha = ramp(u, 0.15 + n * 0.12, 0.25 + n * 0.12) * k;
                    p.loose.push(puff);
                }
            }
            Motion::Melt => {
                let flat = ramp(u, 0.05, 0.5) - ramp(u, 0.7, 0.85);
                let back = arc((u - 0.8) / 0.2);
                p.height = 1.0 - 0.55 * flat + 0.12 * back;
                p.width = 1.0 + 0.4 * flat - 0.07 * back;
                p.arms(-0.4 * flat, long(5.0));
            }
            Motion::Levitate => {
                let up = ramp(u, 0.05, 0.3) - ramp(u, 0.75, 0.95);
                p.y = -(8.0 + 1.0 * wave(t, 0.6)) * up;
                p.arms(-0.35 * up, long(7.0));
                p.legs = [1.5 * up, 0.0, 0.0, 1.5 * up];
                if up > 0.4 {
                    p.face = Face::Sleep;
                }
            }
            Motion::KickLegs => {
                p.height = 1.0 - 0.06 * k;
                step(p, 1.5, 2.6);
                p.turn = 0.06 * wave(t, 0.75) * k;
                p.arms(-0.3 * k, long(5.0));
            }
            Motion::Sway => {
                p.turn = 0.16 * wave(t, 0.65) * k;
                p.x = 1.8 * wave(t, 0.65) * k;
                p.arms(0.25 * wave(t, 0.65) * k, long(6.0));
            }
            Motion::Worm => {
                let down = ramp(u, 0.0, 0.12) - ramp(u, 0.88, 1.0);
                p.turn = (1.35 + 0.2 * wave(t, 1.8)) * down;
                p.y = -(1.5 + 2.0 * wave(t + 0.15, 1.8)).max(0.0) * down + 1.5 * down;
                p.x = 8.0 * wave(u, 1.0) * down;
                p.arms(0.6 * wave(t, 1.8) * down, long(6.0));
            }
            Motion::Hula => {
                p.x = 2.4 * wave(t, 1.3) * k;
                p.turn = 0.1 * wave(t + 0.2, 1.3) * k;
                p.arms(0.9 * k, long(7.0));
                for n in 0..12u8 {
                    let at = f32::from(n) / 12.0 * 2.0 * PI + t * 9.0;
                    let mut bead = Loose::new(
                        if n % 2 == 0 { "confettiA" } else { "confettiB" },
                        p.x + at.cos() * 12.0,
                        -5.0 + at.sin() * 2.2,
                    );
                    bead.size = 0.8;
                    bead.alpha = k;
                    bead.behind = at.sin() < 0.0;
                    p.loose.push(bead);
                }
            }
            Motion::Sprint => {
                step(p, 5.0, 2.6);
                p.turn = 0.2 * k;
                p.y = -wave(t, 5.0).abs() * 1.4 * k;
                p.right.angle = 0.9 * wave(t, 5.0) * k;
                p.left.angle = -0.9 * wave(t, 5.0) * k;
                p.arms_reach(long(6.0));
            }

            Motion::Munch => {
                let up = ramp(u, 0.02, 0.15) - ramp(u, 0.85, 0.95);
                let bites = ((u - 0.18) / 0.62 * 4.0).clamp(0.0, 4.0);
                let bite = arc(bites.fract());
                // Up beside it, and round to its mouth for each bite.
                p.right.angle = (-0.85 - 1.15 * bite) * up;
                p.right.reach = long(7.5);
                p.right.size = 1.0 - 0.13 * bites.floor();
                p.right.turn = -0.35 * bite;
                p.height = 1.0 - 0.05 * bite;
                p.face = if bite > 0.55 { Face::Open } else { Face::Chew };
                if u > 0.86 {
                    p.face = Face::Love;
                }
                if bites < 3.7 {
                    p.right.item = self.item;
                } else {
                    p.right.angle *= 0.6;
                }
                for n in 0..3u8 {
                    let n = f32::from(n);
                    let mut crumb =
                        Loose::new("confettiB", 2.0 + n * 2.0 - 2.0, -9.0 + bites.fract() * 9.0);
                    crumb.size = 0.5;
                    crumb.alpha = if bites > 0.0 && bites < 4.0 {
                        1.0 - bites.fract()
                    } else {
                        0.0
                    };
                    p.loose.push(crumb);
                }
            }
            Motion::TossCatch => {
                let up = (u - 0.2) / 0.5;
                p.right.angle = if u < 0.2 {
                    0.6 * ramp(u, 0.0, 0.18)
                } else {
                    1.1 * k
                };
                p.right.reach = long(8.0);
                if u < 0.2 {
                    p.right.item = self.item;
                } else if (0.0..1.0).contains(&up) {
                    // Up, over its head and into its mouth.
                    let mut food = Loose::new(
                        self.item.unwrap_or("apple"),
                        14.0 - 14.0 * up,
                        -14.0 - 17.0 * arc(up) + 4.0 * up,
                    );
                    food.turn = up * 6.0;
                    food.size = 1.0 - 0.45 * up * up;
                    p.loose.push(food);
                    p.face = Face::Open;
                    p.gaze = (1.6 * (1.0 - up), -1.0);
                } else {
                    p.face = Face::Chew;
                    p.height = 1.0 - 0.06 * wave(t, 3.4).abs() * k;
                }
            }
            Motion::ShowOff => {
                let up = ramp(u, 0.05, 0.25) - ramp(u, 0.8, 0.95);
                p.right.angle = 1.25 * up;
                p.left.angle = 0.3 * up;
                p.arms_reach(long(8.5));
                p.right.item = (k > 0.2).then_some(self.item).flatten();
                p.right.turn = 0.18 * wave(t, 1.6) * up;
                p.y = -1.6 * wave(t, 1.6).abs() * up;
                p.gaze = (1.4 * up, -up);
            }
            Motion::Swing => {
                let swing = wave(t, 1.25);
                p.right.angle = (0.45 + 0.85 * swing) * k;
                p.right.reach = long(8.5);
                p.right.item = (k > 0.2).then_some(self.item).flatten();
                p.right.turn = -0.7 * swing * k;
                p.turn = -0.09 * swing * k;
                p.left.angle = -0.3 * swing * k;
            }
            Motion::Balance => {
                let lean = wave(t, 0.7) + 0.4 * wave(t, 1.7);
                p.x = 2.0 * lean * k;
                p.turn = 0.06 * lean * k;
                p.arms((0.35 + 0.3 * lean.abs()) * k, long(8.0));
                step(p, 1.4, 0.9);
                let mut thing = Loose::new(
                    self.item.unwrap_or("ball"),
                    p.x * 1.4,
                    -20.0 - 6.0 * (1.0 - k),
                );
                thing.turn = -0.16 * lean * k;
                thing.alpha = k;
                p.loose.push(thing);
            }
            Motion::HideBehind => {
                let up = ramp(u, 0.05, 0.2) - ramp(u, 0.82, 0.95);
                let peek = wave(u, 1.5).max(0.0) * up;
                p.x = 4.0 * wave(u, 1.5) * up;
                p.height = 1.0 - 0.14 * up + 0.1 * peek;
                let mut thing = Loose::new(self.item.unwrap_or("gift"), 0.0, -7.0);
                thing.size = 1.7 * up;
                thing.alpha = up;
                p.loose.push(thing);
                p.face = if peek > 0.4 { Face::Happy } else { self.face };
            }

            Motion::Strut => {
                p.x = 9.0 * wave(u, 1.0) * k;
                step(p, 1.7, 1.8);
                p.turn = 0.08 * wave(t, 1.7) * k;
                p.right.angle = 0.5 * wave(t, 1.7) * k;
                p.left.angle = -0.5 * wave(t, 1.7) * k;
                p.arms_reach(long(6.0));
                p.hat_lift = 14.0 * (1.0 - k);
            }
            Motion::Bob => {
                let beat = wave(t, 1.7).abs();
                p.height = 1.0 - 0.09 * beat * k;
                p.turn = 0.07 * wave(t, 0.85) * k;
                p.arms(0.35 * beat * k, long(6.0));
                p.hat_lift = 14.0 * (1.0 - k) + 0.7 * beat * k;
            }
            Motion::Tip => {
                let tip = ramp(u, 0.2, 0.4) - ramp(u, 0.65, 0.85);
                p.right.angle = 1.95 * tip;
                p.right.reach = long(10.0);
                p.hat_lift = 14.0 * (1.0 - k) + 3.5 * tip;
                p.turn = 0.14 * tip;
            }
            Motion::Twirl => {
                let turn = (smooth(u) * 6.0 * PI).cos();
                p.width = if turn.abs() < 0.12 { 0.12 } else { turn };
                p.y = -5.0 * arc(u);
                p.hat_lift = 14.0 * (1.0 - k) + 3.0 * arc(u);
                p.arms(0.6 * k, long(7.0));
            }

            Motion::Typing => {
                p.arms(-2.0, 7.0);
                p.left.angle += 0.2 * wave(t, 3.5);
                p.right.angle += 0.2 * wave(t, 2.75);
                p.gaze = (0.8 * wave(t, 0.5), 0.8);
                p.height = 1.0 - 0.015 * wave(t, 5.0).abs();
                p.loose.push(Loose::new("lid", 0.0, -3.6));
            }
            Motion::Reading => {
                p.arms(-2.0, 7.0);
                p.gaze = (1.6 * wave(t, 0.5), 0.8);
                let mut book = Loose::new("book", 0.0, -3.8);
                let page = arc((u * 2.0).fract() * 4.0 - 3.0);
                book.size = 0.92 + 0.05 * page;
                p.right.angle += 0.5 * page;
                p.loose.push(book);
            }
            Motion::Hammering => {
                let beat = (t * 1.75).fract();
                let down = if beat < 0.65 {
                    1.0 - ramp(beat, 0.0, 0.6)
                } else {
                    ramp(beat, 0.65, 0.8)
                };
                p.right.angle = 1.25 - 1.5 * down;
                p.right.reach = 9.0;
                p.right.item = self.item;
                p.right.turn = 1.0 * down;
                p.height = 1.0 - 0.05 * down;
                p.turn = 0.08 * down;
                if beat > 0.78 {
                    for n in 0..3u8 {
                        let n = f32::from(n);
                        let mut spark = Loose::new(
                            "confettiB",
                            19.0 + n * 1.6,
                            -3.0 - n * 2.0 - (beat - 0.78) * 14.0,
                        );
                        spark.size = 0.6;
                        p.loose.push(spark);
                    }
                }
            }
            Motion::Searching => {
                let along = wave(t, 0.5);
                p.x = 6.0 * along;
                step(p, 2.0, 1.4);
                p.right.angle = 0.1 + 0.25 * wave(t, 1.0);
                p.right.reach = 8.5;
                p.right.item = self.item;
                p.gaze = (1.8, 0.7);
                p.turn = 0.09;
            }
            Motion::Browsing => {
                p.right.angle = 1.1;
                p.right.reach = 8.0;
                p.left.angle = 0.5 + 0.25 * wave(t, 1.5);
                p.left.reach = 7.0;
                let mut globe = Loose::new("globe", 13.0, -22.0 + 0.8 * wave(t, 1.0));
                let turn = wave(t, 0.75);
                globe.size = 1.25;
                globe.turn = 0.35 * turn;
                p.loose.push(globe);
                p.gaze = (1.6, -1.0);
            }
            Motion::Writing => {
                p.right.angle = -0.35 + 0.12 * wave(t, 4.0);
                p.right.reach = 8.0 + 0.8 * wave(t, 1.0);
                p.right.item = self.item;
                p.right.turn = -0.25 + 0.15 * wave(t, 4.0);
                p.left.angle = -0.4;
                p.gaze = (1.6, 0.8);
                p.loose.push(Loose {
                    behind: true,
                    ..Loose::new("paper", 17.0, -3.0)
                });
            }
            Motion::Painting => {
                p.right.angle = 0.5 + 0.55 * wave(t, 1.0);
                p.right.reach = 9.0;
                p.right.item = self.item;
                p.gaze = (1.6, -0.8 * wave(t, 1.0));
                for n in 0..5u8 {
                    let at = f32::from(n) / 5.0;
                    let mut dab = Loose::new(
                        [
                            "confettiA",
                            "confettiB",
                            "confettiC",
                            "confettiD",
                            "confettiA",
                        ][usize::from(n)],
                        18.0 + 2.0 * wave(at, 2.0),
                        -5.0 - at * 14.0,
                    );
                    dab.alpha = ramp(u, at * 0.8, at * 0.8 + 0.1) * (1.0 - ramp(u, 0.92, 1.0));
                    dab.behind = true;
                    p.loose.push(dab);
                }
            }
            Motion::Calling => {
                p.right.angle = 1.55;
                p.right.reach = 7.0;
                p.right.item = self.item;
                p.left.angle = 0.25 + 0.4 * wave(t, 1.0);
                p.left.reach = 7.0;
                if wave(t, 2.25) > 0.0 {
                    p.face = Face::Open;
                }
                p.turn = 0.05 * wave(t, 0.5);
            }
            Motion::Gazing => {
                // Its eye to the glass that stands on the floor.
                p.x = -4.0;
                p.right.angle = 0.25 + 0.15 * wave(t, 0.5);
                p.right.reach = 6.0;
                p.left.angle = -0.5;
                p.left.reach = 4.0;
                p.turn = 0.08 + 0.04 * wave(t, 0.25);
                let mut glass = Loose::new(self.item.unwrap_or("telescope"), 15.0, -7.4);
                glass.size = 1.1;
                p.loose.push(glass);
                p.gaze = (1.6, -1.2);
            }
            Motion::Mixing => {
                p.right.angle = 0.75 + 0.12 * wave(t, 5.0);
                p.right.reach = 8.0;
                p.right.item = self.item;
                p.right.turn = 0.25 * wave(t, 5.0);
                p.gaze.0 = 1.4;
                for n in 0..3u8 {
                    let phase = (u * 3.0 + f32::from(n) / 3.0).fract();
                    let mut bubble =
                        Loose::new("bubble", 14.0 + 1.5 * wave(phase, 1.0), -24.0 - phase * 9.0);
                    bubble.alpha = 1.0 - phase;
                    bubble.size = 0.5 + 0.5 * phase;
                    p.loose.push(bubble);
                }
            }
            Motion::Sweeping => {
                let side = wave(t, 0.75);
                p.x = 4.0 * wave(t, 0.25);
                p.right.angle = -0.45 + 0.3 * side;
                p.right.reach = 8.0;
                p.right.item = self.item;
                p.right.turn = -0.3 + 0.35 * side;
                p.turn = 0.06 * side;
                step(p, 0.75, 1.0);
                let mut puff = Loose::new("puff", 20.0 + 2.0 * side, -2.0);
                puff.alpha = side.max(0.0) * 0.8;
                p.loose.push(puff);
            }
            Motion::Carrying => {
                p.arms(1.45, 7.5);
                step(p, 2.0, 1.6);
                p.x = 6.0 * wave(t, 0.25);
                p.height = 0.95 + 0.02 * wave(t, 4.0);
                let mut load = Loose::new("box", p.x, -22.5 - 0.6 * wave(t, 4.0).abs());
                load.size = 1.25;
                load.turn = 0.05 * wave(t, 2.0);
                p.loose.push(load);
            }
            Motion::Sipping => {
                let up = ramp(u, 0.2, 0.4) - ramp(u, 0.6, 0.8);
                p.right.angle = -0.6 - 1.25 * up;
                p.right.reach = 7.5;
                p.right.item = self.item;
                p.right.turn = -0.5 * up;
                if up > 0.6 {
                    p.face = Face::Chew;
                }
            }
            Motion::Juggle(balls) => {
                let count = f32::from(balls.max(1));
                for n in 0..balls {
                    let phase = (u * 4.0 + f32::from(n) / count).fract();
                    let mut ball = Loose::new(
                        ["ball", "basketball", "football", "globe", "donut"][usize::from(n) % 5],
                        11.0 - 22.0 * phase,
                        -15.0 - (7.0 + 1.6 * count) * arc(phase),
                    );
                    ball.turn = phase * 5.0;
                    ball.size = 0.75;
                    p.loose.push(ball);
                }
                p.right.angle = 0.75 + 0.3 * wave(u * 4.0 * count, 1.0);
                p.left.angle = 0.75 - 0.3 * wave(u * 4.0 * count, 1.0);
                p.arms_reach(6.5);
                p.gaze = (1.2 * wave(u * 4.0, 1.0), -1.2);
            }

            Motion::Breathe => {
                let breath = 0.5 - 0.5 * (u * 2.0 * PI).cos();
                p.height = 1.0 + 0.025 * breath;
                p.width = 1.0 - 0.012 * breath;
                p.face = if (0.62..0.66).contains(&u) {
                    Face::Sleep
                } else {
                    self.face
                };
            }
            Motion::Dangle => {
                p.arms(-0.9 + 0.12 * wave(t, 1.0), 6.0);
                step(p, 1.0, 1.2);
                p.height = 1.05;
            }
            Motion::DangleScared => {
                p.arms(1.0 + 0.5 * wave(t, 5.0), 8.0);
                step(p, 5.0, 2.4);
                p.height = 1.08;
            }
            Motion::DangleHappy => {
                p.arms(0.6 + 0.35 * wave(t, 2.5), 8.0);
                step(p, 2.5, 2.0);
            }
            Motion::Tumble => {
                p.arms(0.9 + 0.2 * wave(t, 4.0), 8.0);
                step(p, 4.0, 1.6);
            }
            Motion::Land => {
                let spring = (1.0 - u) * (u * 3.0 * PI).cos();
                p.height = 1.0 - 0.3 * spring;
                p.width = 1.0 + 0.24 * spring;
                p.arms(0.5 * spring, long(6.0));
            }
            Motion::LandHard => {
                let flat = 1.0 - ramp(u, 0.45, 0.7);
                p.height = 1.0 - 0.55 * flat + 0.03 * wave(t, 6.0) * flat;
                p.width = 1.0 + 0.4 * flat;
                p.arms(-0.1 * flat, reach + 4.0 * flat);
                p.turn = 0.1 * wave(t, 1.6) * (1.0 - flat) * k;
                p.face = if u < 0.92 { Face::Dizzy } else { Face::Calm };
            }
            Motion::Sleep => {
                let breath = 0.5 - 0.5 * (u * 2.0 * PI).cos();
                p.height = 0.86 + 0.05 * breath;
                p.width = 1.06 - 0.02 * breath;
                p.arms(-0.35, reach);
            }
            Motion::Wake => {
                hop(p, (u - 0.05) / 0.35, 6.0);
                p.arms(1.2 * arc(u), long(7.0));
                if u > 0.5 {
                    p.face = Face::Happy;
                }
            }
            Motion::AskSign => {
                // Held low: over its head is what it asks.
                p.right.angle = -0.35 + 0.1 * wave(u, 3.0);
                p.right.reach = 8.0;
                p.right.item = self.item;
                p.right.size = 0.8;
                p.right.turn = 0.14 * wave(u, 3.0);
                p.left.angle = 0.6 + 0.4 * wave(u, 6.0);
                p.left.reach = 8.0;
            }
            Motion::AskHop => {
                hop(p, (u * 2.0).fract() * 1.5, 6.0);
                p.right.angle = -0.25;
                p.right.reach = 8.0;
                p.right.item = self.item;
                p.right.size = 0.8;
                p.right.turn = 0.2 * wave(u, 4.0);
                p.left.angle = 1.0 + 0.4 * wave(u, 6.0);
                p.left.reach = 8.0;
            }
            Motion::AskKnock => {
                // Leans to the glass and knocks: it has waited for long.
                let hit = (u * 6.0).fract();
                let near = 1.0 + 0.14 * ramp(u, 0.0, 0.15) - 0.14 * ramp(u, 0.88, 1.0);
                p.width = near;
                p.height = near;
                p.right.angle = 2.35 + 0.35 * arc(hit);
                p.right.reach = 9.0;
                p.left.angle = -0.8;
                p.left.reach = 6.0;
            }
            Motion::Cheer(kind) => {
                let beat = (t * 1.9).fract();
                match kind {
                    0 => {
                        hop(p, beat * 1.15, 10.0 * k);
                        p.arms((1.15 + 0.3 * wave(t, 3.8)) * k, long(8.0));
                    }
                    1 => {
                        let flip = ramp(u, 0.1, 0.45);
                        hop(p, (u - 0.1) / 0.35, 17.0);
                        hop(p, (u - 0.5) / 0.2, 8.0);
                        hop(p, (u - 0.72) / 0.2, 8.0);
                        p.turn = flip * 4.0 * PI;
                        p.arms(1.2 * k, long(8.0));
                    }
                    2 | 4 => {
                        hop(p, beat * 1.3, 6.0 * k);
                        p.right.angle = 1.35 * k;
                        p.right.reach = long(9.0);
                        p.right.item = (k > 0.2).then_some(self.item).flatten();
                        p.right.turn = 0.3 * wave(t, 2.4) * k;
                        p.left.angle = (1.1 + 0.3 * wave(t, 3.8)) * k;
                        p.left.reach = long(8.0);
                    }
                    3 => {
                        let beat = wave(t, 1.75);
                        p.x = beat * 2.4 * k;
                        p.turn = -0.12 * beat * k;
                        p.left.angle = (0.5 + 0.8 * beat) * k;
                        p.right.angle = (0.5 - 0.8 * beat) * k;
                        p.arms_reach(long(8.5));
                        p.height = 1.0 - 0.08 * wave(t, 3.5).abs() * k;
                    }
                    _ => {
                        // Off it goes, and comes down again.
                        let up = ramp(u, 0.12, 0.5) - ramp(u, 0.62, 0.92);
                        p.y = -17.0 * up;
                        p.arms(1.4 * k, long(8.0));
                        p.x = 0.5 * wave(t, 9.0) * up;
                        let mut rocket = Loose::new("rocket", 11.0 + p.x, p.y - 8.0);
                        rocket.size = 1.3 * k;
                        p.loose.push(rocket);
                        for n in 0..4u8 {
                            let phase = (t * 3.0 + f32::from(n) / 4.0).fract();
                            let mut smoke = Loose::new(
                                "puff",
                                11.0 + 2.0 * wave(phase + f32::from(n), 1.0),
                                p.y - 2.0 + phase * 9.0,
                            );
                            smoke.alpha = (1.0 - phase) * up.max(0.3) * k;
                            p.loose.push(smoke);
                        }
                    }
                }
            }
            Motion::Sorry => {
                p.height = 1.0 - 0.1 * k;
                p.turn = 0.08 * wave(t, 0.6) * k;
                p.arms(-0.8 * k, long(6.0));
                p.gaze.1 = 0.8 * k;
            }
            Motion::Alarm => {
                p.right.angle = 1.2 * k;
                p.right.reach = long(8.0);
                p.right.item = (k > 0.2).then_some(self.item).flatten();
                p.right.turn = 0.55 * wave(t, 4.0) * k;
                hop(p, (t * 2.5).fract() * 1.2, 4.0 * k);
            }
            Motion::Purr => {
                p.width = 1.0 + 0.05 * wave(t, 3.0) * k;
                p.height = 1.0 - 0.06 * k - 0.03 * wave(t, 3.0) * k;
                p.turn = 0.08 * wave(t, 1.0) * k;
            }
            Motion::Gulp => {
                let fall = ramp(u, 0.0, 0.3);
                if fall < 1.0 {
                    let mut file =
                        Loose::new(self.item.unwrap_or("paper"), 0.0, -26.0 + 16.0 * fall);
                    file.size = 1.2 - 0.8 * fall;
                    file.turn = fall * 1.5;
                    p.loose.push(file);
                    p.face = Face::Open;
                    p.gaze.1 = -1.0;
                } else {
                    let chew = wave(t, 3.0) * k;
                    p.height = 1.0 - 0.09 * chew;
                    p.width = 1.0 + 0.09 * chew;
                }
            }
            Motion::Walk => {
                step(p, 4.0, 1.8);
                p.y = -wave(t, 4.0).abs() * 0.7;
                p.turn = 0.04 * wave(t, 2.0);
                p.gaze.0 = 1.6;
            }
            Motion::Listen => {
                p.right.angle = 2.0;
                p.right.reach = 7.0;
                p.turn = 0.12 + 0.03 * wave(u, 2.0);
                p.gaze = (1.2, -0.6);
            }
            Motion::PopIn => {
                let grow = 1.0 - (1.0 - u).powi(2) * (u * 9.0).cos();
                p.width = grow.clamp(0.02, 1.3);
                p.height = grow.clamp(0.02, 1.3);
                p.arms(1.0 * arc(u), long(7.0));
            }
            Motion::PopOut => {
                let left = 1.0 - ramp(u, 0.25, 0.95);
                p.width = left.max(0.02) * (1.0 + 0.2 * arc(u * 2.0));
                p.height = left.max(0.02);
                p.right.angle = 1.2 * arc(u);
                p.right.reach = long(7.0);
            }
        }
    }
}

impl Pose {
    fn arms_reach(&mut self, reach: f32) {
        self.left.reach = reach;
        self.right.reach = reach;
    }
}

/// A number between 0 and 1 that is always the same for `n`.
fn chance(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0xffff) as f32 / 65535.0
}

/// Lets what `air` is rise, fall or burst around it.
fn fly(air: Air, t: f32, d: f32, looped: bool, p: &mut Pose) {
    // Whole rounds in a loop, so its end meets its beginning.
    let rounds = |every: f32| {
        if looped {
            t / d * (d / every).round().max(1.0)
        } else {
            t / every
        }
    };
    let mut rise = |name: &'static str, count: u32, every: f32, size: f32, high: f32| {
        for n in 0..count {
            let at = rounds(every) + n as f32 / count as f32;
            let phase = at.fract();
            // None before the clip's own beginning, none born at its end.
            if !looped
                && (at < n as f32 / count as f32 + 0.02
                    || t - phase * every < 0.0
                    || t + (1.0 - phase) * every > d + 0.35)
            {
                continue;
            }
            let round = if looped { 0 } else { at as u32 };
            let side = chance(n * 7 + round * 13) * 2.0 - 1.0;
            let mut thing = Loose::new(
                name,
                side * 13.0 + wave(phase + side, 1.0) * 1.4,
                -17.0 - phase * high,
            );
            thing.alpha = (phase * 5.0).min((1.0 - phase) * 2.5).clamp(0.0, 1.0);
            thing.size = size * (0.7 + 0.5 * phase);
            thing.turn = side * 0.3;
            p.loose.push(thing);
        }
    };
    match air {
        Air::Hearts => rise("heart", 3, 1.3, 0.85, 13.0),
        Air::Notes => rise("note", 2, 1.2, 0.85, 13.0),
        Air::Zeds => rise("zed", 3, 2.5, 0.8, 14.0),
        Air::Bubbles => rise("bubble", 3, 1.2, 0.8, 13.0),
        Air::Asking => rise("ask", 1, 1.8, 0.9, 7.0),
        Air::Sweat => {
            for side in [-1.0f32, 1.0] {
                let phase = (rounds(1.0) + if side > 0.0 { 0.5 } else { 0.0 }).fract();
                let mut drop = Loose::new(
                    "drop",
                    side * (9.0 + 4.0 * phase),
                    -16.0 - 3.0 * arc(phase) + 5.0 * phase,
                );
                drop.alpha = (1.0 - phase)
                    * (t * 4.0).min((d - t) * 4.0).clamp(0.0, 1.0).max(if looped {
                        1.0
                    } else {
                        0.0
                    });
                drop.size = 0.7;
                p.loose.push(drop);
            }
        }
        Air::Anger => {
            let mut mark = Loose::new("anger", 9.0, -18.0);
            mark.size = 1.0 + 0.15 * wave(t, 3.0);
            p.loose.push(mark);
        }
        Air::Bang => {
            let shown = if looped {
                1.0
            } else {
                smooth(t / 0.15).min(smooth((d - t) / 0.3))
            };
            let mut mark = Loose::new(
                "bang",
                12.0,
                -20.0 - 0.8 * wave(t / d * (d * 2.0).round(), 1.0).abs(),
            );
            mark.size = shown;
            mark.alpha = shown;
            p.loose.push(mark);
        }
        Air::Sparks => {
            for n in 0..5u32 {
                let phase = (t * 0.9 + n as f32 / 5.0).fract();
                let round = (t * 0.9 + n as f32 / 5.0) as u32;
                let mut spark = Loose::new(
                    "spark",
                    (chance(n * 31 + round * 5) * 2.0 - 1.0) * 17.0,
                    -2.0 - chance(n * 17 + round * 3) * 24.0,
                );
                spark.size = 0.75 * arc(phase);
                spark.alpha = arc(phase) * smooth(t / 0.3).min(smooth((d - t) / 0.3));
                spark.turn = phase;
                p.loose.push(spark);
            }
        }
        Air::Stars => {
            for n in 0..4u8 {
                let at = f32::from(n) / 4.0 * 2.0 * PI + t * 5.0;
                let mut star = Loose::new("star", at.cos() * 11.0, -17.0 + at.sin() * 2.6);
                star.behind = at.sin() < 0.0;
                star.size = 0.65;
                star.alpha = smooth(t / 0.2).min(smooth((d - t) / 0.4));
                p.loose.push(star);
            }
        }
        Air::Puffs => {
            for side in [-1.0f32, 1.0] {
                for n in 0..2u8 {
                    let far = f32::from(n) * 3.0;
                    let phase = (t / d.min(0.6)).min(1.0);
                    let mut puff = Loose::new(
                        "puff",
                        side * (9.0 + far + 7.0 * phase),
                        -1.5 - 3.0 * phase * f32::from(n),
                    );
                    puff.alpha = 1.0 - phase;
                    puff.size = 0.8 + phase * 0.6;
                    p.loose.push(puff);
                }
            }
        }
        Air::Confetti => {
            for n in 0..34u32 {
                let start = chance(n) * 1.1;
                let age = t - start;
                let life = 1.9 + chance(n + 90);
                if age < 0.0 || age > life {
                    continue;
                }
                // Shot up from both sides, then drifting down.
                let side = if n % 2 == 0 { -1.0 } else { 1.0 };
                let speed = 22.0 + 16.0 * chance(n + 40);
                let drift = -side * (3.0 + 13.0 * chance(n + 60));
                let mut bit = Loose::new(
                    ["confettiA", "confettiB", "confettiC", "confettiD"][n as usize % 4],
                    side * 18.0
                        + drift * (1.0 - (-1.6 * age).exp()) * 1.2
                        + wave(age + chance(n), 0.9),
                    (-3.0 - speed * (1.0 - (-2.6 * age).exp()) * 0.85 + 7.5 * age * age).min(-1.0),
                );
                bit.turn = age * (4.0 + 6.0 * chance(n + 20)) * side;
                bit.size = 0.95;
                bit.alpha = ((life - age) * 2.5).clamp(0.0, 1.0);
                bit.behind = n % 3 == 0;
                p.loose.push(bit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        art::Skin,
        pose::{self, canvas_size, draw},
        raster::Canvas,
    };
    use std::{
        collections::{HashMap, HashSet},
        hash::{DefaultHasher, Hash, Hasher},
    };

    #[test]
    fn there_are_more_than_five_hundred_and_each_has_its_own_name() {
        let names: HashSet<&str> = library().iter().map(|clip| clip.name.as_str()).collect();
        assert_eq!(names.len(), library().len());
        assert!(library().len() > 500, "{}", library().len());
    }

    /// Not only its name: what is drawn differs from every other clip.
    #[test]
    fn no_two_animations_look_alike() {
        let skin = Skin::robot();
        let (width, height) = canvas_size(1.0);
        let mut seen: HashMap<u64, &str> = HashMap::new();
        let mut canvas = Canvas::new(width, height);
        for clip in library() {
            let mut hasher = DefaultHasher::new();
            for frame in 1..8u8 {
                canvas.clear();
                let pose = clip.pose(clip.seconds * f32::from(frame) / 8.0, skin.resting_arm);
                draw(
                    &mut canvas,
                    &skin,
                    &pose,
                    1.0,
                    pose::HALF_WIDTH,
                    pose::ABOVE,
                );
                canvas.pixels.hash(&mut hasher);
            }
            if let Some(other) = seen.insert(hasher.finish(), &clip.name) {
                panic!("{} looks like {other}", clip.name);
            }
        }
    }

    #[test]
    fn each_moves_and_none_leaves_its_place_changed() {
        let skin = Skin::robot();
        for clip in library() {
            let frames: Vec<_> = (0..=24u8)
                .map(|n| clip.pose(clip.seconds * f32::from(n) / 24.0, skin.resting_arm))
                .collect();
            assert!(
                frames.windows(2).any(|pair| pair[0] != pair[1]),
                "{} stands still",
                clip.name
            );
            for pose in &frames {
                for value in [pose.x, pose.y, pose.turn, pose.width, pose.height] {
                    assert!(value.is_finite(), "{}", clip.name);
                }
                assert!(pose.x.abs() <= 15.0 && pose.y >= -20.0, "{}", clip.name);
            }
            if clip.looped
                || matches!(
                    clip.motion,
                    Motion::PopIn | Motion::PopOut | Motion::Land | Motion::LandHard
                )
            {
                continue;
            }
            for (when, pose) in [("start", &frames[0]), ("end", &frames[24])] {
                let whole = pose.turn / (2.0 * PI);
                assert!(
                    pose.x.abs() < 0.3
                        && pose.y.abs() < 0.3
                        && (whole - whole.round()).abs() < 0.02
                        && (pose.width.abs() - 1.0).abs() < 0.12
                        && (pose.height - 1.0).abs() < 0.15,
                    "{} at its {when}: {pose:?}",
                    clip.name
                );
            }
        }
    }

    #[test]
    fn a_loop_ends_where_it_begins() {
        let skin = Skin::robot();
        for clip in library().iter().filter(|clip| clip.looped) {
            let first = clip.pose(0.0, skin.resting_arm);
            let last = clip.pose(clip.seconds - 1e-3, skin.resting_arm);
            let near = |a: f32, b: f32, by: f32| (a - b).abs() < by;
            assert!(
                near(first.x, last.x, 0.4)
                    && near(first.y, last.y, 0.6)
                    && near(first.turn, last.turn, 0.05)
                    && near(first.right.angle, last.right.angle, 0.3)
                    && near(first.left.angle, last.left.angle, 0.3),
                "{}: {first:?} {last:?}",
                clip.name
            );
        }
    }
}
