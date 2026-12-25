//! The genie's minimize hook (issue #249): a `WH_CBT` hook procedure that the
//! dock installs for the whole desktop while the genie is on.
//!
//! With the genie on, a window's own minimize animation is off, so it
//! vanishes the instant it minimizes, and every other notice of a minimize
//! (`EVENT_SYSTEM_MINIMIZESTART`, the shell hook) comes after that. Until the
//! dock's stand-in shows, the desktop shows: a flash. `HCBT_MINMAX` is the one
//! notice that comes first, inside `ShowWindow` in the minimizing program and
//! before the window is hidden, which is why this runs there.
//!
//! It only asks the dock and waits for its answer, at most
//! [`TIMEOUT_MS`]: the dock puts the stand-in up, waits for it to reach the
//! screen and returns, and only then does Windows hide the window.
//!
//! Windows loads this DLL into every 64-bit program on the desktop that it
//! may (not into elevated ones); for 32-bit programs it calls the procedure
//! in the dock instead, on the thread that installed it. It must never panic:
//! a panic would end the program it runs in. So it allocates nothing and
//! calls nothing that can fail but Win32, whose errors it ignores.
//!
//! Games are left out (#306): many run an anti-cheat that unloads modules
//! the game did not load itself, and Windows, which still counts the hook as
//! loaded there, then calls into a module that is gone and crashes the game
//! as it closes its windows. `DllMain` refuses to load into a program
//! installed by a game launcher, and Windows does not load a hook module
//! that refuses. Their minimizes still fly, from the minimize event.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicI32, AtomicU32, Ordering},
};

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        System::{LibraryLoader::GetModuleFileNameW, Threading::GetCurrentThreadId},
        UI::Controls::{LIST_VIEW_ITEM_STATE_FLAGS, LVHITTESTINFO, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_GETITEMSTATE, LVM_HITTEST, LVM_SETITEMSTATE},
        UI::Input::KeyboardAndMouse::{GetKeyState, VK_RBUTTON, VK_SHIFT},
        UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, CallNextHookEx, FindWindowW, GA_ROOT, GetAncestor,
            GetClassNameW, GetParent, GetSystemMetrics, GetWindowThreadProcessId, HC_ACTION, HCBT_MINMAX,
            IsHungAppWindow, IsIconic, IsWindowVisible, MOUSEHOOKSTRUCT, PostMessageW,
            RegisterWindowMessageW, SM_CXDRAG, SM_CYDRAG, SMTO_ABORTIFHUNG, SMTO_NORMAL, SW_FORCEMINIMIZE, SW_MINIMIZE,
            SW_SHOWMINIMIZED, SW_SHOWMINNOACTIVE, SendMessageTimeoutW, SendMessageW,
            WM_MOUSEMOVE, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
        },
    },
    core::{BOOL, PCWSTR, w},
};

/// The folders game launchers install games into (Steam, Epic, Riot, Xbox,
/// EA, Ubisoft, GOG, Rockstar), lowercase.
const GAME_FOLDERS: [&str; 8] = [
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\xboxgames\",
    r"\ea games\",
    r"\ubisoft game launcher\games\",
    r"\gog galaxy\games\",
    r"\rockstar games\",
];

/// The dock's control window: `veluna_shell::dock_link::DOCK_WINDOW_CLASS`.
const DOCK_WINDOW_CLASS: PCWSTR = w!("VelunaWindow");
/// The message the dock waits for: `veluna::minimize_hook::MESSAGE`.
const PRE_MINIMIZE: PCWSTR = w!("Veluna.PreMinimize");
/// The longest a minimize waits for the dock. A busy dock gives up the
/// stand-in, never the minimize; a hung one is skipped at once.
const TIMEOUT_MS: u32 = 150;

/// Loads into every program but games: see the module notes.
///
/// # Safety
///
/// Called by the loader, under its lock: it reads the program's path and
/// nothing else.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(_: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    const DLL_PROCESS_ATTACH: u32 = 1;
    if reason != DLL_PROCESS_ATTACH {
        return true.into();
    }
    let mut path = [0u16; 1024];
    // SAFETY: Writes at most the buffer's length; `None` is this program.
    let length = unsafe { GetModuleFileNameW(None, &mut path) } as usize;
    (!is_game(&path[..length.min(path.len())])).into()
}

/// Whether `path` (a program's, UTF-16) is inside a game launcher's library.
fn is_game(path: &[u16]) -> bool {
    GAME_FOLDERS.iter().any(|folder| {
        let folder = folder.as_bytes();
        path.windows(folder.len()).any(|part| {
            part.iter()
                .zip(folder)
                .all(|(&unit, &byte)| lowercase(unit) == u16::from(byte))
        })
    })
}

fn lowercase(unit: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

/// The `WH_CBT` hook procedure.
///
/// # Safety
///
/// Called by Windows as a hook procedure, with the arguments it documents.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn veluna_cbt_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // `lParam`'s low word is the `SW_` command, `wParam` the window.
    if u32::try_from(code) == Ok(HCBT_MINMAX) && minimizes((l.0 & 0xFFFF) as i32) {
        // SAFETY: A window handle from Windows; every call tolerates a stale one.
        unsafe { tell_dock(HWND(w.0 as *mut _)) };
    }
    // SAFETY: Passes the call on unchanged.
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn minimizes(command: i32) -> bool {
    [
        SW_MINIMIZE,
        SW_SHOWMINIMIZED,
        SW_SHOWMINNOACTIVE,
        SW_FORCEMINIMIZE,
    ]
    .iter()
    .any(|minimize| minimize.0 == command)
}

/// Waits while the dock puts up `window`'s stand-in.
unsafe fn tell_dock(window: HWND) {
    // SAFETY: Read-only window queries and one bounded message.
    unsafe {
        // Only an app window on screen can flash.
        if GetAncestor(window, GA_ROOT) != window
            || IsIconic(window).as_bool()
            || !IsWindowVisible(window).as_bool()
        {
            return;
        }
        let Ok(dock) = FindWindowW(DOCK_WINDOW_CLASS, PCWSTR::null()) else {
            return;
        };
        let (mut dock_process, mut process) = (0, 0);
        GetWindowThreadProcessId(dock, Some(&raw mut dock_process));
        GetWindowThreadProcessId(window, Some(&raw mut process));
        // The dock's own windows never fly.
        if dock_process == 0 || dock_process == process {
            return;
        }
        let message = RegisterWindowMessageW(PRE_MINIMIZE);
        if message == 0 {
            return;
        }
        // `SMTO_NORMAL`: the program goes on answering messages sent to it
        // meanwhile, as with any `SendMessage`, so the dock may ask it things.
        let _ = SendMessageTimeoutW(
            dock,
            message,
            WPARAM(window.0 as usize),
            LPARAM(0),
            SMTO_NORMAL | SMTO_ABORTIFHUNG,
            TIMEOUT_MS,
            None,
        );
    }
}

/// The message a right-click on the desktop posts to the dock:
/// `veluna::desktop_menu::MESSAGE`. `lParam` is the place on screen.
const DESKTOP_MENU: PCWSTR = w!("Veluna.DesktopMenu");
/// `wParam` of that message: a click beside the icons, a click on one, and
/// the button going down on one, so that its menu is read meanwhile.
const EMPTY: usize = 0;
const ICON: usize = 1;
const ICON_DOWN: usize = 2;

/// Where a right button went down that is ours until it comes up.
static PRESSED: AtomicU32 = AtomicU32::new(NOT_OURS);
const NOT_OURS: u32 = 0;
const ON_EMPTY: u32 = 1;
const ON_ICON: u32 = 2;
/// The next press is one given back to Explorer.
const GIVEN_BACK: u32 = 3;
/// Where the button went down, on screen.
static START: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];

/// The `WH_MOUSE` hook procedure of the thread the desktop's icons live on.
/// A right-click on the desktop opens the dock's menu; with Shift held or
/// without the dock it stays with Windows, and so does dragging an icon with
/// the right button.
///
/// # Safety
///
/// Called by Windows as a hook procedure, with the arguments it documents.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn veluna_desktop_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let message = w.0 as u32;
    if u32::try_from(code) == Ok(HC_ACTION)
        && matches!(
            message,
            WM_MOUSEMOVE | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP
        )
        && l.0 != 0
    {
        // SAFETY: For these messages `lParam` is a valid `MOUSEHOOKSTRUCT`.
        let mouse = unsafe { &*(l.0 as *const MOUSEHOOKSTRUCT) };
        if message == WM_MOUSEMOVE {
            if PRESSED.load(Ordering::Relaxed) == ON_ICON {
                // SAFETY: Window queries on this thread, and a posted message.
                unsafe { give_back_a_drag(mouse.hwnd, mouse.pt) };
            }
        } else if message == WM_RBUTTONUP {
            let on = match PRESSED.swap(NOT_OURS, Ordering::Relaxed) {
                ON_EMPTY => Some(EMPTY),
                ON_ICON => Some(ICON),
                _ => None,
            };
            if let Some(on) = on {
                // SAFETY: Looks the dock up and posts; both may fail harmlessly.
                unsafe { ask_for_menu(on, mouse.pt) };
                return LRESULT(1);
            }
        } else if PRESSED.load(Ordering::Relaxed) == GIVEN_BACK {
            PRESSED.store(NOT_OURS, Ordering::Relaxed);
        } else {
            // SAFETY: Window queries on this thread, which owns the desktop.
            // Shift asks for Windows' own menu.
            let place = unsafe {
                (GetKeyState(i32::from(VK_SHIFT.0)) >= 0)
                    .then(|| place_on_desktop(mouse.hwnd, mouse.pt))
                    .flatten()
                    .filter(|_| dock().is_some())
            };
            let on = match place {
                None => NOT_OURS,
                Some(Place::Empty) => ON_EMPTY,
                Some(Place::Icon(_)) => ON_ICON,
            };
            START[0].store(mouse.pt.x, Ordering::Relaxed);
            START[1].store(mouse.pt.y, Ordering::Relaxed);
            PRESSED.store(on, Ordering::Relaxed);
            // SAFETY: The desktop's own list, on its thread.
            unsafe {
                match place {
                    Some(Place::Empty) => select_nothing(mouse.hwnd),
                    Some(Place::Icon(index)) => {
                        select_icon(mouse.hwnd, index);
                        ask_for_menu(ICON_DOWN, mouse.pt);
                    }
                    None => {}
                }
            }
            if place.is_some() {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: Passes the call on unchanged.
    unsafe { CallNextHookEx(None, code, w, l) }
}

unsafe fn dock() -> Option<HWND> {
    // SAFETY: Read-only lookup by a constant class.
    let dock = unsafe { FindWindowW(DOCK_WINDOW_CLASS, PCWSTR::null()) }.ok()?;
    // SAFETY: Read-only query. A dock that hangs leaves the click to Windows.
    (!unsafe { IsHungAppWindow(dock) }.as_bool()).then_some(dock)
}

/// The button moves on with an icon: Explorer gets the press after all, and
/// drags it as it always did.
unsafe fn give_back_a_drag(list: HWND, at: POINT) {
    // SAFETY: Read-only queries, and a message for this thread's own list.
    unsafe {
        if GetKeyState(i32::from(VK_RBUTTON.0)) >= 0 {
            // It came up over another window.
            PRESSED.store(NOT_OURS, Ordering::Relaxed);
            return;
        }
        let mut start = POINT {
            x: START[0].load(Ordering::Relaxed),
            y: START[1].load(Ordering::Relaxed),
        };
        if (at.x - start.x).abs() <= GetSystemMetrics(SM_CXDRAG)
            && (at.y - start.y).abs() <= GetSystemMetrics(SM_CYDRAG)
        {
            return;
        }
        PRESSED.store(NOT_OURS, Ordering::Relaxed);
        if is_class(list, w!("SysListView32")) && ScreenToClient(list, &mut start).as_bool() {
            const RIGHT_BUTTON: usize = 2; // MK_RBUTTON
            let place = (start.x & 0xFFFF) | (start.y & 0xFFFF) << 16;
            PRESSED.store(GIVEN_BACK, Ordering::Relaxed);
            let _ = PostMessageW(
                Some(list),
                WM_RBUTTONDOWN,
                WPARAM(RIGHT_BUTTON),
                LPARAM(place as isize),
            );
        }
    }
}

/// A right-click on an icon that is not selected selects it alone; on one of
/// several selected icons it means them all.
unsafe fn select_icon(list: HWND, index: i32) {
    // SAFETY: The list belongs to this thread and only reads the structure.
    unsafe {
        let selected = SendMessageW(
            list,
            LVM_GETITEMSTATE,
            Some(WPARAM(index as usize)),
            Some(LPARAM(LVIS_SELECTED.0 as isize)),
        );
        if selected.0 as u32 & LVIS_SELECTED.0 == 0 {
            select_nothing(list);
        }
        let both = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
        let item = LVITEMW {
            state: both,
            stateMask: both,
            ..Default::default()
        };
        SendMessageW(
            list,
            LVM_SETITEMSTATE,
            Some(WPARAM(index as usize)),
            Some(LPARAM(&raw const item as isize)),
        );
    }
}

/// A click beside the icons lets go of them, as it does without the hook.
unsafe fn select_nothing(list: HWND) {
    let item = LVITEMW {
        stateMask: LVIS_SELECTED,
        ..Default::default()
    };
    // SAFETY: The list belongs to this thread and only reads the structure;
    // the window without a list ignores the message.
    unsafe {
        if is_class(list, w!("SysListView32")) {
            SendMessageW(
                list,
                LVM_SETITEMSTATE,
                Some(WPARAM(usize::MAX)),
                Some(LPARAM(&raw const item as isize)),
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Empty,
    Icon(i32),
}

/// `None` where the desktop is not.
unsafe fn place_on_desktop(window: HWND, at: POINT) -> Option<Place> {
    // SAFETY: Read-only queries; the hit test goes to a window of this
    // thread, so the structure it fills in is in its own memory.
    unsafe {
        if is_class(window, w!("SHELLDLL_DefView")) {
            // The icons are hidden.
            return GetParent(window)
                .is_ok_and(is_desktop)
                .then_some(Place::Empty);
        }
        let on_desktop = is_class(window, w!("SysListView32"))
            && GetParent(window).is_ok_and(|host| {
                is_class(host, w!("SHELLDLL_DefView")) && GetParent(host).is_ok_and(is_desktop)
            });
        if !on_desktop || GetWindowThreadProcessId(window, None) != GetCurrentThreadId() {
            return None;
        }
        let mut hit = LVHITTESTINFO {
            pt: at,
            iItem: -1,
            ..Default::default()
        };
        if !ScreenToClient(window, &mut hit.pt).as_bool() {
            return None;
        }
        let index = SendMessageW(
            window,
            LVM_HITTEST,
            Some(WPARAM(0)),
            Some(LPARAM(&raw mut hit as isize)),
        )
        .0;
        Some(if index < 0 {
            Place::Empty
        } else {
            Place::Icon(index as i32)
        })
    }
}

/// The two windows Explorer keeps the desktop in, not a folder's window.
fn is_desktop(window: HWND) -> bool {
    is_class(window, w!("Progman")) || is_class(window, w!("WorkerW"))
}

fn is_class(window: HWND, class: PCWSTR) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: Writes at most the buffer's length; the class is a constant.
    unsafe {
        let length = GetClassNameW(window, &mut name) as usize;
        name[..length] == *class.as_wide()
    }
}

unsafe fn ask_for_menu(on: usize, at: POINT) {
    // SAFETY: Read-only queries, a right the click gave this program, and a
    // posted message.
    unsafe {
        let Some(dock) = dock() else {
            return;
        };
        let mut process = 0;
        GetWindowThreadProcessId(dock, Some(&raw mut process));
        // So that the menu can take the keyboard.
        let _ = AllowSetForegroundWindow(process);
        let place = (at.x & 0xFFFF) | (at.y & 0xFFFF) << 16;
        let _ = PostMessageW(
            Some(dock),
            RegisterWindowMessageW(DESKTOP_MENU),
            WPARAM(on),
            LPARAM(place as isize),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A desktop of this test's own, never shown and found by nobody else.
    #[test]
    fn the_desktop_and_its_icons_open_the_menu_and_folders_do_not() {
        use windows::Win32::{
            Foundation::RECT,
            Graphics::Gdi::ClientToScreen,
            UI::{
                Controls::{InitCommonControls, LVIF_TEXT, LVM_GETITEMRECT, LVM_INSERTITEMW},
                WindowsAndMessaging::{
                    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, RegisterClassW,
                    WINDOW_STYLE, WNDCLASSW, WS_CHILD, WS_POPUP,
                },
            },
        };
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            // SAFETY: The arguments are passed on.
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let window = |class: PCWSTR, style: WINDOW_STYLE, parent: HWND| {
            let new = WNDCLASSW {
                lpfnWndProc: Some(plain),
                lpszClassName: class,
                ..Default::default()
            };
            // SAFETY: Windows of this test; the list keeps the system's class.
            unsafe {
                if class.as_wide() != w!("SysListView32").as_wide() {
                    RegisterClassW(&new);
                }
                CreateWindowExW(
                    Default::default(),
                    class,
                    None,
                    style,
                    0,
                    0,
                    400,
                    300,
                    Some(parent),
                    None,
                    None,
                    None,
                )
                .unwrap()
            }
        };
        // SAFETY: Every message goes to this thread's own windows.
        unsafe {
            InitCommonControls();
            for (top, ours) in [(w!("WorkerW"), true), (w!("VelunaTestFolder"), false)] {
                let expected = ours.then_some(Place::Empty);
                let top = window(top, WS_POPUP, HWND_MESSAGE);
                let host = window(w!("SHELLDLL_DefView"), WS_CHILD, top);
                let list = window(w!("SysListView32"), WS_CHILD, host);
                let mut name: Vec<u16> = "Icon\0".encode_utf16().collect();
                let item = LVITEMW {
                    mask: LVIF_TEXT,
                    pszText: windows::core::PWSTR(name.as_mut_ptr()),
                    state: LVIS_SELECTED,
                    stateMask: LVIS_SELECTED,
                    ..Default::default()
                };
                let send = |message, w, l| SendMessageW(list, message, Some(WPARAM(w)), Some(l));
                send(LVM_INSERTITEMW, 0, LPARAM(&raw const item as isize));
                let mut icon = RECT::default();
                send(LVM_GETITEMRECT, 0, LPARAM(&raw mut icon as isize));
                assert!(icon.right > icon.left && icon.right < 380, "{icon:?}");
                let place = |x, y| {
                    let mut at = POINT { x, y };
                    let _ = ClientToScreen(list, &mut at);
                    at
                };
                let middle = place((icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2);
                let icon = ours.then_some(Place::Icon(0));
                assert_eq!(place_on_desktop(list, middle), icon);
                assert_eq!(place_on_desktop(list, place(390, 290)), expected);
                assert_eq!(place_on_desktop(host, place(390, 290)), expected);
                assert_eq!(place_on_desktop(top, place(390, 290)), None);
                let second = LVITEMW { iItem: 1, ..item };
                send(LVM_INSERTITEMW, 0, LPARAM(&raw const second as isize));
                let selected = |index| {
                    let mask = LPARAM(LVIS_SELECTED.0 as isize);
                    send(LVM_GETITEMSTATE, index, mask).0 != 0
                };
                // Several stay together, one alone lets go of the others.
                send(LVM_SETITEMSTATE, usize::MAX, LPARAM(&raw const item as isize));
                select_icon(list, 1);
                assert!(selected(0) && selected(1));
                select_nothing(list);
                assert!(!selected(0) && !selected(1));
                select_icon(list, 0);
                assert!(selected(0) && !selected(1));
                select_icon(list, 1);
                assert!(!selected(0) && selected(1));
                PRESSED.store(ON_ICON, Ordering::Relaxed);
                // No button is down: nothing to give back.
                give_back_a_drag(list, place(390, 290));
                assert_eq!(PRESSED.swap(NOT_OURS, Ordering::Relaxed), NOT_OURS);
                DestroyWindow(top).unwrap();
            }
        }
    }
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_RESTORE, SW_SHOWNORMAL};

    fn utf16(path: &str) -> Vec<u16> {
        path.encode_utf16().collect()
    }

    #[test]
    fn games_from_launcher_libraries_are_left_out() {
        for game in [
            r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
            r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
            r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe",
            r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe",
            r"C:\Program Files\EA Games\Apex\r5apex.exe",
        ] {
            assert!(is_game(&utf16(game)), "{game}");
        }
        for app in [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Windows\explorer.exe",
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe",
        ] {
            assert!(!is_game(&utf16(app)), "{app}");
        }
    }

    #[test]
    fn only_minimize_commands_ask_the_dock() {
        assert!(minimizes(SW_MINIMIZE.0));
        assert!(minimizes(SW_SHOWMINNOACTIVE.0));
        assert!(minimizes(SW_FORCEMINIMIZE.0));
        assert!(!minimizes(SW_RESTORE.0));
        assert!(!minimizes(SW_SHOWNORMAL.0));
        assert!(!minimizes(SW_HIDE.0));
    }
}
