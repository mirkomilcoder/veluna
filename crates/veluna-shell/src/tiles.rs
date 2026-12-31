//! Every Dock icon on the same rounded tile, as macOS draws its apps (#195).
//!
//! An icon is measured once (`Glyph::measure`) and composed with its tile
//! into one premultiplied image at the size the Dock draws it (`compose`).
//! The Dock shows that image as any other icon: nothing is drawn per frame,
//! and turning tiles off shows the original pixels again.
//!
//! As on macOS, art in one color becomes a white glyph on a vivid tile of
//! that color (Mail, Messages), and any other art keeps its colors on a white
//! tile (Safari, Photos). Each tile is lit from above and casts a soft shadow.
//!
//! Glass tiles (`Style::Glass`) have no color of their own: the image is only
//! what the light does on clear glass, and what is behind it shows through.
//! The art is never repainted on them; the glass turns milky under black art
//! and smoky under white art instead, so that both stay legible.

use crate::icons::IconImage;

/// The tile's default margin, as a fraction of the icon; the Start tile matches
/// it while tiles are on at 100%.
pub const INSET: f32 = 0.05;
/// Outer margin at the smallest tile scale (`75%`): a compact, airy squircle.
const INSET_COMPACT: f32 = 0.13;
/// Outer margin at the largest tile scale (`125%`): a fuller squircle that
/// still leaves room for anti-aliasing and a subtle drop shadow.
const INSET_FULL: f32 = 0.02;
/// The art's longer side on its tile at 100%: a white glyph, then art in color.
const GLYPH_ART: f32 = 0.62;
const COLOR_ART: f32 = 0.78;

/// Normalized scale offset in `-1.0..=1.0` around `100%` (`75..=125`).
fn scale_offset(scale_percent: u32) -> f32 {
    let clamped = scale_percent.clamp(
        veluna_config::ICON_TILE_SCALE_RANGE.0,
        veluna_config::ICON_TILE_SCALE_RANGE.1,
    );
    (clamped as f32 - veluna_config::DEFAULT_ICON_TILE_SCALE as f32) / 25.0
}

/// The tile's outer margin as a fraction of the icon slot for `scale_percent`
/// (`75..=125`). Equals [`INSET`] at `100%`.
#[must_use]
pub fn inset_for(scale_percent: u32) -> f32 {
    let t = scale_offset(scale_percent);
    if t <= 0.0 {
        INSET + (-t) * (INSET_COMPACT - INSET)
    } else {
        INSET - t * (INSET - INSET_FULL)
    }
}

/// Inner artwork multiplier around `1.0` for `scale_percent` (`75..=125`).
#[must_use]
pub fn inner_art_factor(scale_percent: u32) -> f32 {
    1.0 + 0.10 * scale_offset(scale_percent)
}

/// The art's longer side as a fraction of the squircle tile for `scale_percent`.
/// Equals `GLYPH_ART` / `COLOR_ART` at `100%` and stays strictly inside the
/// rounded corners up to `125%`.
#[must_use]
pub fn art_fraction_for(scale_percent: u32, white_glyph: bool) -> f32 {
    let base = if white_glyph { GLYPH_ART } else { COLOR_ART };
    (base * inner_art_factor(scale_percent)).clamp(0.55, 0.84)
}
/// Below this opacity a pixel is a shadow or a glow, not the art's outline.
const OUTLINE_ALPHA: u8 = 64;
/// Colors are read from at most this many samples along each side.
const SAMPLES: usize = 64;
const HUE_BUCKETS: usize = 36;

/// The colors an app's menu offers, in its order (`Strings::tile_colors`).
pub const PALETTE: [[u8; 3]; 10] = [
    [0xff, 0xff, 0xff],
    [0x3a, 0x3a, 0x3c],
    [0xff, 0x45, 0x3a],
    [0xff, 0x9f, 0x0a],
    [0xff, 0xd6, 0x0a],
    [0x30, 0xd1, 0x58],
    [0x40, 0xc8, 0xe0],
    [0x0a, 0x84, 0xff],
    [0xbf, 0x5a, 0xf2],
    [0xff, 0x37, 0x5f],
];

/// What the tiles are made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// White and vivid tiles, lit from above.
    #[default]
    Light,
    /// Near black tiles; a one color art keeps that color on them.
    Dark,
    /// Glass of this sRGB color, with the art in light shades of it.
    Tinted([u8; 3]),
    /// Clear glass over what is behind it, with the art as it is.
    Glass,
}

impl Style {
    /// The tiles the settings ask for.
    pub fn of(config: &veluna_config::Config) -> Self {
        match config.icon_tile_style {
            veluna_config::IconTileStyle::Light => Self::Light,
            veluna_config::IconTileStyle::Dark => Self::Dark,
            veluna_config::IconTileStyle::Glass => Self::Glass,
            veluna_config::IconTileStyle::Tinted => Self::Tinted(
                hex(&config.icon_tint)
                    .or_else(crate::system::accent_color)
                    .unwrap_or([10, 132, 255]),
            ),
        }
    }
}

/// `#rrggbb` as red, green and blue.
fn hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// How much of what is behind a glass tile it hides.
const GLASS: f32 = 0.55;

/// What the tile reads from an icon's art.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// The art's outline in the source image: left, top, right, bottom
    /// (exclusive), shadows left out.
    bounds: [u32; 4],
    /// The art is a tile of its own: it is cut to the Dock's tile instead of
    /// being put on one, so it never looks framed twice.
    tiled: bool,
    /// The art is drawn in one color (and white): its hue, for a white glyph
    /// on a tile of that color.
    single: Option<Hue>,
    /// The art is all but white, so it needs a dark tile to be seen.
    pale: bool,
    /// The color along the art's border, under art that is a tile.
    edge: [u8; 3],
}

/// A color in OKLCh: its angle, chroma and lightness.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hue {
    angle: f32,
    chroma: f32,
    lightness: f32,
}

impl Glyph {
    /// `None` for an empty (fully transparent) image.
    pub fn measure(image: &IconImage) -> Option<Self> {
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 || image.bgra.len() < width * height * 4 {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        for (y, row) in image.bgra.chunks_exact(width * 4).take(height).enumerate() {
            let pixels = row.as_chunks::<4>().0;
            let visible = |pixel: &[u8; 4]| pixel[3] >= OUTLINE_ALPHA;
            let Some(first) = pixels.iter().position(visible) else {
                continue;
            };
            let last = pixels.iter().rposition(visible).unwrap_or(first);
            left = left.min(first);
            right = right.max(last + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
        if left >= right || top >= bottom {
            return None;
        }
        let (art_width, art_height) = (right - left, bottom - top);
        // Colors from a grid of samples: plenty for an average, and the same
        // work whatever the icon's size.
        let step = (art_width.max(art_height) / SAMPLES).max(1);
        let band = (art_width.min(art_height) / 24).max(step);
        let (mut sampled, mut opaque) = (0usize, 0usize);
        let (mut total, mut chromatic, mut dark) = (0.0f32, 0.0f32, 0.0f32);
        let mut white = 0.0f32;
        let mut hues = [[0.0f32; 4]; HUE_BUCKETS];
        let (mut edge, mut edge_weight) = ([0.0f32; 3], 0.0f32);
        for y in (top..bottom).step_by(step) {
            for x in (left..right).step_by(step) {
                let pixel = image.bgra[(y * width + x) * 4..].first_chunk::<4>()?;
                sampled += 1;
                if pixel[3] >= 200 {
                    opaque += 1;
                }
                if pixel[3] < 128 {
                    continue;
                }
                let cover = f32::from(pixel[3]) / 255.0;
                let (straight, [lightness, a, b]) = pixel_lab(pixel);
                total += cover;
                if lightness > 0.85 && a.hypot(b) <= 0.05 {
                    white += cover;
                }
                if a.hypot(b) > 0.05 {
                    chromatic += cover;
                    let angle = b.atan2(a).rem_euclid(std::f32::consts::TAU);
                    let bucket = (angle / std::f32::consts::TAU * HUE_BUCKETS as f32) as usize;
                    let sums = &mut hues[bucket % HUE_BUCKETS];
                    sums[0] += cover;
                    for (sum, value) in sums[1..].iter_mut().zip([a, b, lightness]) {
                        *sum += value * cover;
                    }
                } else if lightness < 0.4 {
                    dark += cover;
                }
                if x < left + band || x + band >= right || y < top + band || y + band >= bottom {
                    for (sum, value) in edge.iter_mut().zip(straight) {
                        *sum += value * cover;
                    }
                    edge_weight += cover;
                }
            }
        }
        let side = width.min(height) as f32;
        let aspect = art_width as f32 / art_height as f32;
        let tiled = opaque as f32 >= sampled as f32 * 0.88
            && (0.92..=1.08).contains(&aspect)
            && art_width.min(art_height) as f32 >= side * 0.6;
        // The strongest hue with its neighbors, 50° of the color wheel.
        let window = (0..HUE_BUCKETS)
            .map(|at| {
                let mut sum = [0.0f32; 4];
                for offset in [HUE_BUCKETS - 2, HUE_BUCKETS - 1, 0, 1, 2] {
                    for (total, value) in sum.iter_mut().zip(hues[(at + offset) % HUE_BUCKETS]) {
                        *total += value;
                    }
                }
                sum
            })
            .max_by(|a, b| a[0].total_cmp(&b[0]));
        let single = window
            .filter(|sum| {
                !tiled
                    && chromatic >= total * 0.5
                    && sum[0] >= chromatic * 0.85
                    && dark < total * 0.08
            })
            .map(|[weight, a, b, lightness]| Hue {
                angle: b.atan2(a),
                chroma: (a / weight).hypot(b / weight),
                lightness: lightness / weight,
            })
            // Pale art (a yellow note) would barely show in white on its
            // color: it keeps its colors on a white tile.
            .filter(|hue| hue.lightness <= 0.8);
        let edge = if edge_weight > 0.0 {
            edge.map(|sum| to_byte(sum / edge_weight))
        } else {
            [0x80; 3]
        };
        Some(Self {
            bounds: [left, top, right, bottom].map(|value| value as u32),
            tiled,
            single,
            pale: !tiled && white >= total * 0.9,
            edge,
        })
    }
}

/// A tile's colors (OKLab), lighter at the top.
#[derive(Clone, Copy, Debug)]
struct Plate {
    top: [f32; 3],
    bottom: [f32; 3],
}

impl Plate {
    /// macOS's white tile.
    const WHITE: Self = Self {
        top: [1.0, 0.0, 0.0],
        bottom: [0.925, 0.0, -0.004],
    };

    /// The tile of the dark style, in OKLab.
    const DARK: Self = Self {
        top: [0.35, 0.001, -0.008],
        bottom: [0.21, 0.001, -0.006],
    };

    /// The tile the art gets when the user chose none.
    fn automatic(glyph: &Glyph) -> Self {
        if glyph.tiled {
            let flat = oklab(glyph.edge.map(|c| f32::from(c) / 255.0));
            return Self {
                top: flat,
                bottom: flat,
            };
        }
        if glyph.pale {
            return Self::DARK;
        }
        let Some(hue) = glyph.single else {
            return Self::WHITE;
        };
        // Vivid, and dark enough for a white glyph.
        let middle = (hue.lightness + 0.04).clamp(0.6, 0.72);
        let chroma = (hue.chroma * 1.2).clamp(0.12, 0.22);
        Self {
            top: in_gamut(middle + 0.09, chroma, hue.angle),
            bottom: in_gamut(middle - 0.07, chroma, hue.angle),
        }
    }

    /// A color the user chose, lit as the automatic ones.
    fn chosen(color: [u8; 3]) -> Self {
        let [lightness, a, b] = oklab(color.map(|c| f32::from(c) / 255.0));
        if lightness > 0.97 {
            return Self::WHITE;
        }
        Self {
            top: [(lightness + 0.07).min(1.0), a, b],
            bottom: [(lightness - 0.06).max(0.0), a, b],
        }
    }

    /// Light enough that art keeps its colors on it, and needs a hairline
    /// to stand out on a light Dock.
    fn light(&self) -> bool {
        (self.top[0] + self.bottom[0]) / 2.0 > 0.8
    }
}

/// `image` on its tile, `side` pixels square, premultiplied: on the color
/// `chosen`, or on the one taken from the art when `None`.
pub fn compose(
    image: &IconImage,
    glyph: &Glyph,
    side: u32,
    chosen: Option<[u8; 3]>,
    style: Style,
) -> IconImage {
    compose_scaled(
        image,
        glyph,
        side,
        chosen,
        style,
        veluna_config::DEFAULT_ICON_TILE_SCALE,
    )
}

/// Like [`compose`], adjusting the squircle's outer margin and inner artwork
/// proportion within the fixed `side × side` slot according to `scale_percent`
/// (`75..=125`, `100` = default).
pub fn compose_scaled(
    image: &IconImage,
    glyph: &Glyph,
    side: u32,
    chosen: Option<[u8; 3]>,
    style: Style,
    scale_percent: u32,
) -> IconImage {
    let plate = match (chosen, style) {
        (Some(color), _) => Plate::chosen(color),
        (None, Style::Light) => Plate::automatic(glyph),
        (None, Style::Dark) => Plate::DARK,
        (None, Style::Tinted(tint)) => Plate::chosen(tint),
        // Unused: clear glass has no color.
        (None, Style::Glass) => Plate::WHITE,
    };
    // A color picked by hand is shown as picked, whatever the style.
    let style = if chosen.is_some() {
        Style::Light
    } else {
        style
    };
    let white = glyph
        .single
        .filter(|_| style == Style::Light && !plate.light());
    let size = side as f32;
    let inset = inset_for(scale_percent);
    let tile = size * (1.0 - 2.0 * inset);
    let [left, top, right, bottom] = glyph.bounds;
    let (art_width, art_height) = ((right - left) as f32, (bottom - top) as f32);
    let scale = if glyph.tiled {
        tile / art_width.min(art_height)
    } else {
        let mut fraction = art_fraction_for(scale_percent, white.is_some());
        if style == Style::Glass {
            // More glass around the art, so that the picture behind is seen.
            fraction *= 0.93;
        }
        tile * fraction / art_width.max(art_height)
    };
    let width = ((art_width * scale).round() as usize).max(1);
    let height = ((art_height * scale).round() as usize).max(1);
    let mut pixels = resize(image, glyph, width, height);
    if let Some(hue) = white {
        whiten(&mut pixels, hue);
    }
    match style {
        Style::Light => {}
        Style::Dark => darken(&mut pixels, width, glyph.tiled),
        Style::Tinted(tint) => tinten(&mut pixels, width, glyph.tiled, tint),
        Style::Glass => {}
    }
    let clear = (style == Style::Glass).then(|| Clear::under(&mut pixels, width, glyph.tiled));
    let art = Art {
        pixels,
        width,
        height,
        // Centered on whole pixels, so the art stays sharp.
        left: (side as i64 - width as i64) / 2,
        top: (side as i64 - height as i64) / 2,
    };
    if let Some(clear) = clear {
        return clear.paint(side, &Tile::new(size, tile), &art);
    }
    let glass = matches!(style, Style::Tinted(_));
    paint(side, Tile::new(size, tile), plate, Some(&art), true, glass)
}

/// What a clear glass tile is like under its art.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clear {
    /// Lets nearly everything through.
    Water,
    /// White enough for black art.
    Milk,
    /// Dark enough for white art.
    Smoke,
    /// The art is a tile of its own and covers the glass; only light falls
    /// on it.
    Covered,
}

impl Clear {
    /// The glass for `pixels`. Art on a flat gray, black or white tile leaves
    /// that tile and stands on the glass; a colored one is the app's own look
    /// and stays.
    fn under(pixels: &mut [[f32; 4]], width: usize, tiled: bool) -> Self {
        if tiled {
            let Some(back) = background(pixels, width).filter(|&back| saturation(back) < 0.22)
            else {
                return Self::Covered;
            };
            repaint(pixels, |colour, alpha| {
                let part = drawn(colour, back);
                let own = std::array::from_fn(|i| {
                    ((colour[i] - back[i] * (1.0 - part)) / part.max(0.25)).clamp(0.0, 1.0)
                });
                (own, alpha * part)
            });
        }
        let (mut all, mut black, mut white) = (0.0, 0.0, 0.0);
        for (colour, alpha) in pixels.iter().map(|&p| straight(p)) {
            if alpha > 0.5 {
                all += 1.0;
                black += f32::from(luma(colour) < 0.24);
                white += f32::from(luma(colour) > 0.86);
            }
        }
        if black > all * 0.55 {
            Self::Milk
        } else if white > all * 0.7 {
            Self::Smoke
        } else {
            Self::Water
        }
    }

    /// The glass itself: its gray and how much it hides, at the top and at
    /// the bottom.
    fn body(self) -> (f32, f32, f32) {
        match self {
            Self::Water => (1.0, 0.17, 0.06),
            Self::Milk => (1.0, 0.70, 0.58),
            Self::Smoke => (0.05, 0.26, 0.36),
            Self::Covered => (1.0, 0.0, 0.0),
        }
    }

    /// `art` on the glass: light gathers along the edge, brightest where it
    /// faces the lamp at the upper left and where it leaves at the lower right.
    fn paint(self, side: u32, shape: &Tile, art: &Art) -> IconImage {
        let size = side as f32;
        let (gray, upper, lower) = self.body();
        let rim = (size / 64.0).max(1.0);
        let bevel = size * 0.075;
        let margin = ((shape.center - shape.half) / size).max(0.0);
        let shadow_fit = (margin / INSET).clamp(0.0, 1.0);
        let (drop, blur) = (
            size * 0.014 * shadow_fit,
            (size * 0.026 * shadow_fit).max(1.0),
        );
        let lift = (size * 0.018).round().max(1.0) as i64;
        let spread = (size * 0.012).round().max(1.0) as i64;
        let top = shape.center - shape.half;
        let mut bgra = vec![0u8; (side * side * 4) as usize];
        for y in 0..side {
            let py = y as f32 + 0.5;
            let along = ((py - top) / (2.0 * shape.half)).clamp(0.0, 1.0);
            for x in 0..side {
                let px = x as f32 + 0.5;
                let distance = shape.distance(px, py);
                let cover = (0.5 - distance).clamp(0.0, 1.0);
                let shade = if cover < 1.0 {
                    let below = shape.distance(px, py - drop);
                    0.24 * (1.0 - smoothstep(-blur, blur, below))
                } else {
                    0.0
                };
                if cover <= 0.0 && shade < 0.004 {
                    continue;
                }
                let ink = art.at(i64::from(x), i64::from(y));
                let mut out = [0.0f32; 4];
                lay(&mut out, gray, upper + (lower - upper) * along);
                if self != Self::Covered {
                    // Thick at the edge: the glass bends more light there.
                    let thick = (1.0 + distance / bevel).clamp(0.0, 1.0);
                    let gloss = (1.0 - along / 0.46).max(0.0).powf(1.4);
                    lay(&mut out, 1.0, 0.16 * thick * thick + 0.10 * gloss);
                    if ink[3] < 1.0 {
                        let depth = art.shade(i64::from(x), i64::from(y), lift, spread);
                        lay(&mut out, 0.0, 0.20 * depth);
                    }
                }
                for channel in 0..4 {
                    out[channel] = ink[channel] + out[channel] * (1.0 - ink[3]);
                }
                let edge = (1.0 - (-distance - 0.5) / rim).clamp(0.0, 1.0);
                if edge > 0.0 {
                    let slope = |dx: f32, dy: f32| {
                        shape.distance(px + dx, py + dy) - shape.distance(px - dx, py - dy)
                    };
                    let (nx, ny) = (slope(1.0, 0.0), slope(0.0, 1.0));
                    let facing = -(nx * 0.55 + ny * 0.835) / nx.hypot(ny).max(1e-4);
                    let light = if facing > 0.0 {
                        0.72 * facing.powf(1.3)
                    } else {
                        0.46 * (-facing).powf(1.6)
                    };
                    lay(&mut out, 1.0, (0.17 + light) * edge);
                }
                let to = &mut bgra[((y * side + x) * 4) as usize..][..4];
                for (at, channel) in [(2, 0), (1, 1), (0, 2)] {
                    to[at] = to_byte(out[channel] * cover);
                }
                to[3] = to_byte(out[3] * cover + shade * (1.0 - cover));
            }
        }
        IconImage {
            width: side,
            height: side,
            bgra,
        }
    }
}

/// `gray` over a premultiplied pixel.
fn lay(under: &mut [f32; 4], gray: f32, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    for (at, channel) in under.iter_mut().enumerate() {
        let own = if at == 3 { 1.0 } else { gray };
        *channel = own * alpha + *channel * (1.0 - alpha);
    }
}

/// A clear glass tile with nothing on it, `side` pixels square, premultiplied.
#[must_use]
pub fn glass(side: u32, scale_percent: u32) -> IconImage {
    let size = side as f32;
    let none = Art {
        pixels: Vec::new(),
        width: 0,
        height: 0,
        left: 0,
        top: 0,
    };
    let tile = size * (1.0 - 2.0 * inset_for(scale_percent));
    Clear::Water.paint(side, &Tile::new(size, tile), &none)
}

/// Whether an item's icon is drawn on clear glass that shows what is behind
/// it, so the Dock has to put the picture behind the Dock under it: not under
/// a color picked by hand, nor under art that covers its tile.
#[must_use]
pub fn shows_through(image: &IconImage, glyph: &Glyph, style: Style) -> bool {
    if style != Style::Glass {
        return false;
    }
    let [left, top, right, bottom] = glyph.bounds;
    let longer = (right - left).max(bottom - top).max(1) as f32;
    let fit = |length: u32| ((length as f32 * 64.0 / longer).round() as usize).max(1);
    let (width, height) = (fit(right - left), fit(bottom - top));
    let mut pixels = resize(image, glyph, width, height);
    Clear::under(&mut pixels, width, glyph.tiled) != Clear::Covered
}

/// An app's own logo, as it is, on `plate`: a tile of glass drawn already.
/// A logo that is a tile of its own stands on the glass as a smaller one, so
/// that every app has the same frame of glass around it.
#[must_use]
pub fn on_glass(
    mut plate: IconImage,
    image: &IconImage,
    glyph: &Glyph,
    scale_percent: u32,
) -> IconImage {
    let side = plate.width;
    let size = side as f32;
    let tile = size * (1.0 - 2.0 * inset_for(scale_percent));
    let fraction = if glyph.tiled { 0.72 } else { COLOR_ART * 0.93 } * inner_art_factor(scale_percent);
    let [left, top, right, bottom] = glyph.bounds;
    let (art_width, art_height) = ((right - left) as f32, (bottom - top) as f32);
    let scale = tile * fraction / art_width.max(art_height);
    let width = ((art_width * scale).round() as usize).max(1);
    let height = ((art_height * scale).round() as usize).max(1);
    let mut pixels = resize(image, glyph, width, height);
    let mut dark = false;
    if glyph.tiled {
        // Square corners would look cut out of paper on the glass.
        let (wide, tall) = (width as f32 / 2.0, height as f32 / 2.0);
        let round = wide.min(tall) * 0.46;
        for (at, pixel) in pixels.iter_mut().enumerate() {
            let x = ((at % width) as f32 + 0.5 - wide).abs() - wide + round;
            let y = ((at / width) as f32 + 0.5 - tall).abs() - tall + round;
            let out = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round;
            let cover = (0.5 - out).clamp(0.0, 1.0);
            *pixel = pixel.map(|value| value * cover);
        }
    } else {
        // Black art would be lost on dark glass: the glass turns milky.
        dark = Clear::under(&mut pixels.clone(), width, false) == Clear::Milk;
    }
    let art = Art {
        pixels,
        width,
        height,
        left: (i64::from(side) - width as i64) / 2,
        top: (i64::from(side) - height as i64) / 2,
    };
    let lift = (size * 0.022).round().max(1.0) as i64;
    let spread = (size * 0.014).round().max(1.0) as i64;
    for y in 0..side {
        for x in 0..side {
            let under = &mut plate.bgra[((y * side + x) * 4) as usize..][..4];
            if under[3] == 0 {
                continue;
            }
            let ink = art.at(i64::from(x), i64::from(y));
            let cover = f32::from(under[3]) / 255.0;
            let shade = if ink[3] < 1.0 {
                1.0 - 0.46 * art.shade(i64::from(x), i64::from(y), lift, spread)
            } else {
                1.0
            };
            for (at, channel) in [(2, 0), (1, 1), (0, 2)] {
                let mut glass = f32::from(under[at]) / 255.0 / cover;
                if dark {
                    glass += (0.93 - glass) * 0.72;
                }
                under[at] = to_byte((ink[channel] + glass * shade * (1.0 - ink[3])) * cover);
            }
        }
    }
    plate
}

/// A small tile of `color` for a menu row, premultiplied.
pub fn swatch(color: [u8; 3], side: u32) -> IconImage {
    let size = side as f32;
    paint(
        side,
        Tile::new(size, size - 2.0),
        Plate::chosen(color),
        None,
        false,
        false,
    )
}

/// Art scaled to its place on the tile, premultiplied RGBA.
struct Art {
    pixels: Vec<[f32; 4]>,
    width: usize,
    height: usize,
    left: i64,
    top: i64,
}

impl Art {
    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let (x, y) = (x - self.left, y - self.top);
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return [0.0; 4];
        }
        self.pixels[y as usize * self.width + x as usize]
    }

    /// How much of a soft shadow of the art, `lift` pixels lower, falls here.
    fn shade(&self, x: i64, y: i64, lift: i64, spread: i64) -> f32 {
        let mut sum = 0.0;
        for dy in -2..=2 {
            for dx in -2..=2 {
                sum += self.at(x + dx * spread, y - lift + dy * spread)[3];
            }
        }
        sum / 25.0
    }
}

/// The tile, lit from above, with `art` on it and its shadow under it.
fn paint(
    side: u32,
    shape: Tile,
    plate: Plate,
    art: Option<&Art>,
    shadow: bool,
    glass: bool,
) -> IconImage {
    let size = side as f32;
    let light = !glass && plate.light();
    // Glass lets what is behind it through, but never through the art.
    let solid = if glass { GLASS } else { 1.0 };
    let rim = (size / 72.0).max(1.0);
    // Tighten the drop shadow when the tile grows past its default 100% margin
    // so it stays smooth and never clips hard against the bottom of the texture.
    let margin = ((shape.center - shape.half) / size).max(0.0);
    let shadow_fit = (margin / INSET).clamp(0.0, 1.0);
    let (drop, blur) = (
        size * 0.012 * shadow_fit,
        (size * 0.022 * shadow_fit).max(1.0),
    );
    let mut bgra = vec![0u8; (side * side * 4) as usize];
    let top = shape.center - shape.half;
    let raised = !glass && shadow;
    let lift = (size * 0.018).round().max(1.0) as i64;
    let spread = (size * 0.012).round().max(1.0) as i64;
    for y in 0..side {
        let py = y as f32 + 0.5;
        let along = ((py - top) / (2.0 * shape.half)).clamp(0.0, 1.0);
        let lab: [f32; 3] =
            std::array::from_fn(|at| plate.top[at] + (plate.bottom[at] - plate.top[at]) * along);
        let row = srgb(lab);
        // Light catches the top edge more than the bottom.
        let gleam = if light {
            0.0
        } else {
            0.55 * (1.0 - along * 1.6).max(0.0)
        };
        for x in 0..side {
            let px = x as f32 + 0.5;
            let distance = shape.distance(px, py);
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            let shade = if shadow && cover < 1.0 {
                let below = shape.distance(px, py - drop);
                0.26 * solid * (1.0 - smoothstep(-blur, blur, below))
            } else {
                0.0
            };
            if cover <= 0.0 && shade < 0.004 {
                continue;
            }
            // Inside the tile, near its edge: 1 at the edge, 0 a rim inward.
            let edge = (1.0 - (-distance - 0.5) / rim).clamp(0.0, 1.0);
            let mut color = row;
            if light {
                // A hairline, as macOS's white tiles have.
                for channel in &mut color {
                    *channel *= 1.0 - 0.11 * edge;
                }
            } else {
                for channel in &mut color {
                    *channel += (1.0 - *channel) * gleam * edge;
                }
            }
            let ink = art.map_or([0.0; 4], |art| art.at(i64::from(x), i64::from(y)));
            // The art stands a little above its tile.
            if let Some(art) = art.filter(|art| raised && cover > 0.0 && ink[3] < 1.0 && art.width < side as usize) {
                let depth = 0.20 * art.shade(i64::from(x), i64::from(y), lift, spread);
                for channel in &mut color {
                    *channel *= 1.0 - depth;
                }
            }
            let out = &mut bgra[((y * side + x) * 4) as usize..][..4];
            for (at, channel) in [(2, 0), (1, 1), (0, 2)] {
                out[at] = to_byte((ink[channel] + color[channel] * (1.0 - ink[3]) * solid) * cover);
            }
            // The bright rim of a glass tile.
            let rimmed = if glass { 0.5 * edge } else { 0.0 };
            if rimmed > 0.0 {
                for channel in &mut out[..3] {
                    let part = f32::from(*channel) / 255.0;
                    *channel = to_byte(part + (cover - part) * rimmed);
                }
            }
            let body = cover * (ink[3] + solid * (1.0 - ink[3]));
            let body = body + (cover - body) * rimmed;
            out[3] = to_byte(body + shade * (1.0 - cover));
        }
    }
    IconImage {
        width: side,
        height: side,
        bgra,
    }
}

/// The art inside `glyph`'s outline, premultiplied RGBA, resized to
/// `width` × `height`: averaged over each target pixel when smaller, so a
/// 256-pixel icon stays crisp at 48, and interpolated when larger.
fn resize(image: &IconImage, glyph: &Glyph, width: usize, height: usize) -> Vec<[f32; 4]> {
    let [left, top, right, bottom] = glyph.bounds.map(|value| value as usize);
    let (source_width, source_height) = (right - left, bottom - top);
    let stride = image.width as usize;
    let columns = weights(source_width, width);
    let rows = weights(source_height, height);
    let mut across = vec![[0.0f32; 4]; width * source_height];
    for y in 0..source_height {
        let row = &image.bgra[((top + y) * stride + left) * 4..][..source_width * 4];
        let row = row.as_chunks::<4>().0;
        for (x, taps) in columns.iter().enumerate() {
            across[y * width + x] = blend(taps.iter().map(|&(at, share)| {
                let [b, g, r, a] = row[at];
                ([r, g, b, a].map(|c| f32::from(c) / 255.0), share)
            }));
        }
    }
    let mut out = vec![[0.0f32; 4]; width * height];
    for (y, taps) in rows.iter().enumerate() {
        for x in 0..width {
            out[y * width + x] = blend(
                taps.iter()
                    .map(|&(at, share)| (across[at * width + x], share)),
            );
        }
    }
    out
}

/// The art, already at its size, as a white glyph: its color turned white,
/// shaded by its lightness, and its own white details cut out so the tile
/// shows through, as macOS's Mail and Messages.
fn whiten(pixels: &mut [[f32; 4]], hue: Hue) {
    for pixel in pixels {
        let alpha = pixel[3];
        if alpha < 1.0 / 255.0 {
            *pixel = [0.0; 4];
            continue;
        }
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
        let (_, [lightness, a, b]) = pixel_lab(&[b, g, r, alpha].map(to_byte));
        let detail = smoothstep(0.8, 0.93, lightness) * (1.0 - smoothstep(0.035, 0.08, a.hypot(b)));
        // The art's own shading, softened: parts lighter than its color show
        // a little of the tile.
        let lit = ((lightness - hue.lightness) / 0.25).clamp(0.0, 1.0);
        *pixel = [alpha * (1.0 - detail) * (1.0 - 0.3 * lit); 4];
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn saturation([r, g, b]: [f32; 3]) -> f32 {
    let high = r.max(g).max(b);
    if high <= 0.0 {
        0.0
    } else {
        (high - r.min(g).min(b)) / high
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 3.0).sqrt()
}

/// A premultiplied pixel's straight color and opacity.
fn straight([r, g, b, a]: [f32; 4]) -> ([f32; 3], f32) {
    if a <= 0.0 {
        ([0.0; 3], 0.0)
    } else {
        ([r, g, b].map(|c| (c / a).min(1.0)), a)
    }
}

fn repaint(pixels: &mut [[f32; 4]], paint: impl Fn([f32; 3], f32) -> ([f32; 3], f32)) {
    for pixel in pixels {
        let (colour, alpha) = straight(*pixel);
        let (colour, alpha) = paint(colour, alpha);
        *pixel = [
            colour[0] * alpha,
            colour[1] * alpha,
            colour[2] * alpha,
            alpha,
        ];
    }
}

/// How much of a pixel is the picture rather than `back`, from 0 to 1.
fn drawn(colour: [f32; 3], back: [f32; 3]) -> f32 {
    smoothstep(0.08, 0.30, apart(colour, back))
}

/// The plain color behind the picture of art that is a tile of its own, when
/// lifting it off leaves enough of a picture to be recognised.
fn background(pixels: &[[f32; 4]], width: usize) -> Option<[f32; 3]> {
    let width = width.max(1);
    let height = pixels.len() / width;
    // A ring just inside the sides, clear of rounded corners.
    let (dx, dy) = (width / 10 + 1, height / 10 + 1);
    if width <= 2 * dx || height <= 2 * dy {
        return None;
    }
    let at = |x: usize, y: usize| straight(pixels[y * width + x]).0;
    let ring: Vec<[f32; 3]> = (dx..width - dx)
        .flat_map(|x| [at(x, dy), at(x, height - 1 - dy)])
        .chain((dy..height - dy).flat_map(|y| [at(dx, y), at(width - 1 - dx, y)]))
        .collect();
    let mean: [f32; 3] =
        std::array::from_fn(|i| ring.iter().map(|c| c[i]).sum::<f32>() / ring.len() as f32);
    let near = ring.iter().filter(|&&c| apart(c, mean) < 0.16).count();
    if near * 100 < ring.len() * 85 {
        return None;
    }
    let (seen, kept) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(seen, kept), (colour, _)| {
            (seen + 1.0, kept + drawn(colour, mean))
        });
    (kept > seen * 0.03 && kept < seen * 0.75).then_some(mean)
}

/// The art as it goes on a dark tile.
fn darken(pixels: &mut [[f32; 4]], width: usize, tiled: bool) {
    if tiled {
        let Some(back) = background(pixels, width) else {
            return repaint(pixels, |colour, alpha| (mix([0.0; 3], colour, 0.74), alpha));
        };
        if luma(back) < 0.22 {
            // Dark already.
            return;
        }
        let colourful = saturation(back) > 0.3;
        return repaint(pixels, |colour, alpha| {
            let part = drawn(colour, back);
            // The color the edge pixels had before blending with the back.
            let own: [f32; 3] = std::array::from_fn(|i| {
                ((colour[i] - back[i] * (1.0 - part)) / part.max(0.25)).clamp(0.0, 1.0)
            });
            let neutral = saturation(own) < 0.18;
            // A white picture takes the color its tile had, and black ink
            // turns light.
            let own = if neutral && colourful && luma(own) > 0.65 {
                mix(back, [1.0; 3], (0.45 - luma(back)).max(0.0))
            } else if neutral && luma(own) < 0.35 {
                mix([1.0; 3], own, 0.15)
            } else {
                own
            };
            (own, alpha * part)
        });
    }
    let (count, pale) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(n, pale), (colour, _)| {
            (n + 1.0, pale + f32::from(luma(colour) > 0.4))
        });
    // A black logo would vanish into the tile. One with light parts shows by
    // those, and turning its black light would hide them.
    if pale < count * 0.04 {
        repaint(pixels, |colour, alpha| {
            if saturation(colour) < 0.25 {
                (mix([1.0; 3], colour, 0.2), alpha)
            } else {
                (colour, alpha)
            }
        });
    }
}

/// The art in light shades of `tint`.
fn tinten(pixels: &mut [[f32; 4]], width: usize, tiled: bool, tint: [u8; 3]) {
    let tint = tint.map(|c| f32::from(c) / 255.0);
    let pale = mix(tint, [1.0; 3], 0.45);
    if tiled && let Some(back) = background(pixels, width) {
        return repaint(pixels, |colour, alpha| {
            let part = drawn(colour, back);
            (mix(pale, [1.0; 3], 0.4 + 0.6 * luma(colour)), alpha * part)
        });
    }
    // The picture's own darkest and lightest, stretched to keep its detail.
    let (low, high) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .map(|(colour, _)| luma(colour))
        .fold((1.0_f32, 0.0_f32), |(low, high), v| {
            (low.min(v), high.max(v))
        });
    let level = |colour| {
        if high - low < 0.08 {
            1.0
        } else {
            ((luma(colour) - low) / (high - low)).clamp(0.0, 1.0)
        }
    };
    // Art that is a tile would hide the glass, so it lets more through.
    let (dim, least) = if tiled {
        (mix(tint, [0.0; 3], 0.3), 0.55)
    } else {
        (mix(tint, [1.0; 3], 0.3), 0.5)
    };
    let most = if tiled { 0.95 } else { 1.0 };
    repaint(pixels, |colour, alpha| {
        // The darker, the more the glass shows through, which keeps the
        // light parts of a dark picture legible.
        let v = level(colour);
        (mix(dim, [1.0; 3], v), alpha * (least + (most - least) * v))
    });
}

/// For each of `target` pixels along one side, the `source` pixels it reads
/// and their shares, which add up to 1.
fn weights(source: usize, target: usize) -> Vec<Vec<(usize, f32)>> {
    let ratio = source as f32 / target as f32;
    (0..target)
        .map(|at| {
            if ratio <= 1.0 {
                // Larger: between the two nearest pixels.
                let center = ((at as f32 + 0.5) * ratio - 0.5).max(0.0);
                let first = (center.floor() as usize).min(source - 1);
                let second = (first + 1).min(source - 1);
                let share = center - first as f32;
                return vec![(first, 1.0 - share), (second, share)];
            }
            let (start, end) = (at as f32 * ratio, (at as f32 + 1.0) * ratio);
            let mut taps = Vec::with_capacity(ratio.ceil() as usize + 1);
            let mut x = start.floor() as usize;
            while (x as f32) < end && x < source {
                let covered = (end.min(x as f32 + 1.0) - start.max(x as f32)).max(0.0);
                taps.push((x, covered / ratio));
                x += 1;
            }
            taps
        })
        .collect()
}

fn blend(taps: impl Iterator<Item = ([f32; 4], f32)>) -> [f32; 4] {
    let mut sum = [0.0f32; 4];
    for (pixel, share) in taps {
        for (total, value) in sum.iter_mut().zip(pixel) {
            *total += value * share;
        }
    }
    sum
}

/// The rounded tile, centered in an icon `size` pixels square.
struct Tile {
    center: f32,
    half: f32,
}

impl Tile {
    fn new(size: f32, tile: f32) -> Self {
        Self {
            center: size / 2.0,
            half: tile / 2.0,
        }
    }

    /// Distance from the tile's edge, near it: negative inside. The edge is a
    /// superellipse, whose curve starts gently as macOS's corners do, instead
    /// of a straight line that meets an arc.
    fn distance(&self, x: f32, y: f32) -> f32 {
        let ax = (x - self.center).abs() / self.half;
        let ay = (y - self.center).abs() / self.half;
        let reach = (ax.powi(5) + ay.powi(5)).powf(0.2);
        if reach < 0.5 {
            return -0.5 * self.half;
        }
        let steep = (ax / reach).powi(4).hypot((ay / reach).powi(4));
        (reach - 1.0) * self.half / steep
    }
}

fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A premultiplied BGRA pixel's straight color (sRGB, 0..1) and OKLab, its
/// sRGB curve read from a table: a pixel costs three cube roots.
fn pixel_lab(pixel: &[u8; 4]) -> ([f32; 3], [f32; 3]) {
    static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let linear = LINEAR.get_or_init(|| std::array::from_fn(|c| to_linear(c as f32 / 255.0)));
    let cover = u32::from(pixel[3]).max(1);
    let straight =
        [pixel[2], pixel[1], pixel[0]].map(|c| ((u32::from(c) * 255 + cover / 2) / cover).min(255));
    (
        straight.map(|c| c as f32 / 255.0),
        linear_oklab(straight.map(|c| linear[c as usize])),
    )
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB (0..1) to OKLab.
fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    linear_oklab(rgb.map(to_linear))
}

/// Linear sRGB to OKLab.
fn linear_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab to linear sRGB, unclamped.
fn linear([lightness, a, b]: [f32; 3]) -> [f32; 3] {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// OKLab to sRGB (0..1), clamped.
fn srgb(lab: [f32; 3]) -> [f32; 3] {
    linear(lab).map(to_srgb)
}

/// The OKLCh color, its chroma lowered until sRGB can show it, so its hue
/// stays the art's.
fn in_gamut(lightness: f32, chroma: f32, angle: f32) -> [f32; 3] {
    let at = |chroma: f32| [lightness, chroma * angle.cos(), chroma * angle.sin()];
    let fits = |lab| linear(lab).iter().all(|c| (-0.001..=1.001).contains(c));
    if fits(at(chroma)) {
        return at(chroma);
    }
    let (mut low, mut high) = (0.0, chroma);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if fits(at(middle)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    at(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A premultiplied `side`-pixel image with `paint` deciding each pixel's
    /// straight color and opacity.
    fn image(side: u32, paint: impl Fn(u32, u32) -> Option<([u8; 3], u8)>) -> IconImage {
        let mut bgra = vec![0; (side * side * 4) as usize];
        for y in 0..side {
            for x in 0..side {
                if let Some(([r, g, b], a)) = paint(x, y) {
                    let pre = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
                    bgra[((y * side + x) * 4) as usize..][..4].copy_from_slice(&[
                        pre(b),
                        pre(g),
                        pre(r),
                        a,
                    ]);
                }
            }
        }
        IconImage {
            width: side,
            height: side,
            bgra,
        }
    }

    fn pixel(image: &IconImage, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width + x) * 4) as usize;
        [
            image.bgra[at],
            image.bgra[at + 1],
            image.bgra[at + 2],
            image.bgra[at + 3],
        ]
    }

    /// A tall bar of `color` with a white stripe across it.
    fn bar(color: [u8; 3]) -> IconImage {
        image(256, |x, y| {
            ((96..160).contains(&x) && (40..216).contains(&y)).then(|| {
                if (120..136).contains(&y) {
                    ([0xff; 3], 255)
                } else {
                    (color, 255)
                }
            })
        })
    }

    #[test]
    fn a_full_square_is_its_own_tile_and_a_small_mark_is_not() -> Result<(), &'static str> {
        let square = image(64, |_, _| Some(([0x20, 0x60, 0xd0], 255)));
        let mark = image(64, |x, y| {
            ((20..44).contains(&x) && (8..56).contains(&y)).then_some(([0x20, 0x60, 0xd0], 255))
        });
        let square = Glyph::measure(&square).ok_or("square")?;
        let mark = Glyph::measure(&mark).ok_or("mark")?;
        assert!(square.tiled && square.single.is_none());
        assert!(!mark.tiled);
        assert_eq!(mark.bounds, [20, 8, 44, 56]);
        assert!(Glyph::measure(&image(16, |_, _| None)).is_none());
        Ok(())
    }

    #[test]
    fn soft_shadows_do_not_widen_the_outline() -> Result<(), &'static str> {
        let art = image(64, |x, y| {
            if (16..48).contains(&x) && (16..48).contains(&y) {
                Some(([0xe0, 0x40, 0x30], 255))
            } else if (48..56).contains(&y) {
                Some(([0, 0, 0], 30))
            } else {
                None
            }
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert_eq!(glyph.bounds, [16, 16, 48, 48]);
        Ok(())
    }

    #[test]
    fn art_in_one_color_becomes_a_white_glyph_on_a_vivid_tile() -> Result<(), &'static str> {
        let art = bar([0x0a, 0x84, 0xff]);
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.single.is_some());
        let out = compose(&art, &glyph, 96, None, Style::Light);
        // The tile, above the glyph: a clear, vivid blue.
        let [b, g, r, a] = pixel(&out, 48, 12);
        assert_eq!(a, 255);
        assert!(b > 200 && r < 120 && g > 90, "{r} {g} {b}");
        // The glyph: white.
        let [b, g, r, _] = pixel(&out, 48, 30);
        assert!(r > 240 && g > 240 && b > 240, "{r} {g} {b}");
        // Its white stripe is cut out: the tile shows through.
        let [b, _, r, _] = pixel(&out, 48, 48);
        assert!(b > 200 && r < 140, "{r} {b}");
        Ok(())
    }

    #[test]
    fn colorful_art_keeps_its_colors_on_a_white_tile() -> Result<(), &'static str> {
        let art = image(256, |x, y| {
            ((64..192).contains(&x) && (64..192).contains(&y)).then_some(if x < 128 {
                ([0xff, 0x30, 0x30], 255)
            } else {
                ([0x30, 0xc0, 0x30], 255)
            })
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.single.is_none());
        let out = compose(&art, &glyph, 96, None, Style::Light);
        assert!(pixel(&out, 48, 10)[..3].iter().all(|&c| c > 235));
        let [b, g, r, _] = pixel(&out, 36, 48);
        assert!(r > 220 && g < 90 && b < 90, "red stays red: {r} {g} {b}");
        Ok(())
    }

    #[test]
    fn clear_glass_shows_what_is_behind_and_never_repaints_the_art() -> Result<(), &'static str> {
        let art = bar([0x0a, 0x84, 0xff]);
        let glyph = Glyph::measure(&art).ok_or("art")?;
        let out = compose(&art, &glyph, 96, None, Style::Glass);
        assert!(shows_through(&art, &glyph, Style::Glass));
        assert!(!shows_through(&art, &glyph, Style::Light));
        // Beside the art: mostly what is behind.
        let beside = pixel(&out, 16, 60)[3];
        assert!(beside > 8 && beside < 90, "{beside}");
        // The art, opaque and in its own blue.
        let [b, _, r, a] = pixel(&out, 48, 26);
        assert!(a == 255 && b > 240 && r < 30, "{r} {b} {a}");
        // Light on the edge: brighter at the upper left than the lower right.
        let at = |x: u32| u32::from(pixel(&out, x, x)[3]);
        let peak = |from: u32, to: u32| (from..to).map(at).max().unwrap_or(0);
        assert!(peak(4, 18) > peak(78, 92) && peak(78, 92) > u32::from(beside));
        assert_eq!(pixel(&out, 0, 0)[3], 0);
        Ok(())
    }

    #[test]
    fn glass_turns_milky_under_black_art_and_smoky_under_white() -> Result<(), &'static str> {
        let beside = |color: [u8; 3]| -> Result<[u8; 4], &'static str> {
            let art = bar(color);
            let glyph = Glyph::measure(&art).ok_or("art")?;
            Ok(pixel(&compose(&art, &glyph, 96, None, Style::Glass), 16, 60))
        };
        let (milk, water, smoke) = (
            beside([0x10; 3])?,
            beside([0x0a, 0x84, 0xff])?,
            beside([0xff; 3])?,
        );
        assert!(milk[3] > 130 && milk[0] > 130, "{milk:?}");
        assert!(milk[3] > water[3] * 2);
        assert!(smoke[3] > water[3] && smoke[0] < smoke[3] / 2, "{smoke:?}");
        Ok(())
    }

    #[test]
    fn a_colored_tile_stays_and_a_plain_one_gives_way_to_the_glass() -> Result<(), &'static str> {
        let tile = |back: [u8; 3], ink: [u8; 3]| {
            image(256, |x, y| {
                let inner = (100..156).contains(&x) && (60..196).contains(&y);
                Some((if inner { ink } else { back }, 255))
            })
        };
        let green = tile([0x25, 0xb0, 0x4f], [0xff; 3]);
        let glyph = Glyph::measure(&green).ok_or("green")?;
        assert!(glyph.tiled && !shows_through(&green, &glyph, Style::Glass));
        let out = compose(&green, &glyph, 96, None, Style::Glass);
        assert_eq!(pixel(&out, 16, 48)[3], 255, "its own color covers the glass");
        let white = tile([0xff; 3], [0x11; 3]);
        let glyph = Glyph::measure(&white).ok_or("white")?;
        assert!(glyph.tiled && shows_through(&white, &glyph, Style::Glass));
        let out = compose(&white, &glyph, 96, None, Style::Glass);
        assert!(pixel(&out, 16, 48)[3] < 220, "the white tile is gone");
        let ink = pixel(&out, 48, 48);
        assert!(ink[3] > 245 && ink[0] < 40, "the mark stays black: {ink:?}");
        Ok(())
    }

    #[test]
    fn a_tile_has_clear_corners_a_soft_shadow_and_centered_art() -> Result<(), &'static str> {
        let art = bar([0xff, 0x30, 0x30]);
        let glyph = Glyph::measure(&art).ok_or("art")?;
        let out = compose(&art, &glyph, 96, Some([0x3a, 0x3a, 0x3c]), Style::Light);
        assert_eq!(
            (out.width, out.height, out.bgra.len()),
            (96, 96, 96 * 96 * 4)
        );
        assert_eq!(pixel(&out, 0, 0)[3], 0, "outside the tile");
        let shadow = pixel(&out, 48, 92);
        assert!(
            shadow[3] > 0 && shadow[3] < 90,
            "a shadow under: {shadow:?}"
        );
        assert_eq!(&shadow[..3], &[0, 0, 0]);
        // The glyph is centered on its outline.
        let row: Vec<bool> = (0..96).map(|x| pixel(&out, x, 30)[2] > 200).collect();
        let first = row.iter().position(|&lit| lit).ok_or("art row")?;
        let last = row.iter().rposition(|&lit| lit).ok_or("art row")?;
        assert!((first as i32 + last as i32 - 95).abs() <= 1);
        Ok(())
    }

    #[test]
    fn art_that_is_a_tile_fills_the_tile_without_a_frame() -> Result<(), &'static str> {
        let art = image(256, |x, y| {
            ((24..232).contains(&x) && (24..232).contains(&y)).then_some(([0x20, 0xa0, 0x40], 255))
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.tiled);
        let out = compose(&art, &glyph, 64, None, Style::Light);
        let inside = pixel(&out, 32, 5);
        assert!(inside[3] > 200 && inside[1] > 120, "{inside:?}");
        assert_eq!(pixel(&out, 1, 1)[3], 0);
        Ok(())
    }

    #[test]
    fn resizing_keeps_the_average_and_vivid_colors_stay_in_gamut() {
        let flat = image(10, |_, _| Some(([0x80, 0x40, 0xff], 255)));
        let expected = [0x80u8, 0x40, 0xff, 0xff].map(|c| f32::from(c) / 255.0);
        let glyph = Glyph {
            bounds: [0, 0, 10, 10],
            tiled: false,
            single: None,
            pale: false,
            edge: [0; 3],
        };
        for side in [3, 7, 10, 23] {
            let out = resize(&flat, &glyph, side, side);
            assert!(
                out.iter()
                    .flatten()
                    .zip(expected.iter().cycle())
                    .all(|(value, expected)| (value - expected).abs() < 1e-4)
            );
        }
        for angle in 0..36 {
            let lab = in_gamut(0.7, 0.3, angle as f32 / 36.0 * std::f32::consts::TAU);
            assert!(linear(lab).iter().all(|c| (-0.002..=1.002).contains(c)));
        }
        let swatch = swatch(PALETTE[7], 20);
        assert_eq!((swatch.width, swatch.bgra.len()), (20, 20 * 20 * 4));
        assert_eq!(pixel(&swatch, 10, 10)[3], 255);
    }

    /// A contact sheet of real icons, original and on tiles, on a light and
    /// a dark Dock: `veluna-tiles.bgra` in the temp folder (BGRA rows).
    #[test]
    #[ignore = "Reads real app icons and writes an image to the temp folder"]
    fn native_contact_sheet_of_real_icons() -> Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: Initializes COM for this test thread; never uninitialized.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let user = std::env::var("USERPROFILE")?;
        let ids = [
            r"C:\Windows\explorer.exe".to_owned(),
            r"C:\Windows\System32\notepad.exe".to_owned(),
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_owned(),
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_owned(),
            format!(r"{user}\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            r"C:\Program Files\Git\git-bash.exe".to_owned(),
            r"C:\Windows\System32\Taskmgr.exe".to_owned(),
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_owned(),
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
                .to_owned(),
            crate::recycle_bin::PARSING_NAME.to_owned(),
            r"C:\Windows\System32\cmd.exe".to_owned(),
        ];
        let cache = crate::icon_cache::IconCache::default();
        let icons: Vec<IconImage> = ids
            .iter()
            .filter_map(|id| {
                let variant = if id == crate::recycle_bin::PARSING_NAME {
                    crate::recycle_bin::EMPTY
                } else {
                    ""
                };
                cache
                    .get_variant(id, variant, 256)
                    .ok()
                    .map(|visual| visual.icon)
            })
            .collect();
        assert!(icons.len() >= 6, "only {} icons", icons.len());
        let (cell, pad) = (96u32, 12u32);
        let width = icons.len() as u32 * (cell + pad) + pad;
        let height = 4 * (cell + pad) + pad;
        let mut sheet = vec![0u8; (width * height * 4) as usize];
        let started = std::time::Instant::now();
        let glyphs = icons
            .iter()
            .map(Glyph::measure)
            .collect::<Option<Vec<_>>>()
            .ok_or("empty icon")?;
        let measured = started.elapsed();
        let tiles: Vec<IconImage> = icons
            .iter()
            .zip(&glyphs)
            .map(|(icon, glyph)| compose(icon, glyph, cell, None, Style::Light))
            .collect();
        eprintln!(
            "{} tiles: measured in {measured:?}, composed in {:?}",
            tiles.len(),
            started.elapsed() - measured
        );
        for (band, back) in [(0u32, [0xe6u8, 0xe6, 0xea]), (2, [0x24, 0x24, 0x28])] {
            for y in band * (cell + pad)..(band + 2) * (cell + pad) + pad {
                for x in 0..width {
                    sheet[((y * width + x) * 4) as usize..][..4]
                        .copy_from_slice(&[back[2], back[1], back[0], 255]);
                }
            }
            for (column, (icon, tiled)) in icons.iter().zip(&tiles).enumerate() {
                let glyph = Glyph {
                    bounds: [0, 0, icon.width, icon.height],
                    tiled: false,
                    single: None,
                    pale: false,
                    edge: [0; 3],
                };
                let plain: Vec<u8> = resize(icon, &glyph, 96, 96)
                    .iter()
                    .flat_map(|[r, g, b, a]| [*b, *g, *r, *a].map(to_byte))
                    .collect();
                for (row, pixels) in [(band, plain.as_slice()), (band + 1, tiled.bgra.as_slice())] {
                    let (ox, oy) = (pad + column as u32 * (cell + pad), pad + row * (cell + pad));
                    for y in 0..cell {
                        for x in 0..cell {
                            let source = &pixels[((y * cell + x) * 4) as usize..][..4];
                            let at = (((oy + y) * width + ox + x) * 4) as usize;
                            let cover = 255 - u32::from(source[3]);
                            for channel in 0..3 {
                                sheet[at + channel] = (u32::from(source[channel])
                                    + u32::from(sheet[at + channel]) * cover / 255)
                                    as u8;
                            }
                        }
                    }
                }
            }
        }
        let path = std::env::temp_dir().join("veluna-tiles.bgra");
        std::fs::write(&path, sheet)?;
        eprintln!("{}x{} {}", width, height, path.display());
        Ok(())
    }

    #[test]
    fn dark_and_glass_tiles_keep_the_art_legible() {
        // A blue square with a white mark, as a tile of its own.
        let art = image(64, |x, y| {
            let inside = (20..44).contains(&x) && (20..44).contains(&y);
            Some((if inside { [255; 3] } else { [0, 90, 220] }, 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let dark = compose(&art, &glyph, 64, None, Style::Dark);
        let [b, g, r, a] = pixel(&dark, 10, 32);
        assert!(a == 255 && r < 100 && g < 100 && b < 100, "a dark tile");
        let [b, _, r, _] = pixel(&dark, 32, 32);
        assert!(b > 180 && r < 100, "its color moved into the mark");
        let glass = compose(&art, &glyph, 64, None, Style::Tinted([200, 40, 40]));
        assert!(
            pixel(&glass, 10, 32)[3] < 200,
            "the tile lets light through"
        );
        let [b, g, r, a] = pixel(&glass, 32, 32);
        assert!(a == 255 && r > 200 && g > 150 && b > 150, "a light mark");
    }

    #[test]
    fn white_art_gets_a_dark_tile_to_show_on() {
        // A white ring, as some apps' whole icon.
        let art = image(64, |x, y| {
            let far = (x as f32 - 32.0).hypot(y as f32 - 32.0);
            (14.0..26.0).contains(&far).then_some(([255; 3], 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let tile = compose(&art, &glyph, 64, None, Style::Light);
        assert!(pixel(&tile, 32, 32)[2] < 100, "a dark tile");
        assert!(pixel(&tile, 46, 32)[2] > 200, "the white art on it");
    }

    #[test]
    fn tile_scale_adjusts_margin_and_inner_art_within_the_same_slot() {
        assert!((inset_for(100) - INSET).abs() < 1e-6);
        assert!(inset_for(75) > inset_for(100));
        assert!(inset_for(100) > inset_for(125));
        assert!(inset_for(125) > 0.0);
        assert!((art_fraction_for(100, true) - GLYPH_ART).abs() < 1e-6);
        assert!((art_fraction_for(100, false) - COLOR_ART).abs() < 1e-6);
        assert!(art_fraction_for(75, false) < art_fraction_for(100, false));
        assert!(art_fraction_for(100, false) < art_fraction_for(125, false));
        // The corner's clearance along the diagonal: 2^(-1/5) ~= 0.870.
        assert!(art_fraction_for(125, false) < 0.85);

        // A small multi-color icon so we get a white tile with colored inner art.
        let art = image(64, |x, y| {
            let inside = (16..48).contains(&x) && (16..48).contains(&y);
            inside.then_some((if x < 32 { [220, 40, 40] } else { [40, 180, 60] }, 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let default_tile = compose(&art, &glyph, 96, None, Style::Light);
        let at_100 = compose_scaled(&art, &glyph, 96, None, Style::Light, 100);
        assert_eq!(default_tile.bgra, at_100.bgra);

        let small = compose_scaled(&art, &glyph, 96, None, Style::Light, 75);
        let large = compose_scaled(&art, &glyph, 96, None, Style::Light, 125);
        assert_eq!((small.width, small.height), (96, 96));
        assert_eq!((large.width, large.height), (96, 96));

        let opaque_pixels = |img: &IconImage| -> usize {
            img.bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] >= 240)
                .count()
        };
        let colored_pixels = |img: &IconImage| -> usize {
            img.bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] >= 240 && (px[2].abs_diff(px[1]) > 40))
                .count()
        };
        assert!(opaque_pixels(&small) < opaque_pixels(&at_100));
        assert!(opaque_pixels(&at_100) < opaque_pixels(&large));
        assert!(colored_pixels(&small) < colored_pixels(&at_100));
        assert!(colored_pixels(&at_100) < colored_pixels(&large));
    }

    #[test]
    fn a_logo_on_glass_keeps_its_colours_and_the_glass_its_edge() {
        let plate = |side: u32| IconImage {
            width: side,
            height: side,
            bgra: (0..side * side)
                .flat_map(|at| {
                    let edge = at % side == 0 || at / side == 0;
                    if edge { [0, 0, 0, 0] } else { [60, 30, 20, 255] }
                })
                .collect(),
        };
        // A red square that fills its picture: a tile of its own.
        let red = IconImage {
            width: 64,
            height: 64,
            bgra: [0, 0, 255, 255].repeat(64 * 64),
        };
        let glyph = Glyph::measure(&red).unwrap_or_else(|| panic!("no art"));
        assert!(glyph.tiled);
        let done = on_glass(plate(100), &red, &glyph, 100);
        let at = |x: usize, y: usize| &done.bgra[(y * 100 + x) * 4..][..4];
        assert_eq!(at(50, 50), [0, 0, 255, 255]);
        assert_eq!(at(0, 50), [0; 4], "nothing outside the glass");
        assert_eq!(at(6, 50)[..3], [60, 30, 20], "glass all around the logo");
        // Its corner is round: glass there, in the logo's shadow.
        assert!(at(19, 19)[2] < 60);
    }
}
