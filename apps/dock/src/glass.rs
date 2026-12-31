//! Liquid Glass: clear tiles that bend what is behind them at their edges.
//!
//! Windows' own backdrop brush only gives a heavy blur, so the glass is
//! computed here. The screen behind a surface is read once, when it opens;
//! each tile then blurs its middle lightly, bends the picture along its rounded
//! edge like a thick lens (a little more for blue than for red), and catches
//! light on its rim. Over a bright screen the glass is light and carries dark
//! text, over a dark one the other way round, so it always belongs to what is
//! behind it and is always readable.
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

/// A picture in linear light, `by` times smaller than the screen it shows.
#[derive(Clone)]
struct Small {
    width: usize,
    height: usize,
    by: usize,
    pixels: Vec<Pixel>,
}

/// What is behind the glass, in two blurred copies. A blurred picture needs
/// few pixels: they are kept small, which makes the glass many times cheaper.
#[derive(Clone)]
pub struct Backdrop {
    width: usize,
    height: usize,
    /// Barely softened: what the edges bend.
    near: Small,
    /// What shows through the middle.
    far: Small,
    /// Light glass, for dark text.
    light: bool,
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
    ensure!(w > 0 && h > 0 && w <= 16_384 && h <= 16_384, "empty area");
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: Every handle made here is released here, and the buffer holds
    // `w` by `h` pixels of 32 bits.
    let copied = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(
            memory,
            0,
            0,
            w,
            h,
            Some(screen),
            area.left,
            area.top,
            SRCCOPY,
        );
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
    ensure!(copied, "could not read the screen");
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

impl Small {
    /// Half the size: each pixel the mean of four.
    fn halved(&self) -> Self {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            let rows = [2 * y, (2 * y + 1).min(self.height - 1)];
            for x in 0..width {
                let columns = [2 * x, (2 * x + 1).min(self.width - 1)];
                let mut sum = [0.0f32; 3];
                for row in rows {
                    for column in columns {
                        let pixel = self.pixels[row * self.width + column];
                        for (total, value) in sum.iter_mut().zip(pixel) {
                            *total += value;
                        }
                    }
                }
                pixels.push(sum.map(|total| total * 0.25));
            }
        }
        Self {
            width,
            height,
            by: self.by * 2,
            pixels,
        }
    }

    /// `sigma` in pixels of the screen.
    fn blurred(self, sigma: f32) -> Self {
        let sigma = sigma / self.by as f32;
        Self {
            pixels: blur(&self.pixels, self.width, self.height, sigma),
            ..self
        }
    }

    /// The colour at a pixel of the screen.
    fn sample(&self, x: f32, y: f32) -> Pixel {
        let by = self.by as f32;
        let place = |at: f32, size: usize| {
            ((at + 0.5) / by - 0.5).clamp(0.0, (size as f32 - 1.001).max(0.0))
        };
        let (x, y) = (place(x, self.width), place(y, self.height));
        let (left, top) = (x as usize, y as usize);
        let (fx, fy) = (x - left as f32, y - top as f32);
        let right = (left + 1).min(self.width - 1);
        let below = (top + 1).min(self.height - 1);
        let at = |x: usize, y: usize| self.pixels[y * self.width + x];
        let (a, b, c, d) = (
            at(left, top),
            at(right, top),
            at(left, below),
            at(right, below),
        );
        std::array::from_fn(|i| {
            let upper = a[i] + (b[i] - a[i]) * fx;
            let lower = c[i] + (d[i] - c[i]) * fx;
            upper + (lower - upper) * fy
        })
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

    /// `bgrx` is what is behind the glass, top row first.
    pub fn new(bgrx: &[u8], width: usize, height: usize, scale: f32) -> Self {
        let mut table = [0.0; 256];
        for (value, entry) in table.iter_mut().enumerate() {
            *entry = to_linear(value as u8);
        }
        let half = Small {
            width,
            height,
            by: 1,
            pixels: bgrx
                .chunks_exact(4)
                .map(|p| [2, 1, 0].map(|channel: usize| table[usize::from(p[channel])]))
                .collect(),
        }
        .halved();
        Self {
            far: half.halved().blurred(FROST * scale),
            near: half.blurred(2.2 * scale),
            width,
            height,
            light: false,
        }
    }

    /// The same glass with `color` in it, from 0 (none) to 1 (nothing else).
    pub fn steeped(&self, color: [u8; 3], amount: f32) -> Self {
        let color = color.map(to_linear);
        let mix = |small: &Small| Small {
            pixels: small
                .pixels
                .iter()
                .map(|p| std::array::from_fn(|i| p[i] + (color[i] - p[i]) * amount))
                .collect(),
            ..*small
        };
        Self {
            near: mix(&self.near),
            far: mix(&self.far),
            ..*self
        }
    }

    /// Makes the glass of `tiles` light over a bright screen and dark over a
    /// dark one. One choice for all of them: they are read as one thing.
    pub fn adapt(&mut self, tiles: &[Tile]) {
        let (mut sum, mut count) = (0.0, 0.0f32);
        for tile in tiles {
            for row in 0..8 {
                for column in 0..8 {
                    let at =
                        |start: f32, size: f32, step: i32| start + size * (step as f32 + 0.5) / 8.0;
                    let color = self.far.sample(
                        at(tile.left, tile.width, column),
                        at(tile.top, tile.height, row),
                    );
                    // As the eye weighs it, not as light adds up.
                    sum += to_srgb(luminance(color)) * tile.width * tile.height;
                    count += tile.width * tile.height;
                }
            }
        }
        self.light = sum / count.max(1.0) > BRIGHT;
    }

    /// Whether what is on the glass has to be dark.
    pub fn light(&self) -> bool {
        self.light
    }

    /// In pixels.
    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// The picture of `tiles`, with their shadows, over nothing.
    pub fn render(&self, tiles: &[Tile], scale: f32) -> IconImage {
        let mut bgra = vec![0u8; self.width * self.height * 4];
        let draw = |first: usize, band: &mut [u8]| {
            for tile in tiles {
                self.shade(tile, scale, first, band);
            }
            for tile in tiles {
                self.fill(tile, scale, first, band);
            }
        };
        // Rows do not know of each other: a panel opens as soon as all cores
        // can make it, a small label on the one that asks.
        let hands = std::thread::available_parallelism().map_or(1, |count| count.get().min(6));
        if hands == 1 || self.width * self.height < 60_000 {
            draw(0, &mut bgra);
        } else {
            // Before the work is shared: the tables are made once.
            let _ = (srgb_table(), lens());
            let rows = self.height.div_ceil(hands);
            std::thread::scope(|scope| {
                for (at, band) in bgra.chunks_mut(rows * self.width * 4).enumerate() {
                    let draw = &draw;
                    scope.spawn(move || draw(at * rows, band));
                }
            });
        }
        IconImage {
            width: self.width as u32,
            height: self.height as u32,
            bgra,
        }
    }

    /// Puts `tiles` into glass already drawn, as drops standing out of it: a
    /// touch brighter, with a rim of their own.
    pub fn raise(&self, tiles: &[Tile], scale: f32, image: &mut IconImage) {
        let glow = if self.light { 0.34 } else { 0.10 };
        for tile in tiles {
            self.fill(tile, scale, 0, &mut image.bgra);
            let (columns, rows) = self.rows(tile, 0.0);
            for y in rows {
                for x in columns.clone() {
                    let (inside, ..) = tile.edge(x as f32 + 0.5, y as f32 + 0.5);
                    let cover = (inside + 0.5).clamp(0.0, 1.0) * glow;
                    let at = (y * self.width + x) * 4;
                    for value in &mut image.bgra[at..at + 3] {
                        *value += ((255 - *value) as f32 * cover) as u8;
                    }
                }
            }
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

    /// The part of `rows` that lies in a band of the picture from `first` on.
    fn within(&self, rows: std::ops::Range<usize>, first: usize, band: &[u8]) -> std::ops::Range<usize> {
        let end = first + band.len() / (self.width * 4);
        rows.start.max(first)..rows.end.min(end).max(rows.start.max(first))
    }

    /// A soft shadow that lifts the tile off a light window.
    fn shade(&self, tile: &Tile, scale: f32, first: usize, bgra: &mut [u8]) {
        let reach = 18.0 * scale;
        let strength = if self.light { 0.20 } else { 0.30 };
        let dropped = Tile {
            top: tile.top + 4.0 * scale,
            ..*tile
        };
        let (columns, rows) = self.rows(&dropped, reach);
        for y in self.within(rows, first, bgra) {
            for x in columns.clone() {
                let (distance, ..) = dropped.edge(x as f32 + 0.5, y as f32 + 0.5);
                let near = (1.0 + distance / reach).clamp(0.0, 1.0);
                let alpha = (near * near * strength * 255.0) as u8;
                let shadow = &mut bgra[((y - first) * self.width + x) * 4 + 3];
                *shadow = (*shadow).max(alpha);
            }
        }
    }

    fn fill(&self, tile: &Tile, scale: f32, first: usize, bgra: &mut [u8]) {
        let half = tile.width.min(tile.height) / 2.0;
        // The curved part of the glass, and how far it can throw a ray.
        let bevel = (17.0 * scale).min(half * 0.8);
        let throw = (34.0 * scale).min(half * 0.85);
        let line = 1.0 * scale;
        let srgb = srgb_table();
        let lens = lens();
        let (columns, rows) = self.rows(tile, 1.0);
        for y in self.within(rows, first, bgra) {
            // Brighter towards the top, as if lit from above.
            let fall = ((y as f32 - tile.top) / tile.height).clamp(0.0, 1.0);
            let sheen = (1.0 - fall) * (1.0 - fall) * if self.light { 0.16 } else { 0.055 };
            for x in columns.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (inside, nx, ny) = tile.edge(px, py);
                let cover = (inside + 0.5).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                // 1 at the edge, 0 where the glass is flat.
                let curve = (1.0 - inside.max(0.0) / bevel).clamp(0.0, 1.0);
                let mut color = [0.0f32; 3];
                if curve > 0.0 {
                    let bend = lens[(curve * (LENS_STEPS - 1) as f32) as usize] * throw;
                    // The rim is polished: the picture is sharp there.
                    let clear = CLEAR + (0.85 - CLEAR) * curve * curve;
                    for (channel, value) in color.iter_mut().enumerate() {
                        // Blue bends more than red: the thin fringe of real glass.
                        let bend = bend * (0.965 + 0.035 * channel as f32);
                        let (sx, sy) = (px - 0.5 - nx * bend, py - 0.5 - ny * bend);
                        let far = self.far.sample(sx, sy)[channel];
                        let near = self.near.sample(sx, sy)[channel];
                        *value = far + (near - far) * clear;
                    }
                } else {
                    let far = self.far.sample(px - 0.5, py - 0.5);
                    let near = self.near.sample(px - 0.5, py - 0.5);
                    color = std::array::from_fn(|i| far[i] + (near[i] - far[i]) * CLEAR);
                }
                let mut color = tone(color, self.light).map(|value| look_up(srgb, value));
                // Light from the upper left, and its way out opposite.
                let facing = (nx * -0.6 + ny * -0.8).clamp(-1.0, 1.0);
                let lit = if facing > 0.0 {
                    facing.powf(2.2)
                } else {
                    (-facing).powf(3.0) * 0.6
                };
                // Not a drawn line: light gathers there, softer than a pixel on
                // both sides, as on the wallpaper's own glass.
                let rim = (-((inside - line * 0.85) / (line * 0.62)).powi(2)).exp();
                let glow = curve.powi(4) * (0.04 + 0.13 * lit);
                let light = if self.light {
                    rim * (0.45 + 0.55 * lit) + glow * 1.6 + sheen
                } else {
                    rim * (0.07 + 0.46 * lit) + glow + sheen
                };
                for value in &mut color {
                    *value += (1.0 - *value) * light.min(1.0);
                }
                let place = ((y - first) * self.width + x) * 4;
                let under = f32::from(bgra[place + 3]) / 255.0;
                for (offset, channel) in [2usize, 1, 0].into_iter().enumerate() {
                    // Over nothing, or over the glass it stands in.
                    let below = f32::from(bgra[place + offset]) * (1.0 - cover);
                    bgra[place + offset] = (color[channel] * cover * 255.0 + below + 0.5) as u8;
                }
                let alpha = cover + under * (1.0 - cover);
                bgra[place + 3] = (alpha * 255.0 + 0.5) as u8;
            }
        }
    }
}

/// How soft the middle of the glass is, in logical pixels.
const FROST: f32 = 15.0;
/// How much of the sharp picture stays in the middle: enough to see that this
/// is glass, not a grey board, and too little to read through the text on it.
const CLEAR: f32 = 0.10;
/// Above this average brightness, from 0 to 1, the glass turns light.
const BRIGHT: f32 = 0.56;

const LENS_STEPS: usize = 256;

/// How far the edge of the glass throws a ray, from the flat part (first) to
/// the rim (last), 1 at most. The edge is a squircle, as on a polished drop,
/// and the ray follows Snell's law through glass of index 1.5.
fn lens() -> &'static [f32; LENS_STEPS] {
    static TABLE: std::sync::OnceLock<[f32; LENS_STEPS]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let throw = |step: usize| {
            let curve = (step as f32 / (LENS_STEPS - 1) as f32).min(0.985);
            let height = (1.0 - curve.powi(4)).powf(0.25);
            let slope = curve.powi(3) / height.powi(3);
            let falls = slope.atan();
            let bends = (falls.sin() / 1.5).asin();
            height * (falls - bends).tan()
        };
        let most = (0..LENS_STEPS).map(throw).fold(0.0, f32::max);
        // Past its peak it holds: a ray turning back would double the edge.
        let mut far = 0.0f32;
        std::array::from_fn(|step| {
            far = far.max(throw(step) / most);
            far
        })
    })
}

/// The brightest the dark glass gets, in linear light: white text on it keeps
/// a contrast of 4.5 to 1.
const BRIGHTEST: f32 = 0.15;
/// The darkest the light glass gets, for the same contrast with dark text.
const DARKEST: f32 = 0.46;

fn luminance(c: Pixel) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// `to_srgb` in steps too fine to see: it is asked for three times a pixel.
fn srgb_table() -> &'static [f32] {
    static TABLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=SRGB_STEPS)
            .map(|i| to_srgb(i as f32 / SRGB_STEPS as f32))
            .collect()
    })
}

const SRGB_STEPS: usize = 8192;

fn look_up(table: &[f32], value: f32) -> f32 {
    table[(value.clamp(0.0, 1.0) * SRGB_STEPS as f32 + 0.5) as usize]
}

/// The colour of the glass over `color`, both in linear light: richer, and
/// always clear of the colour of the text on it.
fn tone(color: Pixel, light: bool) -> Pixel {
    let y = luminance(color).max(0.0);
    if light {
        let kept = DARKEST + (1.0 - DARKEST) * y.min(1.0);
        let tinted = color.map(|value| (kept + (value - y) * 0.9).clamp(0.0, 1.0));
        // Cutting off what is too bright also darkens it a little.
        let lift = (DARKEST - luminance(tinted)).max(0.0);
        return tinted.map(|value| (value + lift * 1.3).min(1.0));
    }
    // Grows like the background in the dark, and levels off below the limit.
    let base = 0.014;
    let room = BRIGHTEST - base;
    let kept = y / (1.0 + y * (1.0 / room - 1.0));
    let rich = color.map(|value| (y + (value - y) * 1.65).max(0.0));
    let by = kept / y.max(1e-4);
    let lifted = rich.map(|value| value * by + base);
    // Saturated colours can still end up above the limit.
    let over = (luminance(lifted) / BRIGHTEST).max(1.0);
    lifted.map(|value| value / over)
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
    fn text_stays_readable_over_any_background() {
        for red in (0..=255).step_by(51) {
            for green in (0..=255).step_by(51) {
                for blue in (0..=255).step_by(51) {
                    let c = [red, green, blue].map(|v| to_linear(v as u8));
                    for light in [false, true] {
                        let shown = tone(c, light)
                            .map(|v| to_linear((look_up(srgb_table(), v) * 255.0).round() as u8));
                        let y = luminance(shown);
                        // Dark text is black at 86 %, so a little of the glass
                        // shows through it.
                        let contrast = if light {
                            (y + 0.05) / (to_linear((to_srgb(y) * 0.14 * 255.0) as u8) + 0.05)
                        } else {
                            1.05 / (y + 0.05)
                        };
                        assert!(contrast >= 4.5, "{red},{green},{blue} {light}: {contrast}");
                    }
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
        let plain = to_srgb(tone(straight.near.sample(22.0, 45.0), false)[1]) * 255.0;
        assert!(f32::from(green(22)) > plain + 25.0);
        assert!(green(60) > 90);
    }

    /// How long the glass of a wide Alt+Tab takes: `--ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn the_glass_of_a_wide_switcher_is_quick() {
        let (width, height) = (1400usize, 520usize);
        let pixels: Vec<u8> = (0..width * height * 4)
            .map(|i| (i * 31 % 251) as u8)
            .collect();
        let tile = Tile {
            left: 50.0,
            top: 50.0,
            width: 1300.0,
            height: 210.0,
            radius: 42.0,
        };
        let under = Tile {
            top: 278.0,
            left: 400.0,
            width: 600.0,
            ..tile
        };
        let start = std::time::Instant::now();
        let glass = Backdrop::new(&pixels, width, height, 1.25);
        let read = start.elapsed();
        let image = glass.render(&[tile, under], 1.25);
        println!("blur {read:?}, all {:?}", start.elapsed());
        assert_eq!(image.width as usize, width);
    }

    #[test]
    fn the_glass_follows_the_screen_behind_it() {
        for (value, light) in [([250u8; 4], true), ([30; 4], false)] {
            let mut glass = flat(value);
            glass.adapt(&[TILE]);
            assert_eq!(glass.light(), light);
        }
    }

    #[test]
    fn edge_distance_and_direction() {
        assert_eq!(TILE.edge(60.0, 45.0).0, 30.0);
        let (inside, nx, ny) = TILE.edge(20.0, 45.0);
        assert!(inside.abs() < 0.01 && nx == -1.0 && ny.abs() < 0.01);
        assert!(TILE.edge(20.0, 15.0).0 < -5.0);
    }

    #[test]
    fn many_hands_make_the_same_glass() {
        let (width, height) = (420, 300);
        let bgrx: Vec<u8> = (0..width * height)
            .flat_map(|at| [(at % 251) as u8, (at / width) as u8, 90, 255])
            .collect();
        let glass = Backdrop::new(&bgrx, width, height, 1.0);
        let tiles = [
            Tile { left: 20.0, top: 20.0, width: 180.0, height: 250.0, radius: 32.0 },
            Tile { left: 210.0, top: 60.0, width: 190.0, height: 76.0, radius: 38.0 },
        ];
        let shared = glass.render(&tiles, 1.0).bgra;
        let mut alone = vec![0; width * height * 4];
        for tile in &tiles {
            glass.shade(tile, 1.0, 0, &mut alone);
        }
        for tile in &tiles {
            glass.fill(tile, 1.0, 0, &mut alone);
        }
        assert!(shared == alone);
    }
}
