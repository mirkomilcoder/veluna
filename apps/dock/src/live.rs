//! Veluna's live island: a small black capsule in the middle of the menu bar
//! that grows, as the iPhone's Dynamic Island does, to tell of what just
//! changed (volume, charger, network, Bluetooth, keyboard language, a new
//! version) and opens into a card with the clock and a focus timer.
//!
//! The shape moves with the compositor's own springs, so growing it costs the
//! program nothing per frame, and an idle island has no timer at all.

use std::time::{Duration, Instant};

use anyhow::Result;
use veluna_shell::{
    arrange,
    happenings::Happening,
    system,
};
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{
            CompositionDrawingSurface, CompositionRoundedRectangleGeometry, ContainerVisual,
            SpriteVisual, Visual,
        },
    },
    Win32::{
        Foundation::RECT,
        UI::WindowsAndMessaging::{
            GW_HWNDPREV, GWLP_USERDATA, GetWindow, HWND_TOPMOST, KillTimer, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
            SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

/// How the island grows, with a little life, and how it draws back in.
const GROWS: Curve = curve(0.44, 0.78);
const SHRINKS: Curve = curve(0.34, 1.0);

use crate::{
    motion::{Curve, curve},
    gfx::{Gfx, Ink},
    glass_board::{self, Shape, Slot},
    menubar::paint::rgba,
    overlay::{Event, Overlay, Pen, white},
};

const BACK: usize = 1;
const SHRINK: usize = 2;
const SECOND: usize = 3;
const LEAVE: usize = 4;
const OPEN: usize = 5;
const BREATHED: usize = 6;
const ANSWER: usize = 7;
const SPOKEN: usize = 8;
/// How long the pointer rests on the island before it opens by itself.
const OPEN_MS: u32 = 350;

/// The window's logical width; the shapes are centred in it.
const CANVAS: f32 = 520.0;
const TOP: f32 = 4.0;
/// Room under the open card for the shade it throws.
const BELOW: f32 = 70.0;
/// A notch hangs from the edge of the screen: this much of it is above.
const ABOVE: f32 = 40.0;
const IDLE: (f32, f32) = (122.0, 34.0);
const HOVERED: (f32, f32) = (130.0, 34.0);
const COUNTING: (f32, f32) = (112.0, 34.0);
const PILL_HEIGHT: f32 = 34.0;
/// The round of colours before the word.
const ORB: f32 = 16.0;
const MINUTES: [u32; 4] = [5, 15, 25, 60];
/// Room for the microphone's wave.
const WAVE: f32 = 38.0;

const fn solid(r: u8, g: u8, b: u8) -> Color {
    Color { A: 255, R: r, G: g, B: b }
}

const GREEN: Color = solid(48, 209, 88);
const BLUE: Color = solid(10, 132, 255);
const RED: Color = solid(255, 69, 58);
const ORANGE: Color = solid(255, 159, 10);
const GREY: Color = solid(118, 118, 128);
const VIOLET: Color = solid(112, 98, 240);

/// What the island follows, read from the menu bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub volume: Option<(u8, bool)>,
    pub battery: Option<(u8, bool)>,
    /// `Some(true)` on Wi-Fi, `Some(false)` on a cable, `None` offline.
    pub network: Option<bool>,
    pub bluetooth: bool,
    pub caps: bool,
    /// Windows' battery saver.
    pub saver: bool,
    pub microphone: bool,
    pub camera: bool,
    pub input: Option<String>,
    /// How often the user has changed it (`keyboard::Language`).
    pub input_switches: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Activity {
    Volume(u8, bool),
    Charging(u8),
    OnBattery(u8),
    LowBattery(u8),
    Online(bool),
    Offline,
    Bluetooth(bool),
    Input(String),
    TimerDone,
    /// A new version is downloaded and checked, waiting for a click.
    Update(String),
    /// Something happened: told in two lines.
    News(News),
}

impl Activity {
    fn seconds(&self) -> f32 {
        match self {
            Self::Input(_) => 1.1,
            Self::Volume(..) => 1.6,
            Self::TimerDone => 8.0,
            Self::LowBattery(_) => 5.0,
            Self::News(news) => news.seconds,
            _ => 2.6,
        }
    }

    /// The light it throws on the wallpaper; none for what is no news.
    fn glow(&self) -> [f32; 4] {
        match self {
            Self::Charging(_) => [0.22, 1.0, 0.5, 0.85],
            Self::LowBattery(_) | Self::Offline => [1.0, 0.2, 0.2, 0.7],
            Self::TimerDone => [1.0, 0.62, 0.2, 0.85],
            Self::Update(_) => [0.55, 0.5, 1.0, 0.6],
            Self::News(news) => news.glow(),
            Self::Bluetooth(true) | Self::Online(_) => [0.35, 0.6, 1.0, 0.45],
            _ => [0.0; 4],
        }
    }

    fn width(&self) -> f32 {
        match self {
            Self::Volume(..) => 320.0,
            Self::Input(_) => 116.0,
            Self::Update(_) => 344.0,
            Self::News(news) => news.width,
            Self::Online(_) | Self::Offline | Self::Bluetooth(_) => 184.0,
            _ => 164.0,
        }
    }
}

/// What deserves the island between two readings, the most urgent first.
fn news(before: &Reading, now: &Reading) -> Option<Activity> {
    if let (Some((was, plugged)), Some((percent, charging))) = (before.battery, now.battery) {
        if charging != plugged {
            return Some(if charging {
                Activity::Charging(percent)
            } else {
                Activity::OnBattery(percent)
            });
        }
        if !charging && [20, 10, 5].iter().any(|&low| percent <= low && was > low) {
            return Some(Activity::LowBattery(percent));
        }
    }
    if now.volume != before.volume && before.volume.is_some() {
        return now
            .volume
            .map(|(percent, muted)| Activity::Volume(percent, muted));
    }
    if now.network != before.network {
        return Some(now.network.map_or(Activity::Offline, Activity::Online));
    }
    if now.bluetooth != before.bluetooth {
        return Some(Activity::Bluetooth(now.bluetooth));
    }
    if now.caps != before.caps {
        return Some(Activity::News(News::caps(now.caps)));
    }
    if now.saver != before.saver && now.battery.is_some() {
        return Some(Activity::News(News::saver(now.saver)));
    }
    // Who listens or looks is told when it begins; the bar's dot stays after.
    for (camera, now, before) in [
        (true, now.camera, before.camera),
        (false, now.microphone, before.microphone),
    ] {
        if now && !before {
            return Some(Activity::News(News::watched(camera, &veluna_shell::status::listening())));
        }
    }
    // Another window may come with a language of its own: that is no news.
    if now.input_switches == before.input_switches {
        return None;
    }
    now.input.clone().map(Activity::Input)
}

/// `m:ss`, or `h:mm:ss` from an hour on, rounded up to the second.
fn remaining(left: Duration) -> String {
    let seconds = left.as_millis().div_ceil(1000);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    if minutes >= 60 {
        format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Scene {
    Hidden,
    Idle { hovered: bool },
    Pill(Activity),
    Card,
    /// A minute of slow breathing.
    Breath,
    /// The day's first word.
    Hello(hello::Hello),
    /// It asks, and waits for an answer.
    Care(Box<Care>),
    /// It listens, or says what it did.
    Voice(Box<Voice>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    /// The search, which also answers.
    Ask,
    Start(u32),
    Stop,
    Quick(Quick),
    /// Install the version offered.
    Install,
    /// Close the offer until the next start.
    Later,
    Answer(Answer),
    Voice(voice::Act),
    /// The microphone, silenced or heard again.
    Mute,
}

/// Where the bar is, and whether the island may show there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub bar: RECT,
    pub scale: f32,
    pub visible: bool,
    /// The song's or the AI plan's notch is in the middle: activities show
    /// under it and an idle island gives way to it.
    pub taken: bool,
    /// Where it stands along the bar: its left end (`align` 0), its middle
    /// (0.5) or its right end (1) is at `at`, and it grows away from there.
    pub align: f32,
    pub at: i32,
    /// Hangs from the edge of the screen instead of floating in the bar.
    pub notch: bool,
    /// Opens when the pointer rests on it.
    pub hover_opens: bool,
}

impl Place {
    /// Under the song's island it floats, whichever its style.
    fn hangs(&self) -> bool {
        self.notch && !self.taken
    }

    fn top(&self) -> f32 {
        if self.hangs() { 0.0 } else { TOP }
    }

    /// The same place on the primary screen, for the wallpaper to draw the
    /// island's shadow and light around.
    fn shape(&self, (width, height): (f32, f32), radius: f32) -> Shape {
        let above = if self.hangs() { ABOVE } else { 0.0 };
        Shape {
            left: self.at as f32 - (CANVAS * self.scale).round() * self.align + self.left(width),
            top: self.bar.top as f32 + ((self.top() - above) * self.scale).round(),
            width: (width * self.scale).round(),
            height: ((height + above) * self.scale).round(),
            radius: radius * self.scale,
            frost: 2.0,
            black: 1.0,
            springs: 1.0,
        }
    }

    /// How far a shape `width` wide is from the left of the canvas, in pixels.
    fn left(&self, width: f32) -> f32 {
        ((CANVAS - width) * self.scale * self.align).round()
    }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Stay,
    /// The screens changed: made again at the next reading.
    Gone,
    Install,
    /// Open the search, which also answers.
    Ask,
    /// Open what the news was about.
    Open(news::Target),
    /// What was asked, what was answered, and which rows were on.
    Care(Subject, Answer, Vec<usize>),
    Voice(voice::Act),
}

pub struct LiveIsland {
    overlay: Overlay,
    place: Place,
    reading: Reading,
    scene: Scene,
    shape: CompositionRoundedRectangleGeometry,
    /// Clipped to the shape, so nothing sticks out while it grows.
    stage: ContainerVisual,
    content: Option<ContainerVisual>,
    hits: Vec<(Hit, (f32, f32, f32, f32))>,
    /// When the running focus timer ends.
    ends: Option<Instant>,
    /// Stays in the resting island until it is answered.
    update: Option<String>,
    /// When it last had something to tell.
    told: Option<Instant>,
    /// The day it last greeted on.
    greeted: Option<i64>,
    /// How long the running timer was set for.
    lasts: Option<Duration>,
    /// The card's light, made once.
    wash: Option<CompositionDrawingSurface>,
    /// What shows that light now: it lets go of it before it is closed.
    lit: Option<SpriteVisual>,
    /// What rises under the pointer, and what is under it now.
    buttons: Vec<(Hit, ContainerVisual)>,
    over: Option<Hit>,
    /// A browser is writing a file into Downloads.
    downloading: bool,
    /// The shade it throws on windows.
    shade: SpriteVisual,
    /// When what it asks has had its time.
    answers_by: Option<Instant>,
    /// Asked, not seen: a click on the resting island asks again.
    waiting: Option<Care>,
    /// The microphone was silenced here.
    muted: bool,
    moving: voice::Moving,
}

impl LiveIsland {
    pub fn new(gfx: &Gfx, place: Place, reading: Reading) -> Result<Self> {
        let overlay = Overlay::new(gfx, w!("Veluna Island"))?;
        let c = &gfx.compositor;
        let size = Vector2::new(
            (CANVAS * place.scale).round(),
            ((CARD.1.max(care::TALLEST) + TOP + BELOW) * place.scale).round(),
        );
        let root = c.CreateContainerVisual()?;
        root.SetSize(size)?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        let shade = shade(gfx, place.scale)?;
        // As large as the shape and where it is, whatever its springs do.
        let follows = |property, expression| -> Result<()> {
            let tied = c.CreateExpressionAnimationWithExpression(expression)?;
            tied.SetReferenceParameter(h!("shape"), &shape)?;
            shade.StartAnimation(property, &tied)?;
            Ok(())
        };
        follows(h!("Size"), h!("shape.Size"))?;
        follows(h!("Offset"), h!("Vector3(shape.Offset.X, shape.Offset.Y, 0)"))?;
        shade.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&shade)?;
        let sprite = c.CreateSpriteShapeWithGeometry(&shape)?;
        sprite.SetFillBrush(&c.CreateColorBrushWithColor(rgba(0, 0, 0, 255))?)?;
        sprite.SetStrokeBrush(&c.CreateColorBrushWithColor(white(26))?)?;
        sprite.SetStrokeThickness(place.scale.round().max(1.0))?;
        let pill = c.CreateShapeVisual()?;
        pill.SetSize(size)?;
        pill.Shapes()?.Append(&sprite)?;
        root.Children()?.InsertAtTop(&pill)?;
        let stage = c.CreateContainerVisual()?;
        stage.SetSize(size)?;
        stage.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        root.Children()?.InsertAtTop(&stage)?;
        overlay.set_root(&root)?;
        let mut island = Self {
            overlay,
            place,
            reading,
            scene: Scene::Hidden,
            shape,
            stage,
            content: None,
            hits: Vec::new(),
            ends: None,
            update: None,
            told: None,
            greeted: None,
            lasts: None,
            wash: None,
            lit: None,
            buttons: Vec::new(),
            over: None,
            downloading: false,
            shade,
            answers_by: None,
            waiting: None,
            muted: false,
            moving: voice::Moving::default(),
        };
        island.attach()?;
        island.rest(gfx)?;
        Ok(island)
    }

    /// Ties the shape to its place, whatever the spring makes of its size.
    fn attach(&self) -> Result<()> {
        let place = &self.place;
        let tied = self.shape.Compositor()?.CreateExpressionAnimationWithExpression(h!(
            "Vector2((width - shape.Size.X) * align, top)"
        ))?;
        let above = if place.hangs() { ABOVE } else { 0.0 };
        tied.SetReferenceParameter(h!("shape"), &self.shape)?;
        tied.SetScalarParameter(h!("width"), (CANVAS * place.scale).round())?;
        tied.SetScalarParameter(h!("align"), place.align)?;
        tied.SetScalarParameter(h!("top"), ((place.top() - above) * place.scale).round())?;
        self.shape.StartAnimation(h!("Offset"), &tied)?;
        Ok(())
    }

    pub fn hwnd(&self) -> windows::Win32::Foundation::HWND {
        self.overlay.hwnd
    }

    /// Keeps it in front of the menu bar, which puts itself on top whenever
    /// it is placed and then took the clicks meant for the island. It stays
    /// behind everything that is in front of the bar.
    pub fn stay_above(&self, bar: windows::Win32::Foundation::HWND) {
        if self.scene == Scene::Hidden {
            return;
        }
        // SAFETY: Both are windows of this thread; the walk only reads.
        unsafe {
            let first = GetWindow(bar, GW_HWNDPREV).ok();
            let mut above = first;
            for _ in 0..64 {
                match above {
                    Some(window) if window == self.overlay.hwnd => return,
                    Some(window) => above = GetWindow(window, GW_HWNDPREV).ok(),
                    None => break,
                }
            }
            let _ = SetWindowPos(
                self.overlay.hwnd,
                Some(first.unwrap_or(HWND_TOPMOST)),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }

    /// Whether it must be made again for this place.
    pub fn outgrown(&self, place: &Place) -> bool {
        self.place.scale != place.scale
    }

    pub fn follow(&mut self, gfx: &Gfx, place: Place, reading: Reading) -> Result<()> {
        if self.place != place {
            let moved = (self.place.hangs(), self.place.align) != (place.hangs(), place.align);
            self.place = place;
            if moved {
                self.attach()?;
                self.jump(self.size())?;
                self.light(self.size());
                if self.scene != Scene::Hidden {
                    self.draw(gfx, false)?;
                }
            }
            if matches!(self.scene, Scene::Care(_) | Scene::Voice(_)) {
                // Asked over whatever fills the screen.
                self.fit();
            } else if !place.visible {
                self.show(gfx, Scene::Hidden)?;
            } else if matches!(self.scene, Scene::Hidden | Scene::Idle { .. }) {
                self.rest(gfx)?;
            } else {
                self.fit();
            }
        }
        self.greet(gfx)?;
        let watched = (reading.microphone, reading.camera);
        if !reading.microphone && std::mem::take(&mut self.muted) {
            // Nobody listens any more: the next call must not begin unheard.
            let _ = veluna_shell::status::set_microphone(true);
        }
        if self.reading == reading {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.reading, reading);
        if watched != (before.microphone, before.camera) && matches!(self.scene, Scene::Idle { .. }) {
            let size = self.size();
            self.spring(size)?;
            self.light(size);
            self.fit();
            self.draw(gfx, false)?;
        }
        if let Some(activity) = news(&before, &self.reading) {
            // Better asleep than empty.
            if arrange::awake() && matches!(activity, Activity::LowBattery(_)) {
                self.keep_awake(false);
            }
            self.tell(gfx, activity)?;
        }
        Ok(())
    }

    /// The version it offers now.
    pub fn offered(&self) -> Option<&str> {
        self.update.as_deref()
    }

    /// A new version is ready to be installed, or none is any more.
    pub fn offer(&mut self, gfx: &Gfx, version: Option<String>) -> Result<()> {
        self.update = version;
        // Whatever it is showing now comes to its end first.
        if matches!(
            self.scene,
            Scene::Hidden | Scene::Idle { .. } | Scene::Pill(Activity::Update(_))
        ) {
            self.rest(gfx)?;
        }
        Ok(())
    }

    /// What the PC told of (`veluna_shell::happenings`), the latest last.
    pub fn hear(&mut self, gfx: &Gfx, happenings: Vec<Happening>) -> Result<()> {
        for happening in happenings {
            if let Happening::Downloading(on) = happening {
                self.downloading = on;
                if matches!(self.scene, Scene::Idle { .. }) {
                    self.draw(gfx, false)?;
                }
            } else if let Some(news) = News::of(happening) {
                self.tell(gfx, Activity::News(news))?;
            }
        }
        Ok(())
    }

    fn tell(&mut self, gfx: &Gfx, activity: Activity) -> Result<()> {
        let activity = match activity {
            Activity::News(news) => Activity::News(news.measured(gfx)?),
            other => other,
        };
        // An open card is in use; it already shows the time and the battery.
        if !self.place.visible || matches!(self.scene, Scene::Card | Scene::Breath | Scene::Care(_) | Scene::Voice(_)) {
            return Ok(());
        }
        self.told = Some(Instant::now());
        glass_board::burst();
        self.timer(BACK, (activity.seconds() * 1000.0) as u32);
        self.show(gfx, Scene::Pill(activity))
    }

    /// Back to the small capsule, or out of the way. An offer stays until it
    /// is answered; only a running timer goes before it.
    fn rest(&mut self, gfx: &Gfx) -> Result<()> {
        self.stop(BACK);
        self.stop(LEAVE);
        let offer = self.update.clone().filter(|_| self.ends.is_none());
        let scene = if let Some(version) = offer.filter(|_| self.place.visible) {
            if !matches!(self.scene, Scene::Pill(Activity::Update(_))) {
                self.told = Some(Instant::now());
            }
            Scene::Pill(Activity::Update(version))
        } else if self.place.visible && !self.place.taken {
            Scene::Idle { hovered: false }
        } else {
            Scene::Hidden
        };
        self.show(gfx, scene)
    }

    fn size(&self) -> (f32, f32) {
        // At rest a notch is as tall as the bar it hangs in.
        let bar = (self.place.bar.bottom - self.place.bar.top) as f32 / self.place.scale;
        let resting = |(width, height): (f32, f32)| {
            (width, if self.place.hangs() { height.max(bar) } else { height })
        };
        match &self.scene {
            Scene::Hidden | Scene::Idle { .. } if self.ends.is_some() => resting(COUNTING),
            Scene::Hidden | Scene::Idle { hovered: false } => {
                resting((IDLE.0 + self.watchers(), IDLE.1))
            }
            Scene::Idle { hovered: true } => {
                let (width, height) = resting((HOVERED.0 + self.watchers(), HOVERED.1));
                (width, if self.place.hangs() { height + 3.0 } else { height })
            }
            Scene::Pill(Activity::News(news)) => (news.width, news::HEIGHT),
            Scene::Pill(activity) => (activity.width(), PILL_HEIGHT),
            Scene::Card => CARD,
            Scene::Breath => quick::BREATH,
            Scene::Hello(hello) => (hello.width, hello::HEIGHT),
            Scene::Care(care) => (care::WIDTH, care.height()),
            Scene::Voice(voice) => voice.size(),
        }
    }

    fn show(&mut self, gfx: &Gfx, scene: Scene) -> Result<()> {
        if self.scene == scene {
            return Ok(());
        }
        // The same activity with a new value changes in place.
        let same = matches!(
            (&self.scene, &scene),
            (Scene::Pill(Activity::Volume(..)), Scene::Pill(Activity::Volume(..)))
                | (Scene::Pill(Activity::Input(_)), Scene::Pill(Activity::Input(_)))
        );
        let hidden = self.scene == Scene::Hidden;
        let before = self.size();
        self.scene = scene;
        let after = self.size();
        if hidden && self.scene != Scene::Hidden {
            // Grows out of nothing rather than from where it was left.
            self.jump((IDLE.0 * 0.5, IDLE.1 * 0.8))?;
        }
        if after.0 * after.1 >= before.0 * before.1 || hidden {
            self.stop(SHRINK);
            self.fit();
        } else {
            self.timer(SHRINK, 620);
        }
        self.light(after);
        self.shed(self.open())?;
        if self.scene == Scene::Hidden {
            self.stop(SHRINK);
            self.fit();
            self.clear(gfx)?;
            return Ok(());
        }
        if !same {
            self.spring(after)?;
        }
        if let Err(error) = self.draw(gfx, !same) {
            // Never an empty black shape over the user's windows.
            veluna_shell::log::line(&format!("island: could not draw {:?}: {error}", self.scene));
            self.wash = None;
            self.scene = if self.place.visible && !self.place.taken {
                Scene::Idle { hovered: false }
            } else {
                Scene::Hidden
            };
            let small = self.size();
            self.spring(small)?;
            self.light(small);
            self.shed(false)?;
            self.fit();
            self.draw(gfx, false)?;
        }
        Ok(())
    }

    /// Something else was opened: the card makes room.
    pub fn close_card(&mut self, gfx: &Gfx) -> Result<()> {
        if self.scene == Scene::Card { self.rest(gfx) } else { Ok(()) }
    }

    /// The language changed: what it says now is said in the new one.
    pub fn redraw(&mut self, gfx: &Gfx) -> Result<()> {
        if self.scene == Scene::Hidden { Ok(()) } else { self.draw(gfx, false) }
    }

    fn open(&self) -> bool {
        matches!(
            self.scene,
            Scene::Card | Scene::Breath | Scene::Hello(_) | Scene::Care(_) | Scene::Voice(_) | Scene::Pill(Activity::News(_))
        )
    }

    /// Open, it stands over the windows and throws a shade on them.
    fn shed(&self, open: bool) -> Result<()> {
        let to = if open { 1.0 } else { 0.0 };
        if !system::animations_enabled() {
            return Ok(self.shade.SetOpacity(to)?);
        }
        let c = self.shade.Compositor()?;
        let curve = if open { GROWS } else { SHRINKS };
        self.shade
            .StartAnimation(h!("Opacity"), &curve.scalar_to(&c, to)?)?;
        Ok(())
    }

    /// Tells the wallpaper where the island goes and what light it gives.
    /// While a song's island has the place, that is the bar's to tell.
    fn light(&self, size: (f32, f32)) {
        if self.place.taken {
            return;
        }
        let shown = self.scene != Scene::Hidden && self.place.visible;
        glass_board::set(
            Slot::Island,
            shown.then(|| self.place.shape(size, self.radius(size.1))),
        );
        let [red, green, blue, strength] = match &self.scene {
            Scene::Pill(activity) => activity.glow(),
            Scene::Breath => [0.42, 0.68, 1.0, 0.85],
            // Its own colours fall on the silk around it.
            Scene::Card => [0.52, 0.55, 1.0, 0.95],
            Scene::Hello(hello) => hello.glow(),
            Scene::Care(care) => care.glow(),
            Scene::Voice(voice) => voice.glow(),
            _ => [0.0; 4],
        };
        glass_board::glow([red, green, blue], strength);
    }

    fn jump(&self, (width, height): (f32, f32)) -> Result<()> {
        for property in [
            h!("Size.X"),
            h!("Size.Y"),
            h!("CornerRadius.X"),
            h!("CornerRadius.Y"),
        ] {
            self.shape.StopAnimation(property)?;
        }
        let scale = self.place.scale;
        let tall = height + if self.place.hangs() { ABOVE } else { 0.0 };
        self.shape
            .SetSize(Vector2::new(width * scale, tall * scale))?;
        let radius = self.radius(height) * scale;
        self.shape.SetCornerRadius(Vector2::new(radius, radius))?;
        Ok(())
    }

    fn radius(&self, height: f32) -> f32 {
        match self.scene {
            Scene::Card => 34.0,
            Scene::Pill(Activity::News(_)) => news::HEIGHT / 2.0,
            Scene::Hello(_) => 32.0,
            Scene::Care(_) | Scene::Voice(_) => 32.0,
            _ if self.place.hangs() => (height * 0.42).min(16.0),
            _ => height / 2.0,
        }
    }

    fn spring(&self, (width, height): (f32, f32)) -> Result<()> {
        if !system::animations_enabled() {
            return self.jump((width, height));
        }
        let scale = self.place.scale;
        let radius = self.radius(height);
        let tall = height + if self.place.hangs() { ABOVE } else { 0.0 };
        let c = self.shape.Compositor()?;
        let (x, y) = ((width * scale).round(), (tall * scale).round());
        let small = width * height < IDLE.0 * IDLE.1 * 1.2;
        let curve = if small || matches!(self.scene, Scene::Idle { .. }) { SHRINKS } else { GROWS };
        // The corners move as the height does: a pill stays a pill.
        for (property, value) in [
            (h!("Size.X"), x),
            (h!("Size.Y"), y),
            (h!("CornerRadius.X"), radius * scale),
            (h!("CornerRadius.Y"), radius * scale),
        ] {
            self.shape
                .StartAnimation(property, &curve.scalar_to(&c, value)?)?;
        }
        Ok(())
    }

    /// The window takes only the room the scene needs, and answers only over
    /// the shape: everything beside it stays the menu bar's.
    fn fit(&self) {
        let hwnd = self.overlay.hwnd;
        // SAFETY: Our own window.
        unsafe {
            if self.scene == Scene::Hidden {
                let _ = ShowWindow(hwnd, SW_HIDE);
                return;
            }
            let Place { bar, scale, taken, align, at, .. } = self.place;
            let size = self.size();
            let px = |value: f32| (value * scale).round() as i32;
            let open = self.open();
            let height = px(size.1 + TOP + if open { BELOW } else { TOP });
            let width = px(CANVAS);
            // Only the shape answers, not the shade under it.
            let left = self.place.left(size.0) as i32;
            let answer = crate::overlay::answering(left, left + px(size.0), px(size.1 + TOP * 2.0));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, answer);
            let top = if taken { bar.bottom + px(2.0) } else { bar.top };
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                at - (width as f32 * align).round() as i32,
                top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn timer(&self, id: usize, milliseconds: u32) {
        // SAFETY: A timer of our own window.
        unsafe { SetTimer(Some(self.overlay.hwnd), id, milliseconds, None) };
    }

    fn stop(&self, id: usize) {
        // SAFETY: A timer of our own window; none is harmless.
        unsafe {
            let _ = KillTimer(Some(self.overlay.hwnd), id);
        }
    }

    fn clear(&mut self, _gfx: &Gfx) -> Result<()> {
        self.hits.clear();
        self.buttons.clear();
        self.moving = voice::Moving { level: self.moving.level, ..voice::Moving::default() };
        // Closing the scene closes its pictures with it; the card's light is
        // made once and used again, and without this the card opened black
        // from the second time on.
        if let Some(lit) = self.lit.take() {
            lit.SetBrush(None::<&windows::UI::Composition::CompositionBrush>)?;
        }
        if let Some(content) = self.content.take() {
            self.stage.Children()?.Remove(&content)?;
            crate::weather::close_tree(&content);
        }
        Ok(())
    }

    fn draw(&mut self, gfx: &Gfx, fade: bool) -> Result<()> {
        self.clear(gfx)?;
        let scale = self.place.scale;
        let size = self.size();
        let content = gfx.compositor.CreateContainerVisual()?;
        // Whole pixels, so text and glyphs stay sharp.
        let left = self.place.left(size.0);
        content.SetOffset(Vector3::new(left, (self.place.top() * scale).round(), 0.0))?;
        content.SetSize(Vector2::new(size.0 * scale, size.1 * scale))?;
        let pen = Pen {
            gfx,
            layers: content.Children()?,
            scale,
        };
        match self.scene.clone() {
            Scene::Hidden => {}
            Scene::Idle { .. } => self.draw_idle(&pen, size)?,
            Scene::Pill(Activity::News(news)) => news.draw(&pen, fade)?,
            Scene::Pill(activity) => {
                self.hits = draw_pill(&pen, &activity, size)?;
            }
            Scene::Card => self.draw_card(&pen, fade && system::animations_enabled())?,
            Scene::Breath => quick::draw_breath(&pen, size)?,
            Scene::Hello(hello) => hello::draw(&pen, &hello)?,
            Scene::Care(care) => self.draw_care(&pen, &care, fade)?,
            Scene::Voice(voice) => self.draw_voice(&pen, &voice, fade)?,
        }
        self.stage.Children()?.InsertAtTop(&content)?;
        // Drawn again under the pointer, it is where it was.
        let over = self.over.take().filter(|_| !fade);
        self.hover(over)?;
        // The card's rows arrive by themselves.
        let own = matches!(self.scene, Scene::Card | Scene::Pill(Activity::News(_)));
        if fade && !own && system::animations_enabled() {
            let c = &gfx.compositor;
            let visual: Visual = content.cast()?;
            visual.SetCenterPoint(Vector3::new(size.0 * scale / 2.0, size.1 * scale / 2.0, 0.0))?;
            let appear = c.CreateScalarKeyFrameAnimation()?;
            appear.InsertKeyFrame(0.0, 0.0)?;
            appear.InsertKeyFrame(0.25, 0.0)?;
            appear.InsertKeyFrame(1.0, 1.0)?;
            appear.SetDuration(TimeSpan { Duration: 260 * 10_000 })?;
            visual.StartAnimation(h!("Opacity"), &appear)?;
            let grow = GROWS.vector(
                c,
                Vector3::new(0.86, 0.86, 1.0),
                Vector3::new(1.0, 1.0, 1.0),
            )?;
            visual.StartAnimation(h!("Scale"), &grow)?;
        }
        self.content = Some(content);
        Ok(())
    }

    /// Room beside the word for who listens and who looks.
    fn watchers(&self) -> f32 {
        let on = |on: bool, room: f32| if on { room } else { 0.0 };
        on(self.reading.microphone, WAVE) + on(self.reading.camera, 18.0)
    }

    /// The microphone as a wave that a click silences, the camera as the
    /// green light it has everywhere.
    fn draw_watchers(&mut self, pen: &Pen, size: (f32, f32)) -> Result<()> {
        let middle = pen.px(size.1 / 2.0);
        let mut right = pen.px(size.0 - 13.0);
        if self.reading.camera {
            let dot = pen.px(8.0);
            pen.boxed((right - dot, (middle - dot / 2.0).round(), dot, dot), dot / 2.0, GREEN, None)?;
            right -= pen.px(18.0);
        }
        if !self.reading.microphone {
            return Ok(());
        }
        let area = (right - pen.px(WAVE - 6.0), 0.0, pen.px(WAVE - 2.0), pen.px(size.1));
        self.hits.push((Hit::Mute, area));
        if self.muted {
            let sign = pen.gfx.glyph_brush(&[('\u{F781}', 1.0)], pen.scale * 0.82, Ink::Light)?;
            let round = pen.px(24.0);
            let left = area.0 + (area.2 - round) / 2.0;
            pen.boxed((left.round(), (middle - round / 2.0).round(), round, round), round / 2.0, RED, None)?;
            pen.put(&sign, left + (round - sign.width) / 2.0, middle)?;
            return Ok(());
        }
        let c = &pen.gfx.compositor;
        let ease = c.CreateCubicBezierEasingFunction(Vector2::new(0.4, 0.0), Vector2::new(0.6, 1.0))?;
        for (index, (tall, long)) in [(9.0, 620), (16.0, 480), (12.0, 700), (18.0, 540), (8.0, 660)].into_iter().enumerate() {
            let bar = c.CreateContainerVisual()?;
            let (width, height) = (pen.px(2.6).max(2.0), pen.px(tall));
            bar.SetSize(Vector2::new(width, height))?;
            bar.SetCenterPoint(Vector3::new(width / 2.0, height / 2.0, 0.0))?;
            bar.SetOffset(Vector3::new(
                (area.0 + pen.px(4.0 + 5.0 * index as f32)).round(),
                (middle - height / 2.0).round(),
                0.0,
            ))?;
            pen.layers.InsertAtTop(&bar)?;
            let inside = Pen { gfx: pen.gfx, layers: bar.Children()?, scale: pen.scale };
            inside.boxed((0.0, 0.0, width, height), width / 2.0, ORANGE, None)?;
            if system::animations_enabled() {
                let sway = c.CreateScalarKeyFrameAnimation()?;
                for (at, size) in [(0.0, 0.42), (0.5, 1.0), (1.0, 0.42)] {
                    sway.InsertKeyFrameWithEasingFunction(at, size, &ease)?;
                }
                sway.SetDuration(TimeSpan { Duration: long * 10_000 })?;
                sway.SetIterationBehavior(windows::UI::Composition::AnimationIterationBehavior::Forever)?;
                bar.StartAnimation(h!("Scale.Y"), &sway)?;
            }
        }
        Ok(())
    }

    fn draw_idle(&mut self, pen: &Pen, size: (f32, f32)) -> Result<()> {
        if self.ends.is_none() {
            self.draw_watchers(pen, size)?;
        }
        // What is left of it is the word's, as if it were alone.
        let size = if self.ends.is_none() { (size.0 - self.watchers(), size.1) } else { size };
        let middle = pen.px(size.1 / 2.0);
        let Some(ends) = self.ends else {
            let word = pen.text(
                crate::strings::island(crate::strings::IslandWord::Ask),
                13.5,
                true,
                size.0 - 44.0,
            )?;
            let (orb, gap) = (pen.px(ORB), pen.px(9.0));
            let beside = if self.downloading { pen.px(18.0) } else { 0.0 };
            let left = ((pen.px(size.0) - beside - orb - gap - word.width) / 2.0).max(pen.px(8.0));
            let ball = orb::put(pen, ORB, (left + orb / 2.0, middle))?;
            // It wakes up under the pointer, and costs nothing otherwise.
            if self.scene == (Scene::Idle { hovered: true }) {
                orb::breathe(pen, &ball)?;
            }
            pen.put(&word, left + orb + gap, middle)?;
            if self.downloading {
                // Something is on its way: a ring that goes round until it is here.
                card::waits(pen, (pen.px(size.0 - 15.0), middle))?;
            } else if self.waiting.is_some() {
                let dot = pen.px(7.0);
                pen.boxed(
                    (pen.px(size.0 - 17.0), (middle - dot / 2.0).round(), dot, dot),
                    dot / 2.0,
                    solid(111, 227, 154),
                    None,
                )?;
            } else if arrange::awake() {
                let cup = pen.gfx.glyph_brush(&[(quick::CUP, 1.0)], pen.scale * 0.62, Ink::Light)?;
                pen.put(&cup, pen.px(size.0 - 5.0) - cup.width, middle)?.SetOpacity(0.7)?;
            }
            return Ok(());
        };
        pen.boxed(
            (pen.px(15.0), middle - pen.px(4.0), pen.px(8.0), pen.px(8.0)),
            pen.px(4.0),
            ORANGE,
            None,
        )?;
        let left = ends.saturating_duration_since(Instant::now());
        let time = pen.text(&remaining(left), 13.5, true, size.0)?;
        pen.put(&time, pen.px(size.0 - 15.0) - time.width, middle)?;
        Ok(())
    }

    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<Outcome> {
        match event {
            Event::Close => return Ok(Outcome::Gone),
            Event::Timer(BACK) => {
                self.stop(BACK);
                self.rest(gfx)?;
            }
            Event::Timer(SHRINK) => {
                self.stop(SHRINK);
                self.fit();
            }
            Event::Timer(LEAVE) => {
                self.stop(LEAVE);
                if self.scene == Scene::Card {
                    self.rest(gfx)?;
                }
            }
            Event::Timer(OPEN) => {
                self.stop(OPEN);
                // Not over the search that has just come out from under it.
                if self.scene == (Scene::Idle { hovered: true }) && !veluna_shell::search_link::is_shown() {
                    self.show(gfx, Scene::Card)?;
                }
            }
            Event::Timer(SECOND) => self.second(gfx)?,
            Event::Timer(ANSWER) => return self.care_tick(gfx),
            Event::Timer(SPOKEN) => {
                self.stop(SPOKEN);
                return Ok(if self.is_voice() { Outcome::Voice(voice::Act::Over) } else { Outcome::Stay });
            }
            Event::Timer(BREATHED) => {
                self.stop(BREATHED);
                if self.scene == Scene::Breath {
                    self.rest(gfx)?;
                }
            }
            Event::Timer(_) | Event::Frame => {}
            Event::Move(x, y) => {
                self.stop(LEAVE);
                self.care_held(true);
                if matches!(self.scene, Scene::Card | Scene::Care(_) | Scene::Voice(_)) {
                    let over = self.hit(x, y);
                    self.hover(over)?;
                }
                if self.scene == (Scene::Idle { hovered: false }) {
                    self.show(gfx, Scene::Idle { hovered: true })?;
                    if self.place.hover_opens {
                        self.timer(OPEN, OPEN_MS);
                    }
                }
            }
            Event::Leave => match self.scene {
                Scene::Idle { .. } => {
                    self.stop(OPEN);
                    self.show(gfx, Scene::Idle { hovered: false })?;
                }
                Scene::Card => {
                    self.hover(None)?;
                    self.timer(LEAVE, 500);
                }
                Scene::Care(_) => {
                    self.hover(None)?;
                    self.care_held(false);
                }
                Scene::Voice(_) => self.hover(None)?,
                _ => {}
            },
            Event::Click(x, y) => return self.click(gfx, x, y),
            Event::Menu(..) if matches!(self.scene, Scene::Care(_) | Scene::Voice(_)) => {}
            // The card with the clock and the timers, whatever a click does.
            Event::Menu(..) => {
                self.stop(BACK);
                let scene = if self.scene == Scene::Card {
                    return self.rest(gfx).map(|()| Outcome::Stay);
                } else {
                    Scene::Card
                };
                self.show(gfx, scene)?;
            }
        }
        Ok(Outcome::Stay)
    }

    /// What is at a place of the window in what it shows now.
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let scale = self.place.scale;
        let left = self.place.left(self.size().0);
        let (x, y) = (x - left, y - (self.place.top() * scale).round());
        self.hits
            .iter()
            .find(|(_, (l, t, w, h))| (*l..l + w).contains(&x) && (*t..t + h).contains(&y))
            .map(|(hit, _)| *hit)
    }

    fn click(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<Outcome> {
        if matches!(self.scene, Scene::Care(_)) {
            return self.care_click(gfx, x, y);
        }
        if self.is_voice() {
            return Ok(self.voice_click(x, y));
        }
        if matches!(self.scene, Scene::Pill(Activity::Update(_))) {
            // A click already on its way to what was there before is no yes.
            if self.told.is_some_and(|told| told.elapsed() < Duration::from_millis(500)) {
                return Ok(Outcome::Stay);
            }
            match self.hit(x, y) {
                Some(Hit::Install) => return Ok(Outcome::Install),
                Some(Hit::Later) => {
                    crate::update::later();
                    self.offer(gfx, None)?;
                    return Ok(Outcome::Stay);
                }
                // Beside them the island opens as it always does.
                _ => {}
            }
        }
        if let Scene::Pill(Activity::News(news)) = &self.scene {
            let opens = news.opens.clone();
            self.rest(gfx)?;
            return Ok(opens.map_or(Outcome::Stay, Outcome::Open));
        }
        if self.scene == Scene::Breath || matches!(self.scene, Scene::Hello(_)) {
            self.stop(BREATHED);
            self.rest(gfx)?;
            return Ok(Outcome::Stay);
        }
        if matches!(self.scene, Scene::Idle { .. }) && self.hit(x, y) == Some(Hit::Mute) {
            self.stop(OPEN);
            if veluna_shell::status::set_microphone(self.muted) {
                self.muted = !self.muted;
            }
            self.draw(gfx, false)?;
            return Ok(Outcome::Stay);
        }
        // At rest a click is a call; a running timer opens its card.
        if matches!(self.scene, Scene::Idle { .. }) && self.ends.is_none() {
            self.stop(OPEN);
            if let Some(care) = self.waiting.take() {
                self.say_care(gfx, care)?;
                return Ok(Outcome::Stay);
            }
            return Ok(Outcome::Voice(voice::Act::Start));
        }
        if self.scene != Scene::Card {
            self.stop(BACK);
            self.show(gfx, Scene::Card)?;
            return Ok(Outcome::Stay);
        }
        match self.hit(x, y) {
            Some(Hit::Install | Hit::Later | Hit::Answer(_) | Hit::Voice(_) | Hit::Mute) => {}
            Some(Hit::Ask) => {
                self.rest(gfx)?;
                return Ok(Outcome::Ask);
            }
            Some(Hit::Quick(quick)) => self.quick(gfx, quick)?,
            Some(Hit::Start(minutes)) => {
                let lasts = Duration::from_secs(u64::from(minutes) * 60);
                self.lasts = Some(lasts);
                self.ends = Some(Instant::now() + lasts);
                self.timer(SECOND, 1000);
                self.draw(gfx, false)?;
            }
            Some(Hit::Stop) => {
                self.ends = None;
                self.stop(SECOND);
                self.draw(gfx, false)?;
            }
            None => self.rest(gfx)?,
        }
        Ok(Outcome::Stay)
    }

    /// Only while the focus timer runs.
    fn second(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(ends) = self.ends else {
            self.stop(SECOND);
            return Ok(());
        };
        if Instant::now() >= ends {
            self.ends = None;
            self.stop(SECOND);
            // SAFETY: Plays the sound Windows has for notifications.
            unsafe {
                let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(
                    windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK,
                );
            }
            if matches!(self.scene, Scene::Card | Scene::Breath) {
                self.scene = Scene::Idle { hovered: false };
            }
            return self.tell(gfx, Activity::TimerDone);
        }
        match self.scene {
            Scene::Idle { .. } | Scene::Card => self.draw(gfx, false),
            _ => Ok(()),
        }
    }
}

/// The shade of the open island, soft enough not to be seen as one.
fn shade(gfx: &Gfx, scale: f32) -> Result<SpriteVisual> {
    let c = &gfx.compositor;
    let radius = (30.0 * scale).round();
    let mask = c.CreateNineGridBrush()?;
    mask.SetSource(&gfx.rounded_mask(radius)?)?;
    mask.SetInsets(radius + 1.0)?;
    let shadow = c.CreateDropShadow()?;
    shadow.SetMask(&mask)?;
    shadow.SetBlurRadius((38.0 * scale).round())?;
    shadow.SetOffset(Vector3::new(0.0, (16.0 * scale).round(), 0.0))?;
    shadow.SetColor(rgba(4, 5, 18, 150))?;
    let host = c.CreateSpriteVisual()?;
    host.SetShadow(&shadow)?;
    Ok(host)
}

/// A white glyph on a round of color, as iOS marks each kind of activity.
fn badge(pen: &Pen, left: f32, middle: f32, glyph: char, color: Color) -> Result<f32> {
    let side = pen.px(24.0);
    pen.boxed(
        (left, (middle - side / 2.0).round(), side, side),
        side / 2.0,
        color,
        None,
    )?;
    let label = pen
        .gfx
        .glyph_brush(&[(glyph, 1.0)], pen.scale * 0.9, Ink::Light)?;
    pen.put(&label, left + (side - label.width) / 2.0, middle)?;
    Ok(left + side)
}

/// Where its buttons are, if it has any: left, top, width and height.
fn draw_pill(
    pen: &Pen,
    activity: &Activity,
    (width, height): (f32, f32),
) -> Result<Vec<(Hit, (f32, f32, f32, f32))>> {
    let px = |value: f32| pen.px(value);
    let middle = (px(height) / 2.0).round();
    let (left, right) = (px(5.0), px(width - 15.0));
    let labelled = |glyph, color, text: &str| -> Result<()> {
        let end = badge(pen, left, middle, glyph, color)?;
        let label = pen.text(text, 13.0, true, width - 48.0)?;
        let room = right - end;
        pen.put(&label, end + ((room - label.width) / 2.0).max(px(6.0)), middle)?;
        Ok(())
    };
    let marked = |glyph, color, text: &str, on: bool| -> Result<()> {
        let end = badge(pen, left, middle, glyph, color)?;
        let label = pen.text(text, 13.0, true, width - 80.0)?;
        pen.put(&label, end + px(10.0), middle)?;
        let mark = if on { '\u{E73E}' } else { '\u{E711}' };
        let mark = pen
            .gfx
            .glyph_brush(&[(mark, 1.0)], pen.scale * 0.78, Ink::Light)?;
        pen.put(&mark, right - mark.width, middle)?;
        Ok(())
    };
    match activity {
        Activity::Volume(percent, muted) => {
            let muted = *muted || *percent == 0;
            let glyph = if muted { '\u{E74F}' } else { '\u{E767}' };
            let end = badge(pen, left, middle, glyph, if muted { GREY } else { BLUE })?;
            let label = pen.text(&percent.to_string(), 13.0, true, 40.0)?;
            pen.put(&label, right - label.width, middle)?;
            let from = end + px(12.0);
            let track = right - px(36.0) - from;
            let thick = px(6.0);
            let top = (middle - thick / 2.0).round();
            pen.boxed((from, top, track, thick), thick / 2.0, white(56), None)?;
            let filled = (track * f32::from(*percent) / 100.0).round();
            if !muted && filled >= 1.0 {
                pen.boxed(
                    (from, top, filled.max(thick), thick),
                    thick / 2.0,
                    white(255),
                    None,
                )?;
            }
            Ok(())
        }
        Activity::Charging(percent) => labelled('\u{E945}', GREEN, &format!("{percent}%")),
        Activity::OnBattery(percent) => labelled('\u{E83F}', GREY, &format!("{percent}%")),
        Activity::LowBattery(percent) => labelled('\u{E851}', RED, &format!("{percent}%")),
        Activity::Online(true) => marked('\u{E701}', BLUE, "Wi-Fi", true),
        Activity::Online(false) => marked('\u{E839}', BLUE, "Ethernet", true),
        Activity::Offline => marked('\u{E701}', RED, "Wi-Fi", false),
        Activity::Bluetooth(on) => {
            marked('\u{E702}', if *on { BLUE } else { GREY }, "Bluetooth", *on)
        }
        Activity::Input(input) => labelled('\u{E765}', VIOLET, input),
        // Two lines of its own (`News::draw`).
        Activity::News(_) => Ok(()),
        Activity::TimerDone => labelled('\u{EA8F}', ORANGE, "0:00"),
        Activity::Update(version) => {
            let end = badge(pen, left, middle, '\u{E74A}', VIOLET)?;
            let label = pen.text(&format!("Veluna {version}"), 13.0, true, 140.0)?;
            pen.put(&label, end + px(10.0), middle)?;
            let install = pen.text(crate::strings::install_now(), 12.0, true, 120.0)?;
            // Later, at the very end.
            let side = px(26.0);
            let close = (right + px(10.0) - side, middle - side / 2.0, side, side);
            pen.boxed(close, side / 2.0, white(36), None)?;
            let cross = pen
                .gfx
                .glyph_brush(&[('\u{E711}', 0.62)], pen.scale * 0.8, Ink::Light)?;
            pen.put(&cross, close.0 + (side - cross.width) / 2.0, middle)?;
            let button = (
                close.0 - px(7.0) - install.width - px(26.0),
                middle - px(13.0),
                install.width + px(26.0),
                px(26.0),
            );
            pen.boxed(button, px(13.0), BLUE, None)?;
            pen.put(&install, button.0 + px(13.0), middle)?;
            return Ok(vec![(Hit::Install, button), (Hit::Later, close)]);
        }
    }
    .map(|()| Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading() -> Reading {
        Reading {
            volume: Some((40, false)),
            battery: Some((55, false)),
            network: Some(true),
            bluetooth: true,
            caps: false,
            saver: false,
            microphone: false,
            camera: false,
            input: Some("EN".into()),
            input_switches: 0,
        }
    }

    #[test]
    fn only_what_changed_is_told_and_the_charger_comes_first() {
        let before = reading();
        assert_eq!(news(&before, &before), None);
        let mut now = reading();
        now.volume = Some((42, false));
        assert_eq!(news(&before, &now), Some(Activity::Volume(42, false)));
        now.battery = Some((55, true));
        assert_eq!(news(&before, &now), Some(Activity::Charging(55)));
        let mut now = reading();
        now.input = Some("RU".into());
        assert_eq!(news(&before, &now), None, "only another window's language");
        now.input_switches = 1;
        assert_eq!(news(&before, &now), Some(Activity::Input("RU".into())));
        now.network = None;
        assert_eq!(news(&before, &now), Some(Activity::Offline));
    }

    #[test]
    fn a_first_reading_and_a_slow_discharge_say_nothing() {
        let mut now = reading();
        now.input = None;
        assert_eq!(news(&Reading { input: None, ..reading() }, &now), None);
        let started = Reading { volume: None, ..reading() };
        assert_eq!(news(&started, &reading()), None);
        let mut drained = reading();
        drained.battery = Some((54, false));
        assert_eq!(news(&reading(), &drained), None);
        let low = Reading { battery: Some((21, false)), ..reading() };
        drained.battery = Some((20, false));
        assert_eq!(news(&low, &drained), Some(Activity::LowBattery(20)));
    }

    #[test]
    fn the_timer_reads_in_minutes_and_hours() {
        assert_eq!(remaining(Duration::from_secs(300)), "5:00");
        assert_eq!(remaining(Duration::from_millis(59_100)), "1:00");
        assert_eq!(remaining(Duration::from_secs(3600)), "1:00:00");
        assert_eq!(remaining(Duration::ZERO), "0:00");
    }
}

#[path = "live/hello.rs"]
mod hello;
#[path = "live/care.rs"]
pub(crate) mod care;
#[path = "live/news.rs"]
pub(crate) mod news;
#[path = "live/orb.rs"]
pub(crate) mod orb;
#[path = "live/card.rs"]
mod card;
#[path = "live/quick.rs"]
mod quick;
#[path = "live/voice.rs"]
pub(crate) mod voice;

use card::CARD;
use care::{Answer, Care, Subject};
use news::News;
use quick::Quick;
use voice::Voice;

#[cfg(test)]
#[path = "live/tour.rs"]
mod tour;
