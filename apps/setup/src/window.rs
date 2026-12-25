//! Setup's one window: the logo, what is going on, a progress line and a
//! single button. Drawn with Direct2D in units of 1/96 inch, so it is sharp
//! at any scale.

use std::{
    cell::RefCell,
    mem,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::{
            COLORREF, D2DERR_RECREATE_TARGET, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
        },
        Graphics::{
            Direct2D::{
                Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F},
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1Bitmap,
                ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_TEXT_ALIGNMENT_CENTER, DWriteCreateFactory, IDWriteFactory,
                IDWriteTextFormat,
            },
            Dwm::{
                DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                DwmSetWindowAttribute,
            },
            Gdi::{
                BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTOPRIMARY,
                MONITORINFO, MonitorFromPoint, PAINTSTRUCT, PtInRect, ScreenToClient,
            },
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
                WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
            },
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            },
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
                VK_RETURN, VK_SPACE,
            },
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Owned, PCWSTR, w},
};
use windows_numerics::Vector2;

use crate::{
    system,
    words::{Stop, Words, words},
};

const WIDTH: f32 = 400.0;
const HEIGHT: f32 = 424.0;
const LOGO: D2D_RECT_F = area(144.0, 44.0, 112.0, 112.0);
const TITLE: D2D_RECT_F = area(0.0, 166.0, WIDTH, 36.0);
const VERSION: D2D_RECT_F = area(0.0, 202.0, WIDTH, 20.0);
const STATUS: D2D_RECT_F = area(32.0, 236.0, WIDTH - 64.0, 76.0);
const NOTE: D2D_RECT_F = area(32.0, 278.0, WIDTH - 64.0, 20.0);
const LINK: D2D_RECT_F = area(90.0, 298.0, WIDTH - 180.0, 22.0);
const LINE: D2D_RECT_F = area(80.0, 324.0, WIDTH - 160.0, 4.0);
const BUTTON: D2D_RECT_F = area(116.0, 352.0, WIDTH - 232.0, 36.0);
const CLOSE: D2D_RECT_F = area(8.0, 8.0, 28.0, 28.0);
const CLOSE_DOT: f32 = 6.5;

const BACK: u32 = 0x1C_1C1E;
const EDGE: u32 = 0x3A_3A3C;
const TEXT: u32 = 0xF5_F5F7;
const SOFT: u32 = 0xA1_A1A6;
const TRACK: u32 = 0x3A_3A3C;
const BLUE: u32 = 0x0A_6CDB;
const BLUE_OVER: u32 = 0x1C_7CE8;
const BLUE_DOWN: u32 = 0x08_5AB8;
const LINK_BLUE: u32 = 0x4D_A3FF;
const RED: u32 = 0xFF_5F57;
const QUIET: u32 = 0x48_484A;

const WEBVIEW_PAGE: PCWSTR = w!("https://developer.microsoft.com/microsoft-edge/webview2/");
const PROGRESS: u32 = WM_APP + 1;
const FINISHED: u32 = WM_APP + 2;
const TICK: usize = 1;

const fn area(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Button,
    Close,
    Link,
}

enum State {
    Ask,
    Working,
    Done { webview: bool },
    Failed(String),
}

struct Canvas {
    target: ID2D1HwndRenderTarget,
    logo: ID2D1Bitmap,
    brush: ID2D1SolidColorBrush,
}

struct View {
    window: HWND,
    words: &'static Words,
    preview: bool,
    state: State,
    /// Progress as it is, and as the line shows it on the way there.
    progress: f32,
    shown: f32,
    over: Option<Part>,
    pressed: Option<Part>,
    d2d: ID2D1Factory,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    strong: IDWriteTextFormat,
    canvas: Option<Canvas>,
}

thread_local! {
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
}
/// How the installation ended, from its thread to the window.
static OUTCOME: Mutex<Option<Result<()>>> = Mutex::new(None);

/// The view, unless Windows calls back in the middle of using it.
fn with<R>(use_it: impl FnOnce(&mut View) -> R) -> Option<R> {
    VIEW.with(|view| view.try_borrow_mut().ok()?.as_mut().map(use_it))
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    }
}

impl View {
    fn new(window: HWND, preview: bool) -> Result<Self> {
        // SAFETY: Factories used on this thread only; names are static.
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let (mut fonts, mut index, mut found) = (None, 0, false.into());
            write.GetSystemFontCollection(&mut fonts, false)?;
            if let Some(fonts) = fonts {
                fonts.FindFamilyName(w!("Inter"), &mut index, &mut found)?;
            }
            let family = if found.as_bool() {
                w!("Inter")
            } else {
                w!("Segoe UI")
            };
            let format = |size: f32, weight: DWRITE_FONT_WEIGHT| -> Result<IDWriteTextFormat> {
                let format = write.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(format)
            };
            Ok(Self {
                window,
                words: words(),
                preview,
                state: State::Ask,
                progress: 0.0,
                shown: 0.0,
                over: None,
                pressed: None,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                title: format(26.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                body: format(13.0, DWRITE_FONT_WEIGHT_NORMAL)?,
                strong: format(14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                canvas: None,
            })
        }
    }

    fn redraw(&self) {
        // SAFETY: Our own window.
        let _ = unsafe { InvalidateRect(Some(self.window), None, false) };
    }

    fn button(&self) -> Option<&'static str> {
        match self.state {
            State::Ask => Some(self.words.install),
            State::Working => None,
            State::Done { .. } => Some(self.words.close),
            State::Failed(_) => Some(self.words.again),
        }
    }

    /// The part at a point of the window, in pixels.
    fn part_at(&self, x: i32, y: i32) -> Option<Part> {
        // SAFETY: Reads our own window's scale.
        let scale = unsafe { GetDpiForWindow(self.window) } as f32 / 96.0;
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        let inside =
            |area: D2D_RECT_F| x >= area.left && x < area.right && y >= area.top && y < area.bottom;
        if matches!(self.state, State::Working) {
            None
        } else if inside(CLOSE) {
            Some(Part::Close)
        } else if inside(BUTTON) {
            Some(Part::Button)
        } else if inside(LINK) && matches!(self.state, State::Done { webview: false }) {
            Some(Part::Link)
        } else {
            None
        }
    }

    /// Does what a part is for. `true` closes the window.
    fn use_part(&mut self, part: Part) -> bool {
        match (part, &self.state) {
            (_, State::Working) => false,
            (Part::Close, _) | (Part::Button, State::Done { .. }) => true,
            (Part::Button, _) => {
                self.begin();
                false
            }
            (Part::Link, _) => {
                // SAFETY: Static texts; opens the user's browser.
                unsafe { ShellExecuteW(None, w!("open"), WEBVIEW_PAGE, None, None, SW_SHOWNORMAL) };
                false
            }
        }
    }

    fn begin(&mut self) {
        (self.progress, self.shown, self.over) = (0.0, 0.0, None);
        self.state = State::Working;
        let (window, preview) = (self.window.0 as isize, self.preview);
        // SAFETY: A timer of our own window, stopped when the work ends.
        unsafe { SetTimer(Some(self.window), TICK, 15, None) };
        thread::spawn(move || {
            let tell = |message: u32, value: usize| {
                // SAFETY: Posting to a window that is gone only fails.
                let _ = unsafe {
                    PostMessageW(
                        Some(HWND(window as *mut _)),
                        message,
                        WPARAM(value),
                        LPARAM(0),
                    )
                };
            };
            let report = |part: f32| tell(PROGRESS, (part * 1000.0) as usize);
            let done = if preview {
                for step in 1..=20 {
                    thread::sleep(Duration::from_millis(120));
                    report(step as f32 / 20.0);
                }
                Ok(())
            } else {
                crate::run(&report)
            };
            *OUTCOME.lock().unwrap_or_else(PoisonError::into_inner) = Some(done);
            tell(FINISHED, 0);
        });
        self.redraw();
    }

    fn finish(&mut self) {
        // SAFETY: The timer `begin` set.
        let _ = unsafe { KillTimer(Some(self.window), TICK) };
        let outcome = OUTCOME.lock().unwrap_or_else(PoisonError::into_inner);
        self.state = match &*outcome {
            Some(Err(error)) => State::Failed(match error.downcast_ref::<Stop>() {
                Some(stop) => stop.to_string(),
                None => format!("{}\n{error:#}", self.words.failed),
            }),
            _ => State::Done {
                // The preview shows the note about it as well.
                webview: !self.preview && system::has_webview(),
            },
        };
        self.redraw();
    }

    fn canvas(&self) -> Result<Canvas> {
        // SAFETY: Plain drawing objects for our own window; the icon and
        // whatever comes from it are copied before they are released.
        unsafe {
            let mut client = RECT::default();
            GetClientRect(self.window, &mut client)?;
            let dpi = GetDpiForWindow(self.window) as f32;
            let target = self.d2d.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: self.window,
                    pixelSize: D2D_SIZE_U {
                        width: client.right as u32,
                        height: client.bottom as u32,
                    },
                    ..Default::default()
                },
            )?;
            let size = ((LOGO.right - LOGO.left) * dpi / 96.0).round() as i32;
            let module = GetModuleHandleW(None)?;
            // winresource gives the icon this number.
            let name = PCWSTR(1 as *const u16);
            let icon = LoadImageW(
                Some(module.into()),
                name,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )?;
            let icon = Owned::new(HICON(icon.0));
            let imaging: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let picture = imaging.CreateFormatConverter()?;
            picture.Initialize(
                &imaging.CreateBitmapFromHICON(*icon)?,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let logo = target.CreateBitmapFromWicBitmap(&picture, None)?;
            let brush = target.CreateSolidColorBrush(&color(TEXT), None)?;
            Ok(Canvas {
                target,
                logo,
                brush,
            })
        }
    }

    fn paint(&mut self) -> Result<()> {
        if self.canvas.is_none() {
            self.canvas = Some(self.canvas()?);
        }
        let canvas = self.canvas.as_ref().context("canvas")?;
        let Canvas {
            target,
            logo,
            brush,
        } = canvas;
        let write = |text: &str, format: &IDWriteTextFormat, area: D2D_RECT_F, rgb: u32| {
            let text: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: Between BeginDraw and EndDraw, on this thread.
            unsafe {
                brush.SetColor(&color(rgb));
                target.DrawText(
                    &text,
                    format,
                    &area,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        };
        let fill = |area: D2D_RECT_F, rgb: u32| {
            let radius = (area.bottom - area.top) / 2.0;
            let shape = D2D1_ROUNDED_RECT {
                rect: area,
                radiusX: radius,
                radiusY: radius,
            };
            // SAFETY: As above.
            unsafe {
                brush.SetColor(&color(rgb));
                target.FillRoundedRectangle(&shape, brush);
            }
        };
        // SAFETY: One balanced BeginDraw and EndDraw.
        let ended = unsafe {
            target.BeginDraw();
            target.Clear(Some(&color(BACK)));
            target.DrawBitmap(
                logo,
                Some(&LOGO),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );

            let dot = Vector2 {
                X: (CLOSE.left + CLOSE.right) / 2.0,
                Y: (CLOSE.top + CLOSE.bottom) / 2.0,
            };
            let working = matches!(self.state, State::Working);
            brush.SetColor(&color(if working { QUIET } else { RED }));
            target.FillEllipse(
                &D2D1_ELLIPSE {
                    point: dot,
                    radiusX: CLOSE_DOT,
                    radiusY: CLOSE_DOT,
                },
                brush,
            );
            if self.over == Some(Part::Close) {
                brush.SetColor(&color(0x5C_0A06));
                for way in [1.0, -1.0] {
                    let (from, to) = (
                        Vector2 {
                            X: dot.X - 2.5,
                            Y: dot.Y - 2.5 * way,
                        },
                        Vector2 {
                            X: dot.X + 2.5,
                            Y: dot.Y + 2.5 * way,
                        },
                    );
                    target.DrawLine(from, to, brush, 1.2, None);
                }
            }

            write("Veluna", &self.title, TITLE, TEXT);
            write(env!("CARGO_PKG_VERSION"), &self.body, VERSION, SOFT);
            match &self.state {
                State::Ask => write(self.words.about, &self.body, STATUS, SOFT),
                State::Working => write(self.words.working, &self.body, STATUS, SOFT),
                State::Done { webview: true } => {
                    write(self.words.ready, &self.strong, STATUS, TEXT)
                }
                State::Done { webview: false } => {
                    let above = D2D_RECT_F {
                        bottom: NOTE.top - 4.0,
                        ..STATUS
                    };
                    write(self.words.ready, &self.strong, above, TEXT);
                    write(self.words.webview, &self.body, NOTE, SOFT);
                    write(self.words.webview_link, &self.body, LINK, LINK_BLUE);
                }
                State::Failed(why) => write(why, &self.body, STATUS, TEXT),
            }
            if working {
                fill(LINE, TRACK);
                let height = LINE.bottom - LINE.top;
                let width = ((LINE.right - LINE.left) * self.shown).max(height);
                fill(
                    D2D_RECT_F {
                        right: LINE.left + width,
                        ..LINE
                    },
                    BLUE_OVER,
                );
            }
            if let Some(label) = self.button() {
                let shade = match (self.over, self.pressed) {
                    (Some(Part::Button), Some(Part::Button)) => BLUE_DOWN,
                    (Some(Part::Button), _) => BLUE_OVER,
                    _ => BLUE,
                };
                fill(BUTTON, shade);
                write(label, &self.strong, BUTTON, 0xFF_FFFF);
            }
            target.EndDraw(None, None)
        };
        if let Err(error) = ended {
            self.canvas = None;
            if error.code() != D2DERR_RECREATE_TARGET {
                return Err(error.into());
            }
            self.redraw();
        }
        Ok(())
    }

    /// One step of the line towards where the work is.
    fn tick(&mut self) {
        let step = (self.progress - self.shown) * 0.16;
        if step.abs() > 0.000_5 {
            self.shown += step;
            self.redraw();
        }
    }

    fn hover(&mut self, over: Option<Part>) {
        if mem::replace(&mut self.over, over) != over {
            self.redraw();
        }
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (
        i32::from(lparam.0 as i16),
        i32::from((lparam.0 >> 16) as i16),
    )
}

unsafe extern "system" fn proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let close = |yes: Option<bool>| {
        if yes == Some(true) {
            // SAFETY: Our own window, on its own thread.
            let _ = unsafe { DestroyWindow(window) };
        }
    };
    // SAFETY: Every call below is about our own window, on its own thread,
    // with what this very message carries.
    unsafe {
        match message {
            WM_PAINT => {
                let mut about = PAINTSTRUCT::default();
                BeginPaint(window, &mut about);
                let _ = with(View::paint);
                let _ = EndPaint(window, &about);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => {
                let (x, y) = point(lparam);
                let mut at = POINT { x, y };
                let mut client = RECT::default();
                let _ = ScreenToClient(window, &mut at);
                let _ = GetClientRect(window, &mut client);
                let part = with(|view| view.part_at(at.x, at.y)).flatten();
                // Anywhere else the window can be dragged by.
                let caption = part.is_none() && PtInRect(&client, at).as_bool();
                return LRESULT(if caption { HTCAPTION } else { HTCLIENT } as isize);
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lparam);
                with(|view| view.hover(view.part_at(x, y)));
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                });
            }
            WM_MOUSELEAVE => drop(with(|view| view.hover(None))),
            WM_SETCURSOR => {
                let link = with(|view| view.over == Some(Part::Link)) == Some(true);
                let shape = if link { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(None, shape).ok());
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point(lparam);
                SetCapture(window);
                with(|view| {
                    view.pressed = view.part_at(x, y);
                    view.redraw();
                });
            }
            WM_LBUTTONUP => {
                let (x, y) = point(lparam);
                let _ = ReleaseCapture();
                close(with(|view| {
                    let pressed = view.pressed.take();
                    view.redraw();
                    match view.part_at(x, y) {
                        Some(part) if pressed == Some(part) => view.use_part(part),
                        _ => false,
                    }
                }));
            }
            // Bit 30: the key was down already.
            WM_KEYDOWN if lparam.0 & (1 << 30) == 0 => {
                let key = wparam.0 as u16;
                if key == VK_RETURN.0 || key == VK_SPACE.0 {
                    close(with(|view| view.use_part(Part::Button)));
                } else if key == VK_ESCAPE.0 {
                    close(with(|view| view.use_part(Part::Close)));
                }
            }
            // Not in the middle of the work: files are being swapped.
            WM_CLOSE => close(with(|view| view.use_part(Part::Close))),
            WM_QUERYENDSESSION => {
                let working = with(|view| matches!(view.state, State::Working));
                return LRESULT((working != Some(true)) as isize);
            }
            WM_TIMER => drop(with(View::tick)),
            PROGRESS => drop(with(|view| view.progress = wparam.0 as f32 / 1000.0)),
            FINISHED => drop(with(View::finish)),
            WM_SIZE => {
                with(|view| view.canvas = None);
            }
            WM_DPICHANGED => {
                let area = *(lparam.0 as *const RECT);
                with(|view| view.canvas = None);
                let _ = SetWindowPos(
                    window,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}

/// Shows the window until it is closed, and says how the installation ended.
/// `preview` only pretends to install.
pub fn show(preview: bool) -> Result<()> {
    let class = w!("VelunaSetup");
    // SAFETY: The window, its class and its view all belong to this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let module = GetModuleHandleW(None)?;
        let icon = |metric| {
            let size = GetSystemMetrics(metric);
            LoadImageW(
                Some(module.into()),
                PCWSTR(1 as *const u16),
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            )
            .map(|icon| HICON(icon.0))
            .unwrap_or_default()
        };
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc),
            hInstance: module.into(),
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            lpszClassName: class,
            ..Default::default()
        });
        // The middle of the display the user is on.
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
        let mut about = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut about);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let pixels = |length: f32| (length * dpi as f32 / 96.0).round() as i32;
        let (width, height, work) = (pixels(WIDTH), pixels(HEIGHT), about.rcWork);
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            &HSTRING::from("Veluna"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        // Windows 11 only; Windows 10 keeps square corners.
        let edge = COLORREF((EDGE & 0xFF) << 16 | (EDGE & 0xFF00) | EDGE >> 16);
        for (attribute, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32),
            (DWMWA_BORDER_COLOR, edge.0),
        ] {
            let _ = DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4);
        }
        let view = View::new(window, preview)?;
        VIEW.with(|slot| *slot.borrow_mut() = Some(view));
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        VIEW.with(|slot| *slot.borrow_mut() = None);
    }
    let outcome = OUTCOME
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    outcome.unwrap_or(Ok(()))
}
