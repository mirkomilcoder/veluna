//! What a right-click on desktop icons offers: the rows Explorer and other
//! programs (archivers, editors) have for them, as plain data, and running
//! one of them.
//!
//! Reading them loads other programs' shell extensions, so it belongs in a
//! helper process, never in the dock. What only the desktop's own view can do
//! well (rename in place, dimmed cut icons, undo) is asked of Explorer by
//! [`crate::desktop_view`].

use std::{
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            Com::CoTaskMemFree,
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        },
        UI::{
            Shell::{
                CMF_CANRENAME, CMF_ITEMMENU, CMIC_MASK_PTINVOKE,
                CMINVOKECOMMANDINFOEX, Common::ITEMIDLIST, GCS_VERBW,
                IContextMenu, IContextMenu2, IContextMenu3, IEnumIDList, IShellFolder, ILGetSize,
                SHBindToParent, SHCreateThreadRef, SHGetDesktopFolder, SHParseDisplayName,
                SHSetInstanceExplorer, SHSetThreadRef,
                SVGIO_SELECTION,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, DispatchMessageW,
                EnumThreadWindows, GMDI_USEDISABLED, GetMenuDefaultItem, GetMenuItemCount, GetMenuItemInfoW, HMENU, IsWindowVisible,
                MENUITEMINFOW, MFS_CHECKED, MFS_DEFAULT, MFS_DISABLED,
                MFT_SEPARATOR, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING,
                MIIM_SUBMENU, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW,
                QS_ALLINPUT, SW_SHOWNORMAL, TranslateMessage, WM_INITMENUPOPUP, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
    },
    core::{BOOL, HSTRING, IUnknown, Interface, PCSTR, PCWSTR, PSTR, PWSTR, w},
};

use crate::{desktop_icons::Desktop, icons};

/// A small picture beside a row, premultiplied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Row {
    Line,
    Item(Item),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// What [`Menu::run`] takes; 0 for a row that only opens `rows`.
    pub id: u32,
    /// The language-independent name some rows have, lowercase.
    pub verb: String,
    pub text: String,
    pub enabled: bool,
    pub checked: bool,
    /// What a double click does.
    pub default: bool,
    pub picture: Option<Picture>,
    pub rows: Vec<Row>,
}

/// `CMIC_MASK_UNICODE`, which the bindings leave out.
const CMIC_UNICODE: u32 = 0x4000;
const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;
/// Deeper menus than this are cut off: none are known.
const DEPTH: u32 = 3;

/// The menu of some items of one folder. For a thread with a single-threaded
/// apartment.
pub struct Menu {
    commands: IContextMenu,
    menu: HMENU,
    owner: HWND,
}

impl Menu {
    /// The menu of the icons selected on the desktop.
    #[must_use]
    pub fn of_desktop_selection() -> Option<Self> {
        let desktop = Desktop::open()?;
        // SAFETY: Synchronous COM calls; the ID lists are copied, then freed.
        unsafe {
            let items = desktop.view.Items::<IEnumIDList>(SVGIO_SELECTION).ok()?;
            let mut ids: Vec<Vec<u8>> = Vec::new();
            loop {
                let mut next = [std::ptr::null_mut::<ITEMIDLIST>()];
                if items.Next(&mut next, None).is_err() || next[0].is_null() {
                    break;
                }
                let size = ILGetSize(Some(next[0])) as usize;
                ids.push(std::slice::from_raw_parts(next[0].cast::<u8>(), size).to_vec());
                CoTaskMemFree(Some(next[0].cast()));
            }
            Self::of(&SHGetDesktopFolder().ok()?, &ids)
        }
    }

    /// The menu of one file or folder.
    #[must_use]
    pub fn of_path(path: &Path) -> Option<Self> {
        // SAFETY: `last` points into `full`, which is freed once after use.
        unsafe {
            let mut full = std::ptr::null_mut::<ITEMIDLIST>();
            SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut full, 0, None).ok()?;
            let mut last = std::ptr::null_mut::<ITEMIDLIST>();
            let menu = SHBindToParent::<IShellFolder>(full, Some(&mut last))
                .ok()
                .and_then(|folder| {
                    let size = ILGetSize(Some(last)) as usize;
                    let id = std::slice::from_raw_parts(last.cast::<u8>(), size).to_vec();
                    Self::of(&folder, &[id])
                });
            CoTaskMemFree(Some(full.cast()));
            menu
        }
    }

    /// What a double click does.
    #[must_use]
    pub fn default_id(&self) -> Option<u32> {
        // SAFETY: A live menu of this thread.
        let id = unsafe { GetMenuDefaultItem(self.menu, 0, GMDI_USEDISABLED) };
        (FIRST..=LAST).contains(&id).then_some(id)
    }

    fn of(folder: &IShellFolder, ids: &[Vec<u8>]) -> Option<Self> {
        if ids.is_empty() {
            return None;
        }
        let ids: Vec<*const ITEMIDLIST> = ids.iter().map(|id| id.as_ptr().cast()).collect();
        // SAFETY: The ID lists live through the calls; the window and the
        // menu are freed once, by `Drop`.
        unsafe {
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Veluna"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            let commands: IContextMenu = folder.GetUIObjectOf(owner, &ids, None).ok()?;
            let menu = CreatePopupMenu().ok()?;
            let this = Self {
                commands,
                menu,
                owner,
            };
            this.commands
                .QueryContextMenu(
                    menu,
                    0,
                    FIRST,
                    LAST,
                    CMF_CANRENAME | CMF_ITEMMENU,
                )
                .ok()
                .ok()?;
            Some(this)
        }
    }

    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        self.read(self.menu, 0)
    }

    fn read(&self, menu: HMENU, depth: u32) -> Vec<Row> {
        // SAFETY: A live menu of this thread.
        let count = unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
        let mut rows = Vec::new();
        for index in 0..count {
            match self.row(menu, index, depth) {
                // One line between groups, none at the ends.
                Some(Row::Line) if matches!(rows.last(), None | Some(Row::Line)) => {}
                Some(row) => rows.push(row),
                None => {}
            }
        }
        if matches!(rows.last(), Some(Row::Line)) {
            rows.pop();
        }
        rows
    }

    fn row(&self, menu: HMENU, index: u32, depth: u32) -> Option<Row> {
        let mut text = [0u16; 512];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU | MIIM_BITMAP,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: text.len() as u32,
            ..Default::default()
        };
        // SAFETY: The buffer and the structure live through the call.
        unsafe { GetMenuItemInfoW(menu, index, true, &raw mut info) }.ok()?;
        if info.fType.contains(MFT_SEPARATOR) {
            return Some(Row::Line);
        }
        let length = (info.cch as usize).min(text.len());
        let text = String::from_utf16_lossy(&text[..length]);
        // "Open\tCtrl+O": the key means nothing in this menu.
        let text = text.split('\t').next().unwrap_or("").trim().to_owned();
        if text.is_empty() {
            return None;
        }
        let mut item = Item {
            text,
            enabled: (info.fState.0 & MFS_DISABLED.0) == 0,
            checked: info.fState.contains(MFS_CHECKED),
            default: info.fState.contains(MFS_DEFAULT),
            // Handles 1 to 11 and -1 stand for pictures drawn by Windows or
            // by the owner. Real ones may be negative too.
            picture: (!(-1..=11).contains(&(info.hbmpItem.0 as isize)))
                .then(|| icons::bitmap_image(info.hbmpItem))
                .flatten()
                .map(|image| Picture {
                    width: image.width,
                    height: image.height,
                    bgra: image.bgra,
                }),
            ..Item::default()
        };
        if info.hSubMenu.is_invalid() {
            if !(FIRST..=LAST).contains(&info.wID) {
                return None;
            }
            item.id = info.wID;
            item.verb = self.verb(info.wID);
        } else {
            if depth >= DEPTH {
                return None;
            }
            self.fill(info.hSubMenu, index);
            item.rows = self.read(info.hSubMenu, depth + 1);
            if item.rows.is_empty() {
                return None;
            }
        }
        Some(Row::Item(item))
    }

    /// Menus of rows are filled in when they open.
    fn fill(&self, menu: HMENU, index: u32) {
        let (w, l) = (WPARAM(menu.0 as usize), LPARAM(index as isize));
        // SAFETY: What a window showing the menu passes on, with live handles.
        unsafe {
            if let Ok(commands) = self.commands.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                let _ = commands.HandleMenuMsg2(WM_INITMENUPOPUP, w, l, Some(&raw mut result));
            } else if let Ok(commands) = self.commands.cast::<IContextMenu2>() {
                let _ = commands.HandleMenuMsg(WM_INITMENUPOPUP, w, l);
            }
        }
    }

    fn verb(&self, id: u32) -> String {
        let mut name = [0u16; 128];
        // SAFETY: Writes at most the buffer's length, in UTF-16 as asked.
        let read = unsafe {
            self.commands.GetCommandString(
                (id - FIRST) as usize,
                GCS_VERBW,
                None,
                PSTR(name.as_mut_ptr().cast()),
                name.len() as u32 - 1,
            )
        };
        if read.is_err() {
            return String::new();
        }
        let length = name.iter().position(|&unit| unit == 0).unwrap_or(0);
        String::from_utf16_lossy(&name[..length]).to_lowercase()
    }

    /// Runs a row, and stays until what it started has let go of this thread.
    pub fn run(&self, id: u32, (x, y): (i32, i32)) -> windows::core::Result<()> {
        if !(FIRST..=LAST).contains(&id) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let folder = crate::desktop_view::folder().unwrap_or_default();
        let folder = HSTRING::from(folder.as_os_str());
        let mut held = 0i32;
        let started = Instant::now();
        // SAFETY: Every pointer lives through the call, `held` until nobody
        // counts in it any more; a small number stands for the row's name.
        let result = unsafe {
            let mut hold: Option<IUnknown> = None;
            if SHCreateThreadRef(&raw mut held, &raw mut hold).is_ok() {
                let _ = SHSetThreadRef(hold.as_ref());
                SHSetInstanceExplorer(hold.as_ref());
            }
            let offset = (id - FIRST) as usize;
            let command = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_UNICODE | CMIC_MASK_PTINVOKE,
                hwnd: self.owner,
                lpVerb: PCSTR(offset as *const u8),
                lpVerbW: PCWSTR(offset as *const u16),
                lpDirectoryW: PCWSTR(folder.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: POINT { x, y },
                ..Default::default()
            };
            let result = self.commands.InvokeCommand((&raw const command).cast());
            let _ = SHSetThreadRef(None);
            SHSetInstanceExplorer(None);
            result
        };
        // Copies, dialogs and what other programs' rows start may go on in
        // threads of this process.
        while started.elapsed() < Duration::from_secs(2)
            // SAFETY: Read again each time: other threads count in it.
            || unsafe { std::ptr::read_volatile(&raw const held) } > 0
            || shows_window()
        {
            pump();
        }
        result
    }
}

/// Hands this process's memory back until the next menu needs it.
pub fn rest() {
    // SAFETY: Asks Windows to trim this very process.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: Both are this value's own, freed once.
        unsafe {
            let _ = DestroyMenu(self.menu);
            let _ = DestroyWindow(self.owner);
        }
    }
}

fn pump() {
    // SAFETY: This thread's own messages.
    unsafe {
        MsgWaitForMultipleObjects(None, false, 150, QS_ALLINPUT);
        let mut message = MSG::default();
        while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// Whether this thread has a window on screen: a dialog of the row's.
fn shows_window() -> bool {
    unsafe extern "system" fn visible(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: A window from the enumeration, and the caller's `bool`.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                *(found.0 as *mut bool) = true;
            }
        }
        true.into()
    }
    let mut found = false;
    // SAFETY: `found` lives through the synchronous enumeration.
    unsafe {
        let _ = EnumThreadWindows(
            windows::Win32::System::Threading::GetCurrentThreadId(),
            Some(visible),
            LPARAM(&raw mut found as isize),
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    fn menu_of(path: &str) -> Menu {
        Menu::of_path(Path::new(path)).unwrap()
    }

    fn print(rows: &[Row], indent: usize) {
        for row in rows {
            match row {
                Row::Line => println!("{:indent$}---", ""),
                Row::Item(item) => {
                    println!(
                        "{:indent$}{} [{}] {}{}{}",
                        "",
                        item.text,
                        item.verb,
                        item.id,
                        if item.picture.is_some() { " rasm" } else { "" },
                        if item.default { " asosiy" } else { "" }
                    );
                    print(&item.rows, indent + 4);
                }
            }
        }
    }

    #[test]
    #[ignore = "Loads this computer's shell extensions; changes nothing"]
    fn a_file_a_folder_and_a_program_have_menus() {
        // SAFETY: Test-only, for the life of the thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let folder = std::env::temp_dir().join("veluna-menyu-sinovi");
        std::fs::create_dir_all(folder.join("Jild")).unwrap();
        std::fs::write(folder.join("Matn.txt"), "salom").unwrap();
        for name in ["Matn.txt", "Jild"] {
            let started = Instant::now();
            let menu = menu_of(&folder.join(name).to_string_lossy());
            let queried = started.elapsed();
            let rows = menu.rows();
            println!("== {name}: {queried:?}, jami {:?}", started.elapsed());
            print(&rows, 0);
            assert!(rows.iter().any(|row| matches!(row, Row::Item(item) if item.verb == "properties")));
        }
        let started = Instant::now();
        let rows = menu_of("C:\\Windows\\notepad.exe").rows();
        println!("== notepad.exe: {:?}", started.elapsed());
        print(&rows, 0);
        for name in ["Matn.txt", "Jild", "Matn.txt"] {
            let started = Instant::now();
            let menu = menu_of(&folder.join(name).to_string_lossy());
            let queried = started.elapsed();
            let count = menu.rows().len();
            println!("== yana {name}: {queried:?}, jami {:?}, {count} qator", started.elapsed());
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore = "Runs a script of its own, which leaves one file in a scratch folder"]
    fn a_chosen_row_does_what_it_says() {
        // SAFETY: Test-only, for the life of the thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let folder = std::env::temp_dir().join("veluna menyu sinovi 2");
        std::fs::create_dir_all(&folder).unwrap();
        let (script, mark) = (folder.join("ishla.cmd"), folder.join("ishladi.txt"));
        std::fs::write(&script, "@echo ha> \"%~dp0ishladi.txt\"\r\n").unwrap();
        let menu = Menu::of_path(&script).unwrap();
        let _ = menu.rows();
        let result = menu.run(menu.default_id().unwrap(), (0, 0));
        let done = mark.exists();
        std::fs::remove_dir_all(folder).unwrap();
        assert!(result.is_ok() && done, "{result:?} {done}");
    }
}
