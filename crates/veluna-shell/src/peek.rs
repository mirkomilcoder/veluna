//! A look inside a file without opening it: Space on a file chosen in Explorer
//! or on the desktop, as people know it from the Mac.
//!
//! Three parts: a keyboard hook that takes Space only where it would do
//! nothing but choose (`Keys`), Explorer's answer to what is chosen
//! (`chosen`), and what there is to see in it (`load`). Files are only read.

use std::{
    cell::RefCell,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IServiceProvider},
            Threading::GetCurrentThreadId,
            Variant::VARIANT,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT,
                VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_UP,
            },
            Shell::{
                IFolderView2, IShellBrowser, IShellItem, IShellItemArray, IShellWindows,
                IWebBrowser2, SID_STopLevelBrowser, SIGDN_FILESYSPATH, SVGIO_SELECTION,
                ShellWindows,
            },
            WindowsAndMessaging::{
                CallNextHookEx, FindWindowExW, GUI_INMENUMODE,
                GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO, GetClassNameW, GetForegroundWindow,
                GetGUIThreadInfo, GetMessageW, GetWindowThreadProcessId, HC_ACTION,
                KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE, PeekMessageW, PostMessageW,
                PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
                WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
            },
        },
    },
    core::{Interface, w},
};

use crate::{
    desktop_icons::{Desktop, Mta},
    icons::IconImage,
};

/// Someone typing a name to jump to it goes on typing: a space so soon after a
/// letter belongs to the name.
const TYPING: Duration = Duration::from_millis(900);

/// What the hook tells the window, as `wParam`.
pub const SPACE: usize = 1;
pub const ESCAPE: usize = 2;
/// Another file is chosen, or may be.
pub const MOVED: usize = 3;

static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether a preview is on screen: Escape is taken only then.
pub fn set_open(open: bool) {
    OPEN.store(open, Ordering::Relaxed);
}

#[derive(Default)]
struct State {
    window: isize,
    message: u32,
    typed: Option<Instant>,
    /// A key whose release is ours, too.
    swallowed: Option<u16>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn class_of(window: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: The buffer lives for the call; a window that is gone has none.
    let length = unsafe { GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..length])
}

fn is_explorer(class: &str) -> bool {
    matches!(class, "CabinetWClass" | "Progman" | "WorkerW")
}

/// The list of files itself, not the address, the search or a name being
/// edited.
fn is_list(class: &str) -> bool {
    matches!(class, "DirectUIHWND" | "SysListView32")
}

/// Whether Space would only choose a file now.
fn on_files() -> bool {
    // SAFETY: Read-only queries of the window in front.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() || !is_explorer(&class_of(front)) {
            return false;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info).is_ok()
            && info.hwndCaret.is_invalid()
            // Not while a menu is open: Space chooses there.
            && info.flags.0 & (GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE).0 == 0
            && is_list(&class_of(info.hwndFocus))
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: Reads the state of one key.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

impl State {
    fn tell(&self, what: usize) -> bool {
        // SAFETY: Posting to the watching window, which may be gone.
        unsafe {
            PostMessageW(
                Some(HWND(self.window as *mut _)),
                self.message,
                WPARAM(what),
                LPARAM(0),
            )
        }
        .is_ok()
    }

    /// `true` when the key ends here.
    fn key(&mut self, key: VIRTUAL_KEY, pressed: bool) -> bool {
        if !pressed {
            let ours = self.swallowed == Some(key.0);
            if ours {
                self.swallowed = None;
            }
            return ours;
        }
        let open = OPEN.load(Ordering::Relaxed);
        if key == VK_SPACE || (key == VK_ESCAPE && open) {
            if self.swallowed == Some(key.0) {
                // Held down.
                return true;
            }
            let modified = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down);
            let typing = key == VK_SPACE && self.typed.is_some_and(|last| last.elapsed() < TYPING);
            if modified || typing || !on_files() {
                return false;
            }
            let what = if key == VK_SPACE { SPACE } else { ESCAPE };
            if self.tell(what) {
                self.swallowed = Some(key.0);
                return true;
            }
            return false;
        }
        if [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN].contains(&key) {
            if open {
                self.tell(MOVED);
            }
        } else if (0x30..=0x5A).contains(&key.0) || (0xBA..=0xE2).contains(&key.0) {
            self.typed = Some(Instant::now());
        }
        false
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: For this hook, lparam points at the key's details.
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let pressed = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        // What a program sends, this one included, goes where it was sent.
        if !event.flags.contains(LLKHF_INJECTED)
            && STATE.with_borrow_mut(|state| state.key(VIRTUAL_KEY(event.vkCode as u16), pressed))
        {
            return LRESULT(1);
        }
    }
    // SAFETY: Passing the event on as it came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The hook, on a thread of its own; dropping it gives Space back.
pub struct Keys {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Keys {
    #[must_use]
    pub fn watch(window: HWND, message: u32) -> Option<Self> {
        let window = window.0 as isize;
        let (ready, started) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("veluna-peek".into())
            .spawn(move || {
                let mut queued = MSG::default();
                STATE.with_borrow_mut(|state| {
                    state.window = window;
                    state.message = message;
                });
                // SAFETY: The queue is made before the thread's id is given out,
                // and the hook is removed by the thread that set it.
                unsafe {
                    let _ = PeekMessageW(&mut queued, None, 0, 0, PM_NOREMOVE);
                    let Ok(set) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else {
                        return;
                    };
                    let _ = ready.send(GetCurrentThreadId());
                    while GetMessageW(&mut queued, None, 0, 0).0 > 0 {}
                    let _ = UnhookWindowsHookEx(set);
                }
            })
            .ok()?;
        Some(Self {
            thread: started.recv().ok()?,
            join: Some(join),
        })
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        // SAFETY: Ends the message loop of our own thread.
        let asked = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if asked.is_ok()
            && let Some(join) = self.join.take()
        {
            let _ = join.join();
        }
    }
}

/// Nothing was chosen: Space does what it always did.
pub fn give_space_back() {
    let stroke = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_SPACE,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    // SAFETY: Two complete structures of our own.
    unsafe {
        SendInput(
            &[stroke(KEYBD_EVENT_FLAGS(0)), stroke(KEYEVENTF_KEYUP)],
            size_of::<INPUT>() as i32,
        );
    }
}

/// The view of the Explorer window `front`, in the tab that is shown.
fn view_of(front: HWND) -> Option<IFolderView2> {
    // SAFETY: COM calls on a thread in an apartment; every pointer passed
    // lives through its synchronous call.
    unsafe {
        // The tab in sight is the first of its kind in the window.
        let tab = FindWindowExW(Some(front), None, w!("ShellTabWindowClass"), None).ok();
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
        for index in 0..windows.Count().ok()? {
            let Ok(found) = windows.Item(&VARIANT::from(index)) else { continue };
            let Ok(window) = found.cast::<IWebBrowser2>() else { continue };
            if !window.HWND().is_ok_and(|hwnd| hwnd.0 == front.0 as isize) {
                continue;
            }
            let Some(browser) = found
                .cast::<IServiceProvider>()
                .and_then(|provider| provider.QueryService::<IShellBrowser>(&SID_STopLevelBrowser))
                .ok()
            else {
                continue;
            };
            if tab.is_some_and(|tab| browser.GetWindow().is_ok_and(|own| own != tab)) {
                continue;
            }
            return browser.QueryActiveShellView().ok()?.cast().ok();
        }
        None
    }
}

/// The one file or folder chosen in the window in front, and how many are.
/// Asks Explorer: not for a thread that draws.
#[must_use]
pub fn chosen() -> Option<(PathBuf, usize)> {
    let _com = Mta::enter();
    // SAFETY: As in `view_of`; the name is freed once.
    unsafe {
        let front = GetForegroundWindow();
        let view = match class_of(front).as_str() {
            "CabinetWClass" => view_of(front)?,
            "Progman" | "WorkerW" => Desktop::open()?.view,
            _ => return None,
        };
        let items: IShellItemArray = view.Items(SVGIO_SELECTION).ok()?;
        let count = items.GetCount().ok()? as usize;
        let first: IShellItem = items.GetItemAt(0).ok()?;
        let name = first.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0.cast()));
        Some((path?, count))
    }
}

/// What there is to see.
pub enum Inside {
    /// A picture, the first page or a frame.
    Picture(IconImage),
    /// The first lines.
    Text(String),
    /// Only its icon.
    Icon(Option<IconImage>),
}

pub struct Peek {
    pub path: PathBuf,
    pub name: String,
    /// `None` for a folder.
    pub size: Option<u64>,
    /// How many are in the folder.
    pub items: Option<usize>,
    pub modified: Option<std::time::SystemTime>,
    pub inside: Inside,
}

/// So much of a text is read, whatever its length.
const TEXT_BYTES: u64 = 24 * 1024;
/// A folder with more is said to have "more than" as many.
const COUNTED: usize = 10_000;

/// The text of `bytes`, which may end in the middle of a letter; `None` for
/// what is no text.
fn text_of(bytes: &[u8]) -> Option<String> {
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
            String::from_utf16_lossy(&units)
        }
        _ => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            let whole = match std::str::from_utf8(bytes) {
                Ok(text) => text,
                // Cut in the middle of the last letter, not broken before it.
                Err(error) if error.error_len().is_none() => {
                    std::str::from_utf8(&bytes[..error.valid_up_to()]).ok()?
                }
                Err(_) => return None,
            };
            whole.to_owned()
        }
    };
    let strange = text
        .chars()
        .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\r' | '\t' | '\u{c}' | '\u{1b}'));
    (!strange && !text.trim().is_empty()).then(|| text.replace("\r\n", "\n").replace('\t', "    "))
}

fn inside(path: &Path, folder: bool, side: u32) -> Inside {
    let name = path.to_string_lossy();
    let program = crate::tracker::is_program(&name) || name.to_lowercase().ends_with(".lnk");
    if !folder && !program {
        // Text first: Windows has no picture of it, or a page too small to read.
        let mut start = Vec::new();
        let read = std::fs::File::open(path)
            .and_then(|file| file.take(TEXT_BYTES).read_to_end(&mut start));
        if read.is_ok()
            && let Some(text) = text_of(&start)
        {
            return Inside::Text(text);
        }
        if let Some(picture) = crate::icons::own_picture(&name, side) {
            return Inside::Picture(picture);
        }
        if let Some(picture) = std::fs::metadata(path)
            .ok()
            .filter(|data| data.len() < 32 * 1024 * 1024)
            .and_then(|_| std::fs::read(path).ok())
            .and_then(|bytes| crate::imagery::decode(&bytes, side.min(2048), 120_000_000))
        {
            return Inside::Picture(picture);
        }
    }
    Inside::Icon(crate::folder::load_stack_icon(&name, 256))
}

/// Reads what there is to see, at most `side` pixels large.
#[must_use]
pub fn load(path: PathBuf, side: u32) -> Option<Peek> {
    let _com = Mta::enter();
    let data = std::fs::metadata(&path).ok()?;
    let folder = data.is_dir();
    Some(Peek {
        name: path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
        size: (!folder).then_some(data.len()),
        items: folder.then(|| std::fs::read_dir(&path).map_or(0, |list| list.take(COUNTED).count())),
        modified: data.modified().ok(),
        inside: inside(&path, folder, side),
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_shown_and_what_is_none_is_not() {
        assert_eq!(text_of("salom\r\ndunyo".as_bytes()).as_deref(), Some("salom\ndunyo"));
        // Cut inside the last letter.
        let cut = "o‘zbek ‘".as_bytes();
        assert_eq!(text_of(&cut[..cut.len() - 1]).as_deref(), Some("o‘zbek "));
        assert_eq!(text_of(&[0xFF, 0xFE, b'h', 0, b'i', 0]).as_deref(), Some("hi"));
        assert_eq!(text_of(b"MZ\x90\x00\x03"), None);
        assert_eq!(text_of(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"), None);
        assert_eq!(text_of(b""), None);
    }

    #[test]
    fn space_is_taken_only_from_a_list_of_files() {
        for class in ["CabinetWClass", "Progman", "WorkerW"] {
            assert!(is_explorer(class));
        }
        assert!(!is_explorer("Chrome_WidgetWin_1"));
        assert!(is_list("DirectUIHWND") && is_list("SysListView32"));
        // Renaming and searching.
        assert!(!is_list("Edit") && !is_list("Windows.UI.Input.InputSite.WindowClass"));
    }

    #[test]
    fn a_key_is_ours_from_the_press_to_the_release() {
        let mut state = State { swallowed: Some(VK_SPACE.0), ..State::default() };
        assert!(state.key(VK_SPACE, true), "held down");
        assert!(state.key(VK_SPACE, false));
        assert!(!state.key(VK_SPACE, false), "only once");
    }

    #[test]
    fn a_folder_tells_how_many_it_has() {
        let place = std::env::temp_dir().join(format!("veluna-peek-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap_or_default();
        std::fs::write(place.join("a.txt"), "matn").unwrap_or_default();
        let folder = load(place.clone(), 64);
        assert_eq!(folder.as_ref().and_then(|peek| peek.items), Some(1));
        let text = load(place.join("a.txt"), 64);
        assert!(text.is_some_and(|peek| peek.size == Some(4) && matches!(peek.inside, Inside::Text(text) if text == "matn")));
        let _ = std::fs::remove_dir_all(place);
    }
}
