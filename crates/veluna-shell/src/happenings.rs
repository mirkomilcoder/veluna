//! What just happened on the PC, for the live island: something copied, a
//! file that came into Downloads, a screenshot, a drive plugged in.
//!
//! One thread sleeps until Windows says so; nothing is asked on a timer. What
//! was copied is looked at only to say a few words of it on screen: it is not
//! kept, not written anywhere and not sent. A program that asks not to be
//! watched, as password keepers do, is heard as nothing at all.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM},
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_FILE_NAME, FindCloseChangeNotification,
            FindFirstChangeNotificationW, FindNextChangeNotification, GetVolumeInformationW,
        },
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, GetClipboardData,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_BITMAP, CF_DIB, CF_HDROP, CF_UNICODETEXT},
            Threading::INFINITE,
        },
        UI::{
            Shell::{
                DragQueryFileW, FOLDERID_Downloads, FOLDERID_Screenshots, HDROP, KF_FLAG_DEFAULT,
                SHGetKnownFolderPath,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, MSG,
                MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
                RegisterClassW, WM_CLIPBOARDUPDATE, WM_DEVICECHANGE, WNDCLASSW, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
    },
    core::{GUID, HSTRING, PCWSTR, w},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happening {
    /// The first words of what was copied; empty when they look like a secret.
    Copied(String),
    CopiedPicture,
    /// The first one's name, and how many.
    CopiedFiles(String, usize),
    /// A file is whole in Downloads.
    Downloaded(PathBuf),
    /// A browser is writing one there, or has stopped.
    Downloading(bool),
    Screenshot(PathBuf),
    /// Its name and its root, `E:\`.
    Drive(String, PathBuf),
    DriveGone(PathBuf),
    /// A notification of some app's.
    Message(Box<crate::notices::Notice>),
}

/// Longer than the island is wide.
const WORDS: usize = 64;
/// The same thing copied twice in a moment is one happening: programs often
/// write the clipboard in several steps.
const SAME: Duration = Duration::from_millis(400);

static NEW: Mutex<Vec<Happening>> = Mutex::new(Vec::new());
static LISTENS: AtomicBool = AtomicBool::new(false);
static TELL: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: OnceLock<u32> = OnceLock::new();

/// Posts `message` to `window` when there is something to `take`. The thread
/// starts with the first listener and rests while nobody listens.
pub fn listen(window: isize, message: u32, on: bool) {
    LISTENS.store(on, Ordering::Relaxed);
    TELL.store(window, Ordering::Relaxed);
    let _ = MESSAGE.set(message);
    static STARTED: AtomicBool = AtomicBool::new(false);
    if on && !STARTED.swap(true, Ordering::Relaxed) {
        let _ = std::thread::Builder::new()
            .name("veluna-happenings".into())
            .spawn(watch);
    }
}

/// What happened since it was last asked, the oldest first.
#[must_use]
pub fn take() -> Vec<Happening> {
    std::mem::take(&mut *NEW.lock().unwrap_or_else(PoisonError::into_inner))
}

fn tell(happening: Happening) {
    if !LISTENS.load(Ordering::Relaxed) {
        return;
    }
    {
        let mut new = NEW.lock().unwrap_or_else(PoisonError::into_inner);
        // A dock that is busy hears of the latest few, not of a flood.
        if new.len() >= 4 {
            new.remove(0);
        }
        new.push(happening);
    }
    if let Some(message) = MESSAGE.get() {
        // SAFETY: Posting to a window that is gone fails harmlessly.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(TELL.load(Ordering::Relaxed) as *mut _)),
                *message,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

/// A notification came or went: tells of the newest if it is a new one.
/// Reads on a thread of its own and returns at once.
pub fn look_for_message() {
    static SEEN: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);
    static LOOKS: AtomicBool = AtomicBool::new(false);
    if !LISTENS.load(Ordering::Relaxed)
        || !crate::notices::readable()
        || LOOKS.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let started = std::thread::Builder::new()
        .name("veluna-message".into())
        .spawn(|| {
            let newest = crate::notices::list().into_iter().next();
            LOOKS.store(false, Ordering::Release);
            let at = newest.as_ref().map_or(0, |notice| notice.at);
            let before = SEEN.fetch_max(at, Ordering::AcqRel);
            // The first look only learns what is there already.
            if before >= 0
                && at > before
                && disturbs()
                && let Some(notice) = newest
            {
                tell(Happening::Message(Box::new(notice)));
            }
        });
    if started.is_err() {
        LOOKS.store(false, Ordering::Release);
    }
}

/// Whether Windows itself would show a notification now: not while the user
/// asked for quiet, plays or presents.
fn disturbs() -> bool {
    use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState};
    // SAFETY: Only reads a state.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_ACCEPTS_NOTIFICATIONS)
}

fn known(folder: &GUID) -> Option<PathBuf> {
    // SAFETY: The shell allocates the string; it is freed once.
    unsafe {
        let path = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(path.0.cast()));
        text.ok().map(PathBuf::from).filter(|path| path.is_dir())
    }
}

/// A folder in which new files are news.
struct Folder {
    path: PathBuf,
    change: HANDLE,
    files: HashSet<PathBuf>,
}

impl Folder {
    fn new(path: PathBuf) -> Option<Self> {
        // SAFETY: The string lives for the call; the handle is closed with it.
        let change = unsafe {
            FindFirstChangeNotificationW(
                &HSTRING::from(path.as_path()),
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME,
            )
        }
        .ok()?;
        let files = files(&path);
        Some(Self { path, change, files })
    }

    /// The files that were not there before; `None` when it is gone.
    fn look(&mut self) -> Option<Vec<PathBuf>> {
        // SAFETY: Our own open handle.
        unsafe { FindNextChangeNotification(self.change) }.ok()?;
        let now = files(&self.path);
        let new = now.difference(&self.files).cloned().collect();
        self.files = now;
        Some(new)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: Opened once, closed once.
        let _ = unsafe { FindCloseChangeNotification(self.change) };
    }
}

fn files(folder: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .collect()
}

/// Whether a browser is still writing it.
fn unfinished(file: &Path) -> bool {
    let ending = file
        .extension()
        .map(|ending| ending.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ending.as_str(),
        "crdownload" | "part" | "partial" | "opdownload" | "download" | "tmp"
    )
}

/// Files nobody put there to be seen.
fn hidden(file: &Path) -> bool {
    file.file_name().is_none_or(|name| {
        let name = name.to_string_lossy();
        name.starts_with('.') || name.starts_with("~$") || name.eq_ignore_ascii_case("desktop.ini")
    })
}

fn watch() {
    crate::power::set_thread_efficiency(true);
    let Some(window) = window() else { return };
    // SAFETY: Our own window, for as long as the thread runs.
    unsafe {
        let _ = AddClipboardFormatListener(window);
    }
    let mut folders = [
        known(&FOLDERID_Downloads).and_then(Folder::new),
        known(&FOLDERID_Screenshots).and_then(Folder::new),
    ];
    let mut downloading = false;
    loop {
        let handles: Vec<HANDLE> = folders.iter().flatten().map(|folder| folder.change).collect();
        // SAFETY: Handles of ours, open until the folders go.
        let woken = unsafe {
            MsgWaitForMultipleObjects(Some(&handles), false, INFINITE, QS_ALLINPUT)
        }
        .0 as usize;
        if woken >= handles.len() {
            let mut message = MSG::default();
            // SAFETY: This thread's own messages.
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            continue;
        }
        let at = folders
            .iter()
            .enumerate()
            .filter(|(_, folder)| folder.is_some())
            .nth(woken)
            .map(|(at, _)| at);
        let Some(at) = at else { continue };
        let Some(new) = folders[at].as_mut().and_then(Folder::look) else {
            folders[at] = None;
            continue;
        };
        let whole = new.into_iter().rfind(|file| !unfinished(file) && !hidden(file));
        if at == 1 {
            if let Some(file) = whole {
                tell(Happening::Screenshot(file));
            }
            continue;
        }
        let writes = folders[0]
            .as_ref()
            .is_some_and(|folder| folder.files.iter().any(|file| unfinished(file)));
        if let Some(file) = whole {
            tell(Happening::Downloaded(file));
        }
        if std::mem::replace(&mut downloading, writes) != writes {
            tell(Happening::Downloading(writes));
        }
    }
}

/// Seen by nobody, and still told of what Windows tells every window.
fn window() -> Option<HWND> {
    // SAFETY: A window of this thread, whose procedure lives with the program.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("VelunaHappenings");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            static LAST: Mutex<Option<(Happening, Instant)>> = Mutex::new(None);
            if LISTENS.load(Ordering::Relaxed)
                && let Some(copied) = copied(hwnd)
            {
                let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
                let again = last
                    .as_ref()
                    .is_some_and(|(before, at)| *before == copied && at.elapsed() < SAME);
                *last = Some((copied.clone(), Instant::now()));
                drop(last);
                if !again {
                    tell(copied);
                }
            }
            LRESULT(0)
        }
        WM_DEVICECHANGE => {
            // SAFETY: For these two Windows passes a header it owns.
            unsafe { drive(w.0 as u32, l.0) };
            LRESULT(1)
        }
        // SAFETY: The arguments Windows passed, handed on.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// # Safety
/// `about` is what came with `WM_DEVICECHANGE` of the kind `event`.
unsafe fn drive(event: u32, about: isize) {
    const ARRIVED: u32 = 0x8000;
    const GONE: u32 = 0x8004;
    const VOLUME: u32 = 2;
    #[repr(C)]
    struct Volume {
        size: u32,
        kind: u32,
        reserved: u32,
        letters: u32,
        flags: u16,
    }
    if !matches!(event, ARRIVED | GONE) || about == 0 {
        return;
    }
    // SAFETY: Every such message begins with the first three numbers; the
    // rest is read only of a volume.
    let letters = unsafe {
        let about = about as *const Volume;
        if (*about).kind != VOLUME || ((*about).size as usize) < 16 {
            return;
        }
        (*about).letters
    };
    let Some(letter) = (0..26u8).find(|bit| letters >> bit & 1 == 1) else {
        return;
    };
    let root = PathBuf::from(format!("{}:\\", char::from(b'A' + letter)));
    if event == GONE {
        tell(Happening::DriveGone(root));
        return;
    }
    let mut name = [0u16; 64];
    // SAFETY: The buffer lives for the call.
    let named = unsafe {
        GetVolumeInformationW(
            &HSTRING::from(root.as_path()),
            Some(&mut name),
            None,
            None,
            None,
            None,
        )
    };
    let length = name.iter().position(|c| *c == 0).unwrap_or(0);
    let name = if named.is_ok() { String::from_utf16_lossy(&name[..length]) } else { String::new() };
    tell(Happening::Drive(name, root));
}

/// What is on the clipboard, unless whoever put it there asks not to be
/// watched.
fn copied(owner: HWND) -> Option<Happening> {
    let has = |format: u32| {
        // SAFETY: Asks about a number.
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    };
    // SAFETY: Registers constant names.
    let private = unsafe {
        [
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
            RegisterClipboardFormatW(w!("Concealed")),
        ]
    };
    if private.into_iter().any(|format| format != 0 && has(format)) {
        return None;
    }
    let (text, files) = (has(u32::from(CF_UNICODETEXT.0)), has(u32::from(CF_HDROP.0)));
    if !text && !files {
        let picture = has(u32::from(CF_BITMAP.0)) || has(u32::from(CF_DIB.0));
        return picture.then_some(Happening::CopiedPicture);
    }
    // SAFETY: The clipboard is closed again; its memory is only read while it
    // is open and locked, within its size.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let read = if files {
            GetClipboardData(u32::from(CF_HDROP.0)).ok().and_then(|data| {
                let drop = HDROP(data.0);
                let count = DragQueryFileW(drop, u32::MAX, None) as usize;
                let mut name = [0u16; 1024];
                let length = DragQueryFileW(drop, 0, Some(&mut name)) as usize;
                let first = PathBuf::from(String::from_utf16_lossy(&name[..length]));
                let first = first.file_name()?.to_string_lossy().into_owned();
                (count > 0).then_some(Happening::CopiedFiles(first, count))
            })
        } else {
            GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok().and_then(|data| {
                let memory = HGLOBAL(data.0);
                // The beginning is enough, however long it is.
                let length = (GlobalSize(memory) / 2).min(4096);
                let start = GlobalLock(memory).cast::<u16>();
                if start.is_null() || length == 0 {
                    return None;
                }
                let text = std::slice::from_raw_parts(start, length);
                let end = text.iter().position(|&c| c == 0).unwrap_or(length);
                let text = String::from_utf16_lossy(&text[..end]);
                let _ = GlobalUnlock(memory);
                (!text.trim().is_empty()).then(|| Happening::Copied(words(&text)))
            })
        };
        let _ = CloseClipboard();
        read
    }
}

/// The first words of `text` in one line; nothing of what may be a password
/// or a key, which others in the room should not read off the screen.
fn words(text: &str) -> String {
    let line = text.split_whitespace().take(24).collect::<Vec<_>>().join(" ");
    if secret(&line) {
        return String::new();
    }
    if line.chars().count() <= WORDS {
        return line;
    }
    let cut: String = line.chars().take(WORDS).collect();
    format!("{}…", cut.trim_end())
}

fn secret(line: &str) -> bool {
    let length = line.chars().count();
    let any = |test: fn(char) -> bool| line.chars().any(test);
    let address = line.contains("://") || line.starts_with("www.") || line.contains('@') && line.contains('.');
    let path = line.contains('\\') || line.contains('/');
    // Keys of services that begin alike, digits in them or not.
    let named = ["sk-", "ghp_", "gho_", "github_pat_", "xox", "AKIA", "AIza", "hf_"]
        .iter()
        .any(|start| line.starts_with(start));
    if named && length >= 16 && !line.contains(' ') {
        return true;
    }
    !line.contains(' ')
        && (6..=512).contains(&length)
        && !address
        && !path
        && any(|c| c.is_ascii_digit())
        && any(char::is_alphabetic)
        && (length >= 20 || any(|c| c.is_ascii_punctuation() && !matches!(c, '.' | '-' | '_')) || any(char::is_uppercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_copied_is_told_in_a_line_and_secrets_are_not() {
        assert_eq!(words("  Salom,\n  dunyo  "), "Salom, dunyo");
        assert_eq!(words("https://example.com/a?b=1"), "https://example.com/a?b=1");
        assert_eq!(words("aziz@mail.uz"), "aziz@mail.uz");
        assert!(words(&"so‘z ".repeat(60)).ends_with('…'));
        assert!(words(&"so‘z ".repeat(60)).chars().count() <= WORDS + 1);
        for hidden in ["Parol123!", "xoxb-1a2b3c4d5e6f7g8h9i", "sk-abcdefghijklmnopqrst", "Qwerty12", "a8f5f167f44f4964e6c998dee827110c"] {
            assert_eq!(words(hidden), "", "{hidden}");
        }
        for shown in ["hisobot", "2026", "veluna-0.4.5", r"C:\Users\me\a1B.txt"] {
            assert_eq!(words(shown), shown);
        }
    }

    #[test]
    fn a_file_is_news_once_it_is_whole() {
        for part in ["a.zip.crdownload", "a.part", "Unconfirmed 1.crdownload", "x.tmp"] {
            assert!(unfinished(Path::new(part)), "{part}");
        }
        assert!(!unfinished(Path::new("a.zip")) && !unfinished(Path::new("README")));
        assert!(hidden(Path::new("desktop.ini")) && hidden(Path::new("~$hisobot.docx")));
        assert!(!hidden(Path::new("hisobot.docx")));
    }

    #[test]
    fn only_what_was_not_there_before_is_new() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!("veluna-news-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("old.txt"), "a")?;
        let mut watched = Folder::new(folder.clone()).ok_or_else(|| std::io::Error::other("no watch"))?;
        std::fs::write(folder.join("new.zip"), "b")?;
        let new = watched.look().ok_or_else(|| std::io::Error::other("gone"))?;
        assert_eq!(new, [folder.join("new.zip")]);
        assert_eq!(watched.look(), Some(Vec::new()));
        drop(watched);
        std::fs::remove_dir_all(&folder)
    }
}
