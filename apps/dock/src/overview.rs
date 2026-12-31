//! Veluna's Win+Tab: every open window laid out side by side over the
//! wallpaper, as macOS's Mission Control does. Windows glide from where they
//! are to their place and back, drawn live by DWM.

use std::{sync::mpsc, thread, time::Instant};

use anyhow::Result;
use veluna_core::spring::Spring;
use veluna_search::mirror::Mirror;
use veluna_shell::{icons::IconImage, imagery, switch_keys, system, system::Monitor, tracker};
use windows::{
    UI::Composition::{CompositionStretch, CompositionSurfaceBrush, ContainerVisual, SpriteVisual, Visual},
    Win32::{
        Foundation::{HWND, RECT},
        UI::{
            Input::KeyboardAndMouse::{
                VIRTUAL_KEY, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE,
                VK_TAB, VK_UP, VK_W,
            },
            WindowsAndMessaging::{
                GW_HWNDNEXT, GetTopWindow, GetWindow, HWND_TOPMOST, IsWindow, IsWindowVisible,
                SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer, SetWindowPos,
            },
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::Gfx,
    menubar::paint::{add_visual, rgba},
    overlay::{Event, Overlay, Pen, Ticker, white},
    thumbnails::Thumbnails,
};

mod veil;

use veil::Veil;

const WATCH: usize = 1;
const WATCH_MS: u32 = 120;
/// Speed of the spring the windows glide on: there in about a third of a
/// second, and back a little sooner, as the choice is made by then.
const GLIDE: f32 = 17.0;
const RETURN: f32 = 21.0;
/// How much the window under the pointer grows, and how fast.
const LIFT: f32 = 0.028;
const LIFT_SPEED: f32 = 32.0;
/// The wallpaper behind the windows is this wide: soft, so that the eye stays
/// on the windows, and quick to read on any PC.
const SOFT: u32 = 480;

const TOP: f32 = 158.0;
/// The strip of virtual desktops: its top, and the size and gap of its cards.
const STRIP: f32 = 44.0;
const CARD: (f32, f32) = (128.0, 72.0);
const CARD_GAP: f32 = 20.0;
/// The most icons on a card.
const CARD_ICONS: usize = 4;
const SIDE: f32 = 56.0;
const BOTTOM: f32 = 40.0;
const GAP: f32 = 36.0;
/// Room under each window for its icon and title.
const CAPTION: f32 = 44.0;
const ICON: f32 = 20.0;

/// Over the wallpaper, so that the windows stand out from any.
const SHADE: windows::UI::Color = rgba(6, 6, 18, 84);

type Area = (f32, f32, f32, f32);

pub struct Item {
    pub hwnd: isize,
    pub id: String,
    /// The app's name, which its icon tells already.
    pub app: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    /// Bring this window to the front, now: it is under the pictures.
    Activate(isize),
    /// Something about the virtual desktops, for Windows to do.
    Space(Space),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// So many desktops to the right.
    Go(i32),
    New,
    Close,
}

/// A virtual desktop, for the strip on top.
pub struct SpaceCard {
    pub name: String,
    pub current: bool,
    /// The apps open on it.
    pub ids: Vec<String>,
}

struct SpaceView {
    name: String,
    current: bool,
    icons: Vec<SpriteVisual>,
}

struct Window {
    hwnd: isize,
    app: String,
    /// From 0 to 1 while it is the chosen one.
    lift: Spring,
    /// Moves from one drawing of the captions to the next.
    icon: Option<SpriteVisual>,
    minimized: bool,
    /// Where it is on the screen, in this window's pixels.
    home: Area,
    from: Area,
    place: Area,
    now: Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Window(usize),
    Close(usize),
    Space(usize),
    CloseSpace(usize),
    NewSpace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Opening,
    Open,
    Closing,
}

pub struct Overview {
    overlay: Overlay,
    /// The desktop behind the windows, with its icons.
    _mirror: Option<Mirror>,
    /// The bare wallpaper, being read, which fades in over those icons.
    bare: Option<mpsc::Receiver<(IconImage, IconImage)>>,
    wallpaper: Option<SpriteVisual>,
    /// The windows' round corners, over their pictures.
    veil: Option<Veil>,
    monitor: Monitor,
    thumbnails: Thumbnails,
    windows: Vec<Window>,
    spaces: Vec<SpaceView>,
    /// The pictures of the virtual desktops.
    cards: ContainerVisual,
    captions: ContainerVisual,
    root: ContainerVisual,
    hits: Vec<(Hit, Area)>,
    chosen: Option<usize>,
    lit: Option<Hit>,
    pointer: Option<(f32, f32)>,
    phase: Phase,
    /// From 0 to 1 on the way to where it goes.
    glide: Spring,
    since: Option<Instant>,
    ticker: Option<Ticker>,
    /// The window in front when it opened.
    pub front: isize,
}

fn mix(from: Area, to: Area, share: f32) -> Area {
    let mix = |a: f32, b: f32| a + (b - a) * share;
    (
        mix(from.0, to.0),
        mix(from.1, to.1),
        mix(from.2, to.2),
        mix(from.3, to.3),
    )
}

fn rect(area: Area) -> RECT {
    RECT {
        left: area.0.round() as i32,
        top: area.1.round() as i32,
        right: (area.0 + area.2).round() as i32,
        bottom: (area.1 + area.3).round() as i32,
    }
}

fn contains(area: Area, x: f32, y: f32) -> bool {
    x >= area.0 && x < area.0 + area.2 && y >= area.1 && y < area.1 + area.3
}

/// Places windows of the given sizes and positions in rows inside `room`,
/// all shrunk by the same amount and as large as they fit, near where they
/// were. `caption` is kept free under each.
fn arrange(homes: &[Area], room: Area, gap: f32, caption: f32) -> Vec<Area> {
    let count = homes.len();
    let mut best: (f32, Vec<Vec<usize>>) = (0.0, Vec::new());
    let mut by_height: Vec<usize> = (0..count).collect();
    let middle = |i: usize| (homes[i].0 + homes[i].2 / 2.0, homes[i].1 + homes[i].3 / 2.0);
    by_height.sort_by(|&a, &b| middle(a).1.total_cmp(&middle(b).1));
    for rows in 1..=count {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut start = 0;
        for row in 0..rows {
            let end = count * (row + 1) / rows;
            let mut line = by_height[start..end].to_vec();
            line.sort_by(|&a, &b| middle(a).0.total_cmp(&middle(b).0));
            lines.push(line);
            start = end;
        }
        let tall: f32 = lines
            .iter()
            .map(|line| line.iter().map(|&i| homes[i].3).fold(1.0, f32::max))
            .sum();
        let high = room.3 - gap * (rows - 1) as f32 - caption * rows as f32;
        let wide = lines
            .iter()
            .map(|line| {
                let widths: f32 = line.iter().map(|&i| homes[i].2).sum();
                (room.2 - gap * (line.len() - 1) as f32) / widths.max(1.0)
            })
            .fold(f32::MAX, f32::min);
        // Never full size: it must look like a picture of the window.
        let scale = (high / tall).min(wide).min(0.72);
        if scale > best.0 {
            best = (scale, lines);
        }
    }
    let (scale, lines) = best;
    let mut places = vec![(room.0, room.1, 1.0, 1.0); count];
    let heights: Vec<f32> = lines
        .iter()
        .map(|line| line.iter().map(|&i| homes[i].3 * scale).fold(0.0, f32::max))
        .collect();
    let total = heights.iter().map(|h| h + caption).sum::<f32>()
        + gap * lines.len().saturating_sub(1) as f32;
    let mut top = room.1 + (room.3 - total) / 2.0;
    for (line, height) in lines.iter().zip(heights) {
        let width = line.iter().map(|&i| homes[i].2 * scale).sum::<f32>()
            + gap * line.len().saturating_sub(1) as f32;
        let mut left = room.0 + (room.2 - width) / 2.0;
        for &i in line {
            let (w, h) = (homes[i].2 * scale, homes[i].3 * scale);
            // Bottoms line up, so the titles do too.
            places[i] = (left, top + height - h, w, h);
            left += w + gap;
        }
        top += height + caption + gap;
    }
    places
}

/// Where card `index` of `count` goes on a screen this wide. The button
/// after the last one is narrower; all shrink when they would not fit.
fn space_place(index: usize, count: usize, wide: f32, scale: f32) -> Area {
    let button = CARD.1;
    let whole = count as f32 * (CARD.0 + CARD_GAP) + button;
    let shrink = ((wide / scale - SIDE * 2.0) / whole).min(1.0) * scale;
    let left = (wide - whole * shrink) / 2.0 + index as f32 * (CARD.0 + CARD_GAP) * shrink;
    let width = if index == count { button } else { CARD.0 };
    (
        left.round(),
        (STRIP * scale).round(),
        (width * shrink).round(),
        (CARD.1 * shrink).round(),
    )
}

/// The picture shrunk to about `width`, each pixel the mean of those it
/// covers.
fn shrink(image: &IconImage, width: u32) -> IconImage {
    let step = (image.width / width.max(1)).max(1) as usize;
    let (w, h) = (image.width as usize / step, image.height as usize / step);
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 4];
            for row in 0..step {
                let from = ((y * step + row) * image.width as usize + x * step) * 4;
                for pixel in image.bgra[from..from + step * 4].as_chunks::<4>().0 {
                    for (sum, &channel) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(channel);
                    }
                }
            }
            bgra.extend(sum.map(|sum| (sum / (step * step) as u32) as u8));
        }
    }
    IconImage {
        width: w as u32,
        height: h as u32,
        bgra,
    }
}

/// Neighbouring pixels mixed, so that the picture can be stretched over the
/// screen without its pixels being seen.
fn soften(image: &mut IconImage) {
    let (width, height) = (image.width as usize, image.height as usize);
    let mut line = vec![[0u8; 4]; width.max(height)];
    let mut run = |start: usize, step: usize, count: usize| {
        for (at, pixel) in line.iter_mut().take(count).enumerate() {
            let from = (start + at * step) * 4;
            pixel.copy_from_slice(&image.bgra[from..from + 4]);
        }
        for at in 0..count {
            let (before, after) = (at.saturating_sub(1), (at + 1).min(count - 1));
            let to = (start + at * step) * 4;
            for channel in 0..4 {
                let mixed = u16::from(line[before][channel])
                    + 2 * u16::from(line[at][channel])
                    + u16::from(line[after][channel]);
                image.bgra[to + channel] = ((mixed + 2) / 4) as u8;
            }
        }
    };
    for _ in 0..3 {
        (0..height).for_each(|y| run(y * width, 1, width));
        (0..width).for_each(|x| run(x, width, height));
    }
}

/// `title` without the app's name at its end: the icon beside it says that.
fn plain_title<'a>(title: &'a str, app: &str) -> &'a str {
    let app = app.trim().to_lowercase();
    [" - ", " \u{2014} ", " \u{2013} "]
        .iter()
        .filter_map(|between| title.rsplit_once(between))
        .max_by_key(|(rest, _)| rest.len())
        .filter(|(rest, last)| {
            let last = last.trim().to_lowercase();
            // "Google Chrome" for Chrome, "Word" for Microsoft Word.
            !rest.trim().is_empty()
                && last.chars().count() > 2
                && !app.is_empty()
                && (last.contains(&app) || app.contains(&last))
        })
        .map_or(title, |(rest, _)| rest.trim_end())
}

/// `area` larger by `share` of itself, around the same middle.
fn grown(area: Area, share: f32) -> Area {
    let (x, y) = (area.2 * share, area.3 * share);
    (area.0 - x / 2.0, area.1 - y / 2.0, area.2 + x, area.3 + y)
}

/// The nearest place from `from` towards (`dx`, `dy`).
fn toward(places: &[Area], from: usize, dx: f32, dy: f32) -> usize {
    let middle = |a: Area| (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
    let (x, y) = middle(places[from]);
    places
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != from)
        .filter_map(|(index, &place)| {
            let (px, py) = middle(place);
            let along = (px - x) * dx + (py - y) * dy;
            let aside = ((px - x) * dy).abs() + ((py - y) * dx).abs();
            (along > 8.0 && (dx == 0.0 || aside < along * 2.0))
                .then_some((index, along + aside * 2.0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(from, |(index, _)| index)
}

fn icon_visual(
    gfx: &Gfx,
    icons: &[(String, CompositionSurfaceBrush)],
    id: &str,
) -> Option<SpriteVisual> {
    let (_, brush) = icons.iter().find(|(known, _)| known == id)?;
    let visual = gfx.compositor.CreateSpriteVisual().ok()?;
    visual.SetBrush(brush).ok()?;
    Some(visual)
}

/// The lowest of `ours` in the stack of windows.
fn lowest(ours: &[HWND]) -> Option<HWND> {
    let mut found = None;
    // SAFETY: Read-only walk over the stack; it ends at the first failure.
    unsafe {
        let mut next = GetTopWindow(None).ok();
        while let Some(window) = next {
            if ours.contains(&window) && IsWindowVisible(window).as_bool() {
                found = Some(window);
            }
            next = GetWindow(window, GW_HWNDNEXT).ok();
        }
    }
    found
}

/// Reads the bare wallpaper away from the window's thread, with a small one
/// about `card` pixels wide.
fn read_wallpaper(screen: RECT, card: u32) -> Option<mpsc::Receiver<(IconImage, IconImage)>> {
    let window = tracker::foreground_window();
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("veluna-wallpaper".into())
        .spawn(move || {
            // While a living wallpaper plays, Windows' own picture is not
            // what is on the desktop. It plays on the main screen, whose
            // corner is where the screens are counted from.
            let living = crate::wallpaper::playing() && (screen.left, screen.top) == (0, 0);
            let image = living
                .then(crate::wallpaper::still::read)
                .flatten()
                .map(|still| shrink(&still, SOFT))
                .or_else(|| imagery::wallpaper(window, SOFT));
            if let Some(mut image) = image {
                let small = shrink(&image, card);
                soften(&mut image);
                let _ = sender.send((image, small));
            }
        })
        .ok()?;
    Some(receiver)
}

/// Comes a little closer while it fades in, as if the eye settled on it.
fn settle(gfx: &Gfx, visual: &SpriteVisual, size: Vector2) -> Result<()> {
    if !system::animations_enabled() {
        return Ok(());
    }
    visual.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
    let c = &gfx.compositor;
    let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.0), Vector2::new(0.0, 1.0))?;
    let animation = c.CreateVector3KeyFrameAnimation()?;
    animation.InsertKeyFrame(0.0, Vector3::new(1.05, 1.05, 1.0))?;
    animation.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &ease)?;
    animation.SetDuration(windows::Foundation::TimeSpan {
        Duration: 420 * 10_000,
    })?;
    visual.StartAnimation(h!("Scale"), &animation)?;
    Ok(())
}

fn fade(gfx: &Gfx, visual: &Visual, from: f32, to: f32, milliseconds: i64) -> Result<()> {
    let animation = gfx.compositor.CreateScalarKeyFrameAnimation()?;
    animation.InsertKeyFrame(0.0, from)?;
    animation.InsertKeyFrame(1.0, to)?;
    animation.SetDuration(windows::Foundation::TimeSpan {
        Duration: milliseconds * 10_000,
    })?;
    visual.StartAnimation(h!("Opacity"), &animation)?;
    Ok(())
}

fn space_views(
    gfx: &Gfx,
    spaces: Vec<SpaceCard>,
    icons: &[(String, CompositionSurfaceBrush)],
) -> Vec<SpaceView> {
    spaces
        .into_iter()
        .map(|space| SpaceView {
            icons: space
                .ids
                .iter()
                .filter_map(|id| icon_visual(gfx, icons, id))
                .take(CARD_ICONS)
                .collect(),
            name: space.name,
            current: space.current,
        })
        .collect()
}

impl Overview {
    /// `items` from front to back. `above`: our bar and dock, which stay over
    /// it as they do on a Mac.
    pub fn open(
        gfx: &Gfx,
        monitor: Monitor,
        items: Vec<Item>,
        spaces: Vec<SpaceCard>,
        icons: Vec<(String, CompositionSurfaceBrush)>,
        above: &[HWND],
    ) -> Result<Self> {
        let screen = monitor.screen;
        let size = Vector2::new(
            (screen.right - screen.left) as f32,
            (screen.bottom - screen.top) as f32,
        );
        let overlay = Overlay::new(gfx, w!("Veluna Win+Tab"))?;
        let mut thumbnails = Thumbnails::new(overlay.hwnd);
        // Windows stacks the pictures as they come: the front one last.
        let order: Vec<isize> = items.iter().rev().map(|item| item.hwnd).collect();
        thumbnails.sync(&order);
        let windows = items
            .into_iter()
            .filter_map(|item| {
                let whole = tracker::visible_rect(item.hwnd);
                let minimized = whole.is_none();
                let bounds = whole.or_else(|| tracker::normal_rect(item.hwnd))?;
                let mut home = (
                    (bounds.left - screen.left) as f32,
                    (bounds.top - screen.top) as f32,
                    (bounds.right - bounds.left).max(40) as f32,
                    (bounds.bottom - bounds.top).max(40) as f32,
                );
                // One minimized while maximized keeps its large picture.
                if minimized && let Some(size) = thumbnails.source(item.hwnd) {
                    let (w, h) = ((size.cx as f32).max(40.0), (size.cy as f32).max(40.0));
                    home.0 += (home.2 - w) / 2.0;
                    home.1 += (home.3 - h) / 2.0;
                    (home.2, home.3) = (w, h);
                }
                Some(Window {
                    hwnd: item.hwnd,
                    app: item.app,
                    lift: Spring::at(0.0, LIFT_SPEED),
                    icon: icon_visual(gfx, &icons, &item.id),
                    minimized,
                    home,
                    from: home,
                    place: home,
                    now: home,
                })
            })
            .collect();
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(size)?;
        // A little shade, so that the windows stand out from any wallpaper.
        let shade = c.CreateColorBrushWithColor(SHADE)?.cast()?;
        add_visual(c, &root.Children()?, &shade, 0.0, 0.0, size.X, size.Y)?;
        let cards = c.CreateContainerVisual()?;
        cards.SetSize(size)?;
        cards.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&cards)?;
        let spaces = space_views(gfx, spaces, &icons);
        let captions = c.CreateContainerVisual()?;
        captions.SetSize(size)?;
        root.Children()?.InsertAtTop(&captions)?;
        overlay.set_root(&root)?;
        let mut overview = Self {
            overlay,
            _mirror: None,
            bare: read_wallpaper(screen, (CARD.0 * monitor.scale) as u32),
            wallpaper: None,
            veil: None,
            monitor,
            thumbnails,
            windows,
            spaces,
            cards,
            captions,
            root,
            hits: Vec::new(),
            chosen: None,
            lit: None,
            pointer: None,
            phase: Phase::Opening,
            glide: Spring::at(0.0, GLIDE),
            since: None,
            ticker: None,
            front: tracker::foreground_window(),
        };
        overview.arrange();
        overview.place(0.0);
        overview.draw(gfx)?;
        let hwnd = overview.overlay.hwnd;
        let mirror = Mirror::new(screen);
        // SAFETY: Our own live windows.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(lowest(above).unwrap_or(HWND_TOPMOST)),
                screen.left,
                screen.top,
                screen.right - screen.left,
                screen.bottom - screen.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            SetTimer(Some(hwnd), WATCH, WATCH_MS, None);
        }
        if let Some(mirror) = &mirror {
            mirror.set_alpha(255);
            mirror.place(hwnd, screen);
        }
        overview._mirror = mirror;
        switch_keys::set_overview(Some(hwnd));
        overview.glide(Phase::Opening);
        Ok(overview)
    }

    pub fn scale(&self) -> f32 {
        self.monitor.scale
    }

    /// The desktops with the apps on them, read while it was opening.
    pub fn set_spaces(
        &mut self,
        gfx: &Gfx,
        spaces: Vec<SpaceCard>,
        icons: &[(String, CompositionSurfaceBrush)],
    ) -> Result<()> {
        self.spaces = space_views(gfx, spaces, icons);
        if self.phase == Phase::Open { self.draw(gfx) } else { Ok(()) }
    }

    pub fn hwnd(&self) -> HWND {
        self.overlay.hwnd
    }

    pub fn closing(&self) -> bool {
        self.phase == Phase::Closing
    }

    fn arrange(&mut self) {
        let scale = self.monitor.scale;
        let screen = self.monitor.screen;
        let room = (
            SIDE * scale,
            TOP * scale,
            (screen.right - screen.left) as f32 - SIDE * 2.0 * scale,
            (screen.bottom - screen.top) as f32 - (TOP + BOTTOM) * scale,
        );
        let homes: Vec<Area> = self.windows.iter().map(|window| window.home).collect();
        for (window, place) in
            self.windows
                .iter_mut()
                .zip(arrange(&homes, room, GAP * scale, CAPTION * scale))
        {
            window.from = window.now;
            window.place = place;
            // What it had grown is in `from` already.
            window.lift = Spring { target: window.lift.target, ..Spring::at(0.0, LIFT_SPEED) };
        }
    }

    fn glide(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = None;
        // Each glide starts from where the windows are now.
        let speed = if phase == Phase::Closing { RETURN } else { GLIDE };
        self.glide = Spring { target: 1.0, ..Spring::at(0.0, speed) };
        self.ticker = Some(Ticker::new(self.overlay.hwnd));
    }

    /// Moves every picture to `share` of its way.
    fn place(&mut self, share: f32) {
        for window in &mut self.windows {
            window.now = grown(
                mix(window.from, window.place, share),
                LIFT * window.lift.value,
            );
            let opacity = match (window.minimized, self.phase) {
                (true, Phase::Opening) => share,
                (true, Phase::Closing) => 1.0 - share,
                _ => 1.0,
            };
            self.thumbnails.place_at(
                window.hwnd,
                rect(window.now),
                (opacity * 255.0).round() as u8,
            );
        }
    }

    /// The round corners follow the pictures, which only they may cover.
    fn round(&mut self, gfx: &Gfx) -> Result<()> {
        let areas: Vec<Area> = self
            .windows
            .iter()
            .map(|window| {
                let now = rect(window.now);
                (
                    now.left as f32,
                    now.top as f32,
                    (now.right - now.left) as f32,
                    (now.bottom - now.top) as f32,
                )
            })
            .collect();
        let Some(veil) = &mut self.veil else {
            return Ok(());
        };
        veil.place(gfx, &areas)?;
        // The wallpaper may come before the windows are in place, or after.
        if !veil.shown {
            veil.shown = true;
            fade(gfx, &veil.root.cast()?, 0.0, 1.0, 160)?;
        }
        Ok(())
    }

    /// Puts the bare wallpaper in place once it has been read. `true` while
    /// it is still awaited.
    fn uncover(&mut self, gfx: &Gfx) -> Result<bool> {
        let Some(bare) = &self.bare else {
            return Ok(false);
        };
        let image = match bare.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Ok(true),
            image => image.ok(),
        };
        self.bare = None;
        if let Some((image, small)) = image {
            self.draw_cards(gfx, &small)?;
            let surface = gfx.image_surface(&image)?;
            let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::UniformToFill)?;
            let visual = gfx.compositor.CreateSpriteVisual()?;
            let size = self.root.Size()?;
            visual.SetSize(size)?;
            visual.SetBrush(&brush)?;
            self.root.Children()?.InsertAtBottom(&visual)?;
            fade(gfx, &visual.cast()?, 0.0, 1.0, 180)?;
            settle(gfx, &visual, size)?;
            self.wallpaper = Some(visual);
            // Without it the windows only keep their square corners.
            self.veil = Veil::new(
                gfx,
                self.overlay.hwnd,
                self.monitor.screen,
                &surface,
                (image.width as f32, image.height as f32),
                (10.0 * self.monitor.scale).round(),
                SHADE,
            )
            .inspect_err(|error| eprintln!("veluna: Win+Tab corners: {error:#}"))
            .ok();
        }
        Ok(false)
    }

    fn frame(&mut self, gfx: &Gfx) -> Result<Outcome> {
        let waiting = self.phase != Phase::Closing && self.uncover(gfx)?;
        // From the first frame, not from the click: a slow start is not cut.
        let now = Instant::now();
        let step = now.duration_since(self.since.replace(now).unwrap_or(now));
        if system::animations_enabled() {
            // A late frame moves as two would, not as ten.
            self.glide.step(step.as_secs_f32().min(0.05));
        } else {
            self.glide = Spring { target: 1.0, ..Spring::at(1.0, GLIDE) };
        }
        let step = step.as_secs_f32().min(0.05);
        for window in &mut self.windows {
            if system::animations_enabled() {
                window.lift.step(step);
            } else {
                window.lift = Spring::at(window.lift.target, LIFT_SPEED);
            }
        }
        let done = self.glide.value;
        self.place(done);
        if !self.glide.is_settled() {
            return Ok(Outcome::Stay);
        }
        if self.phase == Phase::Open {
            self.round(gfx)?;
        }
        if !waiting && self.windows.iter().all(|window| window.lift.is_settled()) {
            self.ticker = None;
        }
        if self.phase == Phase::Closing {
            return Ok(Outcome::Done);
        }
        if self.phase == Phase::Opening {
            self.phase = Phase::Open;
            self.draw(gfx)?;
            self.round(gfx)?;
            fade(gfx, &self.captions.cast()?, 0.0, 1.0, 120)?;
            fade(gfx, &self.cards.cast()?, 0.0, 1.0, 160)?;
        }
        Ok(Outcome::Stay)
    }

    /// Sends the windows back, with `window` in front.
    pub fn close(&mut self, gfx: &Gfx, window: Option<usize>) -> Result<Outcome> {
        if self.phase == Phase::Closing {
            return Ok(Outcome::Stay);
        }
        switch_keys::set_overview(None);
        // Its corners are of the wallpaper: not over windows on their way.
        self.veil = None;
        let chosen = window.and_then(|index| self.windows.get_mut(index));
        let hwnd = chosen.map(|window| {
            window.minimized = false;
            window.hwnd
        });
        if let Some(hwnd) = hwnd {
            self.thumbnails.raise(hwnd);
        }
        for window in &mut self.windows {
            window.from = window.now;
            window.place = window.home;
            window.lift = Spring::at(0.0, LIFT_SPEED);
        }
        if self.phase == Phase::Open {
            fade(gfx, &self.cards.cast()?, 1.0, 0.0, 120)?;
        }
        self.glide(Phase::Closing);
        if let Some(wallpaper) = &self.wallpaper {
            fade(gfx, &wallpaper.cast()?, 1.0, 0.0, 240)?;
        }
        self.draw(gfx)?;
        Ok(hwnd.map_or(Outcome::Stay, Outcome::Activate))
    }

    fn choose(&mut self, gfx: &Gfx, chosen: Option<usize>, lit: Option<Hit>) -> Result<()> {
        if self.chosen != chosen || self.lit != lit {
            self.chosen = chosen;
            self.lit = lit;
            for (index, window) in self.windows.iter_mut().enumerate() {
                window.lift.target = f32::from(chosen == Some(index));
            }
            if self.ticker.is_none() {
                self.since = None;
                self.ticker = Some(Ticker::new(self.overlay.hwnd));
            }
            self.draw(gfx)?;
        }
        Ok(())
    }

    pub fn key(&mut self, gfx: &Gfx, key: u16, shift: bool) -> Result<Outcome> {
        if self.phase == Phase::Closing {
            return Ok(Outcome::Stay);
        }
        let count = self.windows.len();
        let key = VIRTUAL_KEY(key);
        // 1 to 9: that desktop.
        if (0x31..=0x39).contains(&key.0) && usize::from(key.0 - 0x31) < self.spaces.len() {
            return self.go(gfx, usize::from(key.0 - 0x31));
        }
        if key == VK_ESCAPE || count == 0 {
            return self.close(gfx, None);
        }
        let places: Vec<Area> = self.windows.iter().map(|window| window.place).collect();
        let next = match (key, self.chosen) {
            (VK_RETURN | VK_SPACE, chosen) => return self.close(gfx, Some(chosen.unwrap_or(0))),
            (VK_DELETE | VK_W, Some(chosen)) => {
                tracker::request_close_window(self.windows[chosen].hwnd);
                return Ok(Outcome::Stay);
            }
            (VK_TAB, Some(chosen)) => (chosen + if shift { count - 1 } else { 1 }) % count,
            (VK_LEFT, Some(chosen)) => toward(&places, chosen, -1.0, 0.0),
            (VK_RIGHT, Some(chosen)) => toward(&places, chosen, 1.0, 0.0),
            (VK_UP, Some(chosen)) => toward(&places, chosen, 0.0, -1.0),
            (VK_DOWN, Some(chosen)) => toward(&places, chosen, 0.0, 1.0),
            (VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, None) => 0,
            _ => return Ok(Outcome::Stay),
        };
        self.choose(gfx, Some(next), None)?;
        Ok(Outcome::Stay)
    }

    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<Outcome> {
        match event {
            Event::Frame if self.ticker.is_some() => return self.frame(gfx),
            Event::Close => return Ok(Outcome::Done),
            Event::Timer(WATCH) if self.phase == Phase::Open => self.drop_closed(gfx)?,
            _ if self.phase == Phase::Closing => {}
            Event::Move(x, y) => {
                let start = *self.pointer.get_or_insert((x, y));
                if (start.0 - x).abs() + (start.1 - y).abs() < 4.0 {
                    return Ok(Outcome::Stay);
                }
                self.pointer = Some((f32::MIN, f32::MIN));
                let hit = self.hit(x, y);
                let chosen = match hit {
                    Some(Hit::Window(index) | Hit::Close(index)) => Some(index),
                    _ => self.chosen,
                };
                self.choose(gfx, chosen, hit.filter(|h| !matches!(h, Hit::Window(_))))?;
            }
            Event::Leave => self.choose(gfx, self.chosen, None)?,
            Event::Click(x, y) => {
                return match self.hit(x, y) {
                    Some(Hit::Window(index)) => self.close(gfx, Some(index)),
                    Some(Hit::Close(index)) => {
                        tracker::request_close_window(self.windows[index].hwnd);
                        Ok(Outcome::Stay)
                    }
                    Some(Hit::Space(index)) => self.go(gfx, index),
                    Some(Hit::CloseSpace(_)) => Ok(Outcome::Space(Space::Close)),
                    Some(Hit::NewSpace) => Ok(Outcome::Space(Space::New)),
                    None => self.close(gfx, None),
                };
            }
            _ => {}
        }
        Ok(Outcome::Stay)
    }

    /// To another virtual desktop, or back when it is this one.
    fn go(&mut self, gfx: &Gfx, index: usize) -> Result<Outcome> {
        let here = self.spaces.iter().position(|space| space.current).unwrap_or(0);
        if index == here || index >= self.spaces.len() {
            return self.close(gfx, None);
        }
        Ok(Outcome::Space(Space::Go(index as i32 - here as i32)))
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(_, area)| contains(*area, x, y))
            .map(|(hit, _)| *hit)
    }

    /// Closes the gap a closed window leaves.
    fn drop_closed(&mut self, gfx: &Gfx) -> Result<()> {
        let count = self.windows.len();
        let chosen = self
            .chosen
            .and_then(|index| self.windows.get(index))
            .map(|window| window.hwnd);
        self.windows.retain(|window| {
            let hwnd = HWND(window.hwnd as *mut _);
            // SAFETY: Plain queries.
            unsafe { IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool() }
        });
        if self.windows.len() == count {
            return Ok(());
        }
        let left: Vec<isize> = self.windows.iter().map(|window| window.hwnd).collect();
        self.thumbnails.sync(&left);
        self.chosen = chosen.and_then(|hwnd| left.iter().position(|&w| w == hwnd));
        for window in &mut self.windows {
            // Already here: no fading in again.
            window.minimized = false;
        }
        if let Some(veil) = &mut self.veil {
            veil.shown = false;
            veil.root.StopAnimation(h!("Opacity"))?;
            veil.root.SetOpacity(0.0)?;
        }
        self.arrange();
        self.glide(Phase::Opening);
        self.draw(gfx)
    }

    /// Titles, the outline of the chosen window and the button on top.
    fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        let c = &gfx.compositor;
        let scale = self.monitor.scale;
        let captions = c.CreateContainerVisual()?;
        captions.SetSize(self.root.Size()?)?;
        self.hits.clear();
        // Out of the old captions, which are closed with all in them.
        for icon in self.windows.iter().filter_map(|window| window.icon.as_ref()) {
            if let Ok(parent) = icon.Parent() {
                parent.Children()?.Remove(icon)?;
            }
        }
        if self.phase == Phase::Open {
            let pen = Pen {
                gfx,
                layers: captions.Children()?,
                scale,
            };
            self.draw_spaces(&pen)?;
            for index in 0..self.windows.len() {
                self.draw_caption(&pen, index)?;
            }
            if self.windows.is_empty() {
                let label = pen.text_within(crate::strings::no_windows(), 20.0, true, 600.0 * scale)?;
                let size = self.root.Size()?;
                pen.put(&label, (size.X - label.width) / 2.0, size.Y / 2.0)?;
            }
        }
        let old = std::mem::replace(&mut self.captions, captions);
        let layers = self.root.Children()?;
        layers.InsertAbove(&self.captions, &old)?;
        layers.Remove(&old)?;
        crate::weather::close_tree(&old);
        Ok(())
    }

    /// The strip of virtual desktops on top: a small picture of each with its
    /// apps, its name, and a button for one more.
    fn draw_spaces(&mut self, pen: &Pen) -> Result<()> {
        let several = self.spaces.len() > 1;
        for index in 0..self.spaces.len() {
            let area = self.space_area(index);
            let space = &self.spaces[index];
            let lit = matches!(self.lit, Some(Hit::Space(i) | Hit::CloseSpace(i)) if i == index);
            let edge = pen.px(if space.current { 3.0 } else { 2.0 });
            let around = (
                area.0 - edge,
                area.1 - edge,
                area.2 + edge * 2.0,
                area.3 + edge * 2.0,
            );
            if space.current && several {
                pen.ring(around, pen.px(12.0), pen.px(2.5))?;
            } else {
                pen.boxed(around, pen.px(12.0), white(0), Some(white(if lit { 190 } else { 60 })))?;
            }
            let label = pen.text_within(&space.name, 11.5, space.current, area.2 + pen.px(10.0))?;
            pen.put(
                &label,
                area.0 + (area.2 - label.width) / 2.0,
                area.1 + area.3 + pen.px(15.0),
            )?;
            self.hits.push((Hit::Space(index), area));
            if several && space.current && lit {
                let hit = Hit::CloseSpace(index);
                let (x, y, reach) = (area.0 + pen.px(4.0), area.1 + pen.px(4.0), pen.px(13.0));
                pen.cross(x, y, pen.px(20.0), self.lit == Some(hit))?;
                self.hits
                    .push((hit, (x - reach, y - reach, reach * 2.0, reach * 2.0)));
            }
        }
        let area = self.space_area(self.spaces.len());
        let lit = self.lit == Some(Hit::NewSpace);
        pen.boxed(area, pen.px(10.0), white(if lit { 70 } else { 28 }), Some(white(60)))?;
        let (x, y) = (area.0 + area.2 / 2.0, area.1 + area.3 / 2.0);
        let (long, thick) = (pen.px(15.0), pen.px(2.0));
        for (w, h) in [(long, thick), (thick, long)] {
            pen.boxed(
                ((x - w / 2.0).round(), (y - h / 2.0).round(), w, h),
                thick / 2.0,
                white(235),
                None,
            )?;
        }
        self.hits.push((Hit::NewSpace, area));
        Ok(())
    }

    /// Where the card of a desktop is; one past the last is the button's.
    fn space_area(&self, index: usize) -> Area {
        let screen = self.monitor.screen;
        space_place(
            index,
            self.spaces.len(),
            (screen.right - screen.left) as f32,
            self.monitor.scale,
        )
    }

    /// The cards' pictures, once the wallpaper has been read. They stay from
    /// one drawing of the names to the next.
    fn draw_cards(&self, gfx: &Gfx, small: &IconImage) -> Result<()> {
        let c = &gfx.compositor;
        let layers = self.cards.Children()?;
        let picture = gfx.image_surface(small)?;
        for (index, space) in self.spaces.iter().enumerate() {
            let area = self.space_area(index);
            let card = c.CreateContainerVisual()?;
            card.SetSize(Vector2::new(area.2, area.3))?;
            card.SetOffset(Vector3::new(area.0, area.1, 0.0))?;
            let shape = c.CreateRoundedRectangleGeometry()?;
            shape.SetSize(Vector2::new(area.2, area.3))?;
            let radius = (10.0 * self.monitor.scale).round();
            shape.SetCornerRadius(Vector2::new(radius, radius))?;
            card.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
            let brush = c.CreateSurfaceBrushWithSurface(&picture)?;
            brush.SetStretch(CompositionStretch::UniformToFill)?;
            add_visual(c, &card.Children()?, &brush.cast()?, 0.0, 0.0, area.2, area.3)?;
            let (side, gap) = (
                (20.0 * self.monitor.scale).round(),
                (5.0 * self.monitor.scale).round(),
            );
            let count = space.icons.len() as f32;
            let mut x = ((area.2 - count * side - (count - 1.0) * gap) / 2.0).round();
            for icon in &space.icons {
                icon.SetSize(Vector2::new(side, side))?;
                icon.SetOffset(Vector3::new(x, ((area.3 - side) / 2.0).round(), 0.0))?;
                card.Children()?.InsertAtTop(icon)?;
                x += side + gap;
            }
            layers.InsertAtTop(&card)?;
        }
        Ok(())
    }

    fn draw_caption(&mut self, pen: &Pen, index: usize) -> Result<()> {
        let window = &self.windows[index];
        let chosen = self.chosen == Some(index);
        let place = window.place;
        let edge = pen.px(4.0);
        self.hits.push((
            Hit::Window(index),
            (
                place.0,
                place.1,
                place.2,
                place.3 + pen.px(CAPTION),
            ),
        ));
        if chosen {
            let around = grown(place, LIFT);
            let ring = |edge: f32| {
                (
                    around.0 - edge,
                    around.1 - edge,
                    around.2 + edge * 2.0,
                    around.3 + edge * 2.0,
                )
            };
            // A thin line, as round as the window itself.
            pen.ring(ring(edge), pen.px(14.0), pen.px(2.0))?;
        }
        let icon = window.icon.as_ref();
        let (side, inset) = (pen.px(ICON), pen.px(10.0));
        let cross = if chosen { pen.px(26.0) } else { 0.0 };
        let icon_room = if icon.is_some() { side + pen.px(7.0) } else { 0.0 };
        let room = place.2.max(pen.px(150.0)) - inset * 2.0 - icon_room - cross;
        let title = tracker::title(window.hwnd);
        let label = pen.text_within(plain_title(&title, &window.app), 12.5, false, room)?;
        let (width, height) = (
            inset * 2.0 + icon_room + label.width + cross,
            pen.px(30.0),
        );
        let left = (place.0 + (place.2 - width) / 2.0).round();
        // Clear of the ring around the chosen one.
        let top = (place.1 + place.3 * (1.0 + LIFT / 2.0) + pen.px(11.0)).round();
        let fill = if chosen { rgba(24, 24, 40, 215) } else { rgba(24, 24, 40, 150) };
        pen.boxed((left, top, width, height), height / 2.0, fill, Some(white(48)))?;
        let middle = top + height / 2.0;
        if let Some(icon) = icon {
            icon.SetSize(Vector2::new(side, side))?;
            icon.SetOffset(Vector3::new(
                left + inset,
                (middle - side / 2.0).round(),
                0.0,
            ))?;
            pen.layers.InsertAtTop(icon)?;
        }
        pen.put(&label, left + inset + icon_room, middle)?;
        if chosen {
            let hit = Hit::Close(index);
            let (x, reach) = (left + width - pen.px(17.0), pen.px(15.0));
            pen.cross(x, middle, pen.px(20.0), self.lit == Some(hit))?;
            self.hits
                .push((hit, (x - reach, middle - reach, reach * 2.0, reach * 2.0)));
        }
        Ok(())
    }
}

impl Drop for Overview {
    fn drop(&mut self) {
        switch_keys::set_overview(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Area = (70.0, 105.0, 1780.0, 925.0);

    fn apart(a: Area, b: Area) -> bool {
        a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1
    }

    #[test]
    fn windows_fit_and_never_overlap() {
        for count in 1..40 {
            let homes: Vec<Area> = (0..count)
                .map(|i| {
                    let i = i as f32;
                    // Maximized, tall, wide and tiny ones, all piled up.
                    let size = [(1920.0, 1045.0), (420.0, 900.0), (1300.0, 300.0), (180.0, 90.0)]
                        [i as usize % 4];
                    (i * 13.0 % 700.0, i * 7.0 % 300.0, size.0, size.1)
                })
                .collect();
            let places = arrange(&homes, ROOM, 45.0, 55.0);
            for (i, &a) in places.iter().enumerate() {
                assert!(a.0 >= ROOM.0 - 0.5 && a.0 + a.2 <= ROOM.0 + ROOM.2 + 0.5, "{count}");
                assert!(a.1 >= ROOM.1 - 0.5 && a.1 + a.3 <= ROOM.1 + ROOM.3 + 0.5, "{count}");
                // The same shape as the window.
                assert!((a.2 / a.3 - homes[i].2 / homes[i].3).abs() < 0.01);
                // Its caption is free as well.
                let whole = (a.0, a.1, a.2, a.3 + 55.0);
                assert!(places.iter().skip(i + 1).all(|&b| apart(whole, b)), "{count}");
            }
        }
        assert!(arrange(&[], ROOM, 45.0, 55.0).is_empty());
    }

    #[test]
    fn desktop_cards_stay_on_the_screen_and_apart() {
        for scale in [1.0, 1.25, 2.0] {
            for count in 1..30 {
                let areas: Vec<Area> =
                    (0..=count).map(|i| space_place(i, count, 1920.0, scale)).collect();
                assert!(areas.windows(2).all(|pair| apart(pair[0], pair[1])));
                assert!(areas[0].0 >= 0.0);
                assert!(areas[count].0 + areas[count].2 <= 1920.0);
                assert!(areas[0].1 + areas[0].3 + 24.0 * scale <= TOP * scale);
                // In the middle of the screen.
                let (left, right) = (areas[0].0, 1920.0 - areas[count].0 - areas[count].2);
                assert!((left - right).abs() <= 3.0, "{left} {right}");
            }
        }
    }

    #[test]
    fn a_small_picture_keeps_its_colors() {
        let image = IconImage { width: 8, height: 4, bgra: [10, 20, 30, 255].repeat(32) };
        let small = shrink(&image, 2);
        assert_eq!((small.width, small.height), (2, 1));
        assert_eq!(small.bgra, [10, 20, 30, 255].repeat(2));
    }

    #[test]
    fn a_title_leaves_out_what_the_icon_says() {
        for (title, app, plain) in [
            ("Dars 3 - Claude - Google Chrome", "Google Chrome", "Dars 3 - Claude"),
            ("Reja.txt - Notepad", "Notepad", "Reja.txt"),
            ("Hisobot \u{2014} Word", "Microsoft Word", "Hisobot"),
            ("Veluna - Settings", "Chrome", "Veluna - Settings"),
            ("Google Chrome", "Google Chrome", "Google Chrome"),
            ("A - B", "", "A - B"),
            ("", "Chrome", ""),
        ] {
            assert_eq!(plain_title(title, app), plain);
        }
    }

    #[test]
    fn a_grown_window_keeps_its_middle_and_clear_of_its_neighbour() {
        let area = grown((100.0, 50.0, 200.0, 100.0), 0.1);
        assert_eq!(area, (90.0, 45.0, 220.0, 110.0));
        // The widest window on a 4K screen, with its ring.
        const { assert!(3840.0 * 0.72 * LIFT / 2.0 + 4.0 < GAP * 1.2) };
    }

    #[test]
    fn softening_keeps_a_flat_colour_and_evens_out_a_dot() {
        let mut flat = IconImage { width: 9, height: 5, bgra: [40, 90, 200, 255].repeat(45) };
        soften(&mut flat);
        assert_eq!(flat.bgra, [40, 90, 200, 255].repeat(45));
        let mut dot = IconImage { width: 9, height: 5, bgra: [0, 0, 0, 255].repeat(45) };
        dot.bgra[(2 * 9 + 4) * 4] = 255;
        soften(&mut dot);
        assert!(dot.bgra[(2 * 9 + 4) * 4] < 60 && dot.bgra[(2 * 9 + 5) * 4] > 0);
    }

    #[test]
    fn arrows_go_to_the_neighbour() {
        let grid = [
            (0.0, 0.0, 10.0, 10.0),
            (100.0, 0.0, 10.0, 10.0),
            (0.0, 100.0, 10.0, 10.0),
            (100.0, 100.0, 10.0, 10.0),
        ];
        assert_eq!(toward(&grid, 0, 1.0, 0.0), 1);
        assert_eq!(toward(&grid, 0, 0.0, 1.0), 2);
        assert_eq!(toward(&grid, 3, -1.0, 0.0), 2);
        assert_eq!(toward(&grid, 3, 0.0, -1.0), 1);
        assert_eq!(toward(&grid, 0, -1.0, 0.0), 0);
    }

    #[test]
    fn gliding_starts_and_ends_in_place() {
        let (a, b) = ((0.0, 0.0, 100.0, 50.0), (40.0, 60.0, 50.0, 25.0));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
    }
}
