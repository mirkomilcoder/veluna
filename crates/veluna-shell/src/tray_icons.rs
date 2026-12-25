//! The notification area's hidden icons, read from Explorer's own list so the
//! dock can show them in a panel of its own. Clicks go back through that
//! list, so every program gets exactly what it expects from the taskbar.
//!
//! Newer builds of Windows 11 draw the list differently and have no such
//! window: `hidden` is then `None`, and Windows' flyout is used.

use std::{ffi::c_void, time::Duration};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WPARAM},
        System::{
            Diagnostics::Debug::ReadProcessMemory,
            Memory::{
                MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx,
                VirtualFreeEx,
            },
            Threading::{
                OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
            },
        },
        UI::WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, FindWindowExW, FindWindowW,
            GetWindowThreadProcessId, HICON, IsWindow, PostMessageW, SMTO_ABORTIFHUNG,
            SendMessageTimeoutW, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
            WM_RBUTTONDOWN, WM_RBUTTONUP, WM_USER,
        },
    },
    core::w,
};

use crate::icons::{IconImage, icon_image};

const TB_GETBUTTON: u32 = WM_USER + 23;
const TB_BUTTONCOUNT: u32 = WM_USER + 24;
const TB_GETITEMRECT: u32 = WM_USER + 29;
const TB_GETBUTTONTEXTW: u32 = WM_USER + 75;
const TBSTATE_HIDDEN: u8 = 0x08;
/// Explorer's list never comes near this.
const MOST: usize = 64;
const TEXT: usize = 256;

/// `TBBUTTON` as a 64-bit Explorer lays it out.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Button {
    image: i32,
    command: i32,
    state: u8,
    style: u8,
    reserved: [u8; 6],
    data: usize,
    text: isize,
}

/// The start of what Explorer keeps for each icon.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Entry {
    owner: usize,
    id: u32,
    message: u32,
    reserved: [u32; 2],
    icon: usize,
}

#[derive(Clone)]
pub struct TrayIcon {
    pub name: String,
    pub image: IconImage,
    list: isize,
    command: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Left,
    Double,
    Right,
}

/// A page of Explorer's memory that its list writes its answers to.
struct Shared {
    process: HANDLE,
    page: *mut c_void,
    list: HWND,
}

impl Shared {
    fn open(list: HWND) -> Option<Self> {
        let mut id = 0;
        // SAFETY: Explorer runs as the same user; what is opened and
        // allocated here is released in `drop`.
        unsafe {
            GetWindowThreadProcessId(list, Some(&raw mut id));
            let process = OpenProcess(
                PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
                false,
                id,
            )
            .ok()?;
            let page = VirtualAllocEx(process, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            let shared = Self { process, page, list };
            (!page.is_null()).then_some(shared)
        }
    }

    fn ask(&self, message: u32, first: usize) -> Option<usize> {
        ask(self.list, message, first, self.page as isize)
    }

    fn read<T: Copy + Default>(&self, from: *const c_void) -> Option<T> {
        let mut value = T::default();
        // SAFETY: Reads plain bytes into a value of that size; the types
        // used here hold only integers.
        unsafe {
            ReadProcessMemory(
                self.process,
                from,
                (&raw mut value).cast(),
                size_of::<T>(),
                None,
            )
        }
        .ok()?;
        Some(value)
    }

    fn text(&self, command: i32) -> String {
        let Some(length) = self
            .ask(TB_GETBUTTONTEXTW, command as usize)
            .filter(|length| (1..=TEXT).contains(length))
        else {
            return String::new();
        };
        let mut units = [0u16; TEXT];
        // SAFETY: The page is larger than the text it is asked for.
        let read = unsafe {
            ReadProcessMemory(
                self.process,
                self.page,
                units.as_mut_ptr().cast(),
                length * 2,
                None,
            )
        };
        if read.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&units[..length])
            .split('\0')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: Releases what `open` made.
        unsafe {
            if !self.page.is_null() {
                let _ = VirtualFreeEx(self.process, self.page, 0, MEM_RELEASE);
            }
            let _ = CloseHandle(self.process);
        }
    }
}

/// Asks Explorer's list something, without waiting for a hung Explorer.
fn ask(list: HWND, message: u32, first: usize, second: isize) -> Option<usize> {
    let mut answer = 0;
    // SAFETY: Messages of the list control; pointers in them are Explorer's.
    let sent = unsafe {
        SendMessageTimeoutW(
            list,
            message,
            WPARAM(first),
            LPARAM(second),
            SMTO_ABORTIFHUNG,
            250,
            Some(&raw mut answer),
        )
    };
    (sent.0 != 0).then_some(answer)
}

fn list() -> Option<HWND> {
    // SAFETY: Lookups by class.
    unsafe {
        let overflow = FindWindowW(w!("NotifyIconOverflowWindow"), None).ok()?;
        FindWindowExW(Some(overflow), None, w!("ToolbarWindow32"), None).ok()
    }
}

/// Whether this Windows keeps the icons in a list that can be read.
#[must_use]
pub fn readable() -> bool {
    list().is_some()
}

/// The hidden icons in Explorer's order; `None` where Windows keeps them in
/// another way.
pub fn hidden() -> Option<Vec<TrayIcon>> {
    let list = list()?;
    let count = ask(list, TB_BUTTONCOUNT, 0, 0)?.min(MOST);
    if count == 0 {
        return Some(Vec::new());
    }
    let shared = Shared::open(list)?;
    let mut icons = Vec::with_capacity(count);
    for index in 0..count {
        if shared.ask(TB_GETBUTTON, index) != Some(1) {
            continue;
        }
        let Some(button) = shared.read::<Button>(shared.page) else {
            continue;
        };
        if button.state & TBSTATE_HIDDEN != 0 || button.data == 0 {
            continue;
        }
        let Some(entry) = shared.read::<Entry>(button.data as *const c_void) else {
            continue;
        };
        // A program that ended without taking its icon away.
        // SAFETY: Read-only check of a handle value.
        if !unsafe { IsWindow(Some(HWND(entry.owner as *mut c_void))) }.as_bool() {
            continue;
        }
        let Some(image) = icon_image(HICON(entry.icon as *mut c_void)) else {
            continue;
        };
        icons.push(TrayIcon {
            name: shared.text(button.command),
            image,
            list: list.0 as isize,
            command: button.command,
        });
    }
    Some(icons)
}

impl TrayIcon {
    /// Clicks the icon in Explorer's list, `after` a moment, so the menu it
    /// opens is not closed by our own panel going away.
    pub fn click(&self, click: Click, after: Duration) {
        let (list, command) = (self.list, self.command);
        // SAFETY: We hold the last click: the program may come forward.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        std::thread::spawn(move || {
            std::thread::sleep(after);
            let list = HWND(list as *mut c_void);
            let Some(area) = place(list, command) else {
                return;
            };
            let x = (area.left + area.right) / 2;
            let y = (area.top + area.bottom) / 2;
            let at = LPARAM(((y as u16 as isize) << 16) | x as u16 as isize);
            let messages: &[(u32, usize)] = match click {
                Click::Left => &[(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)],
                Click::Double => &[(WM_LBUTTONDBLCLK, 1), (WM_LBUTTONUP, 0)],
                Click::Right => &[(WM_RBUTTONDOWN, 2), (WM_RBUTTONUP, 0)],
            };
            // SAFETY: Mouse messages for Explorer's own list.
            unsafe {
                let _ = PostMessageW(Some(list), WM_MOUSEMOVE, WPARAM(0), at);
                for (message, keys) in messages {
                    let _ = PostMessageW(Some(list), *message, WPARAM(*keys), at);
                }
            }
        });
    }
}

/// Where an icon is in the list now: others may have come and gone.
fn place(list: HWND, command: i32) -> Option<RECT> {
    let shared = Shared::open(list)?;
    let count = ask(list, TB_BUTTONCOUNT, 0, 0)?.min(MOST);
    for index in 0..count {
        if shared.ask(TB_GETBUTTON, index) == Some(1)
            && shared.read::<Button>(shared.page)?.command == command
            && shared.ask(TB_GETITEMRECT, index) == Some(1)
        {
            let [left, top, right, bottom] = shared.read::<[i32; 4]>(shared.page)?;
            return Some(RECT { left, top, right, bottom });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    /// `cargo test -p veluna-shell tray_icons -- --ignored --nocapture`
    #[test]
    #[ignore = "Reads this PC's notification area"]
    fn reads_the_hidden_icons() {
        let icons = super::hidden().expect("no classic list on this Windows");
        for icon in &icons {
            println!("{:?} {}x{}", icon.name, icon.image.width, icon.image.height);
        }
        assert!(!icons.is_empty());
    }
}
