//! Alt+Tab, Alt+` and Win+Tab for Veluna's own window switcher and overview.
//!
//! Windows reserves these, so a low-level keyboard hook on its own thread
//! claims them and posts what to do. While the dock does not answer, the keys
//! go back to Windows: Alt+Tab must always work.

use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicIsize, AtomicU64, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{SystemInformation::GetTickCount64, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HC_ACTION, IsWindowVisible, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW,
            UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN, WM_TIMER,
        },
    },
};

const TAB: u16 = 0x09;
/// The key above Tab.
const GRAVE: u16 = 0xC0;
const SPACE: u16 = 0x20;
const N: u16 = 0x4E;
/// How long the dock may leave a key unanswered before Windows gets the next.
const PATIENCE_MS: u64 = 1500;
/// How long a held key's repeats are kept while the dock does not answer.
const HOLD_MS: u64 = 5000;
const LET_THROUGH_MS: u64 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Next,
    Previous,
    /// The next window of the same app.
    SameApp,
    /// Alt was released.
    Commit,
    /// Opens or closes the overview.
    Overview,
    /// Opens or closes the notifications.
    Notices,
    /// Any other key while the switcher or the overview is open.
    Key { key: u16, shift: bool },
}

impl Command {
    fn pack(self) -> (usize, isize) {
        match self {
            Self::Next => (1, 0),
            Self::Previous => (2, 0),
            Self::SameApp => (3, 0),
            Self::Commit => (4, 0),
            Self::Overview => (5, 0),
            Self::Notices => (7, 0),
            Self::Key { key, shift } => (6, isize::from(key as i16) | isize::from(shift) << 16),
        }
    }

    #[must_use]
    pub fn unpack(code: usize, data: isize) -> Option<Self> {
        Some(match code {
            1 => Self::Next,
            2 => Self::Previous,
            3 => Self::SameApp,
            4 => Self::Commit,
            5 => Self::Overview,
            7 => Self::Notices,
            6 => Self::Key {
                key: (data & 0xffff) as u16,
                shift: data >> 16 & 1 != 0,
            },
            _ => return None,
        })
    }
}

/// The dock's window that takes the commands, and the open overview.
static TARGET: AtomicIsize = AtomicIsize::new(0);
static OVERVIEW: AtomicIsize = AtomicIsize::new(0);
/// When the oldest command the dock has not taken yet was posted.
static UNSEEN: AtomicU64 = AtomicU64::new(0);
/// Until when Win+Tab belongs to Windows.
static THROUGH: AtomicU64 = AtomicU64::new(0);
/// Until when an Esc of our own is meant for Windows.
static ESCAPE_THROUGH: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    // SAFETY: Reads a counter.
    unsafe { GetTickCount64() }.max(1)
}

/// The dock took a command: it is alive.
pub fn seen() {
    UNSEEN.store(0, Ordering::Relaxed);
}

/// The overview's window while it is open: it then gets the keys.
pub fn set_overview(window: Option<HWND>) {
    OVERVIEW.store(window.map_or(0, |w| w.0 as isize), Ordering::Relaxed);
}

/// Leaves the next Win+Tab to Windows (its Task View).
pub fn let_through() {
    THROUGH.store(now() + LET_THROUGH_MS, Ordering::Relaxed);
}

/// The next Esc sent by Veluna closes something of Windows', and is no key for
/// the open overview.
pub fn let_escape_through() {
    ESCAPE_THROUGH.store(now() + LET_THROUGH_MS, Ordering::Relaxed);
}

/// Whether Windows' own Task View was asked for on purpose just now.
#[must_use]
pub fn letting_through() -> bool {
    now() < THROUGH.load(Ordering::Relaxed)
}

/// Whether the overview is ours to open.
#[must_use]
pub fn watching() -> bool {
    TARGET.load(Ordering::Relaxed) != 0
}

pub fn request(command: Command) -> bool {
    let target = TARGET.load(Ordering::Relaxed);
    if target == 0 {
        return false;
    }
    let (code, data) = command.pack();
    MESSAGE.load(Ordering::Relaxed) != 0
        // SAFETY: Posting to the dock's window, which may be gone.
        && unsafe {
            PostMessageW(
                Some(HWND(target as *mut _)),
                MESSAGE.load(Ordering::Relaxed) as u32,
                WPARAM(code),
                LPARAM(data),
            )
        }
        .is_ok()
}

/// The window that shows the keyboard layout, and its timer.
static INPUT: (AtomicIsize, AtomicIsize) = (AtomicIsize::new(0), AtomicIsize::new(0));

/// Who to tell, with its own `WM_TIMER`, that the layout may have changed.
pub fn tell_input(window: Option<(HWND, usize)>) {
    let (window, timer) = window.map_or((0, 0), |(window, timer)| (window.0 as isize, timer));
    INPUT.1.store(timer as isize, Ordering::Relaxed);
    INPUT.0.store(window, Ordering::Relaxed);
}

fn input_may_have_changed() {
    let window = INPUT.0.load(Ordering::Relaxed);
    if window != 0 {
        // SAFETY: Posting to a window of the dock, which may be gone.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                WM_TIMER,
                WPARAM(INPUT.1.load(Ordering::Relaxed) as usize),
                LPARAM(0),
            );
        }
    }
}

static MESSAGE: AtomicIsize = AtomicIsize::new(0);

#[must_use]
pub fn alt_down() -> bool {
    down(VK_MENU)
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: Reads the state of one key.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

#[derive(Clone, Copy, Default)]
struct Held {
    alt: bool,
    win: bool,
    ctrl: bool,
    shift: bool,
}

/// What the keys pressed so far mean.
struct Keys {
    switching: bool,
    /// Keys whose press Windows never saw: it must not see the release.
    taken: [bool; 256],
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            switching: false,
            taken: [false; 256],
        }
    }
}

fn is_modifier(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0xA0..=0xA5) || key == VK_LWIN.0 || key == VK_RWIN.0
}

/// Volume, media, brightness and Print Screen work over anything.
fn is_global(key: u16) -> bool {
    matches!(key, 0x2C | 0xA6..=0xB7 | 0xE8 | 0xFF)
}

impl Keys {
    fn press(&mut self, key: u16, held: Held, overview: bool) -> Option<Command> {
        if is_modifier(key) || is_global(key) {
            return None;
        }
        let alone_with_alt = held.alt && !held.ctrl && !held.win;
        let command = if key == TAB && alone_with_alt {
            self.switching = true;
            if held.shift {
                Command::Previous
            } else {
                Command::Next
            }
        } else if key == GRAVE && alone_with_alt {
            self.switching = true;
            Command::SameApp
        } else if key == TAB && held.win && !held.alt && !held.ctrl && !held.shift {
            Command::Overview
        } else if key == N && held.win && !held.alt && !held.ctrl && !held.shift {
            Command::Notices
        } else if self.switching && held.alt || overview && !held.win && !held.ctrl && !held.alt {
            Command::Key {
                key,
                shift: held.shift,
            }
        } else {
            return None;
        };
        self.taken[usize::from(key) & 0xff] = true;
        Some(command)
    }

    /// Whether a press only repeats one that was already taken, with nothing
    /// more to do: Win+Tab held down opens the overview once, and nothing held
    /// down may spill over to Windows while the dock is `waiting` to answer.
    fn only_held(&self, key: u16, win: bool, waiting: bool) -> bool {
        self.taken[usize::from(key) & 0xff] && (waiting || (key == TAB || key == N) && win)
    }

    /// Whether to keep the release from Windows, and what it means.
    fn release(&mut self, key: u16) -> (bool, Option<Command>) {
        if matches!(key, 0x12 | 0xA4 | 0xA5) && std::mem::take(&mut self.switching) {
            return (false, Some(Command::Commit));
        }
        (std::mem::take(&mut self.taken[usize::from(key) & 0xff]), None)
    }
}

thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
}

fn overview_open() -> bool {
    let window = OVERVIEW.load(Ordering::Relaxed);
    // SAFETY: Plain query; a destroyed window is not visible.
    window != 0 && unsafe { IsWindowVisible(HWND(window as *mut _)).as_bool() }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: For this hook, lparam points at the key's details.
        let details = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let key = details.vkCode as u16;
        let ours = key == VK_ESCAPE.0
            && details.flags.contains(LLKHF_INJECTED)
            && now() < ESCAPE_THROUGH.load(Ordering::Relaxed);
        let pressed = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !ours && take(key, pressed) {
            return LRESULT(1);
        }
    }
    // SAFETY: Passing the event on as it came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Handles one key; `true` keeps it from everyone else.
fn take(key: u16, pressed: bool) -> bool {
    if !pressed {
        if is_modifier(key) || key == SPACE {
            input_may_have_changed();
        }
        let (keep, command) = KEYS.with_borrow_mut(|keys| keys.release(key));
        if let Some(command) = command {
            post(command);
        }
        return keep;
    }
    let unseen = UNSEEN.load(Ordering::Relaxed);
    let waited = if unseen == 0 { 0 } else { now().saturating_sub(unseen) };
    let win = down(VK_LWIN) || down(VK_RWIN);
    if waited < HOLD_MS && KEYS.with_borrow(|keys| keys.only_held(key, win, waited > 0)) {
        return true;
    }
    if waited > PATIENCE_MS {
        KEYS.with_borrow_mut(|keys| keys.switching = false);
        return false;
    }
    let held = Held {
        alt: down(VK_MENU),
        win,
        ctrl: down(VK_CONTROL),
        shift: down(VK_SHIFT),
    };
    if (key == TAB || key == N) && held.win && now() < THROUGH.load(Ordering::Relaxed) {
        return false;
    }
    let (command, first) = KEYS.with_borrow_mut(|keys| {
        let before = keys.switching;
        let command = keys.press(key, held, overview_open());
        (command, !before)
    });
    let Some(command) = command else {
        return false;
    };
    // Windows sees Alt or the Windows key pressed and released with nothing
    // in between, which would open a menu or Start. It also lets the dock
    // bring the chosen window to the front.
    if first && !matches!(command, Command::Key { .. }) {
        crate::winkey::mask_chord();
    }
    if !post(command) {
        KEYS.with_borrow_mut(|keys| {
            keys.switching = false;
            keys.taken[usize::from(key) & 0xff] = false;
        });
        return false;
    }
    true
}

fn post(command: Command) -> bool {
    let _ = UNSEEN.compare_exchange(0, now(), Ordering::Relaxed, Ordering::Relaxed);
    request(command)
}

/// The hook, on a thread of its own so that nothing the dock does can delay
/// typing. Dropping it gives the keys back to Windows.
pub struct SwitchKeys {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl SwitchKeys {
    /// Posts each command to `window` as `message` (see `Command::unpack`).
    pub fn watch(window: HWND, message: u32) -> Option<Self> {
        TARGET.store(window.0 as isize, Ordering::Relaxed);
        MESSAGE.store(message as isize, Ordering::Relaxed);
        seen();
        let (ready, started) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("veluna-switch-keys".into())
            .spawn(move || {
                let mut message = MSG::default();
                // SAFETY: The queue is made before the thread's id is given
                // out, and the hook is removed by the thread that set it.
                unsafe {
                    let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                    let Ok(set) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else {
                        return;
                    };
                    let _ = ready.send(GetCurrentThreadId());
                    while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
                    let _ = UnhookWindowsHookEx(set);
                }
            })
            .ok()?;
        let Ok(thread) = started.recv() else {
            TARGET.store(0, Ordering::Relaxed);
            return None;
        };
        Some(Self {
            thread,
            join: Some(join),
        })
    }
}

impl Drop for SwitchKeys {
    fn drop(&mut self) {
        TARGET.store(0, Ordering::Relaxed);
        // SAFETY: Ends the message loop of our own thread.
        let asked = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if asked.is_ok()
            && let Some(join) = self.join.take()
        {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALT: Held = Held {
        alt: true,
        win: false,
        ctrl: false,
        shift: false,
    };
    const NONE: Held = Held {
        alt: false,
        ..ALT
    };
    const LEFT_ALT: u16 = 0xA4;

    #[test]
    fn alt_tab_switches_until_alt_is_released() {
        let mut keys = Keys::default();
        assert_eq!(keys.press(TAB, ALT, false), Some(Command::Next));
        assert_eq!(keys.release(TAB), (true, None));
        let back = Held { shift: true, ..ALT };
        assert_eq!(keys.press(TAB, back, false), Some(Command::Previous));
        assert_eq!(keys.release(TAB), (true, None));
        assert!(matches!(keys.press(b'Q'.into(), ALT, false), Some(Command::Key { .. })));
        assert_eq!(keys.release(b'Q'.into()), (true, None));
        // Windows sees Alt go up, or it would stay pressed for everyone.
        assert_eq!(keys.release(LEFT_ALT), (false, Some(Command::Commit)));
        assert_eq!(keys.release(LEFT_ALT), (false, None));
    }

    #[test]
    fn other_shortcuts_stay_with_their_owners() {
        let mut keys = Keys::default();
        let f4 = 0x73;
        assert_eq!(keys.press(f4, ALT, false), None);
        assert_eq!(keys.release(f4), (false, None));
        assert_eq!(keys.press(TAB, NONE, false), None);
        // Ctrl+Alt+Tab and Ctrl+Win+Tab are Windows' own.
        let ctrl = Held { ctrl: true, ..ALT };
        assert_eq!(keys.press(TAB, ctrl, false), None);
        // Volume keys work while switching.
        keys.press(TAB, ALT, false);
        assert_eq!(keys.press(0xAF, ALT, false), None);
    }

    #[test]
    fn the_overview_takes_plain_keys_only_while_open() {
        let mut keys = Keys::default();
        let win = Held {
            alt: false,
            win: true,
            ..ALT
        };
        assert_eq!(keys.press(TAB, win, false), Some(Command::Overview));
        assert_eq!(keys.release(TAB), (true, None));
        assert_eq!(keys.press(0x1B, NONE, false), None);
        assert!(keys.press(0x1B, NONE, true).is_some());
        // Win+N is ours; Win+Shift+N is not, and neither is a plain N.
        assert_eq!(keys.press(N, win, false), Some(Command::Notices));
        assert_eq!(keys.press(N, Held { shift: true, ..win }, false), None);
        assert_eq!(keys.press(N, NONE, false), None);
        // Win+L locks the PC even then.
        assert_eq!(keys.press(b'L'.into(), win, true), None);
    }

    #[test]
    fn a_held_key_does_its_work_once() {
        let mut keys = Keys::default();
        let win = Held {
            alt: false,
            win: true,
            ..ALT
        };
        assert!(!keys.only_held(TAB, true, false));
        keys.press(TAB, win, false);
        assert!(keys.only_held(TAB, true, false));
        keys.release(TAB);
        assert!(!keys.only_held(TAB, true, false));
        // Alt+Tab held down goes on through the apps, unless the dock is busy.
        keys.press(TAB, ALT, false);
        assert!(!keys.only_held(TAB, false, false));
        assert!(keys.only_held(TAB, false, true));
    }

    #[test]
    fn commands_survive_the_message_queue() {
        for command in [
            Command::Next,
            Command::Previous,
            Command::SameApp,
            Command::Commit,
            Command::Overview,
            Command::Notices,
            Command::Key { key: 0xC0, shift: true },
            Command::Key { key: 0x1B, shift: false },
        ] {
            let (code, data) = command.pack();
            assert_eq!(Command::unpack(code, data), Some(command));
        }
        assert_eq!(Command::unpack(0, 0), None);
    }
}
