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
        CompositionRoundedRectangleGeometry, ContainerVisual, Desktop::DesktopWindowTarget,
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
        QUIET: "Jim rejim", "Не беспокоить", "Do not disturb";
        SAVER: "Tejash", "Экономия", "Saver";
        CAST: "Uzatish", "Трансляция", "Cast";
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
        DISPLAY: "Ekran", "Экран", "Display";
        SOUND: "Ovoz", "Звук", "Sound";
        NO_MUSIC: "Musiqa yo‘q", "Нет музыки", "Not playing";
        SETTINGS: "Sozlamalar", "Параметры", "Settings";
        SCREENSHOT: "Rasmga olish", "Снимок", "Screenshot";
        CALCULATOR: "Kalkulyator", "Калькулятор", "Calculator";
        CAMERA: "Kamera", "Камера", "Camera";
        WIFI_SETTINGS: "Wi-Fi sozlamalari…", "Параметры Wi-Fi…", "Wi-Fi settings…";
        NOTICES: "Bildirishnomalar", "Уведомления", "Notifications";
        NO_NOTICES: "Yangi bildirishnoma yo‘q", "Новых уведомлений нет", "No new notifications";
        CLEAR: "Tozalash", "Очистить", "Clear";
        YESTERDAY: "Kecha", "Вчера", "Yesterday";
        NO_ICONS: "Yashirin ikonka yo‘q", "Нет скрытых значков", "No hidden icons";
    }
}

/// One cell of the grid; every tile spans whole cells.
const CELL: f32 = 68.0;
const SPACE: f32 = 12.0;
const STEP: f32 = CELL + SPACE;
const DOUBLE: f32 = CELL * 2.0 + SPACE;
const WIDTH: f32 = CELL * 4.0 + SPACE * 3.0;
const HEIGHT: f32 = CELL * 6.0 + SPACE * 5.0;
const PAD: f32 = 16.0;
const GAP: f32 = 8.0;
const DISC: f32 = 40.0;
/// The corner of a tile of one cell.
const TILE: f32 = 23.0;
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
const CALCULATOR: char = '\u{E8EF}';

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
    Calculator,
    Camera,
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
    glow: Option<ShapeVisual>,
    /// What an icon without a caption is, shown under the pointer.
    name: Option<std::borrow::Cow<'static, str>>,
}

struct Level {
    slider: Slider,
    fill: CompositionRoundedRectangleGeometry,
    left: f32,
    width: f32,
    height: f32,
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
    /// The glass already drawn, and for which tiles.
    glass: Option<(Vec<Tile>, SpriteVisual)>,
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
        Side::Below => (center_x - width * if place.size == FULL { 0.78 } else { 0.5 }, anchor.bottom as f32 + gap),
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
                self.end_drag();
            }
            Event::Leave => self.hover(gfx, None)?,
            Event::Move(x, y) => {
                if let Some(slider) = self.drag {
                    self.slide_to(slider, x)?;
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
                let hit = self.hit_at(x, y).map(|index| self.hits[index].act.clone());
                if let Some(act) = hit.filter(|act| Some(act) == pressed.as_ref()) {
                    return self.act(gfx, act);
                }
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
        let act = self.hits[index].act.clone();
        // The ring belongs to the keyboard.
        if self.focus.as_ref().is_some_and(|focus| *focus != Act::Field) {
            self.focus = None;
            self.build(gfx, Entrance::None)?;
        }
        if let Act::Slide(slider) = act {
            self.drag = Some(slider);
            // SAFETY: Our own window, while its button is down.
            unsafe { SetCapture(self.hwnd) };
            self.slide_to(slider, x)?;
        } else {
            self.pressed = Some(act);
        }
        Ok(false)
    }

    fn slide_to(&mut self, slider: Slider, x: f32) -> Result<()> {
        let Some(level) = self.levels.iter().find(|level| level.slider == slider) else {
            return Ok(());
        };
        let percent = level_at(x, level.left, level.width, level.height);
        self.set_level(slider, percent)
    }

    fn set_level(&mut self, slider: Slider, percent: u8) -> Result<()> {
        if self.target_level == Some((slider, percent)) {
            return Ok(());
        }
        self.target_level = Some((slider, percent));
        if let Some(level) = self.levels.iter().find(|level| level.slider == slider) {
            level.fill.SetSize(Vector2::new(
                fill_width(percent, level.width, level.height),
                level.height,
            ))?;
        }
        if self.pending.replace((slider, percent)).is_none() {
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(self.hwnd), SLIDER_TIMER, 33, None);
            }
        }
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
            return self.step(slider, if delta > 0 { 4 } else { -4 });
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

    fn step(&mut self, slider: Slider, by: i32) -> Result<()> {
        let Some(from) = self.level(slider) else {
            return Ok(());
        };
        self.set_level(slider, (i32::from(from) + by).clamp(0, 100) as u8)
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
                self.step(slider, if key == VK_RIGHT { 5 } else { -5 })?;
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
            Act::Calculator => return Ok(self.leave("calculator:")),
            Act::Camera => return Ok(self.leave("microsoft.windows.camera:")),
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
        let round = CELL / 2.0;
        if self.page == Page::Tray {
            let (width, height) = self.place.size;
            return vec![(0.0, 0.0, width, height, 24.0)];
        }
        if self.page == Page::Notices {
            return self.notice_tiles();
        }
        if self.page == Page::Wifi {
            return vec![(0.0, 0.0, WIDTH, HEIGHT, 32.0)];
        }
        let mut tiles = vec![
            (0.0, 0.0, DOUBLE, CELL, round),
            (STEP * 2.0, 0.0, DOUBLE, DOUBLE, 28.0),
            (0.0, STEP, CELL, CELL, TILE),
            (STEP, STEP, CELL, CELL, TILE),
            (0.0, STEP * 2.0, DOUBLE, CELL, round),
            (STEP * 2.0, STEP * 2.0, CELL, CELL, TILE),
            (STEP * 3.0, STEP * 2.0, CELL, CELL, TILE),
        ];
        let mut row = 3.0;
        for _ in 0..self.sliders().len() {
            tiles.push((0.0, STEP * row, WIDTH, CELL, 26.0));
            row += 1.0;
        }
        tiles.extend((0..4u8).map(|i| (STEP * f32::from(i), STEP * row, CELL, CELL, TILE)));
        tiles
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

    /// Puts the glass at the bottom of `layers`, and draws it again only when
    /// the tiles change. `false` when there is no picture to bend.
    fn lay_glass(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        shadow: f32,
        size: Vector2,
    ) -> Result<bool> {
        let scale = self.place.scale;
        let px = |value: f32| (value * scale).round();
        let tiles: Vec<Tile> = self
            .tiles()
            .into_iter()
            .map(|(x, y, width, height, radius)| Tile {
                left: shadow + px(x),
                top: shadow + px(y),
                width: px(width),
                height: px(height),
                radius: px(radius),
            })
            .collect();
        if let Some((drawn, visual)) = &self.glass
            && *drawn == tiles
        {
            // Out of the old picture first: that one is closed with all in it.
            if let Ok(parent) = visual.Parent() {
                parent.Children()?.Remove(visual)?;
            }
            layers.InsertAtBottom(visual)?;
            return Ok(true);
        }
        let Some(backdrop) = &mut self.backdrop else {
            self.glass = None;
            return Ok(false);
        };
        // Once, for as long as the panel is open: it never changes its mind.
        if self.glass.is_none() {
            backdrop.adapt(&tiles);
        }
        let surface = gfx.image_surface(&backdrop.render(&tiles, scale))?;
        let c = &gfx.compositor;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?.cast()?;
        let visual = add_visual(c, layers, &brush, 0.0, 0.0, size.X, size.Y)?;
        self.glass = Some((tiles, visual));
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
        // Everything that moves together: the glass and what is on it.
        let sheet = c.CreateContainerVisual()?;
        sheet.SetSize(size)?;
        root.Children()?.InsertAtTop(&sheet)?;
        let below = sheet.Children()?;
        if !self.lay_glass(gfx, &below, shadow, size)? {
            // The screen could not be read: plain dark tiles.
            for (x, y, w, h, radius) in self.tiles() {
                add_rounded_box(
                    c,
                    &below,
                    shadow + px(x),
                    shadow + px(y),
                    px(w),
                    px(h),
                    px(radius),
                    rgba(44, 44, 58, 244),
                    Some(white(70)),
                )?;
            }
        }
        let content = c.CreateContainerVisual()?;
        content.SetSize(Vector2::new(px(self.place.size.0), px(self.place.size.1)))?;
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
            layers: content.Children()?,
            scale,
            origin: shadow,
            listed: false,
            focus: self.focus.clone(),
            hits: Vec::new(),
            bright: self.backdrop.as_ref().is_some_and(Backdrop::light),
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

        let previous = self.target.Root().ok();
        self.target.SetRoot(&root)?;
        if let Some(previous) = previous.and_then(|v| v.cast::<ContainerVisual>().ok()) {
            crate::weather::close_tree(&previous);
        }
        if entrance != Entrance::None && system::animations_enabled() {
            // Grows out of what was clicked, as macOS's panels do.
            let anchor = self.place.anchor;
            let from = Vector3::new(
                (((anchor.left + anchor.right) / 2 - bounds.left) as f32).clamp(0.0, size.X),
                (((anchor.top + anchor.bottom) / 2 - bounds.top) as f32).clamp(0.0, size.Y),
                0.0,
            );
            let (origin, small) = match entrance {
                Entrance::Open => (from, 0.86),
                // The Wi-Fi tile opens into the list, and closes back into it.
                _ => (
                    Vector3::new(shadow + px(CELL), shadow + px(CELL / 2.0), 0.0),
                    if entrance == Entrance::Forward { 0.80 } else { 1.10 },
                ),
            };
            enter(gfx, &sheet.cast()?, origin, small)?;
        }
        Ok(())
    }

    fn draw_tray(&self, p: &mut Painter) -> Result<()> {
        if self.tray.is_empty() {
            let (width, height) = self.place.size;
            return p.centered(text::NO_ICONS(), width / 2.0, height / 2.0, 13.0, width - PAD);
        }
        for (index, icon) in self.tray.iter().enumerate() {
            let x = TRAY_PAD + (index % TRAY_ROW) as f32 * TRAY_CELL;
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
        let inset = (CELL - DISC) / 2.0;
        let after = inset + DISC;
        let captions = after + 10.0;
        let room = DOUBLE - captions - 10.0;

        p.hit(Act::OpenWifi, 0.0, 0.0, DOUBLE, CELL, CELL / 2.0)?;
        let on = state.wifi == Some(true);
        p.disc(inset, inset, DISC, WIFI, on, Act::Wifi)?;
        if wifi.is_empty() {
            p.label("Wi-Fi", captions, 34.0, 13.5, true, room)?;
        } else {
            p.label("Wi-Fi", captions, 26.0, 13.5, true, room)?;
            p.soft(wifi, captions, 43.0, room)?;
        }

        self.draw_music(p)?;

        // The name of a connected device, when there is one.
        let bluetooth = state.bluetooth == Some(true);
        p.tile(
            (0.0, STEP),
            glyph::BLUETOOTH,
            "Bluetooth",
            bluetooth,
            Act::Bluetooth,
        )?;
        p.tile(
            (STEP, STEP),
            glyph::AIRPLANE,
            text::AIRPLANE(),
            status::airplane(),
            Act::Airplane,
        )?;

        let y = STEP * 2.0;
        p.hit(Act::Quiet, 0.0, y, DOUBLE, CELL, CELL / 2.0)?;
        p.rounded(inset, y + inset, DISC, DISC, DISC / 2.0, p.wash(46))?;
        let middle = y + CELL / 2.0;
        p.symbol(MOON, inset + DISC / 2.0, middle, 18.0, p.ink(), 1.0)?;
        p.words(text::QUIET(), captions, middle, 13.5, room)?;
        p.tile((STEP * 2.0, y), CAST, text::CAST(), false, Act::Cast)?;
        let saving = power_mode::saver().is_some_and(|saver| saver.enabled);
        p.tile((STEP * 3.0, y), LEAF, text::SAVER(), saving, Act::Saver)?;

        let mut y = STEP * 3.0;
        for (slider, percent) in self.sliders() {
            let (name, symbols) = match slider {
                Slider::Brightness => (text::DISPLAY(), (SUN, SUN)),
                Slider::Volume if percent == 0 => (text::SOUND(), (glyph::MUTE, glyph::VOLUME[3])),
                Slider::Volume => (text::SOUND(), (glyph::VOLUME[1], glyph::VOLUME[3])),
            };
            let level = p.slider(y, slider, name, symbols, percent)?;
            self.levels.push(level);
            if slider == Slider::Volume {
                p.hit(Act::Mute, 12.0, y + 32.0, 28.0, 28.0, 14.0)?;
            }
            y += STEP;
        }
        for (index, (symbol, name, act)) in [
            (GEAR, text::SETTINGS(), Act::Settings),
            (CROP, text::SCREENSHOT(), Act::Screenshot),
            (CALCULATOR, text::CALCULATOR(), Act::Calculator),
            (glyph::CAMERA, text::CAMERA(), Act::Camera),
        ]
        .into_iter()
        .enumerate()
        {
            p.tile((STEP * index as f32, y), symbol, name, false, act)?;
        }
        Ok(())
    }

    /// What plays now, with its controls.
    fn draw_music(&self, p: &mut Painter) -> Result<()> {
        let left = STEP * 2.0;
        let side = 46.0;
        let track = self
            .track
            .as_ref()
            .filter(|track| track.playing || !track.title.trim().is_empty());
        let c = &p.gfx.compositor;
        let (x, y, pixels) = (p.px(left + 14.0), p.px(14.0), p.px(side));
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
            p.rounded(left + 14.0, 14.0, side, side, 10.0, p.wash(46))?;
        }
        if track.is_none_or(|track| track.artwork.is_none()) {
            let middle = 14.0 + side / 2.0;
            p.symbol(NOTE, left + middle, middle, 20.0, p.ink(), 1.0)?;
        }
        let room = DOUBLE - 28.0;
        let (title, artist) = track.map_or((text::NO_MUSIC(), ""), |track| {
            (track_title(track), track.artist.as_str())
        });
        p.label(title, left + 14.0, 76.0, 13.0, true, room)?;
        p.soft(artist, left + 14.0, 93.0, room)?;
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
                p.hit(act, center - 18.0, 104.0, 36.0, 36.0, 18.0)?;
            }
            let icon = p
                .gfx
                .transport_brush(glyph, p.scale * size / 18.0, p.ink())?;
            p.brush(&icon, center - icon.width / p.scale / 2.0, 122.0)?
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

        let foot = HEIGHT - FOOT;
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
        let height = HEIGHT - FOOT - top;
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

/// Draws in the panel's logical units and records what can be clicked.
struct Painter<'a> {
    gfx: &'a Gfx,
    layers: VisualCollection,
    scale: f32,
    /// Where the panel starts in its window, for hits.
    origin: f32,
    listed: bool,
    focus: Option<Act>,
    hits: Vec<Hit>,
    /// The glass is light: what is on it has to be dark.
    bright: bool,
    /// What was on in the picture before; `None` when nothing should move.
    was_lit: Option<Vec<Act>>,
    lit: Vec<Act>,
}

/// The colour a switch lights up in, the one people know from their phones.
fn lamp(act: &Act) -> windows::UI::Color {
    match act {
        Act::Airplane => rgba(255, 149, 0, 255),
        Act::Saver => rgba(40, 180, 86, 255),
        _ => BLUE,
    }
}

const BLUE: windows::UI::Color = windows::UI::Color {
    A: 255,
    R: 10,
    G: 118,
    B: 255,
};

impl Painter<'_> {
    fn ink(&self) -> Ink {
        if self.bright { Ink::Dark } else { Ink::Light }
    }

    /// The colour of the text, this strong: fields, lines and quiet buttons.
    fn wash(&self, alpha: u8) -> windows::UI::Color {
        if self.bright {
            // Dark on light looks stronger than light on dark.
            rgba(12, 14, 22, (f32::from(alpha) * 0.62) as u8)
        } else {
            white(alpha)
        }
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
            lamp(act),
            None,
        )?;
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

    /// Bold words that never lose their end: on two lines when one is short.
    fn words(&self, text: &str, x: f32, middle: f32, size: f32, room: f32) -> Result<()> {
        let whole = self
            .gfx
            .text_brush_sized(text, self.scale, size, true, self.ink())?;
        let halves = text
            .match_indices(' ')
            .map(|(at, _)| (&text[..at], &text[at + 1..]))
            .min_by_key(|(a, b)| a.chars().count().abs_diff(b.chars().count()));
        if let Some((first, second)) = halves
            && whole.width > self.px(room)
        {
            self.label(first, x, middle - 8.0, size - 0.5, true, room)?;
            return self.label(second, x, middle + 8.0, size - 0.5, true, room);
        }
        self.label(text, x, middle, size, true, room)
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
            self.wash(33),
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
        self.rounded(x, y, side, side, side / 2.0, self.wash(46))?;
        self.lamp(x, y, side, side / 2.0, on, &act)?;
        self.hit(act, x, y, side, side, side / 2.0)?;
        let ink = if on { Ink::Light } else { self.ink() };
        self.symbol(symbol, x + side / 2.0, y + side / 2.0, side * 0.44, ink, 1.0)
    }

    /// A tile with one icon and what it is, lit all over while on.
    fn tile(
        &mut self,
        (x, y): (f32, f32),
        symbol: char,
        name: &'static str,
        on: bool,
        act: Act,
    ) -> Result<()> {
        self.lamp(x, y, CELL, TILE, on, &act)?;
        self.hit(act, x, y, CELL, CELL, TILE)?;
        let ink = if on { Ink::Light } else { self.ink() };
        let center = x + CELL / 2.0;
        self.symbol(symbol, center, y + 27.0, 21.0, ink, 1.0)?;
        let label =
            self.gfx
                .text_brush_fitted(name, self.scale, 10.0, false, ink, self.px(CELL - 6.0))?;
        self.brush(&label, center - label.width / self.scale / 2.0, y + 51.0)
            .map(|_| ())
    }

    fn switch(&mut self, x: f32, y: f32, on: bool, act: Act) -> Result<()> {
        let fill = if on { rgba(40, 180, 86, 255) } else { self.wash(62) };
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

    /// A caption over a thin track between two icons.
    fn slider(
        &mut self,
        y: f32,
        slider: Slider,
        name: &str,
        symbols: (char, char),
        percent: u8,
    ) -> Result<Level> {
        self.label(name, 18.0, y + 21.0, 13.0, true, WIDTH - 36.0)?;
        let middle = y + 46.0;
        self.symbol(symbols.0, 26.0, middle, 13.0, self.ink(), 1.0)?;
        self.symbol(symbols.1, WIDTH - 26.0, middle, 16.0, self.ink(), 1.0)?;
        let (x, wide, tall) = (44.0, WIDTH - 88.0, 8.0);
        let c = &self.gfx.compositor;
        let (left, top) = (self.px(x), self.px(middle - tall / 2.0));
        let (width, height) = (self.px(wide), self.px(tall));
        self.rounded(x, middle - tall / 2.0, wide, tall, tall / 2.0, self.wash(70))?;
        let (_, fill) = retained_rounded_box(
            c,
            &self.layers,
            left,
            top,
            width,
            height,
            height / 2.0,
            if self.bright { BLUE } else { white(255) },
            None,
        )?;
        fill.SetSize(Vector2::new(fill_width(percent, width, height), height))?;
        let act = Act::Slide(slider);
        if self.focus.as_ref() == Some(&act) {
            self.ring(x - 8.0, middle - 14.0, wide + 16.0, 28.0, 14.0)?;
        }
        // Easy to grab: well above and below the thin track.
        self.hits.push(Hit {
            act,
            left: self.origin + left - self.px(8.0),
            top: self.origin + self.px(middle - 18.0),
            right: self.origin + left + width + self.px(8.0),
            bottom: self.origin + self.px(middle + 18.0),
            listed: false,
            glow: None,
            name: None,
        });
        Ok(Level {
            slider,
            fill,
            left: self.origin + left,
            width,
            height,
        })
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
                    size: FULL,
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
                    size: FULL,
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
