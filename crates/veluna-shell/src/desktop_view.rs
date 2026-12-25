//! What the desktop's menu does: how its icons are sorted and sized, new
//! files, and pasting. All of it is asked of Explorer's own desktop view (see
//! `desktop_icons`), on threads that may wait for it.

use std::{
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, PROPERTYKEY, WPARAM},
        Storage::EnhancedStorage::{
            PKEY_DateModified, PKEY_ItemNameDisplay, PKEY_ItemTypeText, PKEY_Size,
        },
        System::{Com::CoTaskMemFree, DataExchange::IsClipboardFormatAvailable},
        UI::{
            Shell::{
                Common::ITEMIDLIST, FOLDERID_Desktop, FVM_ICON, FWF_AUTOARRANGE, FWF_SNAPTOGRID,
                IFolderView2, ILFindLastID, ILGetSize, KF_FLAG_DEFAULT, SHCNE_CREATE, SHCNE_MKDIR,
                SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath,
                SHParseDisplayName, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN,
                SVSI_DESELECTOTHERS, SVSI_EDIT, SVSI_ENSUREVISIBLE, SVSI_POSITIONITEM,
            },
            WindowsAndMessaging::{
                GetParent, GetShellWindow, PostMessageW, SetForegroundWindow, WM_COMMAND,
                WM_CONTEXTMENU,
            },
        },
    },
    core::HSTRING,
};

use crate::desktop_icons::{Desktop, Mta, desktop_list};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Size,
    Kind,
    Modified,
}

impl Sort {
    const ALL: [Self; 4] = [Self::Name, Self::Size, Self::Kind, Self::Modified];

    fn key(self) -> PROPERTYKEY {
        match self {
            Self::Name => PKEY_ItemNameDisplay,
            Self::Size => PKEY_Size,
            Self::Kind => PKEY_ItemTypeText,
            Self::Modified => PKEY_DateModified,
        }
    }
}

/// How the desktop shows its icons now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub sort: Option<Sort>,
    /// The side of an icon, at 96 DPI.
    pub size: i32,
    pub arranged: bool,
    pub on_grid: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    Sort(Sort),
    IconSize(i32),
    Arrange(bool),
    Grid(bool),
    Refresh,
    /// A folder of this name at a place on screen, ready to be renamed.
    NewFolder(String, (i32, i32)),
    /// An empty text file, likewise.
    NewText(String, (i32, i32)),
    Paste,
    /// Windows' own menu.
    WindowsMenu((i32, i32)),
    /// For the selected icons; the place is where a menu would open.
    Items(ItemOrder, (i32, i32)),
}

/// What Explorer's own desktop does with its selected icons: it dims what is
/// cut, renames in place and can undo it all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemOrder {
    Cut,
    Copy,
    Rename,
    Link,
    Delete,
    Properties,
    WindowsMenu,
}

/// Asks Explorer, for a moment at most: a menu waits for the answer.
#[must_use]
pub fn state() -> State {
    let (send, receive) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("desktop view".into())
        .spawn(move || {
            let _com = Mta::enter();
            if let Some(desktop) = Desktop::open() {
                let _ = send.send(read(&desktop.view));
            }
        });
    receive
        .recv_timeout(Duration::from_millis(150))
        .unwrap_or_default()
}

fn read(view: &IFolderView2) -> State {
    let mut state = State::default();
    // SAFETY: Synchronous COM calls whose outputs live through them.
    unsafe {
        let mut mode = Default::default();
        let _ = view.GetViewModeAndIconSize(&mut mode, &mut state.size);
        let flags = view.GetCurrentFolderFlags().unwrap_or(0);
        state.arranged = flags & FWF_AUTOARRANGE.0 as u32 != 0;
        state.on_grid = flags & FWF_SNAPTOGRID.0 as u32 != 0;
        let mut columns = [SORTCOLUMN::default()];
        if view.GetSortColumnCount().is_ok_and(|count| count > 0)
            && view.GetSortColumns(&mut columns).is_ok()
        {
            state.sort = Sort::ALL
                .into_iter()
                .find(|sort| sort.key() == columns[0].propkey);
        }
    }
    state
}

/// Whether there are files to paste.
#[must_use]
pub fn can_paste() -> bool {
    const FILES: u32 = 15; // CF_HDROP
    // SAFETY: Read-only query.
    unsafe { IsClipboardFormatAvailable(FILES) }.is_ok()
}

/// The desktop's folder.
#[must_use]
pub fn folder() -> Option<PathBuf> {
    // SAFETY: The path is copied, then freed once.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let copy = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        copy
    }
}

/// Starts a task. Call it on the thread that has the foreground.
pub fn run(task: Task) {
    // Renaming, pasting and Windows' menu need the desktop in front.
    if !matches!(
        task,
        Task::Sort(_) | Task::IconSize(_) | Task::Arrange(_) | Task::Grid(_)
    ) {
        // SAFETY: The shell's window; refused harmlessly.
        let _ = unsafe { SetForegroundWindow(GetShellWindow()) };
    }
    let _ = thread::Builder::new()
        .name("desktop view".into())
        .spawn(move || {
            let _com = Mta::enter();
            if let Err(error) = perform(&task) {
                crate::log::line(&format!("desktop menu: {task:?}: {error}"));
            }
        });
}

/// Undocumented, and the same since Windows XP: what the desktop's own menu
/// sends its view. `the_desktops_orders_do_what_they_say` tries them out.
const LINK: usize = 0x7010;
const DELETE: usize = 0x7011;
const RENAME: usize = 0x7012;
const PROPERTIES: usize = 0x7013;
const CUT: usize = 0x7018;
const COPY: usize = 0x7019;
const PASTE: usize = 0x701A;
const REFRESH: usize = 0x7103;

fn perform(task: &Task) -> windows::core::Result<()> {
    let missing = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
    let list = desktop_list().ok_or_else(missing)?;
    // SAFETY: Read-only query, and messages posted to Explorer's own window.
    let host = unsafe { GetParent(list) }?;
    let order =
        |command| unsafe { PostMessageW(Some(host), WM_COMMAND, WPARAM(command), LPARAM(0)) };
    match task {
        Task::Paste => return order(PASTE),
        Task::Refresh => return order(REFRESH),
        Task::Items(what, at) => {
            return match what {
                ItemOrder::Cut => order(CUT),
                ItemOrder::Copy => order(COPY),
                ItemOrder::Rename => order(RENAME),
                ItemOrder::Link => order(LINK),
                ItemOrder::Delete => order(DELETE),
                ItemOrder::Properties => order(PROPERTIES),
                ItemOrder::WindowsMenu => windows_menu(host, list, *at),
            };
        }
        _ => {}
    }
    let desktop = Desktop::open().ok_or_else(missing)?;
    let view = &desktop.view;
    let flag = |flag: u32, on: bool| unsafe {
        view.SetCurrentFolderFlags(flag, if on { flag } else { 0 })
    };
    // SAFETY: Synchronous COM calls; their inputs live through them.
    unsafe {
        match task {
            Task::Sort(sort) => {
                let direction = if matches!(sort, Sort::Size | Sort::Modified) {
                    SORT_DESCENDING
                } else {
                    SORT_ASCENDING
                };
                view.SetSortColumns(&[SORTCOLUMN {
                    propkey: sort.key(),
                    direction,
                }])
            }
            Task::IconSize(size) => view.SetViewModeAndIconSize(FVM_ICON, *size),
            Task::Arrange(on) => flag(FWF_AUTOARRANGE.0 as u32, *on),
            Task::Grid(on) => flag(FWF_SNAPTOGRID.0 as u32, *on),
            Task::NewFolder(name, at) => create(&desktop, name, "", *at),
            Task::NewText(name, at) => create(&desktop, name, ".txt", *at),
            Task::WindowsMenu(at) => {
                // Nothing selected: the menu of the desktop, not of an icon.
                let _ = view.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32);
                windows_menu(host, list, *at)
            }
            Task::Paste | Task::Refresh | Task::Items(..) => Ok(()),
        }
    }
}

fn windows_menu(host: HWND, list: HWND, (x, y): (i32, i32)) -> windows::core::Result<()> {
    let at = (x & 0xFFFF) | (y & 0xFFFF) << 16;
    // SAFETY: What the list sends its host after a right-click.
    unsafe {
        PostMessageW(
            Some(host),
            WM_CONTEXTMENU,
            WPARAM(list.0 as usize),
            LPARAM(at as isize),
        )
    }
}

/// `name`, or the first "name (2)" that is free.
fn free_name(taken: impl Fn(&str) -> bool, name: &str, ending: &str) -> String {
    let mut candidate = format!("{name}{ending}");
    let mut number = 2;
    while taken(&candidate) {
        candidate = format!("{name} ({number}){ending}");
        number += 1;
    }
    candidate
}

fn create(
    desktop: &Desktop,
    name: &str,
    ending: &str,
    (x, y): (i32, i32),
) -> windows::core::Result<()> {
    let folder =
        folder().ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let path = folder.join(free_name(|name| folder.join(name).exists(), name, ending));
    let event = if ending.is_empty() {
        std::fs::create_dir(&path)?;
        SHCNE_MKDIR
    } else {
        // Never over a file that appeared meanwhile.
        std::fs::File::create_new(&path)?;
        SHCNE_CREATE
    };
    let path = HSTRING::from(path.as_os_str());
    // SAFETY: The path and the ID list live through each call; the list is
    // freed once.
    unsafe {
        SHChangeNotify(
            event,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            Some(path.as_ptr().cast()),
            None,
        );
        let mut full = std::ptr::null_mut::<ITEMIDLIST>();
        SHParseDisplayName(&path, None, &mut full, 0, None)?;
        let item = ILFindLastID(full).cast_const();
        let id = std::slice::from_raw_parts(item.cast::<u8>(), ILGetSize(Some(item)) as usize);
        // Explorer shows it a moment after it is made.
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            let mut shown = false;
            desktop.each_item(|other, _| {
                shown = other == id;
                shown
            });
            if shown || Instant::now() > until {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
        let at = desktop.screen_to_list(POINT { x, y });
        let result = desktop.view.SelectAndPositionItems(
            1,
            &item,
            Some(&at),
            (SVSI_EDIT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_POSITIONITEM.0)
                as u32,
        );
        CoTaskMemFree(Some(full.cast()));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_never_takes_a_name_in_use() {
        let taken = ["Yangi jild", "Yangi jild (2)", "Matn.txt"];
        let free = |name, ending| free_name(|name| taken.contains(&name), name, ending);
        assert_eq!(free("Yangi jild", ""), "Yangi jild (3)");
        assert_eq!(free("Matn", ".txt"), "Matn (2).txt");
        assert_eq!(free("Boshqa", ""), "Boshqa");
    }

    #[test]
    #[ignore = "Makes an empty folder on this desktop, and takes it away again"]
    fn a_new_folder_appears_on_the_desktop() {
        let _com = Mta::enter();
        let name = "Veluna sinov jildi";
        let path = folder().unwrap().join(name);
        assert!(!path.exists());
        let result = perform(&Task::NewFolder(name.into(), (900, 500)));
        let made = path.is_dir();
        // Only ever an empty folder.
        let removed = std::fs::remove_dir(&path);
        println!("{result:?}, made: {made}, removed: {removed:?}");
        assert!(result.is_ok() && made && removed.is_ok());
    }

    #[test]
    #[ignore = "Asks this desktop's Explorer; changes nothing"]
    fn the_desktop_says_how_it_shows_its_icons() {
        let started = Instant::now();
        let state = state();
        println!("{state:?} in {:?}; {:?}", started.elapsed(), folder());
        assert!(state.size >= 16);
    }
}
