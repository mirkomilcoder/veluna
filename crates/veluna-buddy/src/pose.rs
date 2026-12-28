//! One moment of the buddy: how its body, arms, face and things stand, in
//! cells from the middle of its feet. `draw` turns it into a picture.

use crate::{
    art::{CLAY, Face, Skin, sprite},
    face,
    raster::{Affine, Canvas},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// Radians: 0 straight out, positive up.
    pub angle: f32,
    /// How long it is, in cells.
    pub reach: f32,
    /// What the hand holds, and how it is turned.
    pub item: Option<&'static str>,
    pub turn: f32,
    pub size: f32,
}

/// Something in the air, or in front of or behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    pub name: &'static str,
    /// The middle of it.
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub size: f32,
    pub alpha: f32,
    /// Behind the body.
    pub behind: bool,
}

impl Loose {
    #[must_use]
    pub const fn new(name: &'static str, x: f32, y: f32) -> Self {
        Self {
            name,
            x,
            y,
            turn: 0.0,
            size: 1.0,
            alpha: 1.0,
            behind: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    /// Radians around the middle of the body.
    pub turn: f32,
    /// Stretch from the feet; a negative width faces the other way.
    pub width: f32,
    pub height: f32,
    /// How high each leg is lifted, in cells.
    pub legs: [f32; 4],
    pub left: Arm,
    pub right: Arm,
    pub face: Face,
    pub gaze: (f32, f32),
    pub hat: Option<&'static str>,
    pub hat_lift: f32,
    pub loose: Vec<Loose>,
    /// How wide the sticker's white edge is, in units; 0 for none.
    pub edge: f32,
}

impl Pose {
    #[must_use]
    pub fn rest(skin_reach: f32) -> Self {
        let arm = Arm {
            angle: 0.0,
            reach: skin_reach,
            item: None,
            turn: 0.0,
            size: 1.0,
        };
        Self {
            x: 0.0,
            y: 0.0,
            turn: 0.0,
            width: 1.0,
            height: 1.0,
            legs: [0.0; 4],
            left: arm,
            right: arm,
            face: Face::Calm,
            gaze: (0.0, 0.0),
            hat: None,
            hat_lift: 0.0,
            loose: Vec::new(),
            edge: 0.62,
        }
    }

    /// Both arms alike.
    pub fn arms(&mut self, angle: f32, reach: f32) {
        for arm in [&mut self.left, &mut self.right] {
            arm.angle = angle;
            arm.reach = reach;
        }
    }
}

/// The room around the feet a picture has, in cells: left and right, above
/// and below. Generous, for jumps, throws and what flies around it.
pub const HALF_WIDTH: f32 = 29.0;
pub const ABOVE: f32 = 42.0;
pub const BELOW: f32 = 5.0;

/// The picture's size in pixels with `cell` pixels a cell.
#[must_use]
pub fn canvas_size(cell: f32) -> (usize, usize) {
    (
        (HALF_WIDTH * 2.0 * cell).ceil() as usize,
        ((ABOVE + BELOW) * cell).ceil() as usize,
    )
}

/// How far down over the head a hat goes, in cells.
fn sits(hat: Option<&str>) -> f32 {
    match hat {
        Some("headphones") => 6.0,
        Some("halo") => -1.5,
        _ => 1.0,
    }
}

/// How far up from its lower end a thing is held.
fn grip(item: &str) -> f32 {
    match item {
        "broom" => 9.0,
        "pencil" | "brush" | "guitar" => 5.0,
        "hammer" | "sword" | "wrench" | "wand" | "magnifier" => 2.5,
        _ => 2.0,
    }
}

const BODY: [f32; 4] = [CLAY[0] as f32, CLAY[1] as f32, CLAY[2] as f32, 1.0];
const NOTHING: [f32; 4] = [0.0; 4];

/// Whether a point is in a box whose corners are just off sharp.
fn block(x: f32, y: f32, half: (f32, f32)) -> bool {
    const ROUND: f32 = 0.22;
    let (dx, dy) = (x.abs() - half.0 + ROUND, y.abs() - half.1 + ROUND);
    dx <= ROUND && dy <= ROUND && dx.max(0.0).hypot(dy.max(0.0)) <= ROUND
}

fn paint_block(canvas: &mut Canvas, to: Affine, half: (f32, f32)) {
    canvas.paint(to, (-half.0, -half.1, half.0, half.1), 1.0, |x, y| {
        if block(x, y, half) { BODY } else { NOTHING }
    });
}

/// Draws `pose`, its feet at (`x`, `y`) in the picture's pixels: a sticker of
/// the robot and what it holds, and what flies around it.
pub fn draw(canvas: &mut Canvas, skin: &Skin, pose: &Pose, cell: f32, x: f32, y: f32) {
    let floor = Affine::at(x, y).then(Affine::scale(cell, cell));
    let half = (skin.width / 2.0, skin.height / 2.0);
    let middle = -(skin.lift + half.1);
    let body = floor
        .then(Affine::at(pose.x, pose.y))
        .then(Affine::scale(pose.width, pose.height))
        .then(Affine::at(0.0, middle))
        .then(Affine::turn(pose.turn))
        .then(Affine::at(0.0, -middle));
    let loose = |canvas: &mut Canvas, thing: &Loose| {
        let Some(sprite) = sprite(thing.name) else {
            return;
        };
        // It keeps clear of the head and the sides.
        let up = ((-thing.y - 8.0) / 4.0).clamp(0.0, 1.0) * 3.0;
        let aside = (thing.x / 8.0).clamp(-1.0, 1.0);
        let to = floor
            .then(Affine::at(thing.x + aside, thing.y - up))
            .then(Affine::turn(thing.turn))
            .then(Affine::scale(thing.size, thing.size))
            .then(Affine::at(-sprite.size().0 / 2.0, -sprite.size().1 / 2.0));
        canvas.draw(sprite, to, thing.alpha);
    };

    for (at, lift) in skin.legs.iter().zip(pose.legs) {
        // Half a unit into the body: no gap shows while it bends.
        let long = skin.lift / 2.0;
        let to = body.then(Affine::at(*at, -long - 0.25 - lift));
        paint_block(canvas, to, (1.0, long + 0.25));
    }
    let trunk = body.then(Affine::at(0.0, middle));
    canvas.paint(trunk, (-half.0, -half.1, half.0, half.1), 1.0, |x, y| {
        if !block(x, y, half) {
            return NOTHING;
        }
        face::at(pose.face, pose.gaze, x + half.0, y + half.1)
            .map_or(BODY, |[r, g, b]| [r, g, b, 1.0])
    });
    if let Some(hat) = pose.hat.and_then(sprite) {
        canvas.draw(
            hat,
            body.then(Affine::at(
                -hat.size().0 / 2.0,
                skin.crown - hat.size().1 + sits(pose.hat) - pose.hat_lift,
            )),
            1.0,
        );
    }
    for (arm, side) in [(&pose.left, -1.0f32), (&pose.right, 1.0)] {
        if arm.reach < 0.6 {
            continue;
        }
        let shoulder = body
            .then(Affine::scale(side, 1.0))
            .then(Affine::at(skin.shoulder.0, skin.shoulder.1))
            .then(Affine::turn(-arm.angle));
        draw_arm(canvas, skin, arm, side, shoulder, cell);
    }
    if pose.edge > 0.0 {
        canvas.sticker((pose.edge * cell).max(1.4), (0.75 * cell).max(1.5));
    }
    // Behind the finished sticker, and in front of it.
    if pose.loose.iter().any(|thing| thing.behind) {
        let front = canvas.take();
        for thing in pose.loose.iter().filter(|thing| thing.behind) {
            loose(canvas, thing);
        }
        canvas.over(&front);
    }
    for thing in pose.loose.iter().filter(|thing| !thing.behind) {
        loose(canvas, thing);
    }
}

fn draw_arm(canvas: &mut Canvas, skin: &Skin, arm: &Arm, side: f32, shoulder: Affine, cell: f32) {
    // It begins a little inside the body, so no gap shows as it turns.
    const INSIDE: f32 = 1.2;
    let long = arm.reach + INSIDE;
    // As thick as in the sticker.
    let half = (long / 2.0, 2.0);
    let limb = shoulder.then(Affine::at(half.0 - INSIDE, 0.0));
    // Over the body, only its shadow tells the arm from it.
    if arm.angle.abs() > 0.2 || arm.reach > skin.resting_arm + 0.5 {
        const SOFT: f32 = 1.0;
        let to = Affine::at(0.0, 0.4 * cell).then(limb);
        let area = (-half.0 - SOFT, -half.1 - SOFT, half.0 + SOFT, half.1 + SOFT);
        canvas.paint_on(to, area, |x, y| {
            let (dx, dy) = ((x.abs() - half.0).max(0.0), (y.abs() - half.1).max(0.0));
            let near = (1.0 - dx.hypot(dy) / SOFT).clamp(0.0, 1.0);
            [84.0, 28.0, 14.0, 0.5 * near]
        });
    }
    paint_block(canvas, limb, half);
    if let Some((name, item)) = arm.item.and_then(|name| Some((name, sprite(name)?))) {
        // Held upright by its lower end, whichever way the arm points.
        let (hx, hy) = shoulder.apply(arm.reach - 1.0, 0.0);
        let to = Affine::at(hx, hy)
            .then(Affine::scale(cell, cell))
            .then(Affine::turn(arm.turn * side))
            .then(Affine::scale(arm.size, arm.size))
            .then(Affine::at(
                -item.size().0 / 2.0,
                -item.size().1 + grip(name),
            ));
        canvas.draw(item, to, 1.0);
        // Its thumb closes over it.
        let thumb = shoulder.then(Affine::at(arm.reach - 1.0, 1.2));
        paint_block(canvas, thumb, (1.0, 0.8));
    }
}
