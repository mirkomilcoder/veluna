//! The small round of colours in the resting island: Veluna is there to be
//! asked. Worked out once for a size; it turns only while pointed at.

use veluna_shell::icons::IconImage;

/// Around the round, from the top on, as in the design.
const COLORS: [[f32; 3]; 4] = [
    [127.0, 180.0, 255.0],
    [199.0, 155.0, 255.0],
    [255.0, 157.0, 122.0],
    [255.0, 217.0, 166.0],
];
/// How far its glow reaches past it, in its own radii.
pub const GLOW: f32 = 1.75;

/// `side` pixels square with the glow in it, premultiplied.
pub fn image(side: u32) -> IconImage {
    let half = side as f32 / 2.0;
    let radius = half / GLOW;
    let mut bgra = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let far = dx.hypot(dy);
            let around = ((dx.atan2(-dy) / std::f32::consts::TAU + 1.0 - 40.0 / 360.0).rem_euclid(1.0))
                * COLORS.len() as f32;
            let at = around as usize % COLORS.len();
            let next = (at + 1) % COLORS.len();
            let part = around.fract();
            let mut color: [f32; 3] =
                std::array::from_fn(|i| COLORS[at][i] + (COLORS[next][i] - COLORS[at][i]) * part);
            // Colours meet softly in the middle, and light falls from above.
            let middle = (1.0 - far / radius).clamp(0.0, 1.0);
            let lit = ((-dy / radius) * 0.5 + 0.5).clamp(0.0, 1.0).powi(3)
                * (far / radius).clamp(0.0, 1.0).powi(4);
            for channel in &mut color {
                *channel += (232.0 - *channel) * (middle * 0.55).min(1.0);
                *channel += (255.0 - *channel) * lit * 0.75;
            }
            let cover = (radius - far + 0.5).clamp(0.0, 1.0);
            let glow = (1.0 - (far - radius).max(0.0) / (half - radius)).clamp(0.0, 1.0);
            let glow = glow * glow * 0.42;
            let mix = |own: f32, halo: f32| own * cover + halo * glow * (1.0 - cover);
            let alpha = mix(1.0, 1.0);
            for (channel, halo) in [(2, 255.0), (1, 170.0), (0, 150.0)] {
                bgra.push(mix(color[channel], halo).clamp(0.0, 255.0) as u8);
            }
            bgra.push((alpha * 255.0) as u8);
        }
    }
    IconImage {
        width: side,
        height: side,
        bgra,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_round_is_solid_and_its_glow_ends_inside_the_picture() {
        let image = image(56);
        let at = |x: usize, y: usize| &image.bgra[(y * 56 + x) * 4..][..4];
        assert_eq!(at(28, 28)[3], 255);
        assert_eq!(at(0, 0)[3], 0);
        assert!(at(28, 0)[3] < 8);
        for pixel in image.bgra.as_chunks::<4>().0 {
            assert!(pixel[..3].iter().all(|channel| *channel <= pixel[3]), "premultiplied");
        }
        // Blue at one side, warm at the other.
        assert!(at(36, 24)[0] > at(36, 24)[2]);
        assert!(at(19, 32)[2] > at(19, 32)[0]);
    }
}
