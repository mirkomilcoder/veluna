//! Liquid Glass: clear tiles that bend what is behind them at their edges.
//!
//! Windows' own backdrop brush only gives a heavy blur, so the glass is
//! computed here. The screen behind a surface is read once, when it opens;
//! each tile then blurs its middle lightly, bends the picture along its rounded
//! edge like a thick lens (a little more for blue than for red), keeps bright
//! backgrounds dark enough for white text, and catches light on its rim.
//!
//! It is plain arithmetic on a small picture, done when a surface is drawn and
//! never per frame, so it works the same on every PC.

use anyhow::{Result, ensure};
use veluna_shell::icons::IconImage;
use windows::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    },
};

type Pixel = [f32; 3];

/// A picture in linear light, with its two blurred copies.
pub struct Backdrop {
    width: usize,
    height: usize,
    /// Barely softened: what the edges bend.
    near: Vec<Pixel>,
    /// What shows through the middle.
    far: Vec<Pixel>,
}

/// A rounded rectangle of glass, in pixels of its backdrop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

fn to_linear(value: u8) -> f32 {
    let v = f32::from(value) / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(value: f32) -> f32 {
    let v = value.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// The screen inside `area`, top row first, as BGRX. Parts off the screen are
/// black.
fn read_screen(area: RECT) -> Result<Vec<u8>> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    ensure!(w > 0 && h > 0 && w <= 16_384 && h <= 16_384, "área vacía");
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: Every handle made here is released here, and the buffer holds
    // `w` by `h` pixels of 32 bits.
    let copied = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY);
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.is_ok() && rows == h
    };
    ensure!(copied, "no se pudo leer la pantalla");
    Ok(pixels)
}

/// Three box passes: close to a Gaussian of the same deviation.
fn blur(source: &[Pixel], width: usize, height: usize, sigma: f32) -> Vec<Pixel> {
    let radius = ((sigma * sigma * 4.0 + 1.0).sqrt() / 2.0 - 0.5).round() as usize;
    let mut picture = source.to_vec();
    if radius == 0 {
        return picture;
    }
    let mut turned = vec![[0.0; 3]; picture.len()];
    for _ in 0..3 {
        // Rows into columns, twice: both directions with one loop.
        blur_rows(&picture, &mut turned, width, height, radius);
        blur_rows(&turned, &mut picture, height, width, radius);
    }
    picture
}

/// Averages each row over `radius` on both sides, and writes it as a column.
fn blur_rows(from: &[Pixel], to: &mut [Pixel], width: usize, height: usize, radius: usize) {
    let share = 1.0 / (2 * radius + 1) as f32;
    for (y, row) in from.chunks_exact(width).enumerate() {
        let at = |x: isize| row[x.clamp(0, width as isize - 1) as usize];
        let mut sum = [0.0f32; 3];
        for x in -(radius as isize)..=radius as isize {
            let p = at(x);
            for (s, v) in sum.iter_mut().zip(p) {
                *s += v;
            }
        }
        for x in 0..width {
            to[x * height + y] = sum.map(|s| s * share);
            let (add, drop) = (
                at(x as isize + radius as isize + 1),
                at(x as isize - radius as isize),
            );
            for channel in 0..3 {
                sum[channel] += add[channel] - drop[channel];
            }
        }
    }
}

impl Backdrop {
    /// Reads what is on screen inside `area` now.
    pub fn capture(area: RECT, scale: f32) -> Result<Self> {
        let pixels = read_screen(area)?;
        Ok(Self::new(
            &pixels,
            (area.right - area.left) as usize,
            (area.bottom - area.top) as usize,
            scale,
        ))
    }

    fn new(bgrx: &[u8], width: usize, height: usize, scale: f32) -> Self {
        let mut table = [0.0; 256];
        for (value, entry) in table.iter_mut().enumerate() {
            *entry = to_linear(value as u8);
        }
        let picture: Vec<Pixel> = bgrx
            .chunks_exact(4)
            .map(|p| [2, 1, 0].map(|channel: usize| table[usize::from(p[channel])]))
            .collect();
        Self {
            near: blur(&picture, width, height, 1.6 * scale),
            far: blur(&picture, width, height, 9.0 * scale),
            width,
            height,
        }
    }

    fn sample(&self, picture: &[Pixel], x: f32, y: f32, channel: usize) -> f32 {
        let x = x.clamp(0.0, self.width as f32 - 1.001);
        let y = y.clamp(0.0, self.height as f32 - 1.001);
        let (left, top) = (x as usize, y as usize);
        let (fx, fy) = (x - left as f32, y - top as f32);
        let right = (left + 1).min(self.width - 1);
        let below = (top + 1).min(self.height - 1);
        let at = |x: usize, y: usize| picture[y * self.width + x][channel];
        let upper = at(left, top) * (1.0 - fx) + at(right, top) * fx;
        let lower = at(left, below) * (1.0 - fx) + at(right, below) * fx;
        upper * (1.0 - fy) + lower * fy
    }

    /// In pixels.
    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// The picture of `tiles`, with their shadows, over nothing.
    pub fn render(&self, tiles: &[Tile], scale: f32) -> IconImage {
        let mut bgra = vec![0u8; self.width * self.height * 4];
        for tile in tiles {
            self.shade(tile, scale, &mut bgra);
        }
        for tile in tiles {
            self.fill(tile, scale, &mut bgra);
        }
        IconImage {
            width: self.width as u32,
            height: self.height as u32,
            bgra,
        }
    }

    fn rows(&self, tile: &Tile, margin: f32) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let span = |from: f32, to: f32, size: usize| {
            (from.floor().max(0.0) as usize).min(size)..(to.ceil().max(0.0) as usize).min(size)
        };
        (
            span(
                tile.left - margin,
                tile.left + tile.width + margin,
                self.width,
            ),
            span(
                tile.top - margin,
                tile.top + tile.height + margin,
                self.height,
            ),
        )
    }

    /// A soft shadow that lifts the tile off a light window.
    fn shade(&self, tile: &Tile, scale: f32, bgra: &mut [u8]) {
        let reach = 16.0 * scale;
        let dropped = Tile {
            top: tile.top + 3.0 * scale,
            ..*tile
        };
        let (columns, rows) = self.rows(&dropped, reach);
        for y in rows {
            for x in columns.clone() {
                let (distance, ..) = dropped.edge(x as f32 + 0.5, y as f32 + 0.5);
                let near = (1.0 + distance / reach).clamp(0.0, 1.0);
                let alpha = (near * near * 0.26 * 255.0) as u8;
                let shadow = &mut bgra[(y * self.width + x) * 4 + 3];
                *shadow = (*shadow).max(alpha);
            }
        }
    }

    fn fill(&self, tile: &Tile, scale: f32, bgra: &mut [u8]) {
        let half = tile.width.min(tile.height) / 2.0;
        // The curved part of the glass, and how far it can throw a ray.
        let bevel = (15.0 * scale).min(half * 0.72);
        let throw = 26.0 * scale;
        let line = 1.15 * scale;
        let (columns, rows) = self.rows(tile, 1.0);
        for y in rows {
            for x in columns.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (inside, nx, ny) = tile.edge(px, py);
                let cover = (inside + 0.5).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                // 1 at the edge, 0 where the glass is flat.
                let curve = (1.0 - inside.max(0.0) / bevel).clamp(0.0, 1.0);
                let bend = curve * curve * curve * throw;
                let sharp = (curve * 1.6).min(1.0);
                let mut color = [0.0f32; 3];
                for (channel, value) in color.iter_mut().enumerate() {
                    // Blue bends more than red: the thin fringe of real glass.
                    let bend = bend * (0.93 + 0.07 * channel as f32);
                    let (sx, sy) = (px - 0.5 - nx * bend, py - 0.5 - ny * bend);
                    let far = self.sample(&self.far, sx, sy, channel);
                    *value = if sharp > 0.0 {
                        let near = self.sample(&self.near, sx, sy, channel);
                        far + (near - far) * sharp * 0.75
                    } else {
                        far
                    };
                }
                let mut color = tone(color);
                // Light from the upper left, and its way out opposite.
                let facing = (nx * -0.6 + ny * -0.8).clamp(-1.0, 1.0);
                let lit = if facing > 0.0 {
                    facing.powf(1.6)
                } else {
                    (-facing).powf(2.2) * 0.75
                };
                let rim = (1.0 - (inside - line * 0.5).abs() / line).clamp(0.0, 1.0);
                let glow = curve.powi(5) * (0.05 + 0.10 * lit);
                let light = rim * (0.13 + 0.62 * lit) + glow;
                for value in &mut color {
                    *value += (1.0 - *value) * light.min(1.0);
                }
                let place = (y * self.width + x) * 4;
                let under = f32::from(bgra[place + 3]) / 255.0;
                for (offset, channel) in [2usize, 1, 0].into_iter().enumerate() {
                    bgra[place + offset] = (color[channel] * cover * 255.0 + 0.5) as u8;
                }
                let alpha = cover + under * (1.0 - cover);
                bgra[place + 3] = (alpha * 255.0 + 0.5) as u8;
            }
        }
    }
}

/// The brightest the glass gets, in linear light: white text on it keeps a
/// contrast of 4.5 to 1.
const BRIGHTEST: f32 = 0.175;

/// The colour of the glass over `color` (linear light), as sRGB from 0 to 1:
/// richer, never too bright for white text and never quite black.
fn tone(color: Pixel) -> Pixel {
    let light = |c: Pixel| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let y = light(color).max(0.0);
    // Grows like the background in the dark, and levels off below the limit.
    let room = BRIGHTEST - 0.012;
    let kept = y / (1.0 + y * (1.0 / room - 1.0));
    let rich = color.map(|value| (y + (value - y) * 1.35).max(0.0));
    let by = kept / y.max(1e-4);
    let lifted = rich.map(|value| value * by + 0.012);
    // Saturated colours can still end up above the limit.
    let over = (light(lifted) / BRIGHTEST).max(1.0);
    lifted.map(|value| to_srgb(value / over))
}

impl Tile {
    /// How far inside the tile a point is (negative outside), and the outward
    /// direction of the nearest edge.
    fn edge(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let (hw, hh) = (self.width / 2.0, self.height / 2.0);
        let radius = self.radius.min(hw).min(hh);
        let (cx, cy) = (x - self.left - hw, y - self.top - hh);
        let (qx, qy) = (cx.abs() - hw + radius, cy.abs() - hh + radius);
        let (sx, sy) = (
            if cx < 0.0 { -1.0 } else { 1.0 },
            if cy < 0.0 { -1.0 } else { 1.0 },
        );
        if qx > 0.0 && qy > 0.0 {
            let length = (qx * qx + qy * qy).sqrt().max(1e-4);
            (radius - length, qx / length * sx, qy / length * sy)
        } else if qx > qy {
            (radius - qx, sx, 0.0)
        } else {
            (radius - qy, 0.0, sy)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(value: [u8; 4]) -> Backdrop {
        Backdrop::new(&value.repeat(120 * 90), 120, 90, 1.0)
    }

    const TILE: Tile = Tile {
        left: 20.0,
        top: 15.0,
        width: 80.0,
        height: 60.0,
        radius: 30.0,
    };

    #[test]
    fn white_text_stays_readable_over_any_background() {
        for red in (0..=255).step_by(51) {
            for green in (0..=255).step_by(51) {
                for blue in (0..=255).step_by(51) {
                    let c = [red, green, blue].map(|v| to_linear(v as u8));
                    let shown = tone(c).map(|v| to_linear((v * 255.0).round() as u8));
                    let y = 0.2126 * shown[0] + 0.7152 * shown[1] + 0.0722 * shown[2];
                    let contrast = 1.05 / (y + 0.05);
                    assert!(contrast >= 4.5, "{red},{green},{blue}: {contrast}");
                }
            }
        }
    }

    #[test]
    fn glass_covers_its_shape_and_nothing_else() {
        let image = flat([200, 120, 40, 0]).render(&[TILE], 1.0);
        let alpha = |x: usize, y: usize| image.bgra[(y * 120 + x) * 4 + 3];
        assert_eq!(alpha(60, 45), 255);
        assert_eq!(alpha(0, 0), 0);
        // The rounded corner is outside: only its shadow.
        assert!(alpha(22, 17) < 90);
        // Premultiplied: no colour is brighter than its alpha.
        assert!(
            image
                .bgra
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|&v| v <= p[3]))
        );
    }

    #[test]
    fn edges_bend_the_picture_and_the_middle_does_not() {
        // Dark left half, bright right half, split inside the left bevel.
        let mut pixels = Vec::new();
        for _ in 0..90 {
            for x in 0..120 {
                pixels.extend(if x < 28 { [0u8; 4] } else { [255; 4] });
            }
        }
        let image = Backdrop::new(&pixels, 120, 90, 1.0).render(&[TILE], 1.0);
        let green = |x: usize| image.bgra[(45 * 120 + x) * 4 + 1];
        // Unbent it would be dark here; the lens shows what is further in.
        let straight = Backdrop::new(&pixels, 120, 90, 1.0);
        let plain = tone([straight.sample(&straight.near, 22.0, 45.0, 1); 3])[1] * 255.0;
        assert!(f32::from(green(22)) > plain + 25.0);
        assert!(green(60) > 90);
    }

    #[test]
    fn edge_distance_and_direction() {
        assert_eq!(TILE.edge(60.0, 45.0).0, 30.0);
        let (inside, nx, ny) = TILE.edge(20.0, 45.0);
        assert!(inside.abs() < 0.01 && nx == -1.0 && ny.abs() < 0.01);
        assert!(TILE.edge(20.0, 15.0).0 < -5.0);
    }
}
