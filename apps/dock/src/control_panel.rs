//! Veluna's control panel, laid out as macOS Tahoe's: separate tiles of clear
//! glass (`glass`) for Wi-Fi, Bluetooth, music, brightness and sound, hanging
//! from the icon the user clicked. It replaces Windows' quick settings and
//! network list, which cannot follow Veluna's bar and dock.
//!
//! The panel owns its window. Slow calls run in `quick_controls`; here there
//! is only drawing and input, and nothing at all while it is closed.

use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use anyhow::Result;
use veluna_core::frame::DockEdge;
use veluna_search::{
    input::{Edit, Typing, control_down, edit_key},
    textfield::TextField,
};
use veluna_shell::{
    launcher, power_mode,
    status, quick_controls::{Command, QuickControls, Security, Snapshot, WifiNetwork, valid_password},
    status::{AudioWatch, Volume},
    system,
    tray_icons::{Click, TrayIcon},
};
use windows::{
    UI::Composition::{
        AnimationDelayBehavior, CompositionRoundedRectangleGeometry,
        CompositionSpriteShape, CompositionStrokeCap, KeyFrameAnimation, ContainerVisual, Desktop::DesktopWindowTarget,
        ShapeVisual, SpriteVisual, Visual, VisualCollection,
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Dwm::DwmFlush,
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{
                GetCapture, GetDoubleClickTime, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
                TrackMouseEvent, VIRTUAL_KEY, VK_C, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
                VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_X,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, KillTimer,
                LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassW, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_SHOWWINDOW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
                WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DISPLAYCHANGE,
                WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
                WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink, TransportGlyph},
    glass::{Backdrop, Tile},
    media::{self, Track},
    menubar::{
        PANEL_SHADOW_MARGIN, glyph,
        island::track_title,
        keyboard::MusicKeyboard,
        paint::{add_rounded_box, add_visual, retained_rounded_box, rgba},
    },
};

pub mod notices;

/// Everything the panel says: in Uzbek, in Russian, and in English for every
/// other language.
mod text {
    use veluna_config::Language;

    fn pick(uz: &'static str, ru: &'static str, en: &'static str) -> &'static str {
        match crate::strings::language() {
            Language::Uz => uz,
            Language::Ru => ru,
            _ => en,
        }
    }

    macro_rules! words {
        ($($name:ident: $uz:literal, $ru:literal, $en:literal;)*) => {
            $(#[allow(non_snake_case)]
            pub fn $name() -> &'static str {
                pick($uz, $ru, $en)
            })*
        };
    }

    words! {
        OFF: "O‘chirilgan", "Выключено", "Off";
        NOT_CONNECTED: "Ulanmagan", "Не в сети", "Offline";
        CONNECTING: "Ulanmoqda…", "Подключение…", "Connecting…";
        NO_ADAPTER: "Qurilma topilmadi", "Нет адаптера", "No adapter";
        AIRPLANE: "Samolyot", "В самолёте", "Airplane";
        QUIET: "Jim rejim", "Тихо", "Quiet";
        SAVER: "Tejash", "Экономия", "Saver";
        CAST: "Uzatish", "Показ", "Cast";
        MICROPHONE: "Mikrofon", "Микрофон", "Microphone";
        EYES: "Ko‘z", "Глаза", "Eyes";
        AWAKE: "Uyg‘oq", "Не спать", "Awake";
        CHARGING: "zaryadda", "заряжается", "charging";
        ON_BATTERY: "batareyada", "от батареи", "on battery";
        HIDDEN_ICONS: "Yashirin ikonkalar", "Скрытые значки", "Hidden icons";
        CONNECTED_SAFE: "Ulangan", "Подключено", "Connected";
        CONNECTED_OPEN: "Ulangan, parolsiz", "Подключено, без пароля", "Connected, open";
        DISCONNECT: "Uzish", "Отключить", "Disconnect";
        CONNECT: "Ulanish", "Подключить", "Connect";
        PASSWORD: "Parol", "Пароль", "Password";
        SAVED: "Saqlangan", "Сохранено", "Saved";
        TURN_ON: "Tarmoqlarni ko‘rish uchun Wi-Fi’ni yoqing", "Включите Wi-Fi, чтобы увидеть сети", "Turn on Wi-Fi to see networks";
        SEARCHING: "Tarmoqlar qidirilmoqda…", "Поиск сетей…", "Looking for networks…";
        FAILED_PASSWORD: "Ulanmadi. Parolni tekshiring", "Не удалось. Проверьте пароль", "Could not connect. Check the password";
        FAILED: "Ulanmadi. Qayta urinib ko‘ring", "Не удалось. Попробуйте снова", "Could not connect. Try again";
        DENIED: "Windows ruxsat bermadi", "Windows не разрешила", "Windows did not allow it";
        DISPLAY: "Yorug‘lik", "Яркость", "Brightness";
        SOUND: "Ovoz", "Звук", "Sound";
        NO_MUSIC: "Musiqa yo‘q", "Нет музыки", "Not playing";
        SETTINGS: "Sozlamalar", "Параметры", "Settings";
        SCREENSHOT: "Skrinshot", "Снимок", "Screenshot";
        WIFI_SETTINGS: "Wi-Fi sozlamalari…", "Параметры Wi-Fi…", "Wi-Fi settings…";
        NOTICES: "Bildirishnomalar", "Уведомления", "Notifications";
        NO_NOTICES: "Yangi bildirishnoma yo‘q", "Новых уведомлений нет", "No new notifications";
        CLEAR: "Tozalash", "Очистить", "Clear";
        YESTERDAY: "Kecha", "Вчера", "Yesterday";
        NO_ICONS: "Yashirin ikonka yo‘q", "Нет скрытых значков", "No hidden icons";
    }
}

/// The grid of the design: four columns, one gap everywhere.
const WIDTH: f32 = 368.0;
const SPACE: f32 = 10.0;
const CELL: f32 = (WIDTH - SPACE * 3.0) / 4.0;
const STEP: f32 = CELL + SPACE;
const DOUBLE: f32 = CELL * 2.0 + SPACE;
/// A tile with a disc; the slab of a slider; the slim row.
const TALL: f32 = 76.0;
const SLAB: f32 = 58.0;
const SLIM: f32 = 44.0;
const BIG: f32 = TALL * 2.0 + SPACE;
const HEIGHT: f32 = BIG + (SPACE + SLAB) * 2.0 + SPACE + SLIM + (SPACE + TALL) * 2.0;
/// The fill of a slider inside its slab.
const FILL_INSET: f32 = 6.0;
const PAD: f32 = 16.0;
const GAP: f32 = 9.0;
const DISC: f32 = 46.0;
const SMALL_DISC: f32 = 36.0;
const TILE: f32 = 32.0;
const ROW: f32 = 42.0;
const FORM: f32 = 50.0;
const FORM_ERROR: f32 = 22.0;
/// The link under the list of networks.
const FOOT: f32 = 44.0;

const WIFI: char = '\u{E701}';
const MOON: char = '\u{E708}';
const LEAF: char = '\u{E8BE}';
const CAST: char = '\u{EC15}';
const SUN: char = '\u{E706}';
const GEAR: char = '\u{E713}';
const BACK: char = '\u{E72B}';
const LOCK: char = '\u{E72E}';
const EYE: char = '\u{E7B3}';
const NOTE: char = '\u{E8D6}';
const CROP: char = '\u{E7A8}';
const MICROPHONE: char = '\u{E720}';
const NO_MICROPHONE: char = '\u{F781}';
const CUP: char = '\u{EC32}';
const MORE: char = '\u{E76C}';

const STATE_CHANGED: u32 = WM_APP + 150;
const AUDIO_CHANGED: u32 = WM_APP + 151;
const FOCUS_LOST: u32 = WM_APP + 152;
const CAPTURE_LOST: u32 = WM_APP + 153;
/// `WM_MOUSELEAVE`, which windows-rs keeps under the controls feature.
const MOUSE_LEAVE: u32 = 0x02A3;
const SLIDER_TIMER: usize = 1;
const CARET_TIMER: usize = 2;
const TRAY_TIMER: usize = 3;
const CARET_MS: u32 = 530;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    Wifi,
    /// The notification area's hidden icons.
    Tray,
    /// The calendar and the notifications.
    Notices,
}

impl Page {
    /// Whether it has a panel of its own size, not the panel of controls.
    pub fn alone(self) -> bool {
        matches!(self, Self::Tray | Self::Notices)
    }
}

/// Which way the panel opens from what was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Under the menu bar.
    Below,
    /// Away from a dock at this edge.
    Dock(DockEdge),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub anchor: RECT,
    pub screen: RECT,
    pub side: Side,
    pub scale: f32,
    /// The panel's own size: it depends on what it opens with.
    pub size: (f32, f32),
}

/// The size of the panel of controls, and of its list of networks.
pub const FULL: (f32, f32) = (WIDTH, HEIGHT);

/// The same where there are `room` logical units of height: a small screen
/// goes without the last row, which holds what is needed least.
#[must_use]
pub fn full(room: f32) -> (f32, f32) {
    (WIDTH, if room >= HEIGHT { HEIGHT } else { HEIGHT - SPACE - TALL })
}

/// One hidden icon's place, and how many stand in a row.
const TRAY_CELL: f32 = 46.0;
const TRAY_PAD: f32 = 12.0;
const TRAY_ROW: usize = 5;

/// The size of the panel for `count` hidden icons.
#[must_use]
pub fn tray_size(count: usize) -> (f32, f32) {
    if count == 0 {
        return (210.0, 52.0);
    }
    let columns = count.min(TRAY_ROW) as f32;
    let rows = count.div_ceil(TRAY_ROW) as f32;
    (
        columns * TRAY_CELL + TRAY_PAD * 2.0,
        rows * TRAY_CELL + TRAY_PAD * 2.0,
    )
}

pub enum Event {
    Press(f32, f32),
    Move(f32, f32),
    Release(f32, f32),
    /// A right click.
    Context(f32, f32),
    Leave,
    Wheel(i16),
    Key(u16),
    Char(u16),
    StateChanged,
    AudioChanged,
    MediaChanged,
    SliderFlush,
    CaretBlink,
    CaptureLost,
    FocusLost,
    /// The time for a second click on a hidden icon is over.
    TrayDone,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slider {
    Brightness,
    Volume,
}

/// What a click, or the keyboard, does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Act {
    Wifi,
    OpenWifi,
    Bluetooth,
    Airplane,
    Quiet,
    Saver,
    Cast,
    Slide(Slider),
    Settings,
    Screenshot,
    Microphone,
    Eyes,
    Awake,
    Power,
    HiddenIcons,
    Mute,
    Media(media::Control),
    WifiSettings,
    Back,
    Disconnect,
    Network(Vec<u8>),
    Field,
    Reveal,
    Submit,
    Tray(usize),
    /// The calendar, this many months on.
    Month(i32),
    Today,
    Notice(u32),
    Dismiss(u32),
    ClearAll,
    NoticeSettings,
}

struct Hit {
    act: Act,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    /// Moves with the list and is cut by it.
    listed: bool,
    /// The piece of glass it is on, which gives way under a press.
    piece: usize,
    glow: Option<ShapeVisual>,
    /// What an icon without a caption is, shown under the pointer.
    name: Option<std::borrow::Cow<'static, str>>,
}

struct Level {
    slider: Slider,
    fill: CompositionRoundedRectangleGeometry,
    /// The line at the end of the fill, and the words that tell the level.
    grip: ShapeVisual,
    words: ContainerVisual,
    name: &'static str,
    left: f32,
    width: f32,
    height: f32,
}

impl Level {
    /// Shows `percent` at once, without drawing the panel again.
    fn show(&self, gfx: &Gfx, percent: u8, scale: f32) -> Result<()> {
        let wide = fill_width(percent, self.width, self.height);
        self.fill.SetSize(Vector2::new(wide, self.height))?;
        let at = self.grip.Offset()?;
        self.grip.SetOffset(Vector3::new(
            (wide - (13.0 * scale).round()).round(),
            at.Y,
            0.0,
        ))?;
        let layers = self.words.Children()?;
        let old: Vec<Visual> = (&layers).into_iter().collect();
        let label =
            gfx.text_brush_sized(&format!("{} {percent}", self.name), scale, 14.0, true, Ink::Light)?;
        add_visual(
            &gfx.compositor,
            &layers,
            &label.brush.cast()?,
            0.0,
            (-label.height / 2.0).round(),
            label.width,
            label.height,
        )?;
        for old in old {
            layers.Remove(&old)?;
            if let Ok(old) = old.cast::<ContainerVisual>() {
                crate::weather::close_tree(&old);
            }
        }
        Ok(())
    }
}

/// The list of networks inside its window.
struct List {
    content: ContainerVisual,
    top: f32,
    height: f32,
    full: f32,
}

impl List {
    fn limit(&self) -> f32 {
        (self.full - self.height).max(0.0)
    }
}

/// The password being typed for one network.
struct Form {
    ssid: Vec<u8>,
    field: TextField,
    shown: bool,
}

pub struct ControlPanel {
    hwnd: HWND,
    target: DesktopWindowTarget,
    place: Place,
    page: Page,
    /// What was behind the panel when it opened: its glass bends this.
    backdrop: Option<Backdrop>,
    /// The glass already drawn, for which tiles, and the piece of each.
    glass: Option<(Vec<Tile>, Vec<SpriteVisual>)>,
    /// What moves on its own: each tile with what is on it.
    pieces: Vec<ContainerVisual>,
    /// The piece under a held button.
    sunk: Option<usize>,
    /// What was drawn switched on, to show what changes.
    lit: Vec<Act>,
    tip: Option<ContainerVisual>,
    content: Option<ContainerVisual>,
    media: Option<Arc<media::Watch>>,
    track: Option<Track>,
    controls: QuickControls,
    state: Snapshot,
    audio: Option<AudioWatch>,
    volume: Option<Volume>,
    keyboard: Option<MusicKeyboard>,
    typing: Typing,
    form: Option<Form>,
    hits: Vec<Hit>,
    levels: Vec<Level>,
    list: Option<List>,
    caret: Option<SpriteVisual>,
    caret_on: bool,
    scroll: f32,
    hover: Option<usize>,
    pressed: Option<Act>,
    focus: Option<Act>,
    drag: Option<Slider>,
    /// Level being dragged, until Windows confirms it.
    target_level: Option<(Slider, u8)>,
    pending: Option<(Slider, u8)>,
    tray: Vec<TrayIcon>,
    /// The hidden icon clicked once a moment ago.
    tray_clicked: Option<usize>,
    notices: notices::Notices,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entrance {
    None,
    Open,
    Forward,
    Backward,
}

/// The panel's window, with room for its shadow, and that room in pixels.
#[must_use]
pub fn window_bounds(place: Place) -> (RECT, f32) {
    let px = |value: f32| (value * place.scale).round();
    let (width, height) = (px(place.size.0), px(place.size.1));
    let (gap, margin, shadow) = (px(GAP), px(12.0), px(PANEL_SHADOW_MARGIN));
    let screen = place.screen;
    let anchor = place.anchor;
    let center_x = (anchor.left + anchor.right) as f32 / 2.0;
    let center_y = (anchor.top + anchor.bottom) as f32 / 2.0;
    let (left, top) = match place.side {
        // The icons sit near the right end: most of the panel goes left.
        Side::Below => (center_x - width * if place.size.0 == WIDTH { 0.78 } else { 0.5 }, anchor.bottom as f32 + gap),
        Side::Dock(DockEdge::Bottom) => {
            (center_x - width / 2.0, anchor.top as f32 - gap - height)
        }
        Side::Dock(DockEdge::Left) => (anchor.right as f32 + gap, center_y - height / 2.0),
        Side::Dock(DockEdge::Right) => {
            (anchor.left as f32 - gap - width, center_y - height / 2.0)
        }
    };
    let fit = |value: f32, start: i32, end: i32, size: f32| {
        let start = start as f32 + margin;
        value.clamp(start, (end as f32 - margin - size).max(start)).round()
    };
    let left = fit(left, screen.left, screen.right, width);
    let top = fit(top, screen.top, screen.bottom, height);
    (
        RECT {
            left: (left - shadow) as i32,
            top: (top - shadow) as i32,
            right: (left + width + shadow) as i32,
            bottom: (top + height + shadow) as i32,
        },
        shadow,
    )
}

/// The level under `x` on a slider: the ends of the pill are 0 and 100.
fn level_at(x: f32, left: f32, width: f32, height: f32) -> u8 {
    let inset = height / 2.0;
    let share = (x - left - inset) / (width - height).max(1.0);
    (share.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// The filled length for `percent`: never less than a circle.
fn fill_width(percent: u8, width: f32, height: f32) -> f32 {
    height + (width - height) * f32::from(percent.min(100)) / 100.0
}

/// The scroll that shows a row from `top` to `bottom` of a list.
fn reveal(scroll: f32, top: f32, bottom: f32, height: f32, limit: f32) -> f32 {
    scroll.min(top).max(bottom - height).clamp(0.0, limit)
}

impl ControlPanel {
    pub fn open(
        gfx: &Gfx,
        place: Place,
        page: Page,
        media: Option<Arc<media::Watch>>,
        tray: Vec<TrayIcon>,
    ) -> Result<Self> {
        // Before our window covers it, and after whatever closed for it left.
        let backdrop = if veluna_shell::performance::light() {
            None
        } else {
            // SAFETY: Waits for one frame at most.
            unsafe {
                let _ = DwmFlush();
            }
            Backdrop::capture(window_bounds(place).0, place.scale)
                .inspect_err(|error| {
                    veluna_shell::log::line(&format!("control panel glass: {error:#}"));
                })
                .ok()
        };
        let hwnd = create_window()?;
        // SAFETY: Our own live window; destroyed here if it gets no target.
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)
        };
        let started = target.map_err(anyhow::Error::from).and_then(|target| {
            Ok((
                target,
                QuickControls::start(hwnd.0 as isize, STATE_CHANGED)?,
            ))
        });
        let (target, controls) = match started {
            Ok(started) => started,
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error);
            }
        };
        let mut audio = AudioWatch::new(hwnd.0 as isize, AUDIO_CHANGED);
        let volume = audio.as_mut().and_then(AudioWatch::volume);
        let mut panel = Self {
            hwnd,
            target,
            place,
            page,
            backdrop,
            glass: None,
            pieces: Vec::new(),
            sunk: None,
            lit: Vec::new(),
            tip: None,
            content: None,
            track: media.as_ref().and_then(|media| media.snapshot()),
            media,
            controls,
            state: Snapshot::default(),
            audio,
            volume,
            keyboard: None,
            typing: Typing::default(),
            form: None,
            hits: Vec::new(),
            levels: Vec::new(),
            list: None,
            caret: None,
            caret_on: true,
            scroll: 0.0,
            hover: None,
            pressed: None,
            focus: None,
            drag: None,
            target_level: None,
            pending: None,
            tray,
            tray_clicked: None,
            notices: notices::Notices::new(),
        };
        if page == Page::Notices {
            panel.load_notices(gfx)?;
        }
        panel.build(gfx, Entrance::Open)?;
        let (bounds, _) = window_bounds(place);
        // SAFETY: Our own live window.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        panel.keyboard = MusicKeyboard::acquire(hwnd);
        Ok(panel)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn show_page(&mut self, gfx: &Gfx, page: Page) -> Result<()> {
        if self.page == page {
            return Ok(());
        }
        self.page = page;
        self.form = None;
        self.scroll = 0.0;
        self.focus = None;
        if page == Page::Wifi {
            self.controls.send(Command::Scan);
        }
        self.build(
            gfx,
            if page == Page::Wifi {
                Entrance::Forward
            } else {
                Entrance::Backward
            },
        )
    }

    /// Handles one event; `true` asks the owner to close the panel.
    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<bool> {
        match event {
            Event::Close => return Ok(true),
            Event::FocusLost => {
                return Ok(self.keyboard.as_ref().is_some_and(|k| !k.owns_focus()));
            }
            Event::StateChanged => self.state_changed(gfx)?,
            Event::AudioChanged => {
                self.volume = self.audio.as_mut().and_then(AudioWatch::volume);
                if self.drag != Some(Slider::Volume) {
                    self.target_level = None;
                    self.build(gfx, Entrance::None)?;
                }
            }
            Event::MediaChanged => {
                let track = self.media.as_ref().and_then(|media| media.snapshot());
                // The position moves all the time and isn't shown here.
                let same = match (&track, &self.track) {
                    (Some(new), Some(old)) => new.same_content(old),
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    self.track = track;
                    if self.page == Page::Main && self.drag.is_none() {
                        self.build(gfx, Entrance::None)?;
                    }
                }
            }
            Event::SliderFlush => self.flush(),
            Event::CaretBlink => {
                self.caret_on = !self.caret_on;
                if let Some(caret) = &self.caret {
                    caret.SetOpacity(if self.caret_on { 1.0 } else { 0.0 })?;
                }
            }
            Event::CaptureLost => {
                self.pressed = None;
                self.rise(gfx)?;
                self.end_drag();
            }
            Event::Leave => self.hover(gfx, None)?,
            Event::Move(x, y) => {
                if let Some(slider) = self.drag {
                    self.slide_to(gfx, slider, x)?;
                } else {
                    self.hover(gfx, self.hit_at(x, y))?;
                }
            }
            Event::Press(x, y) => return self.press(gfx, x, y),
            Event::Release(x, y) => {
                if self.drag.is_some() {
                    self.end_drag();
                    return Ok(false);
                }
                let pressed = self.pressed.take();
                let sunk = self.sunk.take();
                let hit = self.hit_at(x, y).map(|index| self.hits[index].act.clone());
                let leaves = match hit.filter(|act| Some(act) == pressed.as_ref()) {
                    Some(act) => self.act(gfx, act)?,
                    None => false,
                };
                // After what it does: that may have drawn the panel again.
                self.sunk = sunk.filter(|_| !leaves && self.pieces.len() > 2);
                self.rise(gfx)?;
                return Ok(leaves);
            }
            Event::Context(x, y) => {
                if let Some(Act::Tray(index)) = self.hit_at(x, y).map(|hit| &self.hits[hit].act)
                    && let Some(icon) = self.tray.get(*index)
                {
                    // After this panel gave the keyboard back.
                    icon.click(Click::Right, Duration::from_millis(80));
                    return Ok(true);
                }
            }
            Event::TrayDone => return Ok(true),
            Event::Wheel(delta) => self.wheel(gfx, delta)?,
            Event::Key(key) => return self.key(gfx, VIRTUAL_KEY(key)),
            Event::Char(unit) => {
                if let Some(text) = self.typing.unit(unit)
                    && !control_down()
                    && let Some(form) = &mut self.form
                {
                    form.field.insert(&text);
                    self.edited(gfx)?;
                }
            }
        }
        Ok(false)
    }

    fn state_changed(&mut self, gfx: &Gfx) -> Result<()> {
        let next = self.controls.snapshot();
        if next == self.state {
            return Ok(());
        }
        let newly_failed = next.failed.is_some() && next.failed != self.state.failed;
        self.state = next;
        // A refused password: ask for it again where it was typed.
        if newly_failed
            && let Some(network) = self
                .state
                .networks
                .iter()
                .find(|network| Some(&network.ssid) == self.state.failed.as_ref())
            && network.security == Security::Password
            && self.page == Page::Wifi
        {
            self.open_form(network.ssid.clone());
        }
        // The network went out of range, or connected by itself.
        if let Some(form) = &self.form
            && !self
                .state
                .networks
                .iter()
                .any(|network| network.ssid == form.ssid && !network.connected)
        {
            self.close_form();
        }
        if self.drag.is_none() {
            self.target_level = None;
        }
        self.build(gfx, Entrance::None)
    }

    fn open_form(&mut self, ssid: Vec<u8>) {
        self.focus = Some(Act::Field);
        self.caret_on = true;
        self.form = Some(Form {
            ssid,
            field: TextField::default(),
            shown: false,
        });
        // SAFETY: A timer on our own window.
        unsafe {
            SetTimer(Some(self.hwnd), CARET_TIMER, CARET_MS, None);
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.focus = None;
        // SAFETY: A timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CARET_TIMER);
        }
    }

    fn edited(&mut self, gfx: &Gfx) -> Result<()> {
        self.caret_on = true;
        self.focus = Some(Act::Field);
        self.build(gfx, Entrance::None)
    }

    /* ------------------------------------------------------------ Input */

    fn hit_at(&self, x: f32, y: f32) -> Option<usize> {
        self.hits.iter().rposition(|hit| {
            let shift = if hit.listed {
                let Some(list) = &self.list else { return false };
                if y < list.top || y >= list.top + list.height {
                    return false;
                }
                self.scroll
            } else {
                0.0
            };
            let y = y + shift;
            x >= hit.left && x < hit.right && y >= hit.top && y < hit.bottom
        })
    }

    fn hover(&mut self, gfx: &Gfx, next: Option<usize>) -> Result<()> {
        if self.hover == next {
            return Ok(());
        }
        for (index, opacity) in [(self.hover, 0.0), (next, 1.0)] {
            if let Some(glow) = index
                .and_then(|index| self.hits.get(index))
                .and_then(|hit| hit.glow.as_ref())
            {
                glow.SetOpacity(opacity)?;
            }
        }
        if self.hover.is_none() {
            // SAFETY: The structure lives through the call.
            unsafe {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                });
            }
        }
        self.hover = next;
        self.show_tip(gfx)
    }

    /// Names the icon under the pointer, which has no caption of its own.
    fn show_tip(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(tip) = self.tip.take()
            && let Ok(parent) = tip.Parent()
        {
            parent.Children()?.Remove(&tip)?;
            crate::weather::close_tree(&tip);
        }
        let Some(content) = &self.content else {
            return Ok(());
        };
        let Some((hit, name)) = self
            .hover
            .and_then(|index| self.hits.get(index))
            .and_then(|hit| hit.name.clone().map(|name| (hit, name)))
        else {
            return Ok(());
        };
        let c = &gfx.compositor;
        let px = |value: f32| (value * self.place.scale).round();
        let label = gfx.text_brush_sized(&name, self.place.scale, 12.0, false, Ink::Light)?;
        let (width, height) = (label.width + px(18.0), px(24.0));
        let (_, shadow) = window_bounds(self.place);
        let center = (hit.left + hit.right) / 2.0 - shadow;
        let left = (center - width / 2.0).clamp(0.0, (px(self.place.size.0) - width).max(0.0));
        // Over the tile's lower edge, so it stays inside the panel's window.
        let top = (hit.bottom - shadow - height * 0.5).min(px(self.place.size.1) - height * 0.6);
        let tip = c.CreateContainerVisual()?;
        tip.SetSize(Vector2::new(width, height))?;
        tip.SetOffset(Vector3::new(left.round(), top.round(), 0.0))?;
        let layers = tip.Children()?;
        add_rounded_box(
            c,
            &layers,
            0.0,
            0.0,
            width,
            height,
            height / 2.0,
            rgba(22, 22, 28, 240),
            Some(white(46)),
        )?;
        add_visual(
            c,
            &layers,
            &label.brush.cast()?,
            px(9.0),
            (height - label.height) / 2.0,
            label.width,
            label.height,
        )?;
        content.Children()?.InsertAtTop(&tip)?;
        self.tip = Some(tip);
        Ok(())
    }

    fn press(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if self.keyboard.is_none() {
            self.keyboard = MusicKeyboard::acquire(self.hwnd);
        }
        let Some(index) = self.hit_at(x, y) else {
            // Between the tiles there is only what is behind the panel.
            return Ok(!self.glass.as_ref().is_some_and(|(tiles, _)| {
                tiles.iter().any(|tile| {
                    x >= tile.left
                        && x < tile.left + tile.width
                        && y >= tile.top
                        && y < tile.top + tile.height
                })
            }));
        };
        let (act, piece) = (self.hits[index].act.clone(), self.hits[index].piece);
        // The ring belongs to the keyboard.
        if self.focus.as_ref().is_some_and(|focus| *focus != Act::Field) {
            self.focus = None;
            self.build(gfx, Entrance::None)?;
        }
        if let Act::Slide(slider) = act {
            self.drag = Some(slider);
            // SAFETY: Our own window, while its button is down.
            unsafe { SetCapture(self.hwnd) };
            self.slide_to(gfx, slider, x)?;
        } else {
            self.pressed = Some(act);
            self.sink(gfx, piece)?;
        }
        Ok(false)
    }

    fn slide_to(&mut self, gfx: &Gfx, slider: Slider, x: f32) -> Result<()> {
        let Some(level) = self.levels.iter().find(|level| level.slider == slider) else {
            return Ok(());
        };
        let percent = level_at(x, level.left, level.width, level.height);
        self.set_level(gfx, slider, percent)
    }

    fn set_level(&mut self, gfx: &Gfx, slider: Slider, percent: u8) -> Result<()> {
        if self.target_level == Some((slider, percent)) {
            return Ok(());
        }
        self.target_level = Some((slider, percent));
        if let Some(level) = self.levels.iter().find(|level| level.slider == slider) {
            level.show(gfx, percent, self.place.scale)?;
        }
        if self.pending.replace((slider, percent)).is_none() {
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(self.hwnd), SLIDER_TIMER, 33, None);
            }
        }
        Ok(())
    }

    /// The glass gives way under the finger, and springs back when let go.
    fn sink(&mut self, gfx: &Gfx, piece: usize) -> Result<()> {
        // One sheet with a list on it stands still: only its rows light up.
        if self.pieces.len() < 3 || !system::animations_enabled() {
            return Ok(());
        }
        self.sunk = Some(piece);
        self.push(gfx, piece, 1.0, 0.945, crate::motion::curve(0.18, 1.0))
    }

    fn rise(&mut self, gfx: &Gfx) -> Result<()> {
        match self.sunk.take() {
            Some(piece) => self.push(gfx, piece, 0.945, 1.0, crate::motion::curve(0.40, 0.55)),
            None => Ok(()),
        }
    }

    fn push(
        &self,
        gfx: &Gfx,
        piece: usize,
        from: f32,
        to: f32,
        spring: crate::motion::Curve,
    ) -> Result<()> {
        let (Some(visual), Some((x, y, w, h, _))) =
            (self.pieces.get(piece), self.tiles().get(piece).copied())
        else {
            return Ok(());
        };
        let shadow = window_bounds(self.place).1;
        let scale = self.place.scale;
        visual.SetCenterPoint(Vector3::new(
            shadow + (x + w / 2.0) * scale,
            shadow + (y + h / 2.0) * scale,
            0.0,
        ))?;
        let all = |value: f32| Vector3::new(value, value, 1.0);
        visual.StartAnimation(h!("Scale"), &spring.vector(&gfx.compositor, all(from), all(to))?)?;
        Ok(())
    }

    fn flush(&mut self) {
        // SAFETY: A timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), SLIDER_TIMER);
        }
        match self.pending.take() {
            Some((Slider::Brightness, percent)) => {
                self.controls.send(Command::Brightness(percent));
            }
            Some((Slider::Volume, percent)) => {
                if let Some(audio) = &mut self.audio
                    && let Err(error) = audio.set_percent(percent)
                {
                    veluna_shell::log::line(&format!("control panel volume: {error}"));
                }
            }
            None => {}
        }
    }

    fn end_drag(&mut self) {
        if self.drag.take().is_some() {
            self.flush();
            // SAFETY: Releases only our own capture.
            unsafe {
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
            }
        }
    }

    fn level(&self, slider: Slider) -> Option<u8> {
        if let Some((target, percent)) = self.target_level
            && target == slider
        {
            return Some(percent);
        }
        match slider {
            Slider::Brightness => self.state.brightness,
            Slider::Volume => self.volume.map(|v| if v.muted { 0 } else { v.percent }),
        }
    }

    fn wheel(&mut self, gfx: &Gfx, delta: i16) -> Result<()> {
        if let Some(Act::Slide(slider)) = self.hover.map(|index| self.hits[index].act.clone()) {
            return self.step(gfx, slider, if delta > 0 { 4 } else { -4 });
        }
        let Some(list) = &self.list else {
            return Ok(());
        };
        let step = f32::from(delta) / 120.0 * ROW * self.place.scale;
        let next = (self.scroll - step).clamp(0.0, list.limit());
        if next != self.scroll {
            self.scroll = next;
            list.content
                .SetOffset(Vector3::new(0.0, -next.round(), 0.0))?;
            self.hover(gfx, None)?;
        }
        Ok(())
    }

    fn step(&mut self, gfx: &Gfx, slider: Slider, by: i32) -> Result<()> {
        let Some(from) = self.level(slider) else {
            return Ok(());
        };
        self.set_level(gfx, slider, (i32::from(from) + by).clamp(0, 100) as u8)
    }

    fn key(&mut self, gfx: &Gfx, key: VIRTUAL_KEY) -> Result<bool> {
        if key == VK_ESCAPE {
            if self.form.is_some() {
                self.close_form();
                self.build(gfx, Entrance::None)?;
            } else if self.page == Page::Wifi {
                self.show_page(gfx, Page::Main)?;
            } else {
                return Ok(true);
            }
            return Ok(false);
        }
        // SAFETY: Reads this window's own keyboard queue.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        if key == VK_TAB || key == VK_DOWN || key == VK_UP {
            return self
                .move_focus(gfx, key == VK_UP || key == VK_TAB && shift)
                .map(|()| false);
        }
        if let Some(Act::Slide(slider)) = self.focus {
            if key == VK_LEFT || key == VK_RIGHT {
                self.step(gfx, slider, if key == VK_RIGHT { 5 } else { -5 })?;
            }
            return Ok(false);
        }
        if self.form.is_some() && self.focus == Some(Act::Field) {
            if key == VK_RETURN {
                return self.act(gfx, Act::Submit);
            }
            // A hidden password does not leave through the clipboard.
            if control_down() && (key == VK_C || key == VK_X) {
                return Ok(false);
            }
            if let Some(form) = &mut self.form
                && edit_key(&mut form.field, key, self.hwnd) != Edit::Ignored
            {
                self.edited(gfx)?;
            }
            return Ok(false);
        }
        if (key == VK_RETURN || key == VK_SPACE)
            && let Some(act) = self.focus.clone()
        {
            return self.act(gfx, act);
        }
        Ok(false)
    }

    fn move_focus(&mut self, gfx: &Gfx, back: bool) -> Result<()> {
        let count = self.hits.len();
        if count == 0 {
            return Ok(());
        }
        let now = self
            .focus
            .as_ref()
            .and_then(|focus| self.hits.iter().position(|hit| hit.act == *focus));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
        };
        let hit = &self.hits[next];
        self.focus = Some(hit.act.clone());
        if hit.listed
            && let Some(list) = &self.list
        {
            self.scroll = reveal(
                self.scroll,
                hit.top - list.top,
                hit.bottom - list.top,
                list.height,
                list.limit(),
            );
        }
        self.build(gfx, Entrance::None)
    }

    fn act(&mut self, gfx: &Gfx, act: Act) -> Result<bool> {
        match act {
            Act::Wifi => match self.state.wifi {
                Some(on) => self.switch(gfx, Command::Wifi(!on))?,
                None => return Ok(self.leave("ms-settings:network-wifi")),
            },
            Act::OpenWifi => self.show_page(gfx, Page::Wifi)?,
            Act::Bluetooth => match self.state.bluetooth {
                Some(on) => self.switch(gfx, Command::Bluetooth(!on))?,
                None => return Ok(self.leave("ms-settings:bluetooth")),
            },
            // Turned on by Windows: only Windows can turn it off.
            Act::Airplane if status::windows_airplane() => {
                return Ok(self.leave("ms-settings:network-airplanemode"));
            }
            Act::Airplane => self.switch(gfx, Command::Airplane(!status::airplane()))?,
            // Windows gives programs no way to switch it: its own page.
            Act::Quiet => return Ok(self.leave("ms-settings:quiethours")),
            Act::Saver => match power_mode::saver() {
                Some(saver) if saver.can_toggle => {
                    if !power_mode::set_saver(!saver.enabled) {
                        return Ok(self.leave("ms-settings:batterysaver"));
                    }
                    self.build(gfx, Entrance::None)?;
                }
                _ => return Ok(self.leave("ms-settings:powersleep")),
            },
            Act::Cast => {
                return Ok(self.leave("ms-settings-connectabledevices:devicediscovery"));
            }
            Act::Settings => return Ok(self.leave("ms-settings:")),
            Act::Screenshot => return Ok(self.leave("ms-screenclip:")),
            Act::Power => return Ok(self.leave("ms-settings:batterysaver")),
            Act::Microphone => match status::microphone() {
                Some(on) if status::set_microphone(!on) => self.build(gfx, Entrance::None)?,
                _ => return Ok(self.leave("ms-settings:sound")),
            },
            Act::Eyes => {
                veluna_shell::warmth::set(!veluna_shell::warmth::on());
                self.build(gfx, Entrance::None)?;
            }
            Act::Awake => {
                let _ = veluna_shell::arrange::stay_awake(!veluna_shell::arrange::awake());
                self.build(gfx, Entrance::None)?;
            }
            // Newer builds of Windows 11 keep them to themselves: their own list.
            Act::HiddenIcons if self.tray.is_empty() => {
                let anchor = self.place.anchor;
                launcher::toggle_hidden_icons(((anchor.left + anchor.right) / 2, anchor.bottom));
                return Ok(true);
            }
            Act::HiddenIcons => self.show_page(gfx, Page::Tray)?,
            Act::WifiSettings => return Ok(self.leave("ms-settings:network-wifi")),
            Act::Mute => {
                if let Some(audio) = &mut self.audio {
                    audio.toggle_mute()?;
                    self.volume = audio.volume();
                }
                self.target_level = None;
                self.build(gfx, Entrance::None)?;
            }
            Act::Media(control) => {
                if let (Some(media), Some(track)) = (&self.media, &self.track) {
                    media.send(track, control);
                }
            }
            Act::Back => self.show_page(gfx, Page::Main)?,
            Act::Disconnect => self.controls.send(Command::Disconnect),
            Act::Network(ssid) => return self.choose(gfx, ssid),
            Act::Field => {
                self.focus = Some(Act::Field);
                self.build(gfx, Entrance::None)?;
            }
            Act::Reveal => {
                if let Some(form) = &mut self.form {
                    form.shown = !form.shown;
                }
                self.edited(gfx)?;
            }
            Act::Submit => {
                if let Some(form) = &self.form {
                    let password = form.field.text();
                    if valid_password(&password) {
                        self.controls.send(Command::Connect {
                            ssid: form.ssid.clone(),
                            password: Some(password),
                        });
                        self.close_form();
                        self.build(gfx, Entrance::None)?;
                    }
                }
            }
            Act::Slide(_) => {}
            Act::NoticeSettings => return Ok(self.leave("ms-settings:notifications")),
            Act::Month(_) | Act::Today | Act::Notice(_) | Act::Dismiss(_) | Act::ClearAll => {
                return self.act_notices(gfx, &act);
            }
            Act::Tray(index) => {
                let Some(icon) = self.tray.get(index) else {
                    return Ok(false);
                };
                // A second click on it in time is a double click.
                if self.tray_clicked.take() == Some(index) {
                    icon.click(Click::Double, Duration::from_millis(60));
                    return Ok(true);
                }
                icon.click(Click::Left, Duration::ZERO);
                self.tray_clicked = Some(index);
                // SAFETY: A timer of our own window.
                unsafe {
                    SetTimer(Some(self.hwnd), TRAY_TIMER, GetDoubleClickTime(), None);
                }
            }
        }
        Ok(false)
    }

    /// Switches a radio and shows it at once: the radio itself takes a second
    /// or more, and a button that waits for it feels broken.
    fn switch(&mut self, gfx: &Gfx, command: Command) -> Result<()> {
        self.controls.send(command);
        self.state = self.controls.snapshot();
        self.build(gfx, Entrance::None)
    }

    fn choose(&mut self, gfx: &Gfx, ssid: Vec<u8>) -> Result<bool> {
        let Some(network) = self.state.networks.iter().find(|n| n.ssid == ssid) else {
            return Ok(false);
        };
        if self.form.as_ref().is_some_and(|form| form.ssid == ssid) {
            self.close_form();
        } else if network.profile.is_some() || network.security == Security::Open {
            self.close_form();
            self.controls.send(Command::Connect {
                ssid,
                password: None,
            });
        } else if network.security == Security::Password {
            self.open_form(ssid);
        } else {
            return Ok(self.leave("ms-settings:network-wifi"));
        }
        self.build(gfx, Entrance::None)?;
        Ok(false)
    }

    /// Opens a page of Windows and closes the panel.
    fn leave(&mut self, page: &str) -> bool {
        // The page takes the keyboard: do not hand it back to another window.
        let origin = launcher::Origin {
            hwnd: self.hwnd.0 as isize,
            x: (self.place.anchor.left + self.place.anchor.right) / 2,
            y: self.place.anchor.bottom,
        };
        if let Err(error) = launcher::open_from(page, origin) {
            veluna_shell::log::line(&format!("control panel: {page}: {error}"));
        }
        true
    }

    /* ---------------------------------------------------------- Drawing */

    /// Where the glass is on this page, in the panel's units.
    fn tiles(&self) -> Vec<(f32, f32, f32, f32, f32)> {
        if self.page == Page::Tray {
            let (width, height) = tray_size(self.tray.len());
            return vec![(self.tray_left(), 0.0, width, height, 24.0)];
        }
        if self.page == Page::Notices {
            return self.notice_tiles();
        }
        if self.page == Page::Wifi {
            return vec![(0.0, 0.0, WIDTH, self.place.size.1, TILE)];
        }
        let mut tiles = vec![
            (0.0, 0.0, DOUBLE, TALL, TALL / 2.0),
            (STEP * 2.0, 0.0, DOUBLE, BIG, TILE),
            (0.0, TALL + SPACE, CELL, TALL, TILE),
            (STEP, TALL + SPACE, CELL, TALL, TILE),
        ];
        let mut y = BIG + SPACE;
        for _ in 0..self.sliders().len() {
            tiles.push((0.0, y, WIDTH, SLAB, SLAB / 2.0));
            y += SLAB + SPACE;
        }
        if self.hides_icons() {
            tiles.push((0.0, y, WIDTH, SLIM, SLIM / 2.0));
            y += SLIM + SPACE;
        }
        for row in 0..self.rows() {
            let y = y + (TALL + SPACE) * f32::from(row);
            tiles.extend((0..4u8).map(|i| (STEP * f32::from(i), y, CELL, TALL, TILE)));
        }
        tiles
    }

    fn rows(&self) -> u8 {
        if self.place.size.1 >= HEIGHT { 2 } else { 1 }
    }

    /// The hidden icons open where the pointer is: at the panel's right end.
    fn tray_left(&self) -> f32 {
        self.place.size.0 - tray_size(self.tray.len()).0
    }

    /// Whether the slim row that leads to the hidden icons is there.
    fn hides_icons(&self) -> bool {
        self.page == Page::Main && (!self.tray.is_empty() || !veluna_shell::tray_icons::readable())
    }

    /// The sliders this PC has, with their levels.
    fn sliders(&self) -> Vec<(Slider, u8)> {
        // Until the first reading, a laptop is taken to have its own screen.
        let waiting = !self.state.ready && system::battery().is_some();
        let brightness = self
            .level(Slider::Brightness)
            .or(waiting.then_some(100))
            .map(|percent| (Slider::Brightness, percent));
        let volume = self
            .level(Slider::Volume)
            .map(|percent| (Slider::Volume, percent));
        brightness.into_iter().chain(volume).collect()
    }

    /// The tiles in pixels of the window.
    fn panes(&self, shadow: f32) -> Vec<Tile> {
        let px = |value: f32| (value * self.place.scale).round();
        self.tiles()
            .into_iter()
            .map(|(x, y, width, height, radius)| Tile {
                left: shadow + px(x),
                top: shadow + px(y),
                width: px(width),
                height: px(height),
                radius: px(radius),
            })
            .collect()
    }

    /// Puts its glass at the bottom of each piece, and draws the glass again
    /// only when the tiles change. `false` when there is no picture to bend.
    fn lay_glass(&mut self, gfx: &Gfx, pieces: &[ContainerVisual], shadow: f32, size: Vector2) -> Result<bool> {
        let tiles = self.panes(shadow);
        if let Some((drawn, visuals)) = &self.glass
            && *drawn == tiles
        {
            for (visual, piece) in visuals.iter().zip(pieces) {
                // Out of the old picture first: that one is closed with all in it.
                if let Ok(parent) = visual.Parent() {
                    parent.Children()?.Remove(visual)?;
                }
                piece.Children()?.InsertAtBottom(visual)?;
            }
            return Ok(true);
        }
        let Some(backdrop) = &self.backdrop else {
            self.glass = None;
            return Ok(false);
        };
        let surface = gfx.image_surface(&backdrop.render(&tiles, self.place.scale))?;
        let c = &gfx.compositor;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?.cast()?;
        let mut visuals = Vec::with_capacity(tiles.len());
        for (tile, piece) in tiles.iter().zip(pieces) {
            let visual = add_visual(c, &piece.Children()?, &brush, 0.0, 0.0, size.X, size.Y)?;
            // All tiles are in one picture; a piece shows its own, with as
            // much of the shadow as does not belong to its neighbours.
            let [left, top, right, bottom] = share(tile, &tiles, size);
            let clip = c.CreateInsetClip()?;
            clip.SetLeftInset(left)?;
            clip.SetTopInset(top)?;
            clip.SetRightInset(size.X - right)?;
            clip.SetBottomInset(size.Y - bottom)?;
            visual.SetClip(&clip)?;
            visuals.push(visual);
        }
        self.glass = Some((tiles, visuals));
        Ok(true)
    }

    fn build(&mut self, gfx: &Gfx, entrance: Entrance) -> Result<()> {
        let (bounds, shadow) = window_bounds(self.place);
        let scale = self.place.scale;
        let px = |value: f32| (value * scale).round();
        let size = Vector2::new(
            (bounds.right - bounds.left) as f32,
            (bounds.bottom - bounds.top) as f32,
        );
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(size)?;
        let sheet = c.CreateContainerVisual()?;
        sheet.SetSize(size)?;
        root.Children()?.InsertAtTop(&sheet)?;
        let below = sheet.Children()?;
        let tiles = self.tiles();
        // Each tile is a piece of glass of its own, with what is on it: they
        // come one after another, and give way one by one.
        let mut pieces = Vec::with_capacity(tiles.len());
        let mut tops = Vec::with_capacity(tiles.len());
        for _ in &tiles {
            let piece = c.CreateContainerVisual()?;
            piece.SetSize(size)?;
            below.InsertAtTop(&piece)?;
            pieces.push(piece);
        }
        if !self.lay_glass(gfx, &pieces, shadow, size)? {
            // The screen could not be read: plain dark tiles.
            for ((x, y, w, h, radius), piece) in tiles.iter().zip(&pieces) {
                add_rounded_box(
                    c,
                    &piece.Children()?,
                    shadow + px(*x),
                    shadow + px(*y),
                    px(*w),
                    px(*h),
                    px(*radius),
                    rgba(28, 30, 46, 246),
                    Some(white(70)),
                )?;
            }
        }
        let own = Vector2::new(px(self.place.size.0), px(self.place.size.1));
        for piece in &pieces {
            let top = c.CreateContainerVisual()?;
            top.SetSize(own)?;
            top.SetOffset(Vector3::new(shadow, shadow, 0.0))?;
            piece.Children()?.InsertAtTop(&top)?;
            tops.push(top.Children()?);
        }
        // Over all pieces: what names an icon under the pointer.
        let content = c.CreateContainerVisual()?;
        content.SetSize(own)?;
        content.SetOffset(Vector3::new(shadow, shadow, 0.0))?;
        below.InsertAtTop(&content)?;

        self.hits.clear();
        self.levels.clear();
        self.list = None;
        self.caret = None;
        self.hover = None;
        self.tip = None;
        let mut painter = Painter {
            gfx,
            layers: tops[0].clone(),
            tops,
            piece: 0,
            scale,
            origin: shadow,
            listed: false,
            focus: self.focus.clone(),
            hits: Vec::new(),
            arrives: entrance == Entrance::Open && system::animations_enabled(),
            was_lit: (entrance == Entrance::None && system::animations_enabled())
                .then(|| std::mem::take(&mut self.lit)),
            lit: Vec::new(),
        };
        match self.page {
            Page::Main => self.draw_main(&mut painter)?,
            Page::Wifi => self.draw_wifi(&mut painter)?,
            Page::Tray => self.draw_tray(&mut painter)?,
            Page::Notices => self.draw_notices(&mut painter)?,
        }
        self.hits = painter.hits;
        self.lit = painter.lit;
        self.content = Some(content);
        self.pieces = pieces;

        let previous = self.target.Root().ok();
        self.target.SetRoot(&root)?;
        if let Some(previous) = previous.and_then(|v| v.cast::<ContainerVisual>().ok()) {
            crate::weather::close_tree(&previous);
        }
        if entrance == Entrance::None || !system::animations_enabled() {
            return Ok(());
        }
        if entrance != Entrance::Open {
            // The Wi-Fi tile opens into the list, and closes back into it.
            let origin = Vector3::new(shadow + px(CELL), shadow + px(TALL / 2.0), 0.0);
            let small = if entrance == Entrance::Forward { 0.80 } else { 1.10 };
            return enter(gfx, &sheet.cast()?, origin, small);
        }
        let up = matches!(self.place.side, Side::Dock(DockEdge::Bottom));
        for (index, (piece, tile)) in self.pieces.iter().zip(self.panes(shadow)).enumerate() {
            fall(gfx, piece, &tile, index, scale, up)?;
        }
        Ok(())
    }

    fn draw_tray(&self, p: &mut Painter) -> Result<()> {
        let start = self.tray_left();
        if self.tray.is_empty() {
            let (width, height) = tray_size(0);
            return p.centered(text::NO_ICONS(), start + width / 2.0, height / 2.0, 13.0, width - PAD);
        }
        for (index, icon) in self.tray.iter().enumerate() {
            let x = start + TRAY_PAD + (index % TRAY_ROW) as f32 * TRAY_CELL;
            let y = TRAY_PAD + (index / TRAY_ROW) as f32 * TRAY_CELL;
            p.hit(Act::Tray(index), x, y, TRAY_CELL, TRAY_CELL, 13.0)?;
            if let Some(hit) = p.hits.last_mut()
                && !icon.name.is_empty()
            {
                let first = icon.name.lines().next().unwrap_or_default();
                let mut name: String = first.chars().take(32).collect();
                if name.len() < first.len() {
                    name = format!("{}…", name.trim_end());
                }
                hit.name = Some(name.into());
            }
            // At its own size, on whole pixels: these pictures are small, and
            // stretched they blur.
            let side = icon.image.width.min(p.px(24.0) as u32).max(1);
            let brush = p.gfx.icon_brush(&icon.image, side)?;
            let place = |start: f32| {
                (p.px(start) + (p.px(TRAY_CELL) - side as f32) / 2.0).round()
            };
            add_visual(
                &p.gfx.compositor,
                &p.layers,
                &brush.cast()?,
                place(x),
                place(y),
                side as f32,
                side as f32,
            )?;
        }
        Ok(())
    }

    fn draw_main(&mut self, p: &mut Painter) -> Result<()> {
        let state = &self.state;
        let wifi = if state.denied {
            text::DENIED()
        } else if state.wifi.is_none() && state.ready {
            text::NO_ADAPTER()
        } else if state.wifi == Some(false) {
            text::OFF()
        } else if state.connecting.is_some() {
            text::CONNECTING()
        } else if let Some(network) = state.current() {
            &network.name
        } else if state.ready {
            text::NOT_CONNECTED()
        } else {
            ""
        };
        let inset = 15.0;
        let captions = inset + DISC + 12.0;
        let room = DOUBLE - captions - 14.0;

        p.hit(Act::OpenWifi, 0.0, 0.0, DOUBLE, TALL, TALL / 2.0)?;
        let on = state.wifi == Some(true);
        p.disc(inset, inset, DISC, WIFI, on, Act::Wifi)?;
        if wifi.is_empty() {
            p.label("Wi-Fi", captions, TALL / 2.0, 15.0, true, room)?;
        } else {
            p.label("Wi-Fi", captions, 28.0, 15.0, true, room)?;
            p.quiet(wifi, captions, 48.0, 13.0, room)?;
        }

        p.on(1);
        match system::battery() {
            Some(battery) => p.charge(battery)?,
            // Without a battery its place is the song's.
            None => self.draw_music(p)?,
        }

        let y = TALL + SPACE;
        p.on(2);
        let bluetooth = state.bluetooth == Some(true);
        p.tile((0.0, y), glyph::BLUETOOTH, "Bluetooth", bluetooth, Act::Bluetooth)?;
        p.on(3);
        let microphone = status::microphone() == Some(true);
        let symbol = if microphone { MICROPHONE } else { NO_MICROPHONE };
        p.tile((STEP, y), symbol, text::MICROPHONE(), microphone, Act::Microphone)?;

        let mut y = BIG + SPACE;
        let mut piece = 4;
        for (slider, percent) in self.sliders() {
            p.on(piece);
            let (name, symbol) = match slider {
                Slider::Brightness => (text::DISPLAY(), SUN),
                Slider::Volume if percent == 0 => (text::SOUND(), glyph::MUTE),
                Slider::Volume => (text::SOUND(), glyph::VOLUME[if percent < 50 { 2 } else { 3 }]),
            };
            let level = p.slider(y, slider, name, symbol, percent)?;
            self.levels.push(level);
            if slider == Slider::Volume {
                p.hit(Act::Mute, 12.0, y + 10.0, 38.0, 38.0, 19.0)?;
            }
            y += SLAB + SPACE;
            piece += 1;
        }
        if self.hides_icons() {
            p.on(piece);
            p.hit(Act::HiddenIcons, 0.0, y, WIDTH, SLIM, SLIM / 2.0)?;
            let middle = y + SLIM / 2.0;
            // The first few are there already, small.
            let mut right = WIDTH - 40.0;
            for icon in self.tray.iter().take(5).rev() {
                let side = icon.image.width.min(p.px(18.0) as u32).max(1);
                let brush = p.gfx.icon_brush(&icon.image, side)?;
                let wide = side as f32 / p.scale;
                add_visual(
                    &p.gfx.compositor,
                    &p.layers,
                    &brush.cast()?,
                    p.px(right - wide),
                    (middle * p.scale - side as f32 / 2.0).round(),
                    side as f32,
                    side as f32,
                )?;
                right -= wide + 9.0;
            }
            p.label(text::HIDDEN_ICONS(), 20.0, middle, 14.0, false, right - 26.0)?;
            p.symbol(MORE, WIDTH - 24.0, middle, 11.0, Ink::Light, 0.9)?;
            y += SLIM + SPACE;
            piece += 1;
        }
        let saving = power_mode::saver().is_some_and(|saver| saver.enabled);
        let rows = [
            (MOON, text::QUIET(), false, Act::Quiet),
            (EYE, text::EYES(), veluna_shell::warmth::on(), Act::Eyes),
            (CUP, text::AWAKE(), veluna_shell::arrange::awake(), Act::Awake),
            (CROP, text::SCREENSHOT(), false, Act::Screenshot),
            (glyph::AIRPLANE, text::AIRPLANE(), status::airplane(), Act::Airplane),
            (LEAF, text::SAVER(), saving, Act::Saver),
            (CAST, text::CAST(), false, Act::Cast),
            (GEAR, text::SETTINGS(), false, Act::Settings),
        ];
        for (index, (symbol, name, on, act)) in rows.into_iter().enumerate().take(usize::from(self.rows()) * 4) {
            p.on(piece + index);
            let place = (STEP * (index % 4) as f32, y + (TALL + SPACE) * (index / 4) as f32);
            p.tile(place, symbol, name, on, act)?;
        }
        Ok(())
    }

    /// What plays now, with its controls.
    fn draw_music(&self, p: &mut Painter) -> Result<()> {
        let left = STEP * 2.0;
        let side = 52.0;
        let track = self
            .track
            .as_ref()
            .filter(|track| track.playing || !track.title.trim().is_empty());
        let c = &p.gfx.compositor;
        let (x, y, pixels) = (p.px(left + 18.0), p.px(16.0), p.px(side));
        if let Some(track) = track {
            let brush = match &track.artwork {
                Some(image) => p.gfx.icon_brush(image, pixels as u32)?,
                None => p.gfx.gradient_cover_brush(
                    track_title(track),
                    &track.artist,
                    pixels as u32,
                    p.px(10.0),
                )?,
            };
            let cover = add_visual(c, &p.layers, &brush.cast()?, x, y, pixels, pixels)?;
            let outline = c.CreateRoundedRectangleGeometry()?;
            outline.SetSize(Vector2::new(pixels, pixels))?;
            outline.SetCornerRadius(Vector2::new(p.px(10.0), p.px(10.0)))?;
            cover.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
        } else {
            p.rounded(left + 18.0, 16.0, side, side, 10.0, p.wash(30))?;
        }
        if track.is_none_or(|track| track.artwork.is_none()) {
            let middle = 16.0 + side / 2.0;
            p.symbol(NOTE, left + 18.0 + side / 2.0, middle, 20.0, p.ink(), 1.0)?;
        }
        let room = DOUBLE - 36.0;
        let (title, artist) = track.map_or((text::NO_MUSIC(), ""), |track| {
            (track_title(track), track.artist.as_str())
        });
        p.label(title, left + 18.0, 84.0, 14.0, true, room)?;
        p.soft(artist, left + 18.0, 102.0, room)?;
        let playing = track.is_some_and(|track| track.playing);
        let middle = left + DOUBLE / 2.0;
        for (offset, glyph, size, control, enabled) in [
            (
                -42.0,
                TransportGlyph::Previous,
                17.0,
                media::Control::Previous,
                track.is_some_and(|track| track.previous),
            ),
            (
                0.0,
                if playing {
                    TransportGlyph::Pause
                } else {
                    TransportGlyph::Play
                },
                22.0,
                media::Control::PlayPause,
                track.is_some_and(|track| track.toggle),
            ),
            (
                42.0,
                TransportGlyph::Next,
                17.0,
                media::Control::Next,
                track.is_some_and(|track| track.next),
            ),
        ] {
            let center = middle + offset;
            if enabled {
                let act = Act::Media(control);
                p.hit(act, center - 18.0, 115.0, 36.0, 36.0, 18.0)?;
            }
            let icon = p
                .gfx
                .transport_brush(glyph, p.scale * size / 18.0, p.ink())?;
            p.brush(&icon, center - icon.width / p.scale / 2.0, 133.0)?
                .SetOpacity(if enabled { 1.0 } else { 0.45 })?;
        }
        Ok(())
    }

    fn draw_wifi(&mut self, p: &mut Painter) -> Result<()> {
        let head = 34.0;
        p.hit(Act::Back, 10.0, head - 18.0, 36.0, 36.0, 18.0)?;
        p.symbol(BACK, 28.0, head, 14.0, p.ink(), 1.0)?;
        p.label("Wi-Fi", 52.0, head, 17.0, true, 160.0)?;
        let on = self.state.wifi == Some(true);
        p.switch(WIDTH - PAD - 50.0, head - 14.5, on, Act::Wifi)?;

        let foot = self.place.size.1 - FOOT;
        p.rounded(PAD, foot, WIDTH - PAD * 2.0, 1.0, 0.5, p.wash(46))?;
        p.hit(Act::WifiSettings, 8.0, foot + 5.0, WIDTH - 16.0, 32.0, 16.0)?;
        p.label(text::WIFI_SETTINGS(), 20.0, foot + 21.0, 13.0, false, 240.0)?;

        let message = match self.state.wifi {
            None if self.state.ready => Some(text::NO_ADAPTER()),
            Some(false) => Some(if self.state.denied {
                text::DENIED()
            } else {
                text::TURN_ON()
            }),
            _ if self.state.networks.is_empty() => Some(text::SEARCHING()),
            _ => None,
        };
        if let Some(message) = message {
            return p.centered(message, WIDTH / 2.0, 130.0, 13.0, WIDTH - PAD * 2.0);
        }

        let mut top = 64.0;
        if let Some(network) = self.state.current() {
            let middle = top + 22.0;
            p.rounded(PAD, middle - 18.0, 36.0, 36.0, 18.0, BLUE)?;
            p.wifi(network.bars, PAD + 18.0, middle, 17.0, Ink::Light)?;
            let left = PAD + 46.0;
            // The words are a little wider in bold than measured.
            let words = p.gfx.text_width(text::DISCONNECT(), p.scale, 13.5)? / p.scale;
            let wide = (words * 1.08 + 26.0).max(62.0);
            let button = WIDTH - PAD - wide;
            let room = button - 8.0 - left;
            p.label(&network.name, left, middle - 8.0, 14.0, true, room)?;
            let safety = if network.security == Security::Open {
                text::CONNECTED_OPEN()
            } else {
                text::CONNECTED_SAFE()
            };
            p.soft(safety, left, middle + 9.0, room)?;
            p.rounded(button, middle - 15.0, wide, 30.0, 15.0, p.wash(51))?;
            p.hit(Act::Disconnect, button, middle - 15.0, wide, 30.0, 15.0)?;
            p.centered_bold(text::DISCONNECT(), button + wide / 2.0, middle)?;
            top += 54.0;
            p.rounded(PAD, top, WIDTH - PAD * 2.0, 1.0, 0.5, p.wash(46))?;
            top += 6.0;
        }
        self.draw_list(p, top)
    }

    fn draw_list(&mut self, p: &mut Painter, top: f32) -> Result<()> {
        let height = self.place.size.1 - FOOT - top;
        let rows: Vec<&WifiNetwork> = self
            .state
            .networks
            .iter()
            .filter(|network| !network.connected)
            .collect();
        let compositor = &p.gfx.compositor;
        let window = compositor.CreateContainerVisual()?;
        window.SetSize(Vector2::new(p.px(WIDTH), p.px(height)))?;
        window.SetOffset(Vector3::new(0.0, p.px(top), 0.0))?;
        window.SetClip(&compositor.CreateInsetClip()?)?;
        let content = compositor.CreateContainerVisual()?;
        window.Children()?.InsertAtTop(&content)?;
        p.layers.InsertAtTop(&window)?;

        let outer = std::mem::replace(&mut p.layers, content.Children()?);
        p.listed = true;
        let shift = p.origin;
        let mut y = 0.0;
        let mut form_end = None;
        // Hits are measured in the window, drawing in the list.
        let list_top = p.px(top);
        for network in rows {
            let first = p.hits.len();
            let form = self.form.as_ref().filter(|form| form.ssid == network.ssid);
            let busy = self.state.connecting.as_ref() == Some(&network.ssid);
            let act = Act::Network(network.ssid.clone());
            p.hit(act, 8.0, y, WIDTH - 16.0, ROW, 14.0)?;
            let middle = y + ROW / 2.0;
            p.wifi(network.bars, 34.0, middle, 17.0, p.ink())?;
            let locked = network.security != Security::Open;
            let note = if busy {
                text::CONNECTING()
            } else if network.profile.is_some() {
                text::SAVED()
            } else {
                ""
            };
            let mut right = WIDTH - 20.0;
            if locked {
                p.symbol(LOCK, right - 7.0, middle, 12.0, p.ink(), 0.9)?;
                right -= 22.0;
            }
            if !note.is_empty() {
                right -= p.soft_right(note, right, middle)? + 10.0;
            }
            p.label(&network.name, 56.0, middle, 14.0, false, right - 56.0)?;
            y += ROW;
            let failed = self.state.failed.as_ref() == Some(&network.ssid);
            if let Some(form) = form {
                self.caret = p.form(form, y, self.focus == Some(Act::Field))?;
                y += FORM;
            }
            if failed {
                let message = if form.is_some() {
                    text::FAILED_PASSWORD()
                } else {
                    text::FAILED()
                };
                p.soft(message, 56.0, y + 4.0, WIDTH - 80.0)?;
                y += FORM_ERROR;
            }
            if form.is_some() {
                form_end = Some(y);
            }
            for hit in &mut p.hits[first..] {
                hit.top += list_top;
                hit.bottom += list_top;
            }
        }
        p.listed = false;
        p.layers = outer;
        let list = List {
            content,
            top: shift + list_top,
            height: p.px(height),
            full: p.px(y + 6.0),
        };
        if let Some(end) = form_end {
            let bottom = p.px(end);
            let start = bottom - p.px(ROW + FORM);
            self.scroll = reveal(self.scroll, start, bottom, list.height, list.limit());
        }
        self.scroll = self.scroll.clamp(0.0, list.limit());
        list.content
            .SetOffset(Vector3::new(0.0, -self.scroll.round(), 0.0))?;
        content_size(&list)?;
        self.list = Some(list);
        Ok(())
    }
}

fn content_size(list: &List) -> Result<()> {
    let size = Vector2::new(0.0, list.full);
    Ok(list.content.SetSize(size)?)
}

const fn white(alpha: u8) -> windows::UI::Color {
    windows::UI::Color {
        A: alpha,
        R: 255,
        G: 255,
        B: 255,
    }
}

/// Fades a visual in while it grows from `small` around `origin`, passing its
/// size by a hair before it settles.
fn enter(gfx: &Gfx, visual: &Visual, origin: Vector3, small: f32) -> Result<()> {
    let c = &gfx.compositor;
    let plain = c.CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.8), Vector2::new(0.4, 1.0))?;
    let time = |ms: i64| windows::Foundation::TimeSpan {
        Duration: ms * 10_000,
    };
    visual.SetCenterPoint(origin)?;
    let grow = crate::motion::POP.vector(
        c,
        Vector3::new(small, small, 1.0),
        Vector3::new(1.0, 1.0, 1.0),
    )?;
    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &plain)?;
    fade.SetDuration(time(170))?;
    visual.StartAnimation(h!("Scale"), &grow)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

/// The part of the window a tile's glass is shown in: up to the middle of the
/// gap to its neighbours, and all of the shadow where it has none.
fn share(tile: &Tile, all: &[Tile], size: Vector2) -> [f32; 4] {
    let (right, bottom) = (tile.left + tile.width, tile.top + tile.height);
    let mut room = [0.0, 0.0, size.X, size.Y];
    for other in all.iter().filter(|other| *other != tile) {
        let (other_right, other_bottom) = (other.left + other.width, other.top + other.height);
        let beside = other.top < bottom && other_bottom > tile.top;
        let above = other.left < right && other_right > tile.left;
        if beside && other_right <= tile.left {
            room[0] = f32::max(room[0], (other_right + tile.left) / 2.0);
        }
        if beside && other.left >= right {
            room[2] = f32::min(room[2], (other.left + right) / 2.0);
        }
        if above && other_bottom <= tile.top {
            room[1] = f32::max(room[1], (other_bottom + tile.top) / 2.0);
        }
        if above && other.top >= bottom {
            room[3] = f32::min(room[3], (other.top + bottom) / 2.0);
        }
    }
    room
}

/// A piece of glass falls into its place, from the bar or up from the Dock,
/// each a moment after the one before it.
fn fall(gfx: &Gfx, piece: &ContainerVisual, tile: &Tile, index: usize, scale: f32, up: bool) -> Result<()> {
    let c = &gfx.compositor;
    let spring = crate::motion::curve(0.42, 0.70);
    let wait = windows::Foundation::TimeSpan {
        Duration: (index as i64 * 18).min(200) * 10_000,
    };
    let edge = if up { tile.top + tile.height } else { tile.top };
    piece.SetCenterPoint(Vector3::new(tile.left + tile.width * 0.7, edge, 0.0))?;
    let grow = spring.vector(c, Vector3::new(0.62, 0.62, 1.0), Vector3::new(1.0, 1.0, 1.0))?;
    let away = 46.0 * scale * if up { 1.0 } else { -1.0 };
    let drop = spring.vector(c, Vector3::new(0.0, away, 0.0), Vector3::default())?;
    let show = c.CreateScalarKeyFrameAnimation()?;
    show.InsertKeyFrame(0.0, 0.0)?;
    show.InsertKeyFrame(1.0, 1.0)?;
    show.SetDuration(windows::Foundation::TimeSpan { Duration: 190 * 10_000 })?;
    for animation in [
        grow.cast::<KeyFrameAnimation>()?,
        drop.cast()?,
        show.cast()?,
    ] {
        animation.SetDelayTime(wait)?;
        animation.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    piece.StartAnimation(h!("Scale"), &grow)?;
    piece.StartAnimation(h!("Offset"), &drop)?;
    piece.StartAnimation(h!("Opacity"), &show)?;
    Ok(())
}

/// Draws in the panel's logical units and records what can be clicked.
struct Painter<'a> {
    gfx: &'a Gfx,
    layers: VisualCollection,
    /// What stands on each piece of glass, and the one being drawn on.
    tops: Vec<VisualCollection>,
    piece: usize,
    scale: f32,
    /// Where the panel starts in its window, for hits.
    origin: f32,
    listed: bool,
    focus: Option<Act>,
    hits: Vec<Hit>,
    /// The panel is only just coming: rings fill, too.
    arrives: bool,
    /// What was on in the picture before; `None` when nothing should move.
    was_lit: Option<Vec<Act>>,
    lit: Vec<Act>,
}

/// What is on is lit in one blue, from the design: a colour each would turn
/// the panel into a fairground.
const BLUE: windows::UI::Color = windows::UI::Color {
    A: 255,
    R: 70,
    G: 125,
    B: 216,
};
const LIT: [windows::UI::Color; 2] = [rgba(95, 151, 232, 255), rgba(46, 99, 201, 255)];

/// Fills a rounded box from top to bottom, or from left to right.
fn blend(gfx: &Gfx, visual: &ShapeVisual, colors: [windows::UI::Color; 2], across: bool) -> Result<()> {
    let c = &gfx.compositor;
    let brush = c.CreateLinearGradientBrush()?;
    brush.SetStartPoint(Vector2::new(0.0, 0.0))?;
    brush.SetEndPoint(if across { Vector2::new(1.0, 0.0) } else { Vector2::new(0.0, 1.0) })?;
    for (at, color) in colors.into_iter().enumerate() {
        brush
            .ColorStops()?
            .Append(&c.CreateColorGradientStopWithOffsetAndColor(at as f32, color)?)?;
    }
    visual
        .Shapes()?
        .GetAt(0)?
        .cast::<CompositionSpriteShape>()?
        .SetFillBrush(&brush)?;
    Ok(())
}

impl Painter<'_> {
    /// Everything from here on stands on this piece of glass.
    fn on(&mut self, piece: usize) {
        if let Some(top) = self.tops.get(piece) {
            self.layers = top.clone();
            self.piece = piece;
        }
    }

    fn ink(&self) -> Ink {
        Ink::Light
    }

    /// The colour of the text, this strong: fields, lines and quiet buttons.
    fn wash(&self, alpha: u8) -> windows::UI::Color {
        white(alpha)
    }

    /// The fill of a switch. It blooms from its middle when it goes on, and
    /// fades when it goes off, so that a press is felt.
    fn lamp(&mut self, x: f32, y: f32, side: f32, radius: f32, on: bool, act: &Act) -> Result<()> {
        let was = self.was_lit.as_ref().map(|lit| lit.contains(act));
        if on {
            self.lit.push(act.clone());
        } else if was != Some(true) {
            return Ok(());
        }
        let c = &self.gfx.compositor;
        let (fill, _) = retained_rounded_box(
            c,
            &self.layers,
            self.px(x),
            self.px(y),
            self.px(side),
            self.px(side),
            self.px(radius),
            BLUE,
            None,
        )?;
        blend(self.gfx, &fill, LIT, false)?;
        if was.is_none_or(|was| was == on) {
            return Ok(());
        }
        let half = self.px(side) / 2.0;
        fill.SetCenterPoint(Vector3::new(half, half, 0.0))?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, if on { 0.35 } else { 1.0 })?;
        fade.InsertKeyFrame(1.0, if on { 1.0 } else { 0.0 })?;
        fade.SetDuration(windows::Foundation::TimeSpan {
            Duration: if on { 110 } else { 190 } * 10_000,
        })?;
        if on {
            let bloom = crate::motion::POP.vector(
                c,
                Vector3::new(0.72, 0.72, 1.0),
                Vector3::new(1.0, 1.0, 1.0),
            )?;
            fill.StartAnimation(h!("Scale"), &bloom)?;
        }
        fill.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }

    fn px(&self, value: f32) -> f32 {
        (value * self.scale).round()
    }

    /// Something to click, with its glow under the pointer and the ring that
    /// marks it for the keyboard.
    fn hit(&mut self, act: Act, x: f32, y: f32, w: f32, h: f32, radius: f32) -> Result<()> {
        let (left, top, width, height) = (self.px(x), self.px(y), self.px(w), self.px(h));
        let (glow, _) = retained_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            left,
            top,
            width,
            height,
            self.px(radius),
            self.wash(26),
            None,
        )?;
        glow.SetOpacity(0.0)?;
        if self.focus.as_ref() == Some(&act) && act != Act::Field {
            self.ring(x, y, w, h, radius)?;
        }
        self.hits.push(Hit {
            act,
            left: self.origin + left,
            top: self.origin + top,
            right: self.origin + left + width,
            bottom: self.origin + top + height,
            listed: self.listed,
            piece: self.piece,
            glow: Some(glow),
            name: None,
        });
        Ok(())
    }

    fn ring(&self, x: f32, y: f32, w: f32, h: f32, radius: f32) -> Result<()> {
        let c = &self.gfx.compositor;
        let stroke = self.px(2.0).max(2.0);
        let geometry = c.CreateRoundedRectangleGeometry()?;
        geometry.SetOffset(Vector2::new(stroke / 2.0, stroke / 2.0))?;
        geometry.SetSize(Vector2::new(self.px(w) - stroke, self.px(h) - stroke))?;
        geometry.SetCornerRadius(Vector2::new(self.px(radius), self.px(radius)))?;
        let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetStrokeBrush(&c.CreateColorBrushWithColor(self.wash(255))?)?;
        shape.SetStrokeThickness(stroke)?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(self.px(w), self.px(h)))?;
        visual.SetOffset(Vector3::new(self.px(x), self.px(y), 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        self.layers.InsertAtTop(&visual)?;
        Ok(())
    }

    fn rounded(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: windows::UI::Color,
    ) -> Result<()> {
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            self.px(x),
            self.px(y),
            self.px(w),
            self.px(h),
            self.px(radius),
            fill,
            None,
        )
    }

    /// Centres `label` vertically on `middle`.
    fn brush(&self, label: &crate::gfx::LabelBrush, x: f32, middle: f32) -> Result<SpriteVisual> {
        add_visual(
            &self.gfx.compositor,
            &self.layers,
            &label.brush.cast()?,
            self.px(x),
            middle * self.scale - label.height / 2.0,
            label.width,
            label.height,
        )
    }

    fn label(
        &self,
        text: &str,
        x: f32,
        middle: f32,
        size: f32,
        bold: bool,
        room: f32,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let room = self.px(room.max(20.0));
        let label =
            self.gfx
                .text_brush_fitted(text, self.scale, size, bold, self.ink(), room)?;
        self.brush(&label, x, middle).map(|_| ())
    }

    /// A second line, a little back.
    fn quiet(&self, text: &str, x: f32, middle: f32, size: f32, room: f32) -> Result<()> {
        let label =
            self.gfx
                .text_brush_fitted(text, self.scale, size, false, self.ink(), self.px(room))?;
        self.brush(&label, x, middle)?.SetOpacity(0.80)?;
        Ok(())
    }

    /// Secondary text.
    fn soft(&self, text: &str, x: f32, middle: f32, room: f32) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let room = self.px(room);
        let label =
            self.gfx
                .text_brush_fitted(text, self.scale, 11.5, false, self.ink(), room)?;
        self.brush(&label, x, middle)?.SetOpacity(0.94)?;
        Ok(())
    }

    /// Secondary text that ends at `right`; returns its width.
    fn soft_right(&self, text: &str, right: f32, middle: f32) -> Result<f32> {
        let label = self
            .gfx
            .text_brush_sized(text, self.scale, 11.5, false, self.ink())?;
        let width = label.width / self.scale;
        self.brush(&label, right - width, middle)?.SetOpacity(0.94)?;
        Ok(width)
    }

    fn centered(&self, text: &str, center: f32, middle: f32, size: f32, room: f32) -> Result<()> {
        let room = self.px(room);
        let label =
            self.gfx
                .text_brush_fitted(text, self.scale, size, false, self.ink(), room)?;
        let x = center - label.width / self.scale / 2.0;
        self.brush(&label, x, middle).map(|_| ())
    }

    fn centered_bold(&self, text: &str, center: f32, middle: f32) -> Result<()> {
        let label = self
            .gfx
            .text_brush_sized(text, self.scale, 13.5, true, self.ink())?;
        let x = center - label.width / self.scale / 2.0;
        self.brush(&label, x, middle).map(|_| ())
    }

    fn symbol(
        &self,
        symbol: char,
        center: f32,
        middle: f32,
        size: f32,
        ink: Ink,
        opacity: f32,
    ) -> Result<()> {
        // `glyph_brush` draws 15 units inside 18.
        let label = self
            .gfx
            .glyph_brush(&[(symbol, 1.0)], self.scale * size / 15.0, ink)?;
        let x = center - label.width / self.scale / 2.0;
        self.brush(&label, x, middle)?.SetOpacity(opacity)?;
        Ok(())
    }

    fn wifi(&self, bars: u8, center: f32, middle: f32, size: f32, ink: Ink) -> Result<()> {
        let label = self
            .gfx
            .wifi_brush(bars, true, self.scale * size / 15.0, ink)?;
        let x = center - label.width / self.scale / 2.0;
        self.brush(&label, x, middle).map(|_| ())
    }

    /// A disc that lights up while on.
    fn disc(&mut self, x: f32, y: f32, side: f32, symbol: char, on: bool, act: Act) -> Result<()> {
        self.rounded(x, y, side, side, side / 2.0, self.wash(26))?;
        self.lamp(x, y, side, side / 2.0, on, &act)?;
        self.hit(act, x, y, side, side, side / 2.0)?;
        self.symbol(symbol, x + side / 2.0, y + side / 2.0, side * 0.46, Ink::Light, 1.0)
    }

    /// A tile with one icon on a disc and what it is under it.
    fn tile(
        &mut self,
        (x, y): (f32, f32),
        symbol: char,
        name: &'static str,
        on: bool,
        act: Act,
    ) -> Result<()> {
        self.hit(act.clone(), x, y, CELL, TALL, TILE)?;
        let center = x + CELL / 2.0;
        let (left, top) = (center - SMALL_DISC / 2.0, y + 9.0);
        self.rounded(left, top, SMALL_DISC, SMALL_DISC, SMALL_DISC / 2.0, self.wash(26))?;
        self.lamp(left, top, SMALL_DISC, SMALL_DISC / 2.0, on, &act)?;
        self.symbol(symbol, center, top + SMALL_DISC / 2.0, 18.0, Ink::Light, 1.0)?;
        let room = self.px(CELL - 8.0);
        let label = self
            .gfx
            .text_brush_fitted(name, self.scale, 12.5, false, Ink::Light, room)?;
        self.brush(&label, center - label.width / self.scale / 2.0, y + 58.5)
            .map(|_| ())
    }

    /// The battery: a ring as full as it is, and the number inside.
    fn charge(&mut self, battery: system::Battery) -> Result<()> {
        let (left, side) = (STEP * 2.0, 118.0);
        let center = (left + DOUBLE / 2.0, BIG / 2.0);
        self.hit(Act::Power, left, 0.0, DOUBLE, BIG, TILE)?;
        let c = &self.gfx.compositor;
        let ring = c.CreateShapeVisual()?;
        let whole = self.px(side);
        ring.SetSize(Vector2::new(whole, whole))?;
        ring.SetOffset(Vector3::new(
            self.px(center.0 - side / 2.0),
            self.px(center.1 - side / 2.0),
            0.0,
        ))?;
        // From the top, clockwise.
        ring.SetCenterPoint(Vector3::new(whole / 2.0, whole / 2.0, 0.0))?;
        ring.SetRotationAngleInDegrees(-90.0)?;
        let share = f32::from(battery.percent.min(100)) / 100.0;
        let low = battery.percent <= 20 && !battery.charging;
        let color = if low { rgba(240, 150, 84, 255) } else { rgba(92, 196, 138, 255) };
        for (part, color) in [(1.0, white(26)), (share, color)] {
            let circle = c.CreateEllipseGeometry()?;
            circle.SetCenter(Vector2::new(whole / 2.0, whole / 2.0))?;
            let radius = self.px(53.0);
            circle.SetRadius(Vector2::new(radius, radius))?;
            circle.SetTrimEnd(part)?;
            let line = c.CreateSpriteShapeWithGeometry(&circle)?;
            line.SetStrokeBrush(&c.CreateColorBrushWithColor(color)?)?;
            line.SetStrokeThickness(self.px(6.0))?;
            line.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            line.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            ring.Shapes()?.Append(&line)?;
            if self.arrives && part < 1.0 {
                // It fills as the panel arrives.
                let fill = crate::motion::curve(0.9, 1.0).scalar(c, 0.0, part)?;
                circle.StartAnimation(h!("TrimEnd"), &fill)?;
            }
        }
        self.layers.InsertAtTop(&ring)?;
        let number =
            self.gfx
                .text_brush_sized(&battery.percent.to_string(), self.scale, 32.0, true, Ink::Light)?;
        let sign = self.gfx.text_brush_sized("%", self.scale, 16.0, true, Ink::Light)?;
        let wide = (number.width + sign.width) / self.scale;
        let x = center.0 - wide / 2.0;
        self.brush(&number, x, center.1 - 8.0)?;
        self.brush(&sign, x + number.width / self.scale, center.1 - 3.0)?
            .SetOpacity(0.8)?;
        let state = if battery.charging { text::CHARGING() } else { text::ON_BATTERY() };
        let label = self
            .gfx
            .text_brush_fitted(state, self.scale, 13.0, false, Ink::Light, self.px(96.0))?;
        self.brush(&label, center.0 - label.width / self.scale / 2.0, center.1 + 20.0)?
            .SetOpacity(0.88)?;
        Ok(())
    }

    fn switch(&mut self, x: f32, y: f32, on: bool, act: Act) -> Result<()> {
        let fill = if on { BLUE } else { self.wash(41) };
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            self.px(x),
            self.px(y),
            self.px(50.0),
            self.px(29.0),
            self.px(14.5),
            fill,
            Some(self.wash(if on { 0 } else { 60 })),
        )?;
        let knob = if on { x + 24.5 } else { x + 3.5 };
        self.rounded(knob, y + 3.5, 22.0, 22.0, 11.0, white(255))?;
        self.hit(act, x, y, 50.0, 29.0, 14.5)
    }

    /// A slab that fills with light up to the level, which is written on it.
    fn slider(
        &mut self,
        y: f32,
        slider: Slider,
        name: &'static str,
        symbol: char,
        percent: u8,
    ) -> Result<Level> {
        let act = Act::Slide(slider);
        let tall = SLAB - FILL_INSET * 2.0;
        let (left, top) = (self.px(FILL_INSET), self.px(y + FILL_INSET));
        let (width, height) = (self.px(WIDTH - FILL_INSET * 2.0), self.px(tall));
        let (body, fill) = retained_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            left,
            top,
            width,
            height,
            height / 2.0,
            white(40),
            None,
        )?;
        blend(self.gfx, &body, [rgba(222, 231, 255, 33), rgba(222, 231, 255, 84)], true)?;
        let (grip, _) = retained_rounded_box(
            &self.gfx.compositor,
            &body.Children()?,
            0.0,
            self.px(12.0),
            self.px(4.0),
            height - self.px(24.0),
            self.px(2.0),
            rgba(230, 235, 247, 255),
            None,
        )?;
        let middle = y + SLAB / 2.0;
        self.symbol(symbol, 31.0, middle, 20.0, Ink::Light, 1.0)?;
        let words = self.gfx.compositor.CreateContainerVisual()?;
        words.SetOffset(Vector3::new(self.px(54.0), self.px(middle), 0.0))?;
        self.layers.InsertAtTop(&words)?;
        if self.focus.as_ref() == Some(&act) {
            self.ring(0.0, y, WIDTH, SLAB, SLAB / 2.0)?;
        }
        // The whole slab can be taken hold of.
        self.hits.push(Hit {
            act,
            left: self.origin,
            top: self.origin + self.px(y),
            right: self.origin + self.px(WIDTH),
            bottom: self.origin + self.px(y + SLAB),
            listed: false,
            piece: self.piece,
            glow: None,
            name: None,
        });
        let level = Level {
            slider,
            fill,
            grip,
            words,
            name,
            left: self.origin + left,
            width,
            height,
        };
        level.show(self.gfx, percent, self.scale)?;
        Ok(level)
    }

    /// The password field, its eye and the button. Returns the caret.
    fn form(&mut self, form: &Form, y: f32, focused: bool) -> Result<Option<SpriteVisual>> {
        let (x, w, h) = (PAD, 180.0, 38.0);
        let y = y + 5.0;
        let c = self.gfx.compositor.clone();
        add_rounded_box(
            &c,
            &self.layers,
            self.px(x),
            self.px(y),
            self.px(w),
            self.px(h),
            self.px(h / 2.0),
            self.wash(26),
            Some(self.wash(if focused { 230 } else { 90 })),
        )?;
        self.hit(Act::Field, x, y, w - 38.0, h, h / 2.0)?;

        // The text slides under a window so that the caret stays in view.
        let room = self.px(w - 16.0 - 40.0);
        let window = c.CreateContainerVisual()?;
        window.SetSize(Vector2::new(room, self.px(h)))?;
        window.SetOffset(Vector3::new(self.px(x + 16.0), self.px(y), 0.0))?;
        window.SetClip(&c.CreateInsetClip()?)?;
        self.layers.InsertAtTop(&window)?;
        let inside = window.Children()?;
        let typed = form.field.text();
        let middle = self.px(h) / 2.0;
        let mut caret_x = 0.0;
        if typed.is_empty() {
            let label =
                self.gfx
                    .text_brush_sized(text::PASSWORD(), self.scale, 14.0, false, self.ink())?;
            add_visual(
                &c,
                &inside,
                &label.brush.cast()?,
                self.px(3.0),
                middle - label.height / 2.0,
                label.width,
                label.height,
            )?
            .SetOpacity(0.85)?;
        } else {
            // One dot per UTF-16 unit keeps the caret's positions.
            let shown = if form.shown {
                typed
            } else {
                "•".repeat(typed.encode_utf16().count())
            };
            let label = self.gfx.editable_text_brush(
                &shown,
                self.scale,
                15.0,
                self.ink(),
                form.field.caret_utf16(),
                form.field.selection_utf16(),
            )?;
            let slide = (label.caret_x + self.px(3.0) - room).max(0.0);
            if let Some((from, to)) = label.selection {
                add_rounded_box(
                    &c,
                    &inside,
                    from - slide,
                    middle - label.height / 2.0,
                    to - from,
                    label.height,
                    self.px(3.0),
                    self.wash(90),
                    None,
                )?;
            }
            add_visual(
                &c,
                &inside,
                &label.brush.cast()?,
                -slide,
                middle - label.height / 2.0,
                label.width,
                label.height,
            )?;
            caret_x = label.caret_x - slide;
        }
        let caret = if focused {
            let height = self.px(20.0);
            Some(add_visual(
                &c,
                &inside,
                &c.CreateColorBrushWithColor(self.wash(255))?.cast()?,
                caret_x,
                middle - height / 2.0,
                self.px(1.5).max(1.0),
                height,
            )?)
        } else {
            None
        };

        let eye = x + w - 38.0;
        self.hit(Act::Reveal, eye, y + 3.0, 34.0, 34.0, 17.0)?;
        let bright = if form.shown { 1.0 } else { 0.8 };
        self.symbol(EYE, eye + 17.0, y + h / 2.0, 15.0, self.ink(), bright)?;

        let button = x + w + 8.0;
        let width = WIDTH - PAD - button;
        let ready = valid_password(&form.field.text());
        let first = self.layers.Count()?;
        self.rounded(button, y, width, h, h / 2.0, BLUE)?;
        let label = self
            .gfx
            .text_brush_sized(text::CONNECT(), self.scale, 14.0, true, Ink::Light)?;
        let text_x = button + (width - label.width / self.scale) / 2.0;
        self.brush(&label, text_x, y + h / 2.0)?;
        if ready {
            self.hit(Act::Submit, button, y, width, h, h / 2.0)?;
        } else {
            self.fade(first, 0.6)?;
        }
        Ok(caret)
    }

    /// Dims everything drawn since the collection had `first` visuals.
    fn fade(&self, first: i32, opacity: f32) -> Result<()> {
        for (index, visual) in (&self.layers).into_iter().enumerate() {
            // Glows keep their own opacity.
            if index as i32 >= first && visual.Opacity()? > 0.0 {
                visual.SetOpacity(opacity)?;
            }
        }
        Ok(())
    }
}

impl Drop for ControlPanel {
    fn drop(&mut self) {
        self.flush();
        self.keyboard = None;
        self.audio = None;
        let previous = self
            .target
            .Root()
            .ok()
            .and_then(|v| v.cast::<ContainerVisual>().ok());
        let _ = self.target.SetRoot(None::<&Visual>);
        let _ = self.target.Close();
        if let Some(root) = previous {
            crate::weather::close_tree(&root);
        }
        // SAFETY: Our own window and timers.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CARET_TIMER);
            let _ = KillTimer(Some(self.hwnd), TRAY_TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn create_window() -> Result<HWND> {
    static CLASS: OnceLock<()> = OnceLock::new();
    // SAFETY: The class is registered once with a procedure that lives as
    // long as the program.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("VelunaControlPanel");
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(panel_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Veluna boshqaruv paneli"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        system::set_window_transitions(hwnd.0 as isize, false);
        Ok(hwnd)
    }
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
    let post = |message| {
        // SAFETY: Our own window. Posted, because Windows sends these while
        // the app is already busy with this panel.
        unsafe {
            let _ = PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0));
        }
        LRESULT(0)
    };
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE | WM_DISPLAYCHANGE => Event::Close,
        WM_ACTIVATE if w.0 & 0xffff == 0 => return post(FOCUS_LOST),
        WM_CAPTURECHANGED => return post(CAPTURE_LOST),
        // SAFETY: Plain query.
        CAPTURE_LOST if unsafe { GetCapture() } != hwnd => Event::CaptureLost,
        FOCUS_LOST => Event::FocusLost,
        STATE_CHANGED => Event::StateChanged,
        AUDIO_CHANGED => Event::AudioChanged,
        MOUSE_LEAVE => Event::Leave,
        WM_KEYDOWN => Event::Key(w.0 as u16),
        WM_CHAR => Event::Char(w.0 as u16),
        WM_MOUSEWHEEL => Event::Wheel((w.0 >> 16) as u16 as i16),
        WM_TIMER if w.0 == SLIDER_TIMER => Event::SliderFlush,
        WM_TIMER if w.0 == CARET_TIMER => Event::CaretBlink,
        WM_TIMER if w.0 == TRAY_TIMER => Event::TrayDone,
        WM_RBUTTONUP => {
            let (x, y) = at();
            Event::Context(x, y)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            Event::Press(x, y)
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            Event::Release(x, y)
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            Event::Move(x, y)
        }
        WM_SETCURSOR => {
            // SAFETY: A shared system cursor.
            unsafe {
                if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(Some(arrow));
                    return LRESULT(1);
                }
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::control_panel_event(hwnd, event);
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn inside(place: Place) -> RECT {
        let (bounds, shadow) = window_bounds(place);
        let shadow = shadow as i32;
        RECT {
            left: bounds.left + shadow,
            top: bounds.top + shadow,
            right: bounds.right - shadow,
            bottom: bounds.bottom - shadow,
        }
    }

    #[test]
    fn panel_stays_on_the_screen_and_off_what_opened_it() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for x in [0, 960, 1700, 1880] {
                let anchor = RECT {
                    left: x,
                    top: 0,
                    right: x + 40,
                    bottom: 35,
                };
                let r = inside(Place {
                    anchor,
                    screen: SCREEN,
                    side: Side::Below,
                    scale,
                    size: full((1080.0 - 35.0) / scale - 22.0),
                });
                assert!(r.top >= anchor.bottom, "{scale} {x}: {r:?}");
                assert!(r.left >= 0 && r.right <= SCREEN.right && r.bottom <= SCREEN.bottom);
            }
            for (side, anchor) in [
                (DockEdge::Bottom, (1400, 1000, 1440, 1040)),
                (DockEdge::Left, (8, 600, 56, 640)),
                (DockEdge::Right, (1864, 600, 1912, 640)),
            ] {
                let (left, top, right, bottom) = anchor;
                let r = inside(Place {
                    anchor: RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    screen: SCREEN,
                    side: Side::Dock(side),
                    scale,
                    size: full(1000.0 / scale - 22.0),
                });
                assert!(r.left >= 0 && r.right <= SCREEN.right);
                assert!(r.top >= 0 && r.bottom <= SCREEN.bottom);
                match side {
                    DockEdge::Bottom => assert!(r.bottom <= top),
                    DockEdge::Left => assert!(r.left >= right),
                    DockEdge::Right => assert!(r.right <= left),
                }
            }
        }
    }

    #[test]
    fn slider_ends_are_reachable_and_match_the_fill() {
        assert_eq!(level_at(0.0, 10.0, 300.0, 50.0), 0);
        assert_eq!(level_at(400.0, 10.0, 300.0, 50.0), 100);
        for percent in [0, 1, 37, 50, 99, 100] {
            // The middle of the fill's round end is under the pointer.
            let x = 10.0 + fill_width(percent, 300.0, 50.0) - 25.0;
            assert_eq!(level_at(x, 10.0, 300.0, 50.0), percent);
        }
    }

    #[test]
    fn list_scrolls_only_as_far_as_needed() {
        assert_eq!(reveal(0.0, 40.0, 80.0, 200.0, 500.0), 0.0);
        assert_eq!(reveal(0.0, 300.0, 340.0, 200.0, 500.0), 140.0);
        assert_eq!(reveal(140.0, 40.0, 80.0, 200.0, 500.0), 40.0);
        assert_eq!(reveal(0.0, 900.0, 960.0, 200.0, 500.0), 500.0);
    }
}

#[cfg(test)]
#[path = "control_panel/tour.rs"]
pub(crate) mod tour;
