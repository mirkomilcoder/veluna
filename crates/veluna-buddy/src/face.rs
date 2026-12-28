//! The robot's faces: a few sharp shapes for each feeling, in units from the
//! upper left corner of its body.

use crate::art::Face;

type Color = [f32; 3];
const INK: Color = [18.0, 13.0, 12.0];
const WHITE: Color = [255.0, 255.0, 255.0];
const RED: Color = [240.0, 62.0, 72.0];
const PINK: Color = [255.0, 146.0, 146.0];
const GOLD: Color = [255.0, 208.0, 58.0];
const BLUE: Color = [110.0, 196.0, 255.0];

/// The middle of the face, which its two halves mirror.
const MIDDLE: f32 = 9.0;

#[derive(Clone, Copy)]
enum Shape {
    /// Left, top, right, bottom.
    Box(f32, f32, f32, f32),
    Corners(&'static [(f32, f32)]),
    /// Middle and radius.
    Round(f32, f32, f32),
}

#[derive(Clone, Copy)]
struct Part {
    shape: Shape,
    color: Color,
    /// Also on the other side.
    both: bool,
    /// Moves with the look.
    eye: bool,
}

const fn eyes(shape: Shape, color: Color) -> Part {
    Part {
        shape,
        color,
        both: true,
        eye: true,
    }
}

const fn left(shape: Shape, color: Color) -> Part {
    Part {
        shape,
        color,
        both: false,
        eye: true,
    }
}

const fn mouth(shape: Shape, color: Color) -> Part {
    Part {
        shape,
        color,
        both: false,
        eye: false,
    }
}

const fn sides(shape: Shape, color: Color) -> Part {
    Part {
        shape,
        color,
        both: true,
        eye: false,
    }
}

/// The squeezed eye of its happiest face: `>`, and `<` on the other side.
const SQUEEZED: Shape = Shape::Corners(&[
    (1.83, 3.83),
    (4.54, 4.87),
    (4.54, 5.92),
    (1.83, 7.0),
    (1.83, 5.92),
    (3.38, 5.42),
    (1.83, 4.87),
]);
const OPEN: Shape = Shape::Box(3.0, 4.0, 5.0, 7.4);
/// Light from the left, in both eyes alike.
const GLINT: Shape = Shape::Box(3.3, 4.35, 4.05, 5.2);
const GLINT_RIGHT: Shape = Shape::Box(13.3, 4.35, 14.05, 5.2);
const SMILE: [Part; 2] = [
    sides(Shape::Box(7.3, 7.8, 8.1, 8.6), INK),
    mouth(Shape::Box(8.1, 8.6, 9.9, 9.4), INK),
];

fn parts(face: Face) -> &'static [Part] {
    const CALM: [Part; 3] = [
        eyes(OPEN, INK),
        left(GLINT, WHITE),
        left(GLINT_RIGHT, WHITE),
    ];
    const HAPPY: [Part; 1] = [eyes(SQUEEZED, INK)];
    const LOVE: [Part; 5] = [
        eyes(Shape::Round(3.05, 4.75, 1.08), RED),
        eyes(Shape::Round(4.95, 4.75, 1.08), RED),
        eyes(
            Shape::Corners(&[(2.1, 5.2), (4.0, 4.6), (5.9, 5.2), (4.0, 7.6)]),
            RED,
        ),
        SMILE[0],
        SMILE[1],
    ];
    const SAD: [Part; 6] = [
        eyes(
            Shape::Corners(&[(3.0, 5.0), (5.0, 4.0), (5.0, 7.2), (3.0, 7.2)]),
            INK,
        ),
        left(Shape::Box(3.9, 5.0, 4.6, 5.7), WHITE),
        left(Shape::Box(13.9, 5.0, 14.6, 5.7), WHITE),
        mouth(Shape::Box(8.1, 8.6, 9.9, 9.3), INK),
        sides(Shape::Box(7.3, 9.3, 8.1, 10.1), INK),
        left(
            Shape::Corners(&[(3.0, 7.6), (3.9, 9.2), (3.0, 10.2), (2.1, 9.2)]),
            BLUE,
        ),
    ];
    const SLEEP: [Part; 2] = [
        eyes(Shape::Box(2.4, 5.9, 5.4, 6.8), INK),
        mouth(Shape::Box(8.3, 8.4, 9.7, 9.4), INK),
    ];
    const WIDE: [Part; 5] = [
        eyes(Shape::Box(2.0, 3.0, 6.0, 7.4), WHITE),
        eyes(Shape::Box(3.1, 4.2, 5.1, 6.5), INK),
        left(Shape::Box(3.4, 4.5, 4.1, 5.2), WHITE),
        left(Shape::Box(13.4, 4.5, 14.1, 5.2), WHITE),
        mouth(Shape::Box(8.1, 8.2, 9.9, 10.0), INK),
    ];
    const COOL: [Part; 7] = [
        mouth(Shape::Box(1.0, 3.6, 17.0, 4.7), INK),
        sides(Shape::Box(2.0, 4.7, 7.6, 6.2), INK),
        sides(Shape::Box(3.0, 6.2, 6.6, 7.2), INK),
        left(Shape::Box(3.0, 4.6, 4.0, 5.4), WHITE),
        left(Shape::Box(4.0, 5.4, 5.0, 6.2), WHITE),
        mouth(Shape::Box(8.2, 8.8, 10.2, 9.5), INK),
        mouth(Shape::Box(10.2, 8.1, 10.9, 8.8), INK),
    ];
    const ANGRY: [Part; 2] = [
        eyes(
            Shape::Corners(&[(2.4, 3.6), (5.4, 5.0), (5.0, 7.4), (3.0, 7.4)]),
            INK,
        ),
        mouth(Shape::Box(7.6, 8.8, 10.4, 9.6), INK),
    ];
    const WINK: [Part; 5] = [
        left(OPEN, INK),
        left(GLINT, WHITE),
        left(
            Shape::Corners(&[
                (16.17, 3.83),
                (13.46, 4.87),
                (13.46, 5.92),
                (16.17, 7.0),
                (16.17, 5.92),
                (14.62, 5.42),
                (16.17, 4.87),
            ]),
            INK,
        ),
        SMILE[0],
        SMILE[1],
    ];
    const DIZZY: [Part; 3] = [
        eyes(
            Shape::Corners(&[(2.2, 4.6), (3.0, 3.8), (5.8, 6.6), (5.0, 7.4)]),
            INK,
        ),
        eyes(
            Shape::Corners(&[(5.0, 3.8), (5.8, 4.6), (3.0, 7.4), (2.2, 6.6)]),
            INK,
        ),
        mouth(Shape::Box(7.6, 8.8, 10.4, 9.6), INK),
    ];
    const STAR: [Part; 3] = [
        eyes(
            Shape::Corners(&[
                (4.0, 2.9),
                (4.75, 4.6),
                (6.55, 4.8),
                (5.2, 6.0),
                (5.6, 7.8),
                (4.0, 6.85),
                (2.4, 7.8),
                (2.8, 6.0),
                (1.45, 4.8),
                (3.25, 4.6),
            ]),
            GOLD,
        ),
        SMILE[0],
        SMILE[1],
    ];
    const FOCUS: [Part; 4] = [
        eyes(Shape::Box(2.4, 4.6, 5.4, 5.4), INK),
        eyes(Shape::Box(3.0, 5.4, 5.0, 7.2), INK),
        left(Shape::Box(3.3, 5.6, 4.0, 6.3), WHITE),
        left(Shape::Box(13.3, 5.6, 14.0, 6.3), WHITE),
    ];
    const MOUTHFUL: [Part; 5] = [
        eyes(OPEN, INK),
        left(GLINT, WHITE),
        left(GLINT_RIGHT, WHITE),
        mouth(Shape::Box(6.2, 8.0, 11.8, 11.2), INK),
        mouth(Shape::Box(7.4, 9.8, 10.6, 11.2), RED),
    ];
    const CHEW: [Part; 3] = [
        eyes(SQUEEZED, INK),
        sides(Shape::Box(1.4, 7.6, 3.8, 9.0), PINK),
        mouth(Shape::Box(7.4, 8.4, 10.6, 9.3), INK),
    ];
    match face {
        Face::Calm => &CALM,
        Face::Happy => &HAPPY,
        Face::Love => &LOVE,
        Face::Sad => &SAD,
        Face::Sleep => &SLEEP,
        Face::Wide => &WIDE,
        Face::Cool => &COOL,
        Face::Angry => &ANGRY,
        Face::Wink => &WINK,
        Face::Dizzy => &DIZZY,
        Face::Star => &STAR,
        Face::Focus => &FOCUS,
        Face::Open => &MOUTHFUL,
        Face::Chew => &CHEW,
    }
}

fn inside(shape: &Shape, x: f32, y: f32) -> bool {
    match *shape {
        Shape::Box(left, top, right, bottom) => {
            (left..right).contains(&x) && (top..bottom).contains(&y)
        }
        Shape::Round(cx, cy, radius) => (x - cx).hypot(y - cy) < radius,
        Shape::Corners(corners) => {
            let mut within = false;
            let mut from = corners[corners.len() - 1];
            for &to in corners {
                if (to.1 > y) != (from.1 > y)
                    && x < (from.0 - to.0) * (y - to.1) / (from.1 - to.1) + to.0
                {
                    within = !within;
                }
                from = to;
            }
            within
        }
    }
}

/// The color of the face at a point of the body, looking `gaze` aside.
pub fn at(face: Face, gaze: (f32, f32), x: f32, y: f32) -> Option<Color> {
    parts(face)
        .iter()
        .rev()
        .find(|part| {
            let (x, y) = if part.eye {
                (x - gaze.0, y - gaze.1)
            } else {
                (x, y)
            };
            inside(&part.shape, x, y) || part.both && inside(&part.shape, 2.0 * MIDDLE - x, y)
        })
        .map(|part| part.color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_shows_and_no_two_are_alike() {
        let mut seen = Vec::new();
        for face in Face::ALL {
            let picture: Vec<bool> = (0..18 * 13 * 16)
                .map(|n| {
                    let (x, y) = (n % 72, n / 72);
                    at(face, (0.0, 0.0), x as f32 / 4.0 + 0.1, y as f32 / 4.0 + 0.1).is_some()
                })
                .collect();
            assert!(picture.iter().any(|&ink| ink), "{face:?}");
            assert!(!seen.contains(&picture), "{face:?}");
            seen.push(picture);
        }
    }
}
