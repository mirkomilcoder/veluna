//! The Start button's two pictures on the Dock (`StartIcon`): the white
//! Windows logo on a blue tile, or Veluna's mark alone.

use super::*;

impl Gfx {
    /// `margin`: the tile's inset as a fraction of `side`, matching the other
    /// tiles while every icon is on one (`tiles::inset_for`).
    /// `logo_fraction`: the Windows logo's side as a fraction of `side`.
    pub fn start_brush(
        &self,
        side: u32,
        margin: f32,
        logo_fraction: f32,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        self.draw(side, side, |dc| {
            // Same margin and corner ratio as a macOS app icon.
            let inset = size * margin;
            let tile = D2D_RECT_F {
                left: inset,
                top: inset,
                right: size - inset,
                bottom: size - inset,
            };
            let radius = (size - 2.0 * inset) * 0.225;
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgb(0.40, 0.80, 1.0, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgb(0.04, 0.42, 0.95, 1.0),
                },
            ];
            // SAFETY: Brushes and geometry live for the duration of the drawing calls.
            unsafe {
                let collection = dc.CreateGradientStopCollection(
                    &stops,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )?;
                let gradient = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            X: 0.0,
                            Y: tile.top,
                        },
                        endPoint: Vector2 {
                            X: 0.0,
                            Y: tile.bottom,
                        },
                    },
                    None,
                    &collection,
                )?;
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: tile,
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &gradient,
                );

                // The Windows logo: four square panes split by a thin gap
                // (0.85 of 18.5 units in its SVG), on whole pixels so the
                // edges stay sharp at every icon size.
                let white = dc.CreateSolidColorBrush(&rgb(1.0, 1.0, 1.0, 0.97), None)?;
                let logo = (size * logo_fraction).round();
                let gap = (logo * 0.046).round().max(1.0);
                let pane = ((logo - gap) / 2.0).floor();
                let origin = ((size - (2.0 * pane + gap)) / 2.0).round();
                for row in 0..2 {
                    for column in 0..2 {
                        let left = origin + column as f32 * (pane + gap);
                        let top = origin + row as f32 * (pane + gap);
                        dc.FillRectangle(
                            &D2D_RECT_F {
                                left,
                                top,
                                right: left + pane,
                                bottom: top + pane,
                            },
                            &white,
                        );
                    }
                }
            }
            Ok(())
        })
    }

    /// Veluna's mark alone, with no tile (`StartIcon::Logo`), in white.
    /// `logo_fraction`: how much of a square logo's side fits in `side`; the
    /// mark is wider than tall, so it takes a little more.
    pub fn start_logo_brush(
        &self,
        side: u32,
        logo_fraction: f32,
    ) -> Result<CompositionSurfaceBrush> {
        self.veluna_brush(side, (logo_fraction * 1.22).min(1.0), Ink::Light)
    }
}
