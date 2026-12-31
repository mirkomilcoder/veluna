//! What the window switcher and the overview share: a glass window over
//! everything that never takes the focus, and drawing in logical units.

use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use anyhow::Result;
use veluna_shell::system;
use windows::{
    UI::{
        Color,
        Composition::{
            ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual, Visual, VisualCollection,
        },
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Dwm::DwmFlush,
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, GetWindowRect, HTCLIENT, HTTRANSPARENT, IDC_ARROW, LoadCursorW,
                MA_NOACTIVATE, PostMessageW, RegisterClassW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetCursor, WM_APP, WM_CLOSE,
                WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_LBUTTONUP, WM_RBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
                WM_NCHITTEST, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, PCWSTR, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    menubar::paint::{add_visual, rgba},
};

const FRAME: u32 = WM_APP + 1;
const MOUSE_LEAVE: u32 = 0x02A3;

/// For `GWLP_USERDATA`: only what is between `left` and `right`, down to
/// `height`, takes the mouse; the rest of the window lets it through.
pub fn answering(left: i32, right: i32, height: i32) -> isize {
    let part = |value: i32| value.clamp(0, 0xFFFF) as isize;
    (part(left) << 32) | (part(right) << 16) | part(height)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(f32, f32),
    Leave,
    Click(f32, f32),
    /// The right button.
    Menu(f32, f32),
    Timer(usize),
    Frame,
    Close,
}

/// A window of ours with its composition tree; both go away together.
pub struct Overlay {
    pub hwnd: HWND,
    target: DesktopWindowTarget,
}

impl Overlay {
    pub fn new(gfx: &Gfx, title: PCWSTR) -> Result<Self> {
        let hwnd = create_window(title)?;
        // SAFETY: Our own live window; destroyed here if it gets no target.
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()
                .and_then(|interop| interop.CreateDesktopWindowTarget(hwnd, true))
        };
        match target {
            Ok(target) => Ok(Self { hwnd, target }),
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(error.into())
            }
        }
    }

    pub fn set_root(&self, root: &ContainerVisual) -> Result<()> {
        Ok(self.target.SetRoot(root)?)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let root = self.target.Root().ok();
        let _ = self.target.SetRoot(None::<&Visual>);
        let _ = self.target.Close();
        if let Some(root) = root.and_then(|v| v.cast::<ContainerVisual>().ok()) {
            crate::weather::close_tree(&root);
        }
        // SAFETY: Our own window; its timers go with it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn create_window(title: PCWSTR) -> Result<HWND> {
    static CLASS: OnceLock<()> = OnceLock::new();
    // SAFETY: The class is registered once with a procedure that lives as
    // long as the program.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("VelunaOverlay");
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            title,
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

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST => {
            // The part that answers (`answering`); zero for a window that
            // answers everywhere.
            // SAFETY: Our own window.
            let answer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
            let mut area = RECT::default();
            if answer != 0 && unsafe { GetWindowRect(hwnd, &mut area) }.is_ok() {
                let (x, y) = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
                let part = |shift: u32| ((answer >> shift) & 0xFFFF) as i32;
                let (left, right) = (area.left + part(32), area.left + part(16));
                if x < left || x >= right || y >= area.top + part(0) {
                    return LRESULT(HTTRANSPARENT as isize);
                }
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_CLOSE | WM_DISPLAYCHANGE => Event::Close,
        FRAME => {
            WAITING.store(false, Ordering::Release);
            Event::Frame
        }
        MOUSE_LEAVE => Event::Leave,
        WM_TIMER => Event::Timer(w.0),
        WM_LBUTTONUP => {
            let (x, y) = at();
            Event::Click(x, y)
        }
        WM_RBUTTONUP => {
            let (x, y) = at();
            Event::Menu(x, y)
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: Our own window and a complete structure.
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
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
            return LRESULT(0);
        }
        // SAFETY: The arguments Windows passed, handed on.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::overlay_event(hwnd, event);
    LRESULT(0)
}

/// A frame is on its way: the next waits until it is drawn.
static WAITING: AtomicBool = AtomicBool::new(false);

/// Sends `Event::Frame` once per screen refresh until it is dropped.
pub struct Ticker(Arc<AtomicBool>);

impl Ticker {
    pub fn new(hwnd: HWND) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let window = hwnd.0 as isize;
        WAITING.store(false, Ordering::Release);
        let _ = std::thread::Builder::new()
            .name("veluna-frames".into())
            .spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    // SAFETY: Waits for the next frame; posting to a window
                    // that is gone only fails.
                    unsafe {
                        if DwmFlush().is_err() {
                            std::thread::sleep(std::time::Duration::from_millis(16));
                        }
                        if !WAITING.swap(true, Ordering::AcqRel)
                            && PostMessageW(
                                Some(HWND(window as *mut _)),
                                FRAME,
                                WPARAM(0),
                                LPARAM(0),
                            )
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
        Self(stop)
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Ticks a popup once per screen refresh while it moves, by sending it the
/// `WM_TIMER` it already knows: window timers come at 64 a second at best and
/// out of step with the screen. Each tick waits for the last to be handled.
pub struct Beat(Arc<AtomicBool>);

impl Beat {
    /// Starts it when `moving`, and ends it when not.
    pub fn keep(beat: &mut Option<Self>, moving: bool, hwnd: HWND, timer: usize) {
        if !moving {
            *beat = None;
        } else if beat.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = Arc::clone(&stop);
            let window = hwnd.0 as isize;
            let _ = std::thread::Builder::new()
                .name("veluna-beat".into())
                .spawn(move || {
                    // A popup unfolds in far less: never outlives a lost end.
                    let end = std::time::Instant::now() + std::time::Duration::from_secs(4);
                    while !stopped.load(Ordering::Acquire) && std::time::Instant::now() < end {
                        // SAFETY: Waits for the screen; a window that is gone
                        // or hung only makes the message fail.
                        unsafe {
                            if DwmFlush().is_err() {
                                std::thread::sleep(std::time::Duration::from_millis(16));
                            }
                            SendMessageTimeoutW(
                                HWND(window as *mut _),
                                WM_TIMER,
                                WPARAM(timer),
                                LPARAM(0),
                                SMTO_ABORTIFHUNG,
                                200,
                                None,
                            );
                        }
                    }
                });
            *beat = Some(Self(stop));
        }
    }
}

impl Drop for Beat {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub const fn white(alpha: u8) -> Color {
    Color {
        A: alpha,
        R: 255,
        G: 255,
        B: 255,
    }
}

/// Draws in pixels, text in logical units.
pub struct Pen<'a> {
    pub gfx: &'a Gfx,
    pub layers: VisualCollection,
    pub scale: f32,
}

impl Pen<'_> {
    pub fn px(&self, value: f32) -> f32 {
        (value * self.scale).round()
    }

    pub fn boxed(
        &self,
        (left, top, width, height): (f32, f32, f32, f32),
        radius: f32,
        fill: Color,
        border: Option<Color>,
    ) -> Result<()> {
        crate::menubar::paint::add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            left,
            top,
            width,
            height,
            radius,
            fill,
            border,
        )
    }

    /// An outline of `stroke` pixels inside the rectangle.
    pub fn ring(
        &self,
        (left, top, width, height): (f32, f32, f32, f32),
        radius: f32,
        stroke: f32,
    ) -> Result<()> {
        let c = &self.gfx.compositor;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        geometry.SetOffset(Vector2::new(stroke / 2.0, stroke / 2.0))?;
        geometry.SetSize(Vector2::new(width - stroke, height - stroke))?;
        geometry.SetCornerRadius(Vector2::new(radius, radius))?;
        let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetStrokeBrush(&c.CreateColorBrushWithColor(white(255))?)?;
        shape.SetStrokeThickness(stroke)?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(width, height))?;
        visual.SetOffset(Vector3::new(left, top, 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        self.layers.InsertAtTop(&visual)?;
        Ok(())
    }

    /// Elided when it is wider than `room`, in the design's pixels.
    pub fn text(&self, text: &str, size: f32, bold: bool, room: f32) -> Result<LabelBrush> {
        self.text_within(text, size, bold, self.px(room))
    }

    /// The same, with `room` in the screen's own pixels.
    pub fn text_within(&self, text: &str, size: f32, bold: bool, room: f32) -> Result<LabelBrush> {
        self.gfx
            .text_brush_fitted(text, self.scale, size, bold, Ink::Light, room.max(24.0))
    }

    pub fn put(&self, label: &LabelBrush, left: f32, middle: f32) -> Result<SpriteVisual> {
        add_visual(
            &self.gfx.compositor,
            &self.layers,
            &label.brush.cast()?,
            left.round(),
            (middle - label.height / 2.0).round(),
            label.width,
            label.height,
        )
    }

    /// A round button with a cross, centred on the point.
    pub fn cross(&self, x: f32, y: f32, side: f32, lit: bool) -> Result<()> {
        let fill = if lit { white(235) } else { rgba(120, 120, 134, 210) };
        self.boxed(
            (x - side / 2.0, y - side / 2.0, side, side),
            side / 2.0,
            fill,
            None,
        )?;
        let ink = if lit { Ink::Dark } else { Ink::Light };
        // `glyph_brush` draws 15 units inside 18.
        let label = self
            .gfx
            .glyph_brush(&[('\u{E711}', 1.0)], side * 0.5 / 15.0, ink)?;
        self.put(&label, x - label.width / 2.0, y).map(|_| ())
    }
}

/// A compositor's queue on the test's own thread, at the screen's true size.
#[cfg(test)]
pub(crate) fn test_queue() -> Result<windows::System::DispatcherQueueController> {
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
    };
    // SAFETY: Before any window of this thread; the queue lives to the end.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        Ok(CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?)
    }
}

#[cfg(test)]
mod tour;
