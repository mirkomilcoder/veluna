//! The small round of colours in the resting island: Veluna is there to be
//! asked. Worked out once for a size; it turns only while pointed at.

use anyhow::Result;
use veluna_shell::icons::IconImage;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{AnimationIterationBehavior, SpriteVisual},
    core::h,
};
use windows_numerics::{Vector2, Vector3};

use crate::overlay::Pen;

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
            let (dx, dy) = ((x as f32 + 0.5 - half) / radius, (y as f32 + 0.5 - half) / radius);
            let far = dx.hypot(dy);
            // Four lights inside a ball, each nearest to its own side: they
            // flow into one another and no line is seen between them.
            let mut color = [0.0f32; 3];
            let mut weight = 0.0;
            for (index, light) in COLORS.iter().enumerate() {
                let turn = (index as f32 / COLORS.len() as f32 + 0.06) * std::f32::consts::TAU;
                let (lx, ly) = (turn.sin() * 0.62, -turn.cos() * 0.62);
                let near = (-((dx - lx).powi(2) + (dy - ly).powi(2)) * 2.1).exp();
                weight += near;
                for (channel, own) in color.iter_mut().zip(light) {
                    *channel += own * near;
                }
            }
            for channel in &mut color {
                *channel /= weight.max(1e-6);
            }
            // The ball: a soft sheen high on its left, a bright rim below.
            let sheen = (-((dx + 0.30).powi(2) + (dy + 0.42).powi(2)) * 5.2).exp();
            let rim = far.clamp(0.0, 1.0).powi(5) * (dy * 0.5 + 0.5).clamp(0.0, 1.0);
            let deep = 1.0 - 0.16 * far.clamp(0.0, 1.0).powi(3);
            for channel in &mut color {
                *channel *= deep;
                *channel += (255.0 - *channel) * (sheen * 0.78 + rim * 0.34).min(1.0);
            }
            let cover = ((1.0 - far) * radius + 0.5).clamp(0.0, 1.0);
            let glow = (1.0 - (far - 1.0).max(0.0) / (GLOW - 1.0)).clamp(0.0, 1.0);
            let glow = glow * glow * glow * 0.46;
            let mix = |own: f32, halo: f32| own * cover + halo * glow * (1.0 - cover);
            for (channel, halo) in [(2, 255.0), (1, 170.0), (0, 158.0)] {
                bgra.push(mix(color[channel], halo).clamp(0.0, 255.0) as u8);
            }
            bgra.push((mix(1.0, 1.0) * 255.0) as u8);
        }
    }
    IconImage {
        width: side,
        height: side,
        bgra,
    }
}

/// A ball `side` wide in the design's pixels, its middle at `at`.
pub fn put(pen: &Pen, side: f32, at: (f32, f32)) -> Result<SpriteVisual> {
    let whole = (pen.px(side) * GLOW).round();
    let ball = pen.gfx.compositor.CreateSpriteVisual()?;
    ball.SetBrush(&pen.gfx.icon_brush(&image(whole as u32), whole as u32)?)?;
    ball.SetSize(Vector2::new(whole, whole))?;
    ball.SetCenterPoint(Vector3::new(whole / 2.0, whole / 2.0, 0.0))?;
    ball.SetOffset(Vector3::new(
        (at.0 - whole / 2.0).round(),
        (at.1 - whole / 2.0).round(),
        0.0,
    ))?;
    pen.layers.InsertAtTop(&ball)?;
    Ok(ball)
}

/// It turns slowly and swells and falls as a sleeper's breath does. Played by
/// the compositor, only while it is on screen.
pub fn breathe(pen: &Pen, ball: &SpriteVisual) -> Result<()> {
    if !veluna_shell::system::animations_enabled() {
        return Ok(());
    }
    let c = &pen.gfx.compositor;
    let turn = c.CreateScalarKeyFrameAnimation()?;
    turn.InsertKeyFrameWithEasingFunction(1.0, 360.0, &c.CreateLinearEasingFunction()?)?;
    turn.SetDuration(TimeSpan { Duration: 9 * 10_000_000 })?;
    turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    ball.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
    let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.42, 0.0), Vector2::new(0.58, 1.0))?;
    let breath = c.CreateVector3KeyFrameAnimation()?;
    for (at, size) in [(0.0, 1.0), (0.5, 1.09), (1.0, 1.0)] {
        breath.InsertKeyFrameWithEasingFunction(at, Vector3::new(size, size, 1.0), &ease)?;
    }
    breath.SetDuration(TimeSpan { Duration: 42_000_000 })?;
    breath.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    ball.StartAnimation(h!("Scale"), &breath)?;
    Ok(())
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
