//! One way of moving for the whole of Veluna: springs told by how long they
//! take (`response`, in seconds) and how much they pass their target
//! (`damping`: 1 not at all, 0.8 by a hair). Played by the compositor, so a
//! busy program does not make them stutter.

use anyhow::Result;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        Compositor, ScalarKeyFrameAnimation, Vector3KeyFrameAnimation,
    },
    core::HSTRING,
};
use windows_numerics::Vector3;

/// Points a spring is drawn through; between them it goes straight.
const POINTS: usize = 28;
/// How close to its target a spring counts as arrived.
const REST: f32 = 0.0015;

#[derive(Clone, Copy, Debug)]
pub struct Curve {
    pub response: f32,
    pub damping: f32,
}

pub const fn curve(response: f32, damping: f32) -> Curve {
    Curve { response, damping }
}

/// Popups and menus: quick, with the least life in them.
pub const POP: Curve = curve(0.34, 0.84);

impl Curve {
    fn speed(self) -> f32 {
        std::f32::consts::TAU / self.response
    }

    /// Seconds until it rests.
    pub fn seconds(self) -> f32 {
        let decay = self.speed() * self.damping.min(1.0);
        // Without overshoot the end drags on for longer.
        let extra = if self.damping >= 0.97 { 1.35 } else { 1.0 };
        -REST.ln() / decay * extra
    }

    /// How much of the way is done after `time`: from 0 to 1, past it on the way.
    pub fn at(self, time: f32) -> f32 {
        let (w, z) = (self.speed(), self.damping.clamp(0.05, 1.0));
        if time <= 0.0 {
            return 0.0;
        }
        if z > 0.995 {
            return 1.0 - (1.0 + w * time) * (-w * time).exp();
        }
        let own = w * (1.0 - z * z).sqrt();
        1.0 - (-z * w * time).exp()
            * ((own * time).cos() + z * w / own * (own * time).sin())
    }

    /// Moments and places of the points it is drawn through, both from 0 to 1.
    fn points(self) -> impl Iterator<Item = (f32, f32)> {
        let whole = self.seconds();
        (1..=POINTS).map(move |index| {
            let part = index as f32 / POINTS as f32;
            (part, if index == POINTS { 1.0 } else { self.at(part * whole) })
        })
    }

    fn span(self) -> TimeSpan {
        TimeSpan {
            Duration: (self.seconds() * 1e7) as i64,
        }
    }

    pub fn vector(self, c: &Compositor, from: Vector3, to: Vector3) -> Result<Vector3KeyFrameAnimation> {
        let linear = c.CreateLinearEasingFunction()?;
        let animation = c.CreateVector3KeyFrameAnimation()?;
        animation.InsertKeyFrame(0.0, from)?;
        for (part, done) in self.points() {
            let mix = |from: f32, to: f32| from + (to - from) * done;
            animation.InsertKeyFrameWithEasingFunction(
                part,
                Vector3::new(mix(from.X, to.X), mix(from.Y, to.Y), mix(from.Z, to.Z)),
                &linear,
            )?;
        }
        animation.SetDuration(self.span())?;
        Ok(animation)
    }

    pub fn scalar(self, c: &Compositor, from: f32, to: f32) -> Result<ScalarKeyFrameAnimation> {
        let linear = c.CreateLinearEasingFunction()?;
        let animation = c.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrame(0.0, from)?;
        for (part, done) in self.points() {
            animation.InsertKeyFrameWithEasingFunction(part, from + (to - from) * done, &linear)?;
        }
        animation.SetDuration(self.span())?;
        Ok(animation)
    }

    /// From wherever the property is when it starts.
    pub fn scalar_to(self, c: &Compositor, to: f32) -> Result<ScalarKeyFrameAnimation> {
        let linear = c.CreateLinearEasingFunction()?;
        let animation = c.CreateScalarKeyFrameAnimation()?;
        animation.SetScalarParameter(&HSTRING::from("target"), to)?;
        animation.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        for (part, done) in self.points() {
            animation.InsertExpressionKeyFrameWithEasingFunction(
                part,
                &HSTRING::from(format!(
                    "this.StartingValue + (target - this.StartingValue) * {done:.5}"
                )),
                &linear,
            )?;
        }
        animation.SetDuration(self.span())?;
        Ok(animation)
    }
}

/// How far an unfolding popup is: `part` of its time to `part` of its way.
pub fn unfold(part: f32) -> f32 {
    const PACE: f32 = 7.0;
    let part = part.clamp(0.0, 1.0);
    let at = |t: f32| 1.0 - (1.0 + PACE * t) * (-PACE * t).exp();
    at(part) / at(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_start_still_and_come_to_rest_in_time() {
        for (response, damping) in [(0.2, 1.0), (0.4, 0.8), (0.34, 0.84), (0.5, 0.7)] {
            let spring = curve(response, damping);
            assert_eq!(spring.at(0.0), 0.0);
            assert!(spring.at(0.004) < 0.02, "no jump at the start");
            assert!((spring.at(spring.seconds()) - 1.0).abs() < 0.004, "{response} {damping}");
            assert!(spring.seconds() < 1.0);
            let most = (0..400).map(|i| spring.at(i as f32 * 0.004)).fold(0.0, f32::max);
            assert!(most < 1.06);
            assert_eq!(damping < 1.0, most > 1.0001);
        }
    }

    #[test]
    fn popups_unfold_all_the_way_and_only_forward() {
        assert_eq!(unfold(0.0), 0.0);
        assert!((unfold(1.0) - 1.0).abs() < 1e-6);
        let steps: Vec<f32> = (0..=100).map(|i| unfold(i as f32 / 100.0)).collect();
        assert!(steps.windows(2).all(|pair| pair[1] >= pair[0]));
    }
}
