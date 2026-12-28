//! One moment of the buddy: how its body, arms, face and things stand, in
//! cells from the middle of its feet. `draw` turns it into a picture.

use crate::{
    art::{Face, Skin, Sprite, sprite},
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
    pub shadow: bool,
}

impl Pose {
    #[must_use]
    pub fn rest(skin_reach: f32) -> Self {
        let arm = Arm {
            angle: 0.0,
            reach: skin_reach,
            item: None,
            turn: 0.0,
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
            shadow: true,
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
pub const HALF_WIDTH: f32 = 26.0;
pub const ABOVE: f32 = 36.0;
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
        Some("headphones") => 7.0,
        Some("halo") => -1.5,
        _ => 1.0,
    }
}

fn arm_sprite(skin: &Skin, reach: f32) -> (Sprite, Sprite) {
    let [line, fill, light] = skin.arm.map(|[r, g, b]| [r, g, b, 255]);
    let length = (reach.round() as usize).clamp(2, 10);
    let mut cells = vec![fill; length * 4];
    for x in 0..length {
        cells[x] = line;
        cells[3 * length + x] = line;
    }
    let sleeve = Sprite {
        width: length,
        height: 4,
        cells,
    };
    let none = [0; 4];
    let hand = Sprite {
        width: 5,
        height: 5,
        cells: vec![
            none, line, line, line, none, //
            fill, fill, light, fill, line, //
            fill, fill, fill, fill, line, //
            fill, fill, fill, fill, line, //
            none, line, line, line, none,
        ],
    };
    (sleeve, hand)
}

/// Draws `pose`, its feet at (`x`, `y`) in the picture's pixels.
pub fn draw(canvas: &mut Canvas, skin: &Skin, pose: &Pose, cell: f32, x: f32, y: f32) {
    let floor = Affine::at(x, y).then(Affine::scale(cell, cell));
    let half = skin.body.width as f32 / 2.0;
    if pose.shadow {
        // Fainter and smaller the higher it is.
        let far = (1.0 + pose.y.min(0.0) / 22.0).clamp(0.25, 1.0);
        canvas.shadow(
            x + pose.x * cell,
            y,
            half * 1.25 * cell * far,
            1.7 * cell,
            0.32 * far,
        );
    }
    let middle = -(skin.lift + skin.body.height as f32 / 2.0);
    let body = floor
        .then(Affine::at(pose.x, pose.y))
        .then(Affine::scale(pose.width, pose.height))
        .then(Affine::at(0.0, middle))
        .then(Affine::turn(pose.turn))
        .then(Affine::at(0.0, -middle));
    let loose = |canvas: &mut Canvas, thing: &Loose| {
        if let Some(sprite) = sprite(thing.name) {
            let to = floor
                .then(Affine::at(thing.x, thing.y))
                .then(Affine::turn(thing.turn))
                .then(Affine::scale(thing.size, thing.size))
                .then(Affine::at(
                    -(sprite.width as f32) / 2.0,
                    -(sprite.height as f32) / 2.0,
                ));
            canvas.draw(sprite, to, thing.alpha);
        }
    };
    for thing in pose.loose.iter().filter(|thing| thing.behind) {
        loose(canvas, thing);
    }

    if let Some(leg) = &skin.leg {
        for (at, lift) in skin.legs.iter().zip(pose.legs) {
            canvas.draw(
                leg,
                body.then(Affine::at(
                    at - leg.width as f32 / 2.0,
                    -(leg.height as f32) - lift,
                )),
                1.0,
            );
        }
    }
    let stepping = pose.legs.iter().any(|&lift| lift > 0.5);
    let torso = skin
        .step
        .as_ref()
        .filter(|_| stepping)
        .unwrap_or(&skin.body);
    let corner = (-half, -(skin.lift + skin.body.height as f32));
    let over = body.then(Affine::at(corner.0, corner.1));
    canvas.draw(torso, over, 1.0);
    let (face, down) = skin.face(pose.face);
    canvas.draw(
        &face,
        over.then(Affine::at(pose.gaze.0, down as f32 + pose.gaze.1)),
        1.0,
    );
    if let Some(hat) = pose.hat.and_then(sprite) {
        canvas.draw(
            hat,
            body.then(Affine::at(
                -(hat.width as f32) / 2.0,
                skin.crown - hat.height as f32 + sits(pose.hat) - pose.hat_lift,
            )),
            1.0,
        );
    }

    for (arm, side) in [(&pose.left, -1.0f32), (&pose.right, 1.0)] {
        if arm.reach < 1.0 {
            continue;
        }
        let shoulder = body
            .then(Affine::scale(side, 1.0))
            .then(Affine::at(skin.shoulder.0, skin.shoulder.1))
            .then(Affine::turn(-arm.angle));
        // At rest the crab's own short arm; reaching out, a hand appears.
        let resting = arm.reach <= skin.resting_arm + 0.5 && arm.item.is_none();
        let (sleeve, hand) = arm_sprite(skin, arm.reach - 3.0);
        if resting {
            // Of one colour and one piece with the body.
            let [line, fill, _] = skin.arm.map(|[r, g, b]| [r, g, b, 255]);
            let flat = skin.faces.is_empty();
            let edge = if flat { fill } else { line };
            let (width, height) = (
                arm.reach.round().max(1.0) as usize,
                if flat { 3 } else { 4 },
            );
            let mut cells = vec![fill; width * height];
            for (at, cell) in cells.iter_mut().enumerate() {
                let (row, column) = (at / width, at % width);
                if row == 0 || row + 1 == height || column + 1 == width {
                    *cell = edge;
                }
            }
            let stub = Sprite {
                width,
                height,
                cells,
            };
            let to = shoulder.then(Affine::at(0.0, -(height as f32) / 2.0));
            canvas.draw(&stub, to, 1.0);
            continue;
        }
        canvas.draw(&sleeve, shoulder.then(Affine::at(0.0, -2.0)), 1.0);
        let grip = (arm.reach - 3.0).round().max(2.0);
        if let Some(item) = arm.item.and_then(sprite) {
            // Held upright by its lower end, whichever way the arm points.
            let (hx, hy) = shoulder.apply(grip + 2.0, 0.0);
            let to = Affine::at(hx, hy)
                .then(Affine::scale(cell, cell))
                .then(Affine::turn(arm.turn * side))
                .then(Affine::at(
                    -(item.width as f32) / 2.0,
                    -(item.height as f32) + 1.5,
                ));
            canvas.draw(item, to, 1.0);
        }
        canvas.draw(&hand, shoulder.then(Affine::at(grip - 1.0, -2.5)), 1.0);
    }
    for thing in pose.loose.iter().filter(|thing| !thing.behind) {
        loose(canvas, thing);
    }
}
