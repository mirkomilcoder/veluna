//! What the chat can do on the PC, and all of it: look at the window behind
//! it (or at the whole screen), and put text where the user was writing.
//!
//! It never presses Enter, never clicks and never runs anything, so what an
//! AI wrote waits in the field until the user sends it.

use std::{mem::size_of, path::PathBuf, thread::sleep, time::Duration};

use serde::Serialize;
use veluna_shell::{icons::IconImage, launcher, screen, system, tracker};
use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, POINT, RECT},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
                GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::{
            Accessibility::{CUIAutomation8, IUIAutomation2},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
                SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
            },
            WindowsAndMessaging::{
                GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW,
                GetWindowThreadProcessId, SetForegroundWindow, SetWindowDisplayAffinity,
                WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_TOPMOST,
            },
        },
    },
    core::w,
};

/// The longest text written at once.
const LONGEST: usize = 20_000;
/// The longer side of a picture: more only costs time, no AI reads finer.
const SIDE: u32 = 1568;

/// Why something was not done; the window has the words for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Barrier {
    /// No window is open behind the chat.
    Nowhere,
    /// The window belongs to an administrator's program.
    Admin,
    /// A terminal: text there can become a command.
    Terminal,
    /// The cursor is in a password field.
    Password,
    /// There is nothing to write, or too much.
    Text,
    Failed,
}

impl Barrier {
    /// For the AI.
    pub const fn words(self) -> &'static str {
        match self {
            Self::Nowhere => "No window is open behind the chat. Ask the user to open one.",
            Self::Admin => "That window runs as administrator; Veluna does not write there.",
            Self::Terminal => {
                "That is a terminal; Veluna does not write there. Give the text here."
            }
            Self::Password => "The cursor is in a password field; Veluna does not write there.",
            Self::Text => "The text is empty or longer than 20000 characters.",
            Self::Failed => "Windows did not let it happen.",
        }
    }
}

/// The window the user had before the chat.
#[derive(Clone, Debug)]
pub struct Place {
    window: isize,
    pub name: String,
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut _)
}

/// The topmost window behind the chat; one pinned over everything, such as a
/// small video, only when there is no other.
pub fn place(chat: isize) -> Result<Place, Barrier> {
    let open: Vec<isize> = tracker::WindowTracker::default()
        .list()
        .into_iter()
        .filter(|window| window.hwnd != chat && !window.minimized)
        .map(|window| window.hwnd)
        .collect();
    let pinned = |window: isize| {
        // SAFETY: A read-only query on a window handle.
        let style = unsafe { GetWindowLongPtrW(handle(window), GWL_EXSTYLE) };
        style as u32 & WS_EX_TOPMOST.0 != 0
    };
    let window = open
        .iter()
        .copied()
        .find(|&window| !pinned(window))
        .or_else(|| open.first().copied())
        .ok_or(Barrier::Nowhere)?;
    let title = tracker::title(window);
    let name = match title.trim() {
        "" => std::path::Path::new(&tracker::process_image(process(window)).unwrap_or_default())
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        title => title.to_owned(),
    };
    Ok(Place { window, name })
}

fn process(window: isize) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` is a valid output.
    unsafe { GetWindowThreadProcessId(handle(window), Some(&mut pid)) };
    pid
}

// ---- Looking ----

/// Leaves the chat out of a picture; it stays on screen.
struct Aside(HWND);

impl Aside {
    fn step(chat: isize) -> Self {
        let chat = handle(chat);
        // SAFETY: The chat is a window of this process.
        if unsafe { SetWindowDisplayAffinity(chat, WDA_EXCLUDEFROMCAPTURE) }.is_ok() {
            // Until the screen has been drawn without it.
            sleep(Duration::from_millis(90));
        }
        Self(chat)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        // SAFETY: As above.
        let _ = unsafe { SetWindowDisplayAffinity(self.0, WDA_NONE) };
    }
}

/// A PNG of the window, or of the whole screen it is on.
pub fn look(chat: isize, place: &Place, whole: bool) -> Result<Vec<u8>, Barrier> {
    let window = tracker::visible_rect(place.window).ok_or(Barrier::Nowhere)?;
    let center = POINT {
        x: i32::midpoint(window.left, window.right),
        y: i32::midpoint(window.top, window.bottom),
    };
    let screen = system::monitor_at(center).ok_or(Barrier::Failed)?.screen;
    let rect = if whole { screen } else { meet(window, screen) };
    let picture = {
        let _aside = Aside::step(chat);
        screen::capture(rect).ok_or(Barrier::Failed)?
    };
    screen::release_capture_cache();
    png(&shrink(picture, SIDE)).ok_or(Barrier::Failed)
}

fn meet(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    }
}

/// Averages the picture down until its longer side is at most `side`.
fn shrink(image: IconImage, side: u32) -> IconImage {
    let longer = image.width.max(image.height);
    if longer <= side || longer == 0 {
        return image;
    }
    let scaled =
        |length: u32| (u64::from(length) * u64::from(side) / u64::from(longer)).max(1) as u32;
    let (width, height) = (scaled(image.width), scaled(image.height));
    let span = |at: u32, to: u32, from: u32| {
        let start = (u64::from(at) * u64::from(from) / u64::from(to)) as usize;
        let end = (u64::from(at + 1) * u64::from(from)).div_ceil(u64::from(to)) as usize;
        start..end.min(from as usize)
    };
    let row = image.width as usize * 4;
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let rows = span(y, height, image.height);
        for x in 0..width {
            let columns = span(x, width, image.width);
            let mut sum = [0u32; 3];
            for line in rows.clone() {
                for pixel in image.bgra
                    [line * row + columns.start * 4..line * row + columns.end * 4]
                    .chunks_exact(4)
                {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*value);
                    }
                }
            }
            let count = (rows.len() * columns.len()).max(1) as u32;
            bgra.extend(sum.map(|sum| (sum / count) as u8));
            bgra.push(255);
        }
    }
    IconImage {
        width,
        height,
        bgra,
    }
}

fn png(image: &IconImage) -> Option<Vec<u8>> {
    let rgb: Vec<u8> = image
        .bgra
        .chunks_exact(4)
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&rgb).ok()?;
    Some(bytes)
}

/// Keeps a picture the user took for the message being written, and clears
/// away yesterday's.
pub fn keep(picture: &[u8]) -> Result<PathBuf, Barrier> {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    let folder = super::folder().ok_or(Barrier::Failed)?.join("ekran");
    std::fs::create_dir_all(&folder).map_err(|_| Barrier::Failed)?;
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let stale = old
            .metadata()
            .and_then(|state| state.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > DAY));
        if stale {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let path = folder.join(format!("ekran-{}.png", veluna_buddy::link::now_ms()));
    std::fs::write(&path, picture).map_err(|_| Barrier::Failed)?;
    Ok(path)
}

// ---- Writing ----

/// The text as it will be written: no control characters, and none of the
/// invisible ones that make a text read differently from what it is.
pub fn clean(text: &str) -> Result<String, Barrier> {
    let text: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|&c| {
            matches!(c, '\n' | '\t')
                || !(c.is_control()
                    || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .collect();
    if text.trim().is_empty() || text.chars().count() > LONGEST {
        return Err(Barrier::Text);
    }
    Ok(text)
}

fn terminal(class: &str) -> bool {
    matches!(
        class,
        "ConsoleWindowClass"
            | "PseudoConsoleWindow"
            | "CASCADIA_HOSTING_WINDOW_CLASS"
            | "mintty"
            | "VirtualConsoleClass"
            | "PuTTY"
            | "org.wezfurlong.wezterm"
            | "Alacritty"
    )
}

/// Puts `text` (see [`clean`]) where the cursor of that window is.
///
/// It is pasted, not typed: outside a text field a paste does nothing, while
/// typed letters would press the app's shortcuts. What the user had copied
/// comes back afterwards.
pub fn write(chat: isize, place: &Place, text: &str) -> Result<(), Barrier> {
    let window = handle(place.window);
    let mut class = [0u16; 128];
    // SAFETY: The buffer lives for the call, which returns the length written.
    let length = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    if length == 0 {
        return Err(Barrier::Nowhere);
    }
    if terminal(&String::from_utf16_lossy(&class[..length])) {
        return Err(Barrier::Terminal);
    }
    if launcher::process_is_elevated(process(place.window)) {
        return Err(Barrier::Admin);
    }
    // SAFETY: Plain window and key-state calls.
    unsafe {
        let _ = SetForegroundWindow(window);
        wait(|| GetForegroundWindow() == window)?;
        // Keys still held would turn the paste into another shortcut.
        wait(|| {
            [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .all(|key| GetAsyncKeyState(i32::from(key.0)) >= 0)
        })?;
    }
    // Until the window has given the focus back to its field.
    sleep(Duration::from_millis(120));
    if in_password() {
        return Err(Barrier::Password);
    }
    let owner = handle(chat);
    let before = Copied::take(owner)?;
    let text: Vec<u8> = text
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    const UNICODE_TEXT: u32 = 13;
    let ours = Copied(vec![(UNICODE_TEXT, text)]);
    if let Err(barrier) = ours.put(owner) {
        let _ = before.put(owner);
        return Err(barrier);
    }
    // SAFETY: Read-only.
    let number = unsafe { GetClipboardSequenceNumber() };
    // SAFETY: Read-only. Another window may have come in between.
    let pasted = unsafe { GetForegroundWindow() } == window && paste();
    if pasted {
        // Slow apps read the clipboard some time after the keys.
        sleep(Duration::from_millis(800));
    }
    // SAFETY: Read-only. Something newer than ours is not to be undone.
    if unsafe { GetClipboardSequenceNumber() } == number {
        let _ = before.put(owner);
    }
    if pasted { Ok(()) } else { Err(Barrier::Failed) }
}

fn wait(mut done: impl FnMut() -> bool) -> Result<(), Barrier> {
    for _ in 0..50 {
        if done() {
            return Ok(());
        }
        sleep(Duration::from_millis(20));
    }
    Err(Barrier::Failed)
}

fn paste() -> bool {
    let key = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let keys = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    // SAFETY: The array lives for the call.
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) == keys.len() as u32 }
}

/// Whether the cursor is in a password field, as far as the app says.
fn in_password() -> bool {
    // SAFETY: COM is left again only where it was entered here; the interface
    // is dropped before.
    unsafe {
        let entered = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let password = (|| {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            // An app that hangs is not waited for.
            let _ = automation.SetConnectionTimeout(700);
            let _ = automation.SetTransactionTimeout(700);
            let field = automation.GetFocusedElement().ok()?;
            Some(field.CurrentIsPassword().ok()?.as_bool())
        })();
        if entered {
            CoUninitialize();
        }
        password.unwrap_or(false)
    }
}

/// What is on the clipboard, by format.
struct Copied(Vec<(u32, Vec<u8>)>);

/// An open clipboard; closes itself.
struct Board;

impl Board {
    fn open(owner: HWND) -> Result<Self, Barrier> {
        for _ in 0..15 {
            // SAFETY: Closed on drop.
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Self);
            }
            // Another app has it for a moment.
            sleep(Duration::from_millis(20));
        }
        Err(Barrier::Failed)
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        // SAFETY: This is only made while the clipboard is open.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Formats whose data is a plain piece of memory. Of the others Windows makes
/// most again by itself (a bitmap from its CF_DIB).
const fn is_memory(format: u32) -> bool {
    !matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8e | 0x200..=0x3ff)
}

impl Copied {
    fn take(owner: HWND) -> Result<Self, Barrier> {
        const MOST: usize = 64 * 1024 * 1024;
        let _board = Board::open(owner)?;
        let mut all = Vec::new();
        let mut total = 0;
        // SAFETY: Memory is read only while locked, within its size.
        unsafe {
            let mut format = EnumClipboardFormats(0);
            while format != 0 {
                if is_memory(format)
                    && let Ok(data) = GetClipboardData(format)
                {
                    let memory = HGLOBAL(data.0);
                    let size = GlobalSize(memory);
                    let start = GlobalLock(memory).cast::<u8>();
                    if !start.is_null() {
                        total += size;
                        if total <= MOST {
                            all.push((format, std::slice::from_raw_parts(start, size).to_vec()));
                        }
                        let _ = GlobalUnlock(memory);
                    }
                }
                format = EnumClipboardFormats(format);
            }
        }
        if total > MOST {
            // It could not be given back: better not to write at all.
            return Err(Barrier::Failed);
        }
        Ok(Self(all))
    }

    /// Clipboard histories are asked to leave it out: neither the text on its
    /// way nor what comes back is something the user copied just now.
    fn put(&self, owner: HWND) -> Result<(), Barrier> {
        let _board = Board::open(owner)?;
        // SAFETY: The clipboard is open; names are constant strings.
        let quiet = unsafe {
            EmptyClipboard().map_err(|_| Barrier::Failed)?;
            [
                w!("ExcludeClipboardContentFromMonitorProcessing"),
                w!("CanIncludeInClipboardHistory"),
                w!("CanUploadToCloudClipboard"),
            ]
            .map(|name| RegisterClipboardFormatW(name))
        };
        let mut done = Ok(());
        for (format, bytes) in &self.0 {
            if !set(*format, bytes) {
                done = Err(Barrier::Failed);
            }
        }
        if !self.0.is_empty() {
            for format in quiet {
                if format != 0 && !self.0.iter().any(|(known, _)| *known == format) {
                    set(format, &0u32.to_le_bytes());
                }
            }
        }
        done
    }
}

/// Adds one format to the open clipboard.
fn set(format: u32, bytes: &[u8]) -> bool {
    // SAFETY: The memory is as long as the bytes; Windows owns it once the
    // clipboard takes it, and it is freed here otherwise.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        let _ = GlobalUnlock(memory);
        if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_written_as_it_reads() {
        assert_eq!(
            clean("Salom\r\n\tdunyo\u{7}\u{202e}!"),
            Ok("Salom\n\tdunyo!".into())
        );
        assert_eq!(clean(" \n"), Err(Barrier::Text));
        assert_eq!(clean(&"a".repeat(LONGEST + 1)), Err(Barrier::Text));
    }

    #[test]
    fn a_picture_gets_smaller_and_keeps_its_colours() {
        let image = |width: u32, height: u32| IconImage {
            width,
            height,
            bgra: [10, 20, 30, 0].repeat((width * height) as usize),
        };
        let small = shrink(image(400, 100), 150);
        assert_eq!((small.width, small.height), (150, 37));
        assert_eq!(small.bgra.len(), 150 * 37 * 4);
        assert!(
            small
                .bgra
                .chunks_exact(4)
                .all(|pixel| pixel == [10, 20, 30, 255])
        );
        assert_eq!(shrink(image(40, 10), 150).width, 40);
        assert!(png(&small).is_some_and(|bytes| bytes.starts_with(b"\x89PNG")));
    }

    #[test]
    fn terminals_are_known() {
        assert!(terminal("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(!terminal("Notepad"));
        assert!(is_memory(13) && is_memory(0xc123) && !is_memory(2));
    }
}
