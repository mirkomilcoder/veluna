//! A pause that covers the screen: Veluna's ball breathes, one thing to do at
//! a time, and the time that is left. There is always a way out of it.

use std::time::{Duration, Instant};

use anyhow::Result;
use veluna_shell::system::{self, Monitor};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{AnimationIterationBehavior, ContainerVisual, Visual},
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            GetSystemMetrics, HWND_TOPMOST, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
            SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer,
            SetWindowPos,
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    care::{self, Pool, Word},
    gfx::Gfx,
    live::orb,
    menubar::paint::rgba,
    overlay::{Event, Overlay, Pen, white},
};

const SECOND: usize = 1;
const GONE: usize = 2;
/// Another thing to do after so long.
const CHANGES: u64 = 50;
/// Begun by Veluna, it lets go only after so long: enough to stand up.
const HOLDS: Duration = Duration::from_secs(12);
const BUTTON: (f32, f32) = (236.0, 44.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    Stays,
    /// The whole of it was taken.
    Rested,
    /// The user is back early, or has something urgent.
    Early,
    Closed,
}

pub struct Rest {
    overlay: Overlay,
    root: ContainerVisual,
    words: ContainerVisual,
    monitor: Monitor,
    /// Where the main screen is in the window.
    at: (f32, f32),
    began: Instant,
    lasts: Duration,
    forced: bool,
    pool: Pool,
    said: u32,
    button: Option<(f32, f32, f32, f32)>,
    leaves: Option<Ends>,
}

impl Rest {
    pub fn new(gfx: &Gfx, lasts: Duration, forced: bool, pool: Pool, said: u32) -> Result<Self> {
        let monitor = system::primary_monitor().ok_or_else(|| anyhow::anyhow!("no screen"))?;
        let overlay = Overlay::new(gfx, w!("Veluna Rest"))?;
        // SAFETY: Only read numbers.
        let (left, top, width, height) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let c = &gfx.compositor;
        let whole = Vector2::new(width as f32, height as f32);
        let root = c.CreateContainerVisual()?;
        root.SetSize(whole)?;
        let night = c.CreateSpriteVisual()?;
        night.SetSize(whole)?;
        night.SetBrush(&c.CreateColorBrushWithColor(rgba(5, 7, 17, 246))?)?;
        root.Children()?.InsertAtTop(&night)?;
        let at = ((monitor.screen.left - left) as f32, (monitor.screen.top - top) as f32);
        let screen = (
            (monitor.screen.right - monitor.screen.left) as f32,
            (monitor.screen.bottom - monitor.screen.top) as f32,
        );
        // Light from below, as before a sunrise.
        let glow = c.CreateSpriteVisual()?;
        glow.SetSize(Vector2::new(screen.0, screen.1))?;
        glow.SetOffset(Vector3::new(at.0, at.1, 0.0))?;
        let light = c.CreateRadialGradientBrush()?;
        light.SetEllipseCenter(Vector2::new(0.5, 1.12))?;
        light.SetEllipseRadius(Vector2::new(0.72, 0.78))?;
        for (part, alpha) in [(0.0, 118), (0.3, 58), (0.6, 18), (1.0, 0)] {
            light.ColorStops()?.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(part, rgba(104, 122, 255, alpha))?,
            )?;
        }
        glow.SetBrush(&light)?;
        root.Children()?.InsertAtTop(&glow)?;
        let pen = Pen { gfx, layers: root.Children()?, scale: monitor.scale };
        let middle = at.0 + screen.0 / 2.0;
        let ball = orb::put(&pen, 148.0, (middle, at.1 + screen.1 * 0.36))?;
        if system::animations_enabled() {
            // Ten seconds in and out: where the heart follows the breath.
            let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.37, 0.0), Vector2::new(0.63, 1.0))?;
            let breath = c.CreateVector3KeyFrameAnimation()?;
            for (part, size) in [(0.0, 0.78), (0.45, 1.16), (1.0, 0.78)] {
                breath.InsertKeyFrameWithEasingFunction(part, Vector3::new(size, size, 1.0), &ease)?;
            }
            breath.SetDuration(TimeSpan { Duration: 100_000_000 })?;
            breath.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            ball.StartAnimation(h!("Scale"), &breath)?;
            let turn = c.CreateScalarKeyFrameAnimation()?;
            turn.InsertKeyFrameWithEasingFunction(1.0, 360.0, &c.CreateLinearEasingFunction()?)?;
            turn.SetDuration(TimeSpan { Duration: 240_000_000 })?;
            turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            ball.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
        }
        let words = c.CreateContainerVisual()?;
        words.SetSize(whole)?;
        root.Children()?.InsertAtTop(&words)?;
        overlay.set_root(&root)?;
        let mut rest = Self {
            overlay,
            root,
            words,
            monitor,
            at,
            began: Instant::now(),
            lasts,
            forced,
            pool,
            said,
            button: None,
            leaves: None,
        };
        rest.draw(gfx)?;
        rest.fade(0.0, 1.0, 900)?;
        // SAFETY: Our own window and its timer.
        unsafe {
            let _ = SetWindowPos(
                rest.overlay.hwnd,
                Some(HWND_TOPMOST),
                left,
                top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            SetTimer(Some(rest.overlay.hwnd), SECOND, 1000, None);
        }
        Ok(rest)
    }

    pub fn hwnd(&self) -> HWND {
        self.overlay.hwnd
    }

    /// Veluna began it, not the user.
    pub fn is_forced(&self) -> bool {
        self.forced
    }

    fn fade(&self, from: f32, to: f32, long: i64) -> Result<()> {
        let visual: Visual = self.root.cast()?;
        if !system::animations_enabled() {
            return Ok(visual.SetOpacity(to)?);
        }
        let fade = self.root.Compositor()?.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, from)?;
        fade.InsertKeyFrame(1.0, to)?;
        fade.SetDuration(TimeSpan { Duration: long * 10_000 })?;
        visual.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }

    fn leave(&mut self, ends: Ends) -> Result<Ends> {
        if self.leaves.is_none() {
            self.leaves = Some(ends);
            self.fade(1.0, 0.0, 420)?;
            // SAFETY: A timer of our own window.
            unsafe { SetTimer(Some(self.overlay.hwnd), GONE, 440, None) };
        }
        Ok(Ends::Stays)
    }

    fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        for child in self.words.Children()? {
            if let Ok(child) = child.cast::<ContainerVisual>() {
                self.words.Children()?.Remove(&child)?;
                crate::weather::close_tree(&child);
            }
        }
        let own = gfx.compositor.CreateContainerVisual()?;
        self.words.Children()?.InsertAtTop(&own)?;
        let scale = self.monitor.scale;
        let pen = Pen { gfx, layers: own.Children()?, scale };
        let screen = self.monitor.screen;
        let (width, height) = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
        let middle = self.at.0 + width / 2.0;
        let room = width / scale - 80.0;
        let put = |text: &str, size: f32, bold: bool, y: f32, opacity: f32| -> Result<()> {
            let label = pen.text(text, size, bold, room)?;
            pen.put(&label, middle - label.width / 2.0, y)?.SetOpacity(opacity)?;
            Ok(())
        };
        let passed = self.began.elapsed();
        let (title, line) = care::say(self.pool, self.said + (passed.as_secs() / CHANGES) as u32);
        let top = self.at.1 + height * 0.60;
        put(title, 34.0, true, top, 1.0)?;
        put(line, 18.0, false, top + pen.px(42.0), 0.78)?;
        let left = self.lasts.saturating_sub(passed).as_secs_f32().ceil() as u64;
        put(&format!("{}:{:02}", left / 60, left % 60), 22.0, true, top + pen.px(98.0), 0.92)?;
        self.button = None;
        if !self.forced || passed >= HOLDS {
            let (wide, tall) = (pen.px(BUTTON.0), pen.px(BUTTON.1));
            let area = ((middle - wide / 2.0).round(), self.at.1 + height - pen.px(108.0), wide, tall);
            pen.boxed(area, tall / 2.0, white(26), Some(white(22)))?;
            let word = care::word(if self.forced { Word::Urgent } else { Word::Back });
            let label = pen.text(word, 15.0, true, BUTTON.0 - 24.0)?;
            pen.put(&label, middle - label.width / 2.0, area.1 + tall / 2.0)?;
            self.button = Some(area);
        }
        Ok(())
    }

    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<Ends> {
        match event {
            Event::Timer(GONE) => return Ok(self.leaves.unwrap_or(Ends::Closed)),
            Event::Timer(SECOND) if self.leaves.is_none() => {
                if self.began.elapsed() >= self.lasts {
                    return self.leave(Ends::Rested);
                }
                self.draw(gfx)?;
            }
            Event::Click(x, y) => {
                if let Some((left, top, width, height)) = self.button
                    && (left..left + width).contains(&x)
                    && (top..top + height).contains(&y)
                {
                    return self.leave(Ends::Early);
                }
            }
            // The screens changed: it would cover the wrong ones.
            Event::Close => return Ok(Ends::Closed),
            _ => {}
        }
        Ok(Ends::Stays)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `VELUNA_SHOTS=<folder> cargo test -p veluna rest::tests::tour -- --ignored`
    #[test]
    #[ignore = "Covers this screen for a moment"]
    fn tour() -> Result<()> {
        use crate::control_panel::tour::{settle, shoot_area};
        let _queue = crate::overlay::test_queue()?;
        let gfx = Gfx::new()?;
        let screen = system::primary_monitor().ok_or_else(|| anyhow::anyhow!("no screen"))?.screen;
        for (name, forced) in [("w1-tanaffus", false), ("w2-nazorat", true)] {
            let mut rest = Rest::new(&gfx, Duration::from_secs(300), forced, Pool::Day, 3)?;
            settle(Duration::from_millis(1500));
            shoot_area(screen, name)?;
            assert_eq!(rest.button.is_none(), forced, "one that was begun holds for a moment");
            rest.began -= HOLDS;
            assert_eq!(rest.handle(&gfx, Event::Timer(SECOND))?, Ends::Stays);
            let (x, y, width, height) = rest.button.expect("always a way out");
            rest.handle(&gfx, Event::Click(x + width / 2.0, y + height / 2.0))?;
            assert_eq!(rest.handle(&gfx, Event::Timer(GONE))?, Ends::Early);
        }
        Ok(())
    }
}
