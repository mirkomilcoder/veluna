//! The island opened: Veluna to ask, the time and the charge, a focus timer
//! and five things Windows has no single button for.
//!
//! It is lit from inside, so that it is alive over any window and not only
//! over the living wallpaper. Its rows come one after another, and what the
//! pointer is on rises a little.

use std::time::Instant;

use anyhow::Result;
use veluna_shell::{arrange, icons::IconImage, system};
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{
            CompositionStrokeCap, Compositor, ContainerVisual, SpriteVisual,
        },
    },
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use super::{Hit, LiveIsland, MINUTES, orb, quick::Quick, remaining};
use crate::{
    gfx::Ink,
    menubar::paint::rgba,
    motion::curve,
    overlay::{Pen, white},
    strings,
};

pub(super) const CARD: (f32, f32) = (404.0, 312.0);
/// From the card's edge to its rows, and to what stands free in it.
const SIDE: f32 = 14.0;
const TEXT: f32 = 25.0;
const ASK: (f32, f32) = (14.0, 50.0);
const ROW: (f32, f32) = (163.0, 44.0);
const ROUND: f32 = 48.0;
/// Between one row's arrival and the next one's.
const STEP_MS: i64 = 45;

const AMBER: Color = rgba(255, 179, 71, 255);
const MINT: Color = rgba(111, 227, 154, 255);

/// Light inside the black glass: where it is (in parts of the card), how far
/// it reaches (in the design's pixels), its colour and strength.
const LIGHTS: [([f32; 2], [f32; 2], [f32; 3], f32); 3] = [
    ([0.10, -0.06], [300.0, 180.0], [116.0, 138.0, 255.0], 0.40),
    ([0.98, -0.05], [260.0, 150.0], [198.0, 140.0, 255.0], 0.24),
    ([0.50, 1.12], [430.0, 130.0], [86.0, 108.0, 255.0], 0.22),
];

/// The card's light as a picture. Finest grain is mixed in: on black, a soft
/// light would otherwise show its steps.
pub(super) fn wash(scale: f32) -> IconImage {
    let (width, height) = ((CARD.0 * scale) as u32, (CARD.1 * scale) as u32);
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    let mut seed = 0x9E37_79B9u32;
    for y in 0..height {
        for x in 0..width {
            let mut color = [0.0f32; 3];
            for (at, reach, light, strength) in LIGHTS {
                let dx = (x as f32 / scale - at[0] * CARD.0) / reach[0];
                let dy = (y as f32 / scale - at[1] * CARD.1) / reach[1];
                let near = (1.0 - dx.hypot(dy)).max(0.0);
                // Without an edge where it ends.
                let share = near * near * (3.0 - 2.0 * near) * strength;
                for (channel, own) in color.iter_mut().zip(light) {
                    *channel += own * share;
                }
            }
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let grain = (seed >> 24) as f32 / 255.0;
            let [red, green, blue] = color.map(|own| (own + grain).clamp(0.0, 255.0) as u8);
            bgra.extend([blue, green, red, 255]);
        }
    }
    IconImage { width, height, bgra }
}

/// A row of its own layer, which arrives as one.
struct Group {
    whole: ContainerVisual,
    index: i64,
}

impl LiveIsland {
    pub(super) fn draw_card(&mut self, pen: &Pen, arrives: bool) -> Result<()> {
        let c = &pen.gfx.compositor;
        let px = |value: f32| pen.px(value);
        let whole = Vector2::new(px(CARD.0), px(CARD.1));
        let light = match &self.wash {
            Some(light) => light.clone(),
            None => {
                let picture = pen.gfx.image_surface(&wash(pen.scale))?;
                self.wash.insert(picture).clone()
            }
        };
        let lit = c.CreateSpriteVisual()?;
        lit.SetSize(whole)?;
        lit.SetBrush(&c.CreateSurfaceBrushWithSurface(&light)?)?;
        pen.layers.InsertAtTop(&lit)?;
        self.lit = Some(lit.clone());
        if arrives {
            fade(c, &lit, 0.0, 1.0, 420, 60)?;
        }

        let mut groups = Vec::new();
        let mut group = || -> Result<Pen> {
            let own = c.CreateContainerVisual()?;
            own.SetSize(whole)?;
            pen.layers.InsertAtTop(&own)?;
            let layers = own.Children()?;
            groups.push(Group { whole: own, index: groups.len() as i64 });
            Ok(Pen { gfx: pen.gfx, layers, scale: pen.scale })
        };
        let ask = group()?;
        self.draw_ask(&ask)?;
        let clock = group()?;
        draw_clock(&clock, arrives)?;
        let timer = group()?;
        self.draw_timer(&timer)?;
        for index in 0..Quick::ROW.len() {
            let own = group()?;
            self.draw_round(&own, index)?;
        }
        if arrives {
            for Group { whole, index } in groups {
                let late = TimeSpan { Duration: (30 + index * STEP_MS) * 10_000 };
                let rise = curve(0.5, 0.74).vector(
                    c,
                    Vector3::new(0.0, px(22.0), 0.0),
                    Vector3::new(0.0, 0.0, 0.0),
                )?;
                rise.SetDelayTime(late)?;
                whole.SetOffset(Vector3::new(0.0, px(22.0), 0.0))?;
                whole.StartAnimation(h!("Offset"), &rise)?;
                fade(c, &whole, 0.0, 1.0, 240, 30 + index * STEP_MS)?;
            }
        }
        Ok(())
    }

    /// A button's own layer, which rises about its middle.
    pub(super) fn button(&mut self, pen: &Pen, hit: Hit, area: (f32, f32, f32, f32)) -> Result<ContainerVisual> {
        let own = pen.gfx.compositor.CreateContainerVisual()?;
        own.SetSize(Vector2::new(area.2, area.3))?;
        own.SetOffset(Vector3::new(area.0, area.1, 0.0))?;
        own.SetCenterPoint(Vector3::new(area.2 / 2.0, area.3 / 2.0, 0.0))?;
        pen.layers.InsertAtTop(&own)?;
        self.hits.push((hit, area));
        self.buttons.push((hit, own.clone()));
        Ok(own)
    }

    fn draw_ask(&mut self, pen: &Pen) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let area = (px(SIDE), px(ASK.0), px(CARD.0 - SIDE * 2.0), px(ASK.1));
        let own = self.button(pen, Hit::Ask, area)?;
        let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
        let middle = area.3 / 2.0;
        inside.boxed((0.0, 0.0, area.2, area.3), middle, white(20), Some(white(16)))?;
        let ball = orb::put(&inside, 30.0, (px(26.0), middle))?;
        orb::breathe(&inside, &ball)?;
        let line = inside.text(strings::ask_line(), 16.5, false, CARD.0 - 110.0)?;
        inside.put(&line, px(54.0), middle)?.SetOpacity(0.80)?;
        Ok(())
    }

    /// How many minutes, or what is left of them.
    fn draw_timer(&mut self, pen: &Pen) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let c = &pen.gfx.compositor;
        let (left, top) = (px(SIDE), px(ROW.0));
        let (width, height) = (px(CARD.0 - SIDE * 2.0), px(ROW.1));
        let (middle, inset) = (top + height / 2.0, px(4.0));
        let Some((ends, whole)) = self.ends.zip(self.lasts) else {
            pen.boxed((left, top, width, height), height / 2.0, white(19), None)?;
            let sign = pen.gfx.glyph_brush(&[('\u{E916}', 1.0)], pen.scale * 1.05, Ink::Light)?;
            let sign = pen.put(&sign, left + px(17.0), middle)?;
            sign.SetOpacity(0.72)?;
            let start = left + px(48.0);
            let side = ((left + width - inset - start) / MINUTES.len() as f32).floor();
            for (index, minutes) in MINUTES.into_iter().enumerate() {
                let area = (start + index as f32 * side, top + inset, side, height - inset * 2.0);
                let own = self.button(pen, Hit::Start(minutes), area)?;
                let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
                // Seen once the pointer is there (`hover`).
                inside.boxed((0.0, 0.0, area.2, area.3), area.3 / 2.0, white(0), None)?;
                let label = inside.text(&strings::minutes(minutes), 14.0, true, side / pen.scale - 6.0)?;
                inside.put(&label, (area.2 - label.width) / 2.0, area.3 / 2.0)?;
            }
            return Ok(());
        };
        // Amber glass, and a ring that empties.
        let warm = c.CreateLinearGradientBrush()?;
        warm.SetStartPoint(Vector2::new(0.0, 0.0))?;
        warm.SetEndPoint(Vector2::new(1.0, 0.0))?;
        for (at, alpha) in [(0.0, 104), (1.0, 34)] {
            warm.ColorStops()?.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(at, rgba(255, 160, 60, alpha))?,
            )?;
        }
        let shape = c.CreateRoundedRectangleGeometry()?;
        shape.SetSize(Vector2::new(width, height))?;
        shape.SetCornerRadius(Vector2::new(height / 2.0, height / 2.0))?;
        let filled = c.CreateSpriteShapeWithGeometry(&shape)?;
        filled.SetFillBrush(&warm)?;
        let bed = c.CreateShapeVisual()?;
        bed.SetSize(Vector2::new(width, height))?;
        bed.SetOffset(Vector3::new(left, top, 0.0))?;
        bed.Shapes()?.Append(&filled)?;
        pen.layers.InsertAtTop(&bed)?;
        let rest = ends.saturating_duration_since(Instant::now());
        let share = (rest.as_secs_f32() / whole.as_secs_f32().max(1.0)).clamp(0.0, 1.0);
        ring(pen, (left + px(22.0), middle), 11.5, 3.2, share, AMBER, None)?;
        let label = pen.text(&remaining(rest), 20.0, true, 160.0)?;
        pen.put(&label, left + px(44.0), middle)?;
        let side = px(100.0);
        let area = (left + width - inset - side, top + inset, side, height - inset * 2.0);
        let own = self.button(pen, Hit::Stop, area)?;
        let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
        inside.boxed((0.0, 0.0, area.2, area.3), area.3 / 2.0, white(38), None)?;
        let word = inside.text(strings::stop_word(), 14.0, true, 92.0)?;
        inside.put(&word, (area.2 - word.width) / 2.0, area.3 / 2.0)?;
        Ok(())
    }

    /// One of the four, with its whole name under it.
    fn draw_round(&mut self, pen: &Pen, index: usize) -> Result<()> {
        let px = |value: f32| pen.px(value);
        let quick = Quick::ROW[index];
        let room = (CARD.0 - SIDE * 2.0) / Quick::ROW.len() as f32;
        let middle = px(SIDE + room * (index as f32 + 0.5));
        let side = px(ROUND);
        let on = match quick {
            Quick::Above => arrange::front().is_some_and(arrange::is_kept_above),
            Quick::Awake => arrange::awake(),
            Quick::Halves | Quick::Breath | Quick::Leave => false,
        };
        let area = ((middle - side / 2.0).round(), px(220.0), side, side);
        let own = self.button(pen, Hit::Quick(quick), area)?;
        // The name answers too.
        if let Some((_, hit)) = self.hits.last_mut() {
            *hit = (middle - px(room / 2.0), px(214.0), px(room), px(84.0));
        }
        let inside = Pen { gfx: pen.gfx, layers: own.Children()?, scale: pen.scale };
        lit_round(&inside, side, on.then_some(quick.lit()))?;
        let ink = if on { Ink::Dark } else { Ink::Light };
        let (word, glyph) = quick.sign();
        match glyph {
            Some(glyph) => {
                let sign = pen.gfx.glyph_brush(&[(glyph, 1.0)], pen.scale * 1.18, ink)?;
                inside.put(&sign, (side - sign.width) / 2.0, side / 2.0)?;
            }
            // A circle within a circle, as the scene it opens.
            None => {
                ring(&inside, (side / 2.0, side / 2.0), 9.5, 1.9, 1.0, white(255), None)?;
                let dot = px(8.0);
                let at = ((side - dot) / 2.0).round();
                inside.boxed((at, at, dot, dot), dot / 2.0, white(255), None)?;
            }
        }
        // A long name is a little smaller, never cut.
        let name = strings::island(word);
        let wide = pen.gfx.text_width(name, 1.0, 11.5)? * 1.05;
        let size = (11.5 * (room - 4.0) / wide).clamp(9.0, 11.5);
        let name = pen.text(name, size, on, room)?;
        let name = pen.put(&name, middle - name.width / 2.0, px(283.0))?;
        name.SetOpacity(if on { 1.0 } else { 0.76 })?;
        Ok(())
    }

    /// What the pointer is on rises; what it left goes back.
    pub(super) fn hover(&mut self, over: Option<Hit>) -> Result<()> {
        if self.over == over {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.over, over);
        if !system::animations_enabled() {
            return Ok(());
        }
        for (hit, own) in &self.buttons {
            let to = match hit {
                _ if Some(*hit) == over => match hit {
                    Hit::Quick(_) => 1.10,
                    Hit::Ask => 1.018,
                    _ => 1.06,
                },
                _ if Some(*hit) == before => 1.0,
                _ => continue,
            };
            let c = own.Compositor()?;
            for part in [h!("Scale.X"), h!("Scale.Y")] {
                own.StartAnimation(part, &curve(0.36, 0.62).scalar_to(&c, to)?)?;
            }
            if let Hit::Start(_) = hit {
                // The minutes have no button of their own until pointed at.
                own.SetOpacity(1.0)?;
            }
        }
        Ok(())
    }

    /// The button just pressed gives way and comes back.
    pub(super) fn bounce(&self, pressed: Hit) -> Result<()> {
        if !system::animations_enabled() {
            return Ok(());
        }
        for (_, own) in self.buttons.iter().filter(|(hit, _)| *hit == pressed) {
            let c = own.Compositor()?;
            let to = if self.over == Some(pressed) { 1.10 } else { 1.0 };
            let back = curve(0.42, 0.48).vector(
                &c,
                Vector3::new(0.84, 0.84, 1.0),
                Vector3::new(to, to, 1.0),
            )?;
            own.StartAnimation(h!("Scale"), &back)?;
        }
        Ok(())
    }
}

/// The time, the date under it, and the charge as a ring.
fn draw_clock(pen: &Pen, arrives: bool) -> Result<()> {
    let px = |value: f32| pen.px(value);
    let time = pen.text(&system::clock_time(false), 44.0, true, 220.0)?;
    pen.put(&time, px(TEXT - 1.0), px(106.0))?;
    let date = pen.text(&crate::menubar::long_date(), 13.5, false, 260.0)?;
    pen.put(&date, px(TEXT + 1.0), px(140.0))?.SetOpacity(0.70)?;
    if let Some(battery) = system::battery() {
        let at = (px(CARD.0 - TEXT - 28.0), px(112.0));
        let low = battery.percent <= 20 && !battery.charging;
        let color = if low { AMBER } else { MINT };
        let share = f32::from(battery.percent.min(100)) / 100.0;
        ring(pen, at, 24.0, 5.0, share, color, arrives.then_some(0.9))?;
        let number = pen.text(&battery.percent.to_string(), 16.0, true, 44.0)?;
        pen.put(&number, at.0 - number.width / 2.0, at.1)?;
        if battery.charging {
            // A spark on the ring's foot, on a dot of the card's black.
            let spark = pen.gfx.glyph_brush(&[('\u{E945}', 1.0)], pen.scale * 0.72, Ink::Light)?;
            let dot = px(17.0);
            let low = at.1 + px(23.0);
            pen.boxed((at.0 - dot / 2.0, low - dot / 2.0, dot, dot), dot / 2.0, rgba(5, 6, 14, 255), None)?;
            pen.put(&spark, at.0 - spark.width / 2.0, low)?;
        }
    }
    Ok(())
}

/// A round button of glass; `lit` makes it glow.
pub(super) fn lit_round(pen: &Pen, side: f32, lit: Option<(Color, Color)>) -> Result<()> {
    let c = &pen.gfx.compositor;
    let (above, below) = lit.unwrap_or((white(52), white(22)));
    let shine = c.CreateLinearGradientBrush()?;
    shine.SetStartPoint(Vector2::new(0.0, 0.0))?;
    shine.SetEndPoint(Vector2::new(0.0, 1.0))?;
    for (at, color) in [(0.0, above), (1.0, below)] {
        shine
            .ColorStops()?
            .Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
    }
    let circle = c.CreateEllipseGeometry()?;
    circle.SetCenter(Vector2::new(side / 2.0, side / 2.0))?;
    circle.SetRadius(Vector2::new(side / 2.0, side / 2.0))?;
    let shape = c.CreateSpriteShapeWithGeometry(&circle)?;
    shape.SetFillBrush(&shine)?;
    let visual = c.CreateShapeVisual()?;
    visual.SetSize(Vector2::new(side, side))?;
    visual.Shapes()?.Append(&shape)?;
    if lit.is_some() {
        let glow = glow(pen, side, above)?;
        pen.layers.InsertAtTop(&glow)?;
    }
    pen.layers.InsertAtTop(&visual)?;
    Ok(())
}

/// Light around a round of `side`.
fn glow(pen: &Pen, side: f32, color: Color) -> Result<SpriteVisual> {
    let c = &pen.gfx.compositor;
    let shadow = c.CreateDropShadow()?;
    let mask = pen.gfx.rounded_mask(side / 2.0)?;
    shadow.SetMask(&mask)?;
    shadow.SetBlurRadius(pen.px(22.0))?;
    shadow.SetColor(Color { A: 190, ..color })?;
    let host = c.CreateSpriteVisual()?;
    host.SetSize(Vector2::new(side, side))?;
    host.SetShadow(&shadow)?;
    Ok(host)
}

/// A ring round `at`, filled clockwise from the top; `fills` makes it fill in
/// so many seconds.
pub(super) fn ring(
    pen: &Pen,
    at: (f32, f32),
    radius: f32,
    thick: f32,
    share: f32,
    color: Color,
    fills: Option<f32>,
) -> Result<()> {
    let c = &pen.gfx.compositor;
    let (radius, thick) = (radius * pen.scale, thick * pen.scale);
    let side = ((radius + thick) * 2.0).ceil();
    let visual = c.CreateShapeVisual()?;
    visual.SetSize(Vector2::new(side, side))?;
    visual.SetOffset(Vector3::new(at.0 - side / 2.0, at.1 - side / 2.0, 0.0))?;
    visual.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
    visual.SetRotationAngleInDegrees(-90.0)?;
    let faint = Color { A: (u16::from(color.A) * 50 / 255) as u8, ..color };
    let parts = if share >= 0.999 { &[(1.0, false)][..] } else { &[(1.0, true), (share, false)][..] };
    for &(part, bed) in parts {
        let circle = c.CreateEllipseGeometry()?;
        circle.SetCenter(Vector2::new(side / 2.0, side / 2.0))?;
        circle.SetRadius(Vector2::new(radius, radius))?;
        circle.SetTrimEnd(part)?;
        let line = c.CreateSpriteShapeWithGeometry(&circle)?;
        line.SetStrokeBrush(&c.CreateColorBrushWithColor(if bed { faint } else { color })?)?;
        line.SetStrokeThickness(thick)?;
        line.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        line.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        visual.Shapes()?.Append(&line)?;
        if let Some(seconds) = fills.filter(|_| !bed) {
            circle.StartAnimation(h!("TrimEnd"), &curve(seconds, 1.0).scalar(c, 0.0, part)?)?;
        }
    }
    pen.layers.InsertAtTop(&visual)?;
    Ok(())
}

/// A small ring that goes round: something is on its way.
pub(super) fn waits(pen: &Pen, at: (f32, f32)) -> Result<()> {
    let c = &pen.gfx.compositor;
    let whole = c.CreateContainerVisual()?;
    let side = pen.px(18.0);
    whole.SetSize(Vector2::new(side, side))?;
    whole.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
    whole.SetOffset(Vector3::new((at.0 - side / 2.0).round(), (at.1 - side / 2.0).round(), 0.0))?;
    pen.layers.InsertAtTop(&whole)?;
    let inside = Pen { gfx: pen.gfx, layers: whole.Children()?, scale: pen.scale };
    ring(&inside, (side / 2.0, side / 2.0), 6.2, 2.0, 0.32, rgba(178, 152, 255, 255), None)?;
    if system::animations_enabled() {
        let turn = c.CreateScalarKeyFrameAnimation()?;
        turn.InsertKeyFrameWithEasingFunction(1.0, 360.0, &c.CreateLinearEasingFunction()?)?;
        turn.SetDuration(TimeSpan { Duration: 11_000_000 })?;
        turn.SetIterationBehavior(windows::UI::Composition::AnimationIterationBehavior::Forever)?;
        whole.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
    }
    Ok(())
}

/// From one opacity to another after `late` milliseconds, seen as `from` until then.
fn fade(
    c: &Compositor,
    visual: &impl Interface,
    from: f32,
    to: f32,
    long: i64,
    late: i64,
) -> Result<()> {
    let visual: windows::UI::Composition::Visual = visual.cast()?;
    let animation = c.CreateScalarKeyFrameAnimation()?;
    let whole = (long + late) as f32;
    animation.InsertKeyFrame(0.0, from)?;
    animation.InsertKeyFrame(late as f32 / whole, from)?;
    animation.InsertKeyFrame(1.0, to)?;
    animation.SetDuration(TimeSpan { Duration: (long + late) * 10_000 })?;
    visual.StartAnimation(h!("Opacity"), &animation)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_is_lit_in_its_corners_and_dark_behind_the_time() {
        let light = wash(1.0);
        assert_eq!((light.width, light.height), (404, 312));
        let at = |x: u32, y: u32| {
            let pixel = &light.bgra[((y * light.width + x) * 4) as usize..][..4];
            assert_eq!(pixel[3], 255);
            pixel[..3].iter().map(|own| u32::from(*own)).sum::<u32>()
        };
        assert!(at(40, 6) > 120, "{}", at(40, 6));
        assert!(at(60, 120) < 48, "{}", at(60, 120));
        assert!(at(200, 306) > 12);
    }
}
