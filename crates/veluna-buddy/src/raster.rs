//! Draws sprites turned, stretched and moved by fractions of a pixel, with
//! smooth edges, into a premultiplied BGRA picture. Software only: the whole
//! buddy is some two hundred pixels wide and is drawn only while it moves.

use crate::art::Sprite;

/// `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    #[must_use]
    pub const fn at(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    #[must_use]
    pub const fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    #[must_use]
    pub fn turn(angle: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// `inner` first, then `self`.
    #[must_use]
    pub fn then(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    #[must_use]
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    fn inverse(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-5 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Self {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }
}

/// Samples a side: 16 a pixel.
const SAMPLES: usize = 4;

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// Premultiplied BGRA.
    pub pixels: Vec<u8>,
}

impl Canvas {
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Draws `sprite`, whose cells `to` carries to pixels.
    pub fn draw(&mut self, sprite: &Sprite, to: Affine, alpha: f32) {
        let Some(back) = to.inverse() else { return };
        if alpha <= 0.0 || sprite.width == 0 {
            return;
        }
        let (w, h) = (sprite.width as f32, sprite.height as f32);
        let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|(x, y)| to.apply(x, y));
        let low = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MAX, f32::min);
        let high = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MIN, f32::max);
        let left = low(|p| p.0).floor().max(0.0) as usize;
        let top = low(|p| p.1).floor().max(0.0) as usize;
        let right = (high(|p| p.0).ceil().max(0.0) as usize).min(self.width);
        let bottom = (high(|p| p.1).ceil().max(0.0) as usize).min(self.height);
        let part = 1.0 / SAMPLES as f32;
        let weight = alpha.min(1.0) / (SAMPLES * SAMPLES) as f32;
        for y in top..bottom {
            for x in left..right {
                let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for sy in 0..SAMPLES {
                    for sx in 0..SAMPLES {
                        let (u, v) = back.apply(
                            x as f32 + (sx as f32 + 0.5) * part,
                            y as f32 + (sy as f32 + 0.5) * part,
                        );
                        if u < 0.0 || v < 0.0 || u >= w || v >= h {
                            continue;
                        }
                        let cell = sprite.cells[v as usize * sprite.width + u as usize];
                        if cell[3] != 0 {
                            r += f32::from(cell[0]);
                            g += f32::from(cell[1]);
                            b += f32::from(cell[2]);
                            a += 255.0;
                        }
                    }
                }
                if a > 0.0 {
                    self.blend(x, y, [b * weight, g * weight, r * weight, a * weight]);
                }
            }
        }
    }

    /// A soft, flat shadow under its feet.
    pub fn shadow(&mut self, x: f32, y: f32, radius_x: f32, radius_y: f32, alpha: f32) {
        if alpha <= 0.0 || radius_x <= 0.0 || radius_y <= 0.0 {
            return;
        }
        let top = (y - radius_y).floor().max(0.0) as usize;
        let bottom = ((y + radius_y).ceil().max(0.0) as usize).min(self.height);
        let left = (x - radius_x).floor().max(0.0) as usize;
        let right = ((x + radius_x).ceil().max(0.0) as usize).min(self.width);
        for py in top..bottom {
            for px in left..right {
                let dx = (px as f32 + 0.5 - x) / radius_x;
                let dy = (py as f32 + 0.5 - y) / radius_y;
                let near = (1.0 - dx * dx - dy * dy).max(0.0);
                if near > 0.0 {
                    self.blend(px, py, [0.0, 0.0, 0.0, near * alpha * 255.0]);
                }
            }
        }
    }

    fn blend(&mut self, x: usize, y: usize, source: [f32; 4]) {
        let at = (y * self.width + x) * 4;
        let keep = 1.0 - source[3] / 255.0;
        for (pixel, value) in self.pixels[at..at + 4].iter_mut().zip(source) {
            *pixel = (f32::from(*pixel) * keep + value).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot() -> Sprite {
        Sprite {
            width: 1,
            height: 1,
            cells: vec![[255, 0, 0, 255]],
        }
    }

    #[test]
    fn whole_cells_are_crisp_and_half_cells_share_their_pixels() {
        let mut canvas = Canvas::new(4, 1);
        canvas.draw(&dot(), Affine::at(1.0, 0.0), 1.0);
        assert_eq!(canvas.pixels[4..8], [0, 0, 255, 255]);
        assert_eq!(canvas.pixels[..4], [0; 4]);
        canvas.clear();
        canvas.draw(&dot(), Affine::at(1.5, 0.0), 1.0);
        assert_eq!(canvas.pixels[7], 128);
        assert_eq!(canvas.pixels[11], 128);
    }

    #[test]
    fn a_flat_or_distant_sprite_draws_nothing_and_does_not_fail() {
        let mut canvas = Canvas::new(4, 4);
        canvas.draw(&dot(), Affine::scale(0.0, 1.0), 1.0);
        canvas.draw(&dot(), Affine::at(-90.0, 500.0), 1.0);
        assert!(canvas.pixels.iter().all(|&value| value == 0));
    }

    #[test]
    fn affine_composition_applies_the_inner_one_first() {
        let both = Affine::at(10.0, 0.0).then(Affine::scale(2.0, 2.0));
        assert_eq!(both.apply(3.0, 1.0), (16.0, 2.0));
    }
}
