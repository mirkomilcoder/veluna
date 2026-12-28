//! The buddy on the screen: its window and thread, the pointer, its cards
//! and its menu.
//!
//! It has a thread of its own, so neither the dock nor the buddy can hold
//! the other up. Windows' messages only leave an `Input` behind; the loop in
//! `run` takes them one at a time, then draws what is due. Asleep or calm it
//! draws nothing and wakes once a second.

mod app;
mod card;
mod desktop;
mod feed;
mod surface;

use std::{
    cell::RefCell,
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread::JoinHandle,
    time::Duration,
};

use serde_json::Value;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Ole::{OleInitialize, OleUninitialize},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, IDC_HAND, LoadCursorW,
            MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
            PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassW, SetCursor, TranslateMessage,
            WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CLIPBOARDUPDATE, WM_DISPLAYCHANGE, WM_INPUT,
            WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
            WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WNDCLASSW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::{PCWSTR, Result, w},
};

use crate::{art::Skin, link::Agent, words::Tongue};

const CLASS: PCWSTR = w!("VelunaBuddy");
const CARD_CLASS: PCWSTR = w!("VelunaBuddyCard");
/// Something waits in the inbox, or the AIs' files changed.
const WAKE: u32 = WM_APP + 61;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// How the user wants it. Sent whole whenever anything changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Pixels a cell at 100 %: about 2, 3 or 4.
    pub size: f32,
    /// Whether it falls when let go.
    pub weight: bool,
    /// Names the program that came forward while the user typed.
    pub guard_focus: bool,
    pub clean_links: bool,
    pub welcome_back: bool,
    /// Without movement of its own (energy saver, animations off).
    pub calm: bool,
    pub dark: bool,
    pub tongue: Tongue,
    pub skin: Skin,
    /// The dock's place on the screen while it shows: left, top, right,
    /// bottom. Something to stand on.
    pub dock: Option<[i32; 4]>,
    /// AIs that are installed and not connected: it offers to, once.
    pub offers: Vec<Agent>,
}

/// Tells the buddy, from any process, that the AIs' files changed; `false`
/// when there is none.
pub fn wake() -> bool {
    // SAFETY: Looks up a window and posts a message without data.
    unsafe {
        FindWindowW(CLASS, PCWSTR::null())
            .is_ok_and(|window| PostMessageW(Some(window), WAKE, WPARAM(0), LPARAM(0)).is_ok())
    }
}

/// What happens elsewhere in Veluna, for it to act out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Good,
    Worried,
    Bad,
    Tired,
    Hello,
    Tidied,
    Rest,
}

/// What it asks of Veluna.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// The small chat, near this point, with files to talk about.
    Chat {
        x: i32,
        y: i32,
        files: Vec<PathBuf>,
    },
    Settings,
    /// A setting changed from its menu.
    Save(&'static str, Value),
    Log(String),
}

enum Note {
    Options(Box<Options>),
    Moment(Moment),
    Locked(bool),
    Quit,
}

/// The buddy, while this lives.
pub struct Buddy {
    window: isize,
    inbox: Arc<Mutex<Vec<Note>>>,
    thread: Option<JoinHandle<()>>,
}

impl Buddy {
    /// Puts it on the screen. `memory` is the file that remembers its place
    /// and what it has shown; `desk` the folder shared with the AIs' hooks.
    pub fn start(
        options: Options,
        memory: PathBuf,
        desk: PathBuf,
        host: impl Fn(Request) + Send + 'static,
    ) -> std::io::Result<Self> {
        let inbox = Arc::new(Mutex::new(Vec::new()));
        let (tell, told) = mpsc::channel();
        let theirs = Arc::clone(&inbox);
        let thread = std::thread::Builder::new()
            .name("veluna-buddy".into())
            .spawn(move || {
                // SAFETY: Paired below, on this thread; dropping needs it.
                let ole = unsafe { OleInitialize(None) }.is_ok();
                let host: Box<dyn Fn(Request)> = Box::new(host);
                match app::App::new(options, memory, desk, theirs) {
                    Ok(app) => {
                        let _ = tell.send(Ok(app.window().0 as isize));
                        run(app, &host);
                    }
                    Err(error) => {
                        let _ = tell.send(Err(std::io::Error::other(error.to_string())));
                    }
                }
                if ole {
                    // SAFETY: As above; every COM object is gone.
                    unsafe { OleUninitialize() };
                }
            })?;
        let window = told
            .recv_timeout(Duration::from_secs(10))
            .map_err(std::io::Error::other)??;
        Ok(Self {
            window,
            inbox,
            thread: Some(thread),
        })
    }

    fn send(&self, note: Note) {
        self.inbox
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(note);
        // SAFETY: Posts without data; a window already gone only fails.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window as *mut _)),
                WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    pub fn update(&self, options: Options) {
        self.send(Note::Options(Box::new(options)));
    }

    pub fn react(&self, moment: Moment) {
        self.send(Note::Moment(moment));
    }

    /// The PC was locked or unlocked.
    pub fn locked(&self, locked: bool) {
        self.send(Note::Locked(locked));
    }
}

impl Drop for Buddy {
    fn drop(&mut self) {
        self.send(Note::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the windows' procedures leave for the loop.
#[derive(Clone, Debug, PartialEq)]
enum Input {
    Down,
    Move,
    Up,
    Menu,
    CaptureLost,
    /// A letter was typed somewhere. Never which one.
    Typed,
    Copied,
    FilesOver(bool),
    Fed(Vec<PathBuf>),
    Wake,
    Displays,
    Front(isize),
    CardMove(i32, i32),
    CardLeave,
    CardUp(i32, i32),
    CardWheel(f32),
    CardKey(u16),
    CardInactive,
}

thread_local! {
    static INPUTS: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
}

fn push_input(input: Input) {
    INPUTS.with_borrow_mut(|inputs| {
        // Only the last place of the pointer matters.
        if matches!(input, Input::Move | Input::Typed) && inputs.back() == Some(&input) {
            return;
        }
        inputs.push_back(input);
    });
}

fn next_input() -> Option<Input> {
    INPUTS.with_borrow_mut(VecDeque::pop_front)
}

fn run(mut app: app::App, host: &dyn Fn(Request)) {
    app.begin();
    loop {
        let wait = app.wait();
        // SAFETY: Waits for this thread's own messages, then takes them.
        unsafe {
            if !wait.is_zero() {
                MsgWaitForMultipleObjectsEx(
                    None,
                    wait.as_millis().clamp(1, 60_000) as u32,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        while let Some(input) = next_input() {
            app.input(input);
        }
        if app.notes() {
            return;
        }
        app.advance();
        // Last, with nothing borrowed: the host may call back at once.
        for request in app.requests() {
            host(request);
        }
    }
}

fn create(class: PCWSTR, activates: bool) -> Result<HWND> {
    static CLASSES: std::sync::Once = std::sync::Once::new();
    // SAFETY: Both classes are registered once with procedures that live as
    // long as the program; the window belongs to this thread.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        CLASSES.call_once(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(body_procedure),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(card_procedure),
                hInstance: instance.into(),
                lpszClassName: CARD_CLASS,
                ..Default::default()
            });
        });
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        CreateWindowExW(
            if activates {
                style
            } else {
                style | WS_EX_NOACTIVATE
            },
            class,
            w!("Veluna"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn hand() -> LRESULT {
    // SAFETY: A shared system cursor.
    unsafe {
        if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
            SetCursor(Some(hand));
        }
    }
    LRESULT(1)
}

const fn low(l: LPARAM) -> i32 {
    (l.0 & 0xffff) as u16 as i16 as i32
}

const fn high(l: LPARAM) -> i32 {
    ((l.0 >> 16) & 0xffff) as u16 as i16 as i32
}

unsafe extern "system" fn body_procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let input = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => return hand(),
        WM_LBUTTONDOWN => Input::Down,
        WM_MOUSEMOVE => Input::Move,
        WM_LBUTTONUP => Input::Up,
        WM_RBUTTONUP => Input::Menu,
        WM_CAPTURECHANGED => Input::CaptureLost,
        WM_CLIPBOARDUPDATE => Input::Copied,
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => Input::Displays,
        WAKE => Input::Wake,
        WM_INPUT => {
            if app::typed_letter(l) {
                push_input(Input::Typed);
            }
            // Windows cleans up the input it lent.
            // SAFETY: Default handling for our own window.
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        // SAFETY: Default handling for our own window.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push_input(input);
    LRESULT(0)
}

unsafe extern "system" fn card_procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let input = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => return hand(),
        WM_MOUSEMOVE => Input::CardMove(low(l), high(l)),
        WM_MOUSELEAVE => Input::CardLeave,
        WM_LBUTTONUP => Input::CardUp(low(l), high(l)),
        WM_MOUSEWHEEL => Input::CardWheel(-high(LPARAM(w.0 as isize)) as f32 / 120.0),
        WM_KEYDOWN => Input::CardKey(w.0 as u16),
        WM_ACTIVATE if w.0 & 0xffff == 0 => Input::CardInactive,
        // SAFETY: Default handling for our own window.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push_input(input);
    LRESULT(0)
}
