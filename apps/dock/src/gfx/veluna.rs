//! Veluna's mark: a ribbon folded into a V, all in one ink.

use super::*;

/// The mark's drawing area, in the units of its outline.
const WIDTH: f32 = 1360.0;
const HEIGHT: f32 = 672.0;
const LEFT: f32 = 32.0;
const TOP: f32 = 36.0;

type Curve = [(f32, f32); 3];

/// The end of the ribbon, on the right.
const BACK: (f32, f32) = (756.0, 377.0);
const BACK_CURVES: [Curve; 6] = [
    [(850.0, 285.0), (930.0, 190.0), (1000.0, 122.0)],
    [(1060.0, 65.0), (1120.0, 36.0), (1195.0, 36.0)],
    [(1270.0, 36.0), (1330.0, 60.0), (1392.0, 94.0)],
    [(1310.0, 130.0), (1250.0, 230.0), (1180.0, 312.0)],
    [(1120.0, 385.0), (1040.0, 438.0), (945.0, 438.0)],
    [(870.0, 438.0), (810.0, 405.0), (756.0, 377.0)],
];
/// The inside of the turn, between both.
const FOLD: (f32, f32) = (700.0, 312.0);
const FOLD_CURVES: [Curve; 5] = [
    [(740.0, 372.0), (830.0, 438.0), (945.0, 438.0)],
    [(1040.0, 438.0), (1120.0, 385.0), (1180.0, 312.0)],
    [(1145.0, 370.0), (1110.0, 415.0), (1075.0, 455.0)],
    [(1030.0, 505.0), (980.0, 533.0), (920.0, 533.0)],
    [(800.0, 533.0), (760.0, 410.0), (700.0, 312.0)],
];
/// The ribbon in front, from the upper left down and through the turn.
const FRONT: (f32, f32) = (32.0, 36.0);
const FRONT_CURVES: [Curve; 11] = [
    [(153.0, 36.0), (274.0, 36.0), (395.0, 36.0)],
    [(480.0, 36.0), (535.0, 75.0), (575.0, 135.0)],
    [(620.0, 200.0), (660.0, 255.0), (700.0, 312.0)],
    [(760.0, 410.0), (800.0, 533.0), (920.0, 533.0)],
    [(980.0, 533.0), (1030.0, 505.0), (1075.0, 455.0)],
    [(1010.0, 535.0), (960.0, 605.0), (890.0, 652.0)],
    [(850.0, 685.0), (800.0, 708.0), (745.0, 708.0)],
    [(660.0, 708.0), (600.0, 675.0), (550.0, 620.0)],
    [(470.0, 530.0), (420.0, 455.0), (375.0, 395.0)],
    [(330.0, 335.0), (290.0, 285.0), (250.0, 235.0)],
    [(180.0, 130.0), (130.0, 70.0), (32.0, 36.0)],
];

impl Gfx {
    /// The mark centred in a square, `fraction` of its side wide.
    pub fn veluna_brush(&self, side: u32, fraction: f32, ink: Ink) -> Result<CompositionSurfaceBrush> {
        let size = side.max(1) as f32;
        let k = size * fraction / WIDTH;
        let (left, top) = ((size - WIDTH * k) / 2.0, (size - HEIGHT * k) / 2.0);
        let at = |(x, y): (f32, f32)| Vector2 {
            X: left + (x - LEFT) * k,
            Y: top + (y - TOP) * k,
        };
        self.draw(side.max(1), side.max(1), |dc| {
            // One colour in three strengths, so the fold still reads.
            for (start, curves, strength) in [
                (BACK, BACK_CURVES.as_slice(), 0.86),
                (FOLD, FOLD_CURVES.as_slice(), 0.45),
                (FRONT, FRONT_CURVES.as_slice(), 1.0),
            ] {
                let mut color = ink.color();
                color.a *= strength;
                // SAFETY: The geometry, sink and brush live through the calls.
                unsafe {
                    let shape = dc.GetFactory()?.CreatePathGeometry()?;
                    let sink = shape.Open()?;
                    sink.BeginFigure(at(start), D2D1_FIGURE_BEGIN_FILLED);
                    for [a, b, end] in curves {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: at(*a),
                            point2: at(*b),
                            point3: at(*end),
                        });
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    let brush = dc.CreateSolidColorBrush(&color, None)?;
                    dc.FillGeometry(&shape, &brush, None);
                }
            }
            Ok(())
        })
    }
}
