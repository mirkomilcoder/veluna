//! A warm light over the whole screen, for tired eyes in the evening.
//!
//! Windows' magnifier multiplies every colour on its way to the screen, so
//! that nothing has to be drawn and no window lies over the others. It ends
//! with this program, whatever happens to it.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::UI::Magnification::{
    MAGCOLOREFFECT, MagInitialize, MagSetFullscreenColorEffect, MagUninitialize,
};

static ON: AtomicBool = AtomicBool::new(false);

/// How much of red, green and blue is left: a paper page under a lamp.
const WARM: [f32; 3] = [1.0, 0.87, 0.70];

#[must_use]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn effect(light: [f32; 3]) -> MAGCOLOREFFECT {
    let mut transform = [0.0; 25];
    for (channel, value) in light.into_iter().chain([1.0, 1.0]).enumerate() {
        transform[channel * 6] = value;
    }
    MAGCOLOREFFECT { transform }
}

/// `false` where Windows refuses, and then nothing changes.
pub fn set(warm: bool) -> bool {
    if warm == on() {
        return true;
    }
    // SAFETY: The effect is this process' own and goes with it; the
    // structure lives for the call.
    let done = unsafe {
        if warm {
            MagInitialize().as_bool() && MagSetFullscreenColorEffect(&effect(WARM)).as_bool()
        } else {
            let done = MagSetFullscreenColorEffect(&effect([1.0; 3])).as_bool();
            let _ = MagUninitialize();
            done
        }
    };
    if done {
        ON.store(warm, Ordering::Relaxed);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warm_light_takes_blue_and_leaves_red() {
        let warm = effect(WARM).transform;
        assert_eq!((warm[0], warm[18], warm[24]), (1.0, 1.0, 1.0));
        assert!(warm[12] < warm[6] && warm[6] < warm[0]);
        assert_eq!(warm.iter().filter(|value| **value != 0.0).count(), 5);
    }
}
