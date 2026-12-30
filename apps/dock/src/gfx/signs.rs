//! The menu bar's own signs, drawn from the design's lines instead of an icon
//! font: rounder and a little bolder, so that they read on glass at a glance.

use super::*;
use windows::Win32::Graphics::{
    Direct2D::{
        D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_LINE_JOIN_ROUND,
        D2D1_STROKE_STYLE_PROPERTIES, ID2D1SolidColorBrush,
    },
    DirectWrite::DWRITE_FONT_WEIGHT_BOLD,
};

/// A line of cubic curves: where it starts, then two handles and an end each.
type Line = ((f32, f32), &'static [[(f32, f32); 3]]);

const fn straight(from: (f32, f32), to: (f32, f32)) -> [(f32, f32); 3] {
    [from, to, to]
}

const WAVES: [Line; 2] = [
    ((11.0, 6.2), &[[(12.0, 7.5), (12.0, 9.5), (11.0, 10.8)]]),
    ((13.6, 3.8), &[[(16.0, 6.4), (16.0, 10.6), (13.6, 13.2)]]),
];
const SPEAKER: Line = (
    (1.5, 6.3),
    &[
        straight((1.5, 6.3), (1.5, 10.7)),
        straight((1.5, 10.7), (4.0, 10.7)),
        straight((4.0, 10.7), (7.8, 13.8)),
        straight((7.8, 13.8), (7.8, 3.2)),
        straight((7.8, 3.2), (4.0, 6.3)),
    ],
);
const SILENCE: [Line; 2] = [
    ((11.6, 6.2), &[straight((11.6, 6.2), (16.2, 10.8))]),
    ((16.2, 6.2), &[straight((16.2, 6.2), (11.6, 10.8))]),
];
const FAN: [Line; 2] = [
    ((4.6, 8.5), &[[(7.4, 5.9), (11.6, 5.9), (14.4, 8.5)]]),
    ((1.5, 5.2), &[[(6.0, 0.9), (13.0, 0.9), (17.5, 5.2)]]),
];
const HANDLE: Line = ((11.2, 11.2), &[straight((11.2, 11.2), (15.2, 15.2))]);
const BOLT: Line = (
    (4.5, 0.0),
    &[
        straight((4.5, 0.0), (0.0, 6.3)),
        straight((0.0, 6.3), (2.8, 6.3)),
        straight((2.8, 6.3), (2.3, 11.0)),
        straight((2.3, 11.0), (7.0, 4.5)),
        straight((7.0, 4.5), (4.0, 4.5)),
    ],
);

struct Pencil<'a> {
    dc: &'a ID2D1DeviceContext,
    scale: f32,
}

impl Pencil<'_> {
    fn path(
        &self,
        (start, curves): Line,
        (left, top): (f32, f32),
        filled: bool,
    ) -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
        let at = |(x, y): (f32, f32)| Vector2 {
            X: (left + x) * self.scale,
            Y: (top + y) * self.scale,
        };
        // SAFETY: A geometry of the device's own factory, opened and closed once.
        unsafe {
            let path = self.dc.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(
                at(start),
                if filled {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            for [a, b, end] in curves {
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: at(*a),
                    point2: at(*b),
                    point3: at(*end),
                });
            }
            sink.EndFigure(if filled {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close()?;
            Ok(path)
        }
    }

    fn stroke(&self, line: Line, ink: &ID2D1SolidColorBrush, wide: f32, filled: bool) -> Result<()> {
        // SAFETY: As above; the brush lives for the calls.
        unsafe {
            let round = self.dc.GetFactory()?.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let path = self.path(line, (0.0, 0.0), filled)?;
            if filled {
                self.dc.FillGeometry(&path, ink, None);
            }
            self.dc.DrawGeometry(&path, ink, wide * self.scale, &round);
        }
        Ok(())
    }
}

/// How the battery is doing, which is all its colour says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Charge {
    Fine,
    Charging,
    Saving,
    Low,
}

fn charge(percent: u8, charging: bool, saver: bool) -> Charge {
    if charging {
        Charge::Charging
    } else if percent <= 20 {
        Charge::Low
    } else if saver {
        Charge::Saving
    } else {
        Charge::Fine
    }
}

impl Charge {
    /// Its top, its bottom, its end and what is written on it.
    fn colors(self) -> [D2D1_COLOR_F; 4] {
        let of = |hex: u32| {
            let part = |shift: u32| ((hex >> shift) & 255) as f32 / 255.0;
            rgb(part(16), part(8), part(0), 1.0)
        };
        match self {
            Self::Charging => [0x7f_dba0, 0x4f_bd7c, 0x63_c78c, 0x04_200f],
            Self::Low => [0xff_9c94, 0xe5_5a5f, 0xee_7074, 0x2a_0608],
            Self::Saving => [0xff_d58c, 0xe8_a94e, 0xf0_ba66, 0x2a_1a02],
            Self::Fine => [0xf4_f7ff, 0xcb_d5ea, 0xd8_e0f2, 0x12_1828],
        }
        .map(of)
    }
}

impl Gfx {
    fn sign(
        &self,
        (width, height): (f32, f32),
        scale: f32,
        ink: Ink,
        draw: impl FnOnce(&Pencil<'_>, &ID2D1SolidColorBrush) -> Result<()>,
    ) -> Result<LabelBrush> {
        let (width, height) = ((width * scale).ceil(), (height * scale).ceil());
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brush lives for the drawing.
            let ink = unsafe { dc.CreateSolidColorBrush(&ink.color(), None)? };
            draw(&Pencil { dc, scale }, &ink)
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }

    pub fn search_sign(&self, scale: f32, ink: Ink) -> Result<LabelBrush> {
        self.sign((17.0, 17.0), scale, ink, |pencil, ink| {
            // SAFETY: The brush lives for the call.
            unsafe {
                pencil.dc.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: 7.2 * scale,
                            Y: 7.2 * scale,
                        },
                        radiusX: 5.2 * scale,
                        radiusY: 5.2 * scale,
                    },
                    ink,
                    1.8 * scale,
                    None,
                );
            }
            pencil.stroke(HANDLE, ink, 1.8, false)
        })
    }

    /// `level` from 0 to 3, as the taskbar counts it.
    pub fn sound_sign(&self, level: u8, muted: bool, scale: f32, ink: Ink) -> Result<LabelBrush> {
        self.sign((19.0, 17.0), scale, ink, |pencil, ink| {
            pencil.stroke(SPEAKER, ink, 1.7, true)?;
            for (index, line) in if muted { SILENCE } else { WAVES }.into_iter().enumerate() {
                let lit = muted || usize::from(level) > index + usize::from(index > 0);
                // SAFETY: A live brush.
                unsafe { ink.SetOpacity(if lit { 1.0 } else { 0.3 }) };
                pencil.stroke(line, ink, 1.7, false)?;
            }
            Ok(())
        })
    }

    pub fn wifi_sign(&self, bars: u8, internet: bool, scale: f32, ink: Ink) -> Result<LabelBrush> {
        self.sign((19.0, 15.0), scale, ink, |pencil, ink| {
            let most = if internet { 1.0 } else { 0.42 };
            for (index, line) in FAN.into_iter().enumerate() {
                let lit = usize::from(bars) > index + 1;
                // SAFETY: A live brush.
                unsafe { ink.SetOpacity(if lit { most } else { 0.3 }) };
                pencil.stroke(line, ink, 1.9, false)?;
            }
            // SAFETY: The brushes live for the call.
            unsafe {
                ink.SetOpacity(1.0);
                let warning = pencil
                    .dc
                    .CreateSolidColorBrush(&rgb(1.0, 0.72, 0.36, 1.0), None)?;
                pencil.dc.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: 9.5 * scale,
                            Y: 12.0 * scale,
                        },
                        radiusX: 1.7 * scale,
                        radiusY: 1.7 * scale,
                    },
                    if internet { ink } else { &warning },
                );
            }
            Ok(())
        })
    }

    /// The battery as one coloured drop with its figure in it.
    pub fn battery_sign(
        &self,
        percent: u8,
        charging: bool,
        saver: bool,
        scale: f32,
    ) -> Result<LabelBrush> {
        const BODY: (f32, f32) = (40.0, 19.0);
        let text: Vec<u16> = percent.min(100).to_string().encode_utf16().collect();
        let [top, bottom, end, ink] = charge(percent, charging, saver).colors();
        // SAFETY: The text outlives the calls that read it.
        let (layout, wide, tall) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0 * scale,
                w!(""),
            )?;
            let layout = self.dwrite.CreateTextLayout(&text, &format, 256.0, 64.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            (layout, metrics.width, metrics.height)
        };
        self.sign((BODY.0 + 3.5, BODY.1), scale, Ink::Dark, |pencil, _| {
            let dc = pencil.dc;
            let (width, height) = (BODY.0 * scale, BODY.1 * scale);
            // SAFETY: Every brush, layout and geometry lives for its call.
            unsafe {
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: top,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: bottom,
                    },
                ];
                let stops = dc.CreateGradientStopCollection(
                    &stops,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )?;
                let body = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: 0.0, Y: 0.0 },
                        endPoint: Vector2 { X: 0.0, Y: height },
                    },
                    None,
                    &stops,
                )?;
                let shape = |left: f32, top: f32, right: f32, bottom: f32, round: f32| {
                    D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left,
                            top,
                            right,
                            bottom,
                        },
                        radiusX: round,
                        radiusY: round,
                    }
                };
                dc.FillRoundedRectangle(&shape(0.0, 0.0, width, height, 7.0 * scale), &body);
                let end = dc.CreateSolidColorBrush(&end, None)?;
                dc.FillRoundedRectangle(
                    &shape(
                        width + 1.5 * scale,
                        6.0 * scale,
                        width + 3.5 * scale,
                        13.0 * scale,
                        scale,
                    ),
                    &end,
                );
                let ink = dc.CreateSolidColorBrush(&ink, None)?;
                // The figure and the bolt stand in the middle together; a
                // full battery on its charger has no room for the bolt.
                let bolt = charging && percent < 100;
                let both = wide + if bolt { 9.0 * scale } else { 0.0 };
                let left = (width - both) / 2.0;
                dc.DrawTextLayout(
                    Vector2 {
                        X: left,
                        Y: (height - tall) / 2.0,
                    },
                    &layout,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                if bolt {
                    let bolt = pencil.path(BOLT, ((left + wide) / scale + 2.0, 4.0), true)?;
                    dc.FillGeometry(&bolt, &ink, None);
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_says_the_most_urgent_thing() {
        assert_eq!(charge(12, true, true), Charge::Charging);
        assert_eq!(charge(12, false, true), Charge::Low);
        assert_eq!(charge(60, false, true), Charge::Saving);
        assert_eq!(charge(60, false, false), Charge::Fine);
    }
}
