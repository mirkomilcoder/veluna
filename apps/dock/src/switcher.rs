//! Veluna's Alt+Tab: the row of large app icons on glass that macOS shows for
//! Command+Tab, and under it live pictures of the chosen app's windows.
//!
//! A quick Alt+Tab goes straight to the previous app without showing anything.

use std::collections::HashMap;

use anyhow::Result;
use veluna_shell::{switch_keys, system::Monitor, tracker};
use windows::{
    UI::Composition::{CompositionSurfaceBrush, ContainerVisual, SpriteVisual},
    Win32::{
        Foundation::RECT,
        Graphics::Dwm::DwmFlush,
        UI::{
            Input::KeyboardAndMouse::{
                VIRTUAL_KEY, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_Q, VK_RETURN, VK_RIGHT,
                VK_SPACE, VK_UP, VK_W,
            },
            WindowsAndMessaging::{
                HWND_TOPMOST, IsWindow, KillTimer, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow,
            },
        },
    },
    core::{Interface, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::Gfx,
    glass::{Backdrop, Tile},
    menubar::paint::{add_visual, rgba},
    overlay::{Event, Overlay, Pen, white},
    thumbnails::Thumbnails,
};

const SHOW: usize = 1;
const WATCH: usize = 2;
/// A tap of Alt+Tab is over before this; only then is there anything to see.
const SHOW_MS: u32 = 90;
const WATCH_MS: u32 = 40;

const CELL: f32 = 112.0;
const PAD: f32 = 16.0;
const NAME: f32 = 30.0;
const GAP: f32 = 14.0;
const THUMB_WIDTH: f32 = 224.0;
const THUMB_HEIGHT: f32 = 136.0;
const TITLE: f32 = 32.0;
const SHADOW: f32 = 40.0;
const CLOSE: f32 = 18.0;

pub struct SwitchApp {
    pub id: String,
    pub name: String,
    /// Most recently used first.
    pub windows: Vec<isize>,
}

/// What to do after an event.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// The pause is over: draw it, with the apps' icons.
    Show,
    Cancel,
    Choose(isize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    App(usize),
    Window(usize),
    Close(usize),
}

/// Which app and which of its windows is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Choice {
    app: usize,
    window: usize,
}

impl Choice {
    fn app(self, counts: &[usize], by: isize) -> Self {
        if counts.len() < 2 {
            return self.window(counts, by);
        }
        Self {
            app: (self.app as isize + by).rem_euclid(counts.len() as isize) as usize,
            window: 0,
        }
    }

    fn window(self, counts: &[usize], by: isize) -> Self {
        let count = counts.get(self.app).copied().unwrap_or(0).max(1) as isize;
        Self {
            window: (self.window as isize + by).rem_euclid(count) as usize,
            ..self
        }
    }
}

pub struct Switcher {
    overlay: Overlay,
    monitor: Monitor,
    apps: Vec<SwitchApp>,
    choice: Choice,
    shown: Option<Shown>,
    /// Where the pointer was when it appeared: it must move to choose.
    pointer: Option<(f32, f32)>,
}

struct Shown {
    backdrop: Option<Backdrop>,
    size: Vector2,
    cell: f32,
    sheet: ContainerVisual,
    /// Glass under the pictures, by how many it is wide.
    under: HashMap<usize, SpriteVisual>,
    /// Between the glass and the icons, and over the lower glass.
    marks: ContainerVisual,
    thumbnails: Thumbnails,
    hits: Vec<(Hit, (f32, f32, f32, f32))>,
    lit: Option<Hit>,
}

fn contains(area: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= area.0 && x < area.0 + area.2 && y >= area.1 && y < area.1 + area.3
}

/// The side of an app's cell so that `count` fit across `room`.
fn cell_side(count: usize, room: f32) -> f32 {
    ((room - PAD * 2.0) / count.max(1) as f32).min(CELL)
}

impl Switcher {
    pub fn open(gfx: &Gfx, monitor: Monitor, apps: Vec<SwitchApp>) -> Result<Self> {
        let overlay = Overlay::new(gfx, w!("Veluna Alt+Tab"))?;
        // SAFETY: Timers on our own window.
        unsafe {
            SetTimer(Some(overlay.hwnd), SHOW, SHOW_MS, None);
            SetTimer(Some(overlay.hwnd), WATCH, WATCH_MS, None);
        }
        Ok(Self {
            overlay,
            monitor,
            apps,
            choice: Choice::default(),
            shown: None,
            pointer: None,
        })
    }

    pub fn hwnd(&self) -> windows::Win32::Foundation::HWND {
        self.overlay.hwnd
    }

    pub fn scale(&self) -> f32 {
        self.monitor.scale
    }

    pub fn ids(&self) -> Vec<String> {
        self.apps.iter().map(|app| app.id.clone()).collect()
    }

    fn counts(&self) -> Vec<usize> {
        self.apps.iter().map(|app| app.windows.len()).collect()
    }

    pub fn move_app(&mut self, gfx: &Gfx, by: isize) -> Result<()> {
        self.choose(gfx, self.choice.app(&self.counts(), by))
    }

    pub fn move_window(&mut self, gfx: &Gfx, by: isize) -> Result<()> {
        self.choose(gfx, self.choice.window(&self.counts(), by))
    }

    fn choose(&mut self, gfx: &Gfx, choice: Choice) -> Result<()> {
        if self.choice == choice {
            return Ok(());
        }
        self.choice = choice;
        self.draw(gfx)
    }

    pub fn chosen(&self) -> Option<isize> {
        self.apps
            .get(self.choice.app)?
            .windows
            .get(self.choice.window)
            .copied()
    }

    pub fn key(&mut self, gfx: &Gfx, key: u16) -> Result<Outcome> {
        match VIRTUAL_KEY(key) {
            VK_ESCAPE => return Ok(Outcome::Cancel),
            VK_RETURN | VK_SPACE => {
                return Ok(self.chosen().map_or(Outcome::Cancel, Outcome::Choose));
            }
            VK_LEFT => self.move_app(gfx, -1)?,
            VK_RIGHT => self.move_app(gfx, 1)?,
            VK_DOWN => self.move_window(gfx, 1)?,
            VK_UP => self.move_window(gfx, -1)?,
            VK_DELETE | VK_W => self.close(self.choice.window),
            VK_Q => {
                if let Some(app) = self.apps.get(self.choice.app) {
                    for &window in &app.windows {
                        tracker::request_close_window(window);
                    }
                }
            }
            _ => {}
        }
        Ok(Outcome::Stay)
    }

    /// Asks the window to close; `watch` drops it once it has.
    fn close(&self, window: usize) {
        if let Some(app) = self.apps.get(self.choice.app)
            && let Some(&hwnd) = app.windows.get(window)
        {
            tracker::request_close_window(hwnd);
        }
    }

    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<Outcome> {
        match event {
            Event::Close => return Ok(Outcome::Cancel),
            Event::Timer(SHOW) => {
                // SAFETY: Our own timer.
                unsafe {
                    let _ = KillTimer(Some(self.overlay.hwnd), SHOW);
                }
                if self.shown.is_none() {
                    return Ok(Outcome::Show);
                }
            }
            Event::Timer(WATCH) => {
                // In case the release of Alt went unseen.
                if !switch_keys::alt_down() {
                    return Ok(self.chosen().map_or(Outcome::Cancel, Outcome::Choose));
                }
                return self.drop_closed(gfx);
            }
            Event::Move(x, y) => {
                let start = *self.pointer.get_or_insert((x, y));
                if (start.0 - x).abs() + (start.1 - y).abs() < 4.0 {
                    return Ok(Outcome::Stay);
                }
                self.pointer = Some((f32::MIN, f32::MIN));
                let hit = self.hit(x, y);
                match hit {
                    Some(Hit::App(app)) if app != self.choice.app => {
                        self.choose(gfx, Choice { app, window: 0 })?;
                    }
                    Some(Hit::Window(window) | Hit::Close(window))
                        if window != self.choice.window =>
                    {
                        self.choose(
                            gfx,
                            Choice {
                                window,
                                ..self.choice
                            },
                        )?;
                    }
                    _ => {}
                }
                self.light(gfx, hit)?;
            }
            Event::Leave => self.light(gfx, None)?,
            Event::Click(x, y) => match self.hit(x, y) {
                Some(Hit::Close(window)) => self.close(window),
                Some(Hit::App(app)) => {
                    self.choose(gfx, Choice { app, window: 0 })?;
                    return Ok(self.chosen().map_or(Outcome::Cancel, Outcome::Choose));
                }
                Some(Hit::Window(window)) => {
                    self.choice.window = window;
                    return Ok(self.chosen().map_or(Outcome::Cancel, Outcome::Choose));
                }
                None => {}
            },
            _ => {}
        }
        Ok(Outcome::Stay)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let shown = self.shown.as_ref()?;
        shown
            .hits
            .iter()
            .rev()
            .find(|(_, area)| contains(*area, x, y))
            .map(|(hit, _)| *hit)
    }

    /// Only the close buttons show that the pointer is on them.
    fn light(&mut self, gfx: &Gfx, hit: Option<Hit>) -> Result<()> {
        let lit = hit.filter(|hit| matches!(hit, Hit::Close(_)));
        if let Some(shown) = &mut self.shown
            && shown.lit != lit
        {
            shown.lit = lit;
            self.draw(gfx)?;
        }
        Ok(())
    }

    fn drop_closed(&mut self, gfx: &Gfx) -> Result<Outcome> {
        // SAFETY: Plain query.
        let open = |hwnd: isize| unsafe {
            IsWindow(Some(windows::Win32::Foundation::HWND(hwnd as *mut _))).as_bool()
                && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(
                    windows::Win32::Foundation::HWND(hwnd as *mut _),
                )
                .as_bool()
        };
        if self.apps.iter().all(|app| app.windows.iter().all(|&w| open(w))) {
            return Ok(Outcome::Stay);
        }
        let current = self.apps.get(self.choice.app).map(|app| app.id.clone());
        let apps = self.apps.len();
        for app in &mut self.apps {
            app.windows.retain(|&hwnd| open(hwnd));
        }
        self.apps.retain(|app| !app.windows.is_empty());
        if self.apps.is_empty() {
            return Ok(Outcome::Cancel);
        }
        let app = current
            .and_then(|id| self.apps.iter().position(|app| app.id == id))
            .unwrap_or(self.choice.app.min(self.apps.len() - 1));
        self.choice = Choice {
            app,
            window: self.choice.window.min(self.apps[app].windows.len() - 1),
        };
        if self.apps.len() != apps && self.shown.is_some() {
            // The row is shorter now: another picture altogether.
            return Ok(Outcome::Show);
        }
        self.draw(gfx)?;
        Ok(Outcome::Stay)
    }

    /// Draws it for the first time, or again for another number of apps.
    pub fn show(&mut self, gfx: &Gfx, icons: &[(String, CompositionSurfaceBrush)]) -> Result<()> {
        let scale = self.monitor.scale;
        let px = |value: f32| (value * scale).round();
        let screen = self.monitor.screen;
        let (screen_width, screen_height) = (
            (screen.right - screen.left) as f32,
            (screen.bottom - screen.top) as f32,
        );
        let room = screen_width / scale * 0.92;
        let cell = cell_side(self.apps.len(), room);
        let most = self.apps.iter().map(|app| app.windows.len()).max().unwrap_or(1);
        let row = px(cell) * self.apps.len() as f32 + px(PAD) * 2.0;
        let shadow = px(SHADOW);
        let width = row
            .max(under_width(most, scale, screen_width))
            .min(screen_width)
            + shadow * 2.0;
        let bar = px(cell + PAD * 2.0 + NAME - 8.0);
        let under = px(TITLE + THUMB_HEIGHT + PAD * 2.0 - 6.0);
        let height = bar + px(GAP) + under + shadow * 2.0;
        let size = Vector2::new(width, height);
        // The icons sit where macOS puts them, at the middle; the pictures
        // hang below.
        let left = screen.left + ((screen_width - width) / 2.0).round() as i32;
        let top = screen.top
            + ((screen_height - bar) / 2.0 - shadow - px(40.0))
                .min(screen_height - height)
                .round() as i32;
        let bounds = RECT {
            left,
            top,
            right: left + width as i32,
            bottom: top + height as i32,
        };
        let backdrop = match self.shown.take().and_then(|shown| shown.backdrop) {
            // Already on screen, so it cannot be read again; the size may
            // differ, and then plain glass will do.
            Some(old) if old.size() == (width as usize, height as usize) => Some(old),
            Some(_) => None,
            None => {
                // SAFETY: Waits for one frame at most.
                unsafe {
                    let _ = DwmFlush();
                }
                Backdrop::capture(bounds, scale).ok()
            }
        };
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(size)?;
        let sheet = c.CreateContainerVisual()?;
        sheet.SetSize(size)?;
        root.Children()?.InsertAtTop(&sheet)?;
        let marks = c.CreateContainerVisual()?;
        marks.SetSize(size)?;
        let layers = sheet.Children()?;
        let row_left = ((width - row) / 2.0).round();
        let glass = Tile {
            left: row_left,
            top: shadow,
            width: row,
            height: bar,
            radius: px(34.0),
        };
        lay_glass(gfx, &layers, backdrop.as_ref(), glass, scale, size)?;
        layers.InsertAtTop(&marks)?;
        let mut hits = Vec::new();
        let side = px(cell * 0.80);
        for (index, app) in self.apps.iter().enumerate() {
            let x = row_left + px(PAD) + px(cell) * index as f32;
            let y = shadow + px(PAD);
            hits.push((Hit::App(index), (x, y, px(cell), px(cell))));
            if let Some((_, brush)) = icons.iter().find(|(id, _)| *id == app.id) {
                let inset = ((px(cell) - side) / 2.0).round();
                add_visual(c, &layers, &brush.cast()?, x + inset, y + inset, side, side)?;
            }
        }
        self.overlay.set_root(&root)?;
        self.shown = Some(Shown {
            backdrop,
            size,
            cell,
            sheet,
            under: HashMap::new(),
            marks,
            thumbnails: Thumbnails::new(self.overlay.hwnd),
            hits,
            lit: None,
        });
        self.draw(gfx)?;
        // SAFETY: Our own live window.
        unsafe {
            SetWindowPos(
                self.overlay.hwnd,
                Some(HWND_TOPMOST),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            let _ = ShowWindow(self.overlay.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    /// Everything that depends on the choice.
    fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        let scale = self.monitor.scale;
        let screen_width = (self.monitor.screen.right - self.monitor.screen.left) as f32;
        let choice = self.choice;
        let (Some(shown), Some(app)) = (&mut self.shown, self.apps.get(choice.app)) else {
            return Ok(());
        };
        let c = &gfx.compositor;
        let marks = c.CreateContainerVisual()?;
        marks.SetSize(shown.size)?;
        let pen = Pen {
            gfx,
            layers: marks.Children()?,
            scale,
        };
        let px = |value: f32| (value * scale).round();
        shown.hits.retain(|(hit, _)| matches!(hit, Hit::App(_)));
        if let Some((_, area)) = shown.hits.get(choice.app).copied() {
            pen.boxed(area, px(24.0), white(46), Some(white(38)))?;
            let label = pen.text(&app.name, 13.5, true, shown.size.X - px(SHADOW * 2.0 + 40.0))?;
            let row = shown.hits.len() as f32 * area.2 + px(PAD) * 2.0;
            let edge = (shown.size.X - row) / 2.0 + px(14.0);
            // Under its icon, but never off the glass.
            let left = (area.0 + (area.2 - label.width) / 2.0)
                .min(shown.size.X - edge - label.width)
                .max(edge.min((shown.size.X - label.width) / 2.0));
            pen.put(&label, left, area.1 + area.3 + px(NAME / 2.0))?;
        }

        let count = app.windows.len();
        let tile_width = under_width(count, scale, screen_width);
        let tile_top = px(SHADOW) + px(shown.cell + PAD * 2.0 + NAME - 8.0) + px(GAP);
        let tile = Tile {
            left: ((shown.size.X - tile_width) / 2.0).round(),
            top: tile_top,
            width: tile_width,
            height: px(TITLE + THUMB_HEIGHT + PAD * 2.0 - 6.0),
            radius: px(26.0),
        };
        if !shown.under.contains_key(&count) {
            let layers = shown.sheet.Children()?;
            let glass = lay_glass(gfx, &layers, shown.backdrop.as_ref(), tile, scale, shown.size)?;
            layers.Remove(&glass)?;
            layers.InsertAtBottom(&glass)?;
            shown.under.insert(count, glass);
        }
        for (wide, glass) in &shown.under {
            glass.SetIsVisible(*wide == count)?;
        }
        shown.thumbnails.sync(&app.windows);
        let slot = (tile.width - px(PAD) * 2.0 - px(12.0) * (count - 1) as f32) / count as f32;
        for (index, &window) in app.windows.iter().enumerate() {
            let left = (tile.left + px(PAD) + (slot + px(12.0)) * index as f32).round();
            let top = tile.top + px(PAD - 4.0);
            let chosen = index == choice.window;
            let area = (
                left - px(6.0),
                top - px(3.0),
                slot + px(12.0),
                tile.height - px(PAD * 2.0 - 14.0),
            );
            if chosen {
                pen.boxed(area, px(16.0), white(40), None)?;
            }
            shown.hits.push((Hit::Window(index), area));
            let middle = top + px(TITLE / 2.0 - 1.0);
            let side = px(CLOSE);
            let title = pen.text(
                &tracker::title(window),
                12.0,
                false,
                slot - side - px(12.0),
            )?;
            pen.put(&title, left + px(2.0), middle)?;
            let (x, reach) = (left + slot - side / 2.0 - px(1.0), px(13.0));
            pen.cross(x, middle, side, shown.lit == Some(Hit::Close(index)))?;
            shown.hits.push((
                Hit::Close(index),
                (x - reach, middle - reach, reach * 2.0, reach * 2.0),
            ));
            shown.thumbnails.place(
                window,
                (
                    left,
                    top + px(TITLE),
                    slot,
                    tile.height - px(TITLE + PAD * 2.0 - 6.0),
                ),
                crate::thumbnails::Corners::default(),
                255,
            );
        }
        let old = std::mem::replace(&mut shown.marks, marks);
        let layers = shown.sheet.Children()?;
        layers.InsertAbove(&shown.marks, &old)?;
        layers.Remove(&old)?;
        crate::weather::close_tree(&old);
        Ok(())
    }
}

/// How wide the glass under `count` pictures is.
fn under_width(count: usize, scale: f32, screen: f32) -> f32 {
    let px = |value: f32| (value * scale).round();
    let count = count.max(1) as f32;
    (px(THUMB_WIDTH) * count + px(12.0) * (count - 1.0) + px(PAD) * 2.0).min(screen * 0.92)
}

/// One tile of glass over the whole window, or a plain dark one when there is
/// no picture to bend.
fn lay_glass(
    gfx: &Gfx,
    layers: &windows::UI::Composition::VisualCollection,
    backdrop: Option<&Backdrop>,
    tile: Tile,
    scale: f32,
    size: Vector2,
) -> Result<SpriteVisual> {
    let c = &gfx.compositor;
    if let Some(backdrop) = backdrop {
        let surface = gfx.image_surface(&backdrop.render(&[tile], scale))?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?.cast()?;
        return add_visual(c, layers, &brush, 0.0, 0.0, size.X, size.Y);
    }
    let plain = c.CreateSpriteVisual()?;
    plain.SetSize(size)?;
    plain.SetOffset(Vector3::new(0.0, 0.0, 0.0))?;
    crate::menubar::paint::add_rounded_box(
        c,
        &plain.Children()?,
        tile.left,
        tile.top,
        tile.width,
        tile.height,
        tile.radius,
        rgba(44, 44, 58, 244),
        Some(white(70)),
    )?;
    layers.InsertAtTop(&plain)?;
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_goes_round_apps_and_then_windows() {
        let counts = [2, 1, 3];
        let start = Choice::default();
        assert_eq!(start.app(&counts, 1), Choice { app: 1, window: 0 });
        assert_eq!(start.app(&counts, -1), Choice { app: 2, window: 0 });
        assert_eq!(start.window(&counts, 1), Choice { app: 0, window: 1 });
        assert_eq!(start.window(&counts, 2), start);
        // One app alone: Alt+Tab goes through its windows.
        assert_eq!(start.app(&[3], 1), Choice { app: 0, window: 1 });
        // Nothing is left to choose after a window closed.
        assert_eq!(start.window(&[], 1), start);
    }

    #[test]
    fn any_number_of_apps_fits_the_screen() {
        for count in 1..60 {
            let cell = cell_side(count, 1413.0);
            assert!(cell <= CELL && cell * count as f32 + PAD * 2.0 <= 1413.1);
        }
        assert!(under_width(30, 1.25, 1920.0) < 1920.0);
    }
}
