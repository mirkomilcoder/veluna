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

    /// Draws `sprite`, whose units `to` carries to pixels.
    pub fn draw(&mut self, sprite: &Sprite, to: Affine, alpha: f32) {
        let fine = sprite.fine;
        let size = (sprite.width as f32 / fine, sprite.height as f32 / fine);
        // Each pixel of the picture is to be seen by some sample.
        let (origin, one) = (to.apply(0.0, 0.0), to.apply(1.0, 0.0));
        let pixels = (one.0 - origin.0).hypot(one.1 - origin.1).max(0.01);
        let grain = ((fine / pixels).ceil() as usize + 1).clamp(2, SAMPLES);
        let area = (0.0, 0.0, size.0, size.1);
        self.fill(to, area, alpha, (false, grain), |u, v| {
            let (x, y) = ((u * fine) as usize, (v * fine) as usize);
            let [r, g, b, a] =
                sprite.cells[y.min(sprite.height - 1) * sprite.width + x.min(sprite.width - 1)];
            [r.into(), g.into(), b.into(), f32::from(a) / 255.0]
        });
    }

    /// Asks `color` for each point of `area` (left, top, right, bottom), in
    /// the units `to` carries to pixels: red, green, blue to 255 and how much
    /// of it there is, to 1. Exact at every size and turn.
    pub fn paint(
        &mut self,
        to: Affine,
        area: (f32, f32, f32, f32),
        alpha: f32,
        color: impl Fn(f32, f32) -> [f32; 4],
    ) {
        self.fill(to, area, alpha, (false, 0), color);
    }

    /// The same, only on what is drawn already.
    pub fn paint_on(
        &mut self,
        to: Affine,
        area: (f32, f32, f32, f32),
        color: impl Fn(f32, f32) -> [f32; 4],
    ) {
        self.fill(to, area, 1.0, (true, 0), color);
    }

    /// `on`: only over what is there. `grain`: how many samples across a pixel
    /// a picture needs; 0 for flat shapes, whose inside needs but one.
    fn fill(
        &mut self,
        to: Affine,
        area: (f32, f32, f32, f32),
        alpha: f32,
        (on, grain): (bool, usize),
        color: impl Fn(f32, f32) -> [f32; 4],
    ) {
        let Some(back) = to.inverse() else { return };
        let (x0, y0, x1, y1) = area;
        if alpha <= 0.0 || x1 <= x0 || y1 <= y0 {
            return;
        }
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| to.apply(x, y));
        let low = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MAX, f32::min);
        let high = |f: fn(&(f32, f32)) -> f32| corners.iter().map(f).fold(f32::MIN, f32::max);
        let left = low(|p| p.0).floor().max(0.0) as usize;
        let top = low(|p| p.1).floor().max(0.0) as usize;
        let right = (high(|p| p.0).ceil().max(0.0) as usize).min(self.width);
        let bottom = (high(|p| p.1).ceil().max(0.0) as usize).min(self.height);
        let samples = if grain == 0 { SAMPLES } else { grain };
        let part = 1.0 / samples as f32;
        let share = alpha.min(1.0) / (samples * samples) as f32;
        let probe = |x: f32, y: f32| {
            let (u, v) = back.apply(x, y);
            if u < x0 || v < y0 || u >= x1 || v >= y1 {
                [0.0; 4]
            } else {
                color(u, v)
            }
        };
        for y in top..bottom {
            for x in left..right {
                let (fx, fy) = (x as f32, y as f32);
                let mut sum = [0.0f32; 4];
                let mut add = |[red, green, blue, much]: [f32; 4], weight: f32| {
                    let much = much * weight;
                    sum[0] += blue * much;
                    sum[1] += green * much;
                    sum[2] += red * much;
                    sum[3] += 255.0 * much;
                };
                let whole = (grain == 0)
                    .then(|| probe(fx + 0.02, fy + 0.02))
                    .filter(|first| {
                        [(0.98, 0.02), (0.02, 0.98), (0.98, 0.98)]
                            .iter()
                            .all(|(dx, dy)| probe(fx + dx, fy + dy) == *first)
                    });
                if let Some(whole) = whole {
                    add(whole, alpha.min(1.0));
                } else {
                    for sy in 0..samples {
                        for sx in 0..samples {
                            add(
                                probe(fx + (sx as f32 + 0.5) * part, fy + (sy as f32 + 0.5) * part),
                                share,
                            );
                        }
                    }
                }
                if sum[3] > 0.0 {
                    if on {
                        let there = self.pixels[(y * self.width + x) * 4 + 3];
                        sum = sum.map(|value| value * f32::from(there) / 255.0);
                    }
                    self.blend(x, y, sum);
                }
            }
        }
    }

    /// Takes the picture off, leaving an empty one.
    pub(crate) fn take(&mut self) -> Vec<u8> {
        let empty = vec![0; self.pixels.len()];
        std::mem::replace(&mut self.pixels, empty)
    }

    /// Lays a whole picture of the same size over this one.
    pub(crate) fn over(&mut self, front: &[u8]) {
        for (under, over) in self
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(front.as_chunks::<4>().0)
        {
            let keep = 255 - u32::from(over[3]);
            for (pixel, value) in under.iter_mut().zip(over) {
                *pixel =
                    (u32::from(*value) + (u32::from(*pixel) * keep + 127) / 255).min(255) as u8;
            }
        }
    }

    /// Makes a sticker of what is drawn so far: a white edge `edge` pixels
    /// wide all around it, and a soft shadow under that.
    pub fn sticker(&mut self, edge: f32, shadow: f32) {
        let (width, height) = (self.width, self.height);
        let there = |pixels: &[u8], x: usize, y: usize| pixels[(y * width + x) * 4 + 3];
        let mut area = (width, height, 0usize, 0usize);
        for y in 0..height {
            for x in 0..width {
                if there(&self.pixels, x, y) != 0 {
                    area = (area.0.min(x), area.1.min(y), area.2.max(x), area.3.max(y));
                }
            }
        }
        if area.0 > area.2 {
            return;
        }
        let reach = edge.ceil() as usize + 1;
        // Room for the edge and the shadow's fall.
        let far = reach + (shadow * 3.0).ceil() as usize;
        let (left, top) = (area.0.saturating_sub(far), area.1.saturating_sub(far));
        let (right, bottom) = (
            (area.2 + far + 1).min(width),
            (area.3 + far + 1).min(height),
        );
        let (w, h) = (right - left, bottom - top);
        // How much of a round brush of that size each pixel lends another.
        let brush: Vec<(isize, isize, f32)> = {
            let reach = reach as isize;
            (-reach..=reach)
                .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
                .filter_map(|(dx, dy)| {
                    let much = (edge + 0.5 - (dx as f32).hypot(dy as f32)).clamp(0.0, 1.0);
                    (much > 0.0).then_some((dx, dy, much))
                })
                .collect()
        };
        let mut rim = vec![0.0f32; w * h];
        for y in area.1..=area.3 {
            for x in area.0..=area.2 {
                let own = there(&self.pixels, x, y);
                if own == 0 {
                    continue;
                }
                // Inside, the neighbours do the same work.
                let inner = x > 0
                    && y > 0
                    && x + 1 < width
                    && y + 1 < height
                    && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .all(|&(x, y)| there(&self.pixels, x, y) == 255);
                if inner {
                    rim[(y - top) * w + x - left] = 1.0;
                    continue;
                }
                let own = f32::from(own) / 255.0;
                for &(dx, dy, much) in &brush {
                    let (tx, ty) = (x as isize + dx, y as isize + dy);
                    if tx >= left as isize
                        && ty >= top as isize
                        && tx < right as isize
                        && ty < bottom as isize
                    {
                        let to = &mut rim[(ty as usize - top) * w + tx as usize - left];
                        *to = to.max(own * much);
                    }
                }
            }
        }
        let mut soft = rim.clone();
        let blur = shadow.round().max(1.0) as usize;
        for _ in 0..2 {
            soft = blurred(&soft, w, h, blur);
        }
        let fall = (shadow * 0.8).round() as usize;
        for y in 0..h {
            for x in 0..w {
                let at = ((y + top) * width + x + left) * 4;
                let rim = rim[y * w + x];
                let under = if y >= fall {
                    soft[(y - fall) * w + x] * 0.42
                } else {
                    0.0
                };
                // Shadow, then the white over it, then what was drawn.
                let white = 255.0 * rim;
                let alpha = 255.0 * (rim + under * (1.0 - rim));
                let pixel = &mut self.pixels[at..at + 4];
                let keep = 1.0 - f32::from(pixel[3]) / 255.0;
                for (n, value) in pixel.iter_mut().enumerate() {
                    let below = if n == 3 { alpha } else { white };
                    *value = (f32::from(*value) + below * keep).round().min(255.0) as u8;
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

/// A box blur, across and then down.
fn blurred(from: &[f32], w: usize, h: usize, reach: usize) -> Vec<f32> {
    let part = 1.0 / (2 * reach + 1) as f32;
    let mut across = vec![0.0; w * h];
    for y in 0..h {
        let row = &from[y * w..(y + 1) * w];
        let mut sum: f32 = row[..reach.min(w)].iter().sum();
        for x in 0..w {
            sum += row.get(x + reach).copied().unwrap_or(0.0);
            across[y * w + x] = sum * part;
            if x >= reach {
                sum -= row[x - reach];
            }
        }
    }
    let mut down = vec![0.0; w * h];
    for x in 0..w {
        let at = |y: usize| across.get(y * w + x).copied().unwrap_or(0.0);
        let mut sum: f32 = (0..reach.min(h)).map(at).sum();
        for y in 0..h {
            sum += at(y + reach);
            down[y * w + x] = sum * part;
            if y >= reach {
                sum -= at(y - reach);
            }
        }
    }
    down
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot() -> Sprite {
        Sprite {
            width: 1,
            height: 1,
            fine: 1.0,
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
    fn a_sticker_has_a_white_edge_and_keeps_its_picture() {
        let mut canvas = Canvas::new(24, 24);
        canvas.draw(
            &dot(),
            Affine::at(10.0, 10.0).then(Affine::scale(4.0, 4.0)),
            1.0,
        );
        canvas.sticker(2.0, 2.0);
        let at = |x: usize, y: usize| {
            let at = (y * 24 + x) * 4;
            [
                canvas.pixels[at],
                canvas.pixels[at + 1],
                canvas.pixels[at + 2],
                canvas.pixels[at + 3],
            ]
        };
        assert_eq!(at(11, 11), [0, 0, 255, 255]);
        assert_eq!(at(9, 12), [255; 4]);
        let shadow = at(12, 17);
        assert!(shadow[3] > 0 && shadow[0] == 0, "{shadow:?}");
        assert_eq!(at(0, 0), [0; 4]);
    }

    #[test]
    fn affine_composition_applies_the_inner_one_first() {
        let both = Affine::at(10.0, 0.0).then(Affine::scale(2.0, 2.0));
        assert_eq!(both.apply(3.0, 1.0), (16.0, 2.0));
    }
}
