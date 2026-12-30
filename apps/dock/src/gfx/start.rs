//! The Start button's two pictures on the Dock (`StartIcon`): Veluna's
//! white mark on a blue tile, or the mark alone.

use super::*;

impl Gfx {
    /// `margin`: the tile's inset as a fraction of `side`, matching the other
    /// tiles while every icon is on one (`tiles::inset_for`).
    /// `logo_fraction`: a square logo's side as a fraction of `side`; the mark is
    /// wider than tall, so it takes a little more.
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
            }
            veluna::fill_mark(dc, size, (logo_fraction * 1.4).min(0.8), Ink::Light)
        })
    }

    /// Veluna's mark on a clear glass tile like the other icons' (see
    /// `tiles::Style::Glass`).
    pub fn start_glass_brush(
        &self,
        side: u32,
        scale_percent: u32,
        logo_fraction: f32,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        let tile = veluna_shell::tiles::glass(side, scale_percent);
        self.draw(side, side, |dc| {
            let whole = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: size,
                bottom: size,
            };
            draw_image_in(
                dc,
                &tile,
                whole,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            )?;
            veluna::fill_mark(dc, size, (logo_fraction * 1.4).min(0.8), Ink::Light)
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
