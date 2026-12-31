//! The window for a look inside a file (`veluna_shell::peek`): a sheet of dark
//! glass that grows out of the middle of the screen, shows the picture or the
//! first lines, and goes again with Space or Escape. The keyboard stays with
//! Explorer: the arrows choose the next file, and the sheet follows.

use anyhow::Result;
use veluna_shell::{
    peek::{Inside, Peek},
    system,
};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{ContainerVisual, Visual},
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            GetForegroundWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer,
            SetWindowPos,
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink},
    glass::{Backdrop, Tile},
    menubar::paint::{add_visual, rgba},
    motion::curve,
    overlay::{Event, Overlay, Pen, white},
};

const HEAD: f32 = 58.0;
const PAD: f32 = 14.0;
const ROUND: f32 = 26.0;
const SHADOW: f32 = 26.0;
/// The largest part of the screen it takes.
const MOST: (f32, f32) = (0.72, 0.80);
const TEXT: (f32, f32) = (680.0, 560.0);
const PLAIN: (f32, f32) = (440.0, 250.0);

/// Looks whether Explorer is still in front.
const WATCH: usize = 1;
const GONE: usize = 2;
const FADE_MS: u32 = 150;

pub struct Sheet {
    window: Overlay,
    peek: Peek,
    /// The window whose file it is.
    front: HWND,
    root: Option<ContainerVisual>,
    leaving: bool,
}

/// The longest side a picture is needed at.
pub fn side() -> u32 {
    system::primary_monitor().map_or(1600, |monitor| {
        let screen = monitor.screen;
        (screen.right - screen.left).max(screen.bottom - screen.top).clamp(800, 2048) as u32
    })
}

/// "3,4 MB".
fn bytes(size: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if size < 1024 {
        return format!("{size} B");
    }
    let mut value = size as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(value < 10.0);
    format!("{value:.digits$} {}", UNITS[unit]).replace('.', ",")
}

/// The sheet's size around a picture, never larger than the screen allows and
/// never narrower than its words need.
fn around((width, height): (f32, f32), room: (f32, f32)) -> (f32, f32) {
    let (most_wide, most_tall) = (room.0 * MOST.0 - PAD * 2.0, room.1 * MOST.1 - HEAD - PAD);
    let shrink = (most_wide / width).min(most_tall / height).min(1.0);
    ((width * shrink).max(320.0) + PAD * 2.0, (height * shrink).max(120.0) + HEAD + PAD)
}

impl Sheet {
    pub fn open(gfx: &Gfx, peek: Peek) -> Result<Self> {
        let mut sheet = Self {
            window: Overlay::new(gfx, w!("Veluna peek"))?,
            peek,
            // SAFETY: Read-only query.
            front: unsafe { GetForegroundWindow() },
            root: None,
            leaving: false,
        };
        sheet.draw(gfx, true)?;
        // SAFETY: A timer of our own window.
        unsafe { SetTimer(Some(sheet.window.hwnd), WATCH, 200, None) };
        Ok(sheet)
    }

    pub fn hwnd(&self) -> HWND {
        self.window.hwnd
    }

    pub fn path(&self) -> &std::path::Path {
        &self.peek.path
    }

    /// Another file was chosen: the sheet turns into it.
    pub fn turn(&mut self, gfx: &Gfx, peek: Peek) -> Result<()> {
        if self.leaving {
            return Ok(());
        }
        self.peek = peek;
        self.draw(gfx, false)
    }

    /// `true` when nothing is left to see.
    pub fn close(&mut self, gfx: &Gfx) -> Result<bool> {
        if self.leaving {
            return Ok(false);
        }
        let Some(root) = self.root.as_ref().filter(|_| system::animations_enabled()) else {
            return Ok(true);
        };
        self.leaving = true;
        let c = &gfx.compositor;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(TimeSpan { Duration: i64::from(FADE_MS) * 10_000 })?;
        root.StartAnimation(h!("Opacity"), &fade)?;
        let all = |value: f32| Vector3::new(value, value, 1.0);
        root.StartAnimation(h!("Scale"), &curve(0.2, 1.0).vector(c, all(1.0), all(0.92))?)?;
        // SAFETY: A timer of our own window.
        unsafe { SetTimer(Some(self.window.hwnd), GONE, FADE_MS + 10, None) };
        Ok(false)
    }

    /// `true` when it is to go at once.
    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<bool> {
        match event {
            Event::Close | Event::Timer(GONE) => Ok(true),
            Event::Click(..) | Event::Menu(..) => self.close(gfx),
            // SAFETY: Read-only query.
            Event::Timer(WATCH) if unsafe { GetForegroundWindow() } != self.front => self.close(gfx),
            _ => Ok(false),
        }
    }

    fn draw(&mut self, gfx: &Gfx, arrives: bool) -> Result<()> {
        let Some((screen, scale)) = system::window_screen(self.front.0 as isize)
            .or_else(|| system::primary_monitor().map(|monitor| monitor.screen))
            .map(|screen| {
                let point = windows::Win32::Foundation::POINT { x: screen.left, y: screen.top };
                (screen, system::monitor_at(point).map_or(1.0, |monitor| monitor.scale))
            })
        else {
            return Ok(());
        };
        let room = (
            (screen.right - screen.left) as f32 / scale,
            (screen.bottom - screen.top) as f32 / scale,
        );
        let (wide, tall) = match &self.peek.inside {
            Inside::Picture(image) => around((image.width as f32 / scale, image.height as f32 / scale), room),
            Inside::Text(_) => (TEXT.0.min(room.0 * MOST.0), TEXT.1.min(room.1 * MOST.1)),
            Inside::Icon(_) => PLAIN,
        };
        let px = |value: f32| (value * scale).round();
        let (width, height, shadow) = (px(wide), px(tall), px(SHADOW));
        let whole = Vector2::new(width + shadow * 2.0, height + shadow * 2.0);
        let left = (screen.left + screen.right) as f32 / 2.0 - whole.X / 2.0;
        let top = (screen.top + screen.bottom) as f32 / 2.0 - whole.Y / 2.0;
        let area = RECT {
            left: left.round() as i32,
            top: top.round() as i32,
            right: left.round() as i32 + whole.X as i32,
            bottom: top.round() as i32 + whole.Y as i32,
        };
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(whole)?;
        let layers = root.Children()?;
        let tile = Tile { left: shadow, top: shadow, width, height, radius: px(ROUND) };
        // Turning, the sheet itself is behind: it would bend its own picture.
        let glass = (arrives && !veluna_shell::performance::light())
            .then(|| Backdrop::capture(area, scale).ok())
            .flatten();
        if let Some(glass) = glass {
            let surface = gfx.image_surface(&glass.render(&[tile], scale))?;
            let brush = c.CreateSurfaceBrushWithSurface(&surface)?.cast()?;
            add_visual(c, &layers, &brush, 0.0, 0.0, whole.X, whole.Y)?;
        }
        let pen = Pen { gfx, layers, scale };
        let dark = if arrives { 150 } else { 246 };
        pen.boxed((shadow, shadow, width, height), px(ROUND), rgba(13, 15, 26, dark), Some(white(44)))?;
        self.draw_head(&pen, (shadow, width))?;
        self.draw_inside(&pen, (shadow + px(PAD), shadow + px(HEAD), width - px(PAD) * 2.0, height - px(HEAD) - px(PAD)))?;

        self.window.set_root(&root)?;
        if let Some(old) = self.root.replace(root.clone()) {
            crate::weather::close_tree(&old);
        }
        // SAFETY: Our own live window.
        unsafe {
            SetWindowPos(
                self.window.hwnd,
                Some(HWND_TOPMOST),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        if system::animations_enabled() {
            let visual: Visual = root.cast()?;
            visual.SetCenterPoint(Vector3::new(whole.X / 2.0, whole.Y / 2.0, 0.0))?;
            let all = |value: f32| Vector3::new(value, value, 1.0);
            let from = if arrives { 0.72 } else { 0.965 };
            visual.StartAnimation(h!("Scale"), &curve(0.40, 0.74).vector(c, all(from), all(1.0))?)?;
            let show = c.CreateScalarKeyFrameAnimation()?;
            show.InsertKeyFrame(0.0, if arrives { 0.0 } else { 0.55 })?;
            show.InsertKeyFrame(1.0, 1.0)?;
            show.SetDuration(TimeSpan { Duration: 140 * 10_000 })?;
            visual.StartAnimation(h!("Opacity"), &show)?;
        }
        Ok(())
    }

    /// Its name, and how large and how old it is.
    fn draw_head(&self, pen: &Pen, (edge, width): (f32, f32)) -> Result<()> {
        let left = edge + pen.px(20.0);
        let room = width / pen.scale - 40.0;
        let name = pen.text(&self.peek.name, 15.0, true, room)?;
        pen.put(&name, left, edge + pen.px(21.0))?;
        let size = match (self.peek.size, self.peek.items) {
            (Some(size), _) => bytes(size),
            (None, Some(count)) => crate::strings::items(count),
            _ => String::new(),
        };
        let line = [size, self.peek.modified.and_then(system::file_time).unwrap_or_default()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        let line = pen.text(&line, 12.0, false, room)?;
        pen.put(&line, left, edge + pen.px(40.0))?.SetOpacity(0.70)?;
        Ok(())
    }

    fn draw_inside(&self, pen: &Pen, (left, top, width, height): (f32, f32, f32, f32)) -> Result<()> {
        let c = &pen.gfx.compositor;
        match &self.peek.inside {
            Inside::Picture(image) | Inside::Icon(Some(image)) => {
                let (wide, tall) = (image.width as f32, image.height as f32);
                let most = if matches!(self.peek.inside, Inside::Icon(_)) { pen.px(128.0) } else { f32::MAX };
                let fit = (width / wide).min(height / tall).min(most / wide.max(tall)).min(1.0);
                let (wide, tall) = ((wide * fit).round(), (tall * fit).round());
                let surface = pen.gfx.image_surface(image)?;
                let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
                brush.SetBitmapInterpolationMode(
                    windows::UI::Composition::CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear,
                )?;
                let picture = add_visual(
                    c,
                    &pen.layers,
                    &brush.cast()?,
                    (left + (width - wide) / 2.0).round(),
                    (top + (height - tall) / 2.0).round(),
                    wide,
                    tall,
                )?;
                if matches!(self.peek.inside, Inside::Picture(_)) {
                    let outline = c.CreateRoundedRectangleGeometry()?;
                    outline.SetSize(Vector2::new(wide, tall))?;
                    outline.SetCornerRadius(Vector2::new(pen.px(14.0), pen.px(14.0)))?;
                    picture.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
                }
            }
            Inside::Text(text) => {
                pen.boxed((left, top, width, height), pen.px(16.0), white(14), None)?;
                let inner = pen.px(16.0);
                let lines = ((height - inner * 2.0) / pen.scale / 17.5).floor().max(1.0) as u32;
                let block = pen.gfx.text_block(text, pen.scale, 13.0, Ink::Light, width - inner * 2.0, lines)?;
                let (x, y) = ((left + inner).round(), (top + inner).round());
                let shown = add_visual(c, &pen.layers, &block.brush.cast()?, x, y, block.width, block.height)?;
                shown.SetOpacity(0.92)?;
            }
            Inside::Icon(None) => {}
        }
        Ok(())
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        veluna_shell::peek::set_open(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_people_write_them() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1536), "1,5 KB");
        assert_eq!(bytes(20 * 1024 * 1024), "20 MB");
        assert_eq!(bytes(1000 * 1024 * 1024), "1,0 GB");
    }

    #[test]
    fn the_sheet_fits_the_picture_and_the_screen() {
        let room = (1536.0, 864.0);
        let (wide, tall) = around((4000.0, 3000.0), room);
        assert!(wide <= room.0 * MOST.0 + 0.1 && tall <= room.1 * MOST.1 + 0.1);
        let shape = (wide - PAD * 2.0) / (tall - HEAD - PAD);
        assert!((shape - 4.0 / 3.0).abs() < 0.01);
        // A small picture is not blown up; its name still has room.
        assert_eq!(around((64.0, 64.0), room), (320.0 + PAD * 2.0, 120.0 + HEAD + PAD));
    }

    #[test]
    #[ignore = "shows the sheet on this screen"]
    fn tour() -> Result<()> {
        use crate::control_panel::tour::{prepare, settle, shoot_area};
        let _queue = prepare()?;
        let gfx = Gfx::new()?;
        let screen = system::monitor_rects().first().copied().unwrap_or_default();
        let place = std::env::temp_dir().join("veluna-peek-tour");
        std::fs::create_dir_all(&place)?;
        let text = place.join("salom.txt");
        std::fs::write(&text, "Salom, Mirkomil!\n\nBu fayl ochilmasdan ko‘rinyapti.\n".repeat(12))?;
        let read = |path: &std::path::Path| {
            veluna_shell::peek::load(path.to_path_buf(), side()).ok_or_else(|| anyhow::anyhow!("not read"))
        };
        let mut sheet = Sheet::open(&gfx, read(&text)?)?;
        settle(std::time::Duration::from_millis(700));
        shoot_area(screen, "r1-matn")?;
        let picture = std::path::Path::new(r"C:\Windows\Web\Wallpaper\Windows\img0.jpg");
        if picture.exists() {
            sheet.turn(&gfx, read(picture)?)?;
            settle(std::time::Duration::from_millis(700));
            shoot_area(screen, "r2-rasm")?;
        }
        sheet.turn(&gfx, read(&place)?)?;
        settle(std::time::Duration::from_millis(700));
        shoot_area(screen, "r3-papka")?;
        assert!(!sheet.close(&gfx)? || !system::animations_enabled());
        let _ = std::fs::remove_dir_all(place);
        Ok(())
    }
}
