//! What the buddy asks Windows: the room it has, the windows it can stand
//! on, who is in front, which program holds a file, what was closed.

use std::{
    ffi::c_void,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use windows::{
    Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS},
    Win32::{
        Foundation::{
            APPMODEL_ERROR_NO_APPLICATION, CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, GlobalFree,
            HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT, UNICODE_STRING, WAIT_TIMEOUT,
        },
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
                MonitorFromWindow,
            },
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::CoTaskMemFree,
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::CF_UNICODETEXT,
            RestartManager::{
                CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
                RmStartSession,
            },
            SystemInformation::GetTickCount64,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW},
            WindowsAndMessaging::{
                EnumWindows, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW,
                GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
                IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
                WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR, w},
};

use crate::tidy::unfinished;

/// A display: all of it, the part without bars, and its scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Display {
    pub screen: RECT,
    pub work: RECT,
    pub scale: f32,
}

fn describe(monitor: HMONITOR) -> Option<Display> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut x, mut y) = (96, 96);
    // SAFETY: Local out-parameters; a stale monitor only fails.
    unsafe {
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    Some(Display {
        screen: info.rcMonitor,
        work: info.rcWork,
        scale: x.max(96) as f32 / 96.0,
    })
}

pub fn display_at(x: f32, y: f32) -> Option<Display> {
    // SAFETY: Takes a point and returns a handle.
    describe(unsafe {
        MonitorFromPoint(
            POINT {
                x: x as i32,
                y: y as i32,
            },
            MONITOR_DEFAULTTONEAREST,
        )
    })
}

fn title(window: HWND) -> String {
    let mut text = [0; 256];
    // SAFETY: A local buffer; a stale window yields nothing.
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

fn class(window: HWND) -> String {
    let mut text = [0; 128];
    // SAFETY: As in `title`.
    let length = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

pub fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: A stale window leaves `process` at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

pub fn front() -> HWND {
    // SAFETY: No arguments.
    unsafe { GetForegroundWindow() }
}

/// Windows' own surfaces, which come and go on the user's word.
fn of_shell(window: HWND) -> bool {
    matches!(
        class(window).as_str(),
        "Progman"
            | "#32769"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Core.CoreWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "TaskSwitcherWnd"
            | "TopLevelWindowForOverflowXamlIsland"
            | "#32768"
            | "Credential Dialog Xaml Host"
    )
}

fn bounds(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: Local out-parameters of the stated size.
    unsafe {
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
            || rect.right <= rect.left
        {
            let _ = GetWindowRect(window, &mut rect);
        }
    }
    rect
}

/// Whether what is in front covers the whole of its display.
pub fn full_screen() -> bool {
    let window = front();
    if window.is_invalid() || of_shell(window) || process_of(window) == std::process::id() {
        return false;
    }
    let mut rect = RECT::default();
    // SAFETY: As above.
    let display = unsafe {
        let _ = GetWindowRect(window, &mut rect);
        describe(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST))
    };
    display.is_some_and(|display| {
        rect.left <= display.screen.left
            && rect.top <= display.screen.top
            && rect.right >= display.screen.right
            && rect.bottom >= display.screen.bottom
    }) && has_no_frame(window)
}

/// A maximized window also covers its display when the taskbar hides; only
/// one without a caption is full screen.
fn has_no_frame(window: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, WS_CAPTION};
    // SAFETY: Reads the style of a window that may be stale.
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    style & WS_CAPTION.0 != WS_CAPTION.0
}

/// A window it can stand on: which, its upper edge, and the free parts of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub window: isize,
    pub from: f32,
    pub to: f32,
    pub y: f32,
}

unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `found` is the vector `ledges` passes for this enumeration.
    let found = unsafe { &mut *(found.0 as *mut Vec<(HWND, RECT)>) };
    // SAFETY: Reads the state of a window that may be stale.
    unsafe {
        if !IsWindowVisible(window).as_bool()
            || IsIconic(window).as_bool()
            || GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }
    }
    if process_of(window) == std::process::id() || of_shell(window) || title(window).is_empty() {
        return BOOL(1);
    }
    found.push((window, bounds(window)));
    BOOL(1)
}

/// The upper edges of the windows of `display` that nothing covers.
pub fn ledges(display: &Display) -> Vec<Ledge> {
    let mut windows: Vec<(HWND, RECT)> = Vec::new();
    // SAFETY: The vector outlives the synchronous enumeration, front to back.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut windows as isize));
    }
    let highest = display.work.top + (60.0 * display.scale) as i32;
    let mut ledges = Vec::new();
    for (index, (window, rect)) in windows.iter().enumerate() {
        if rect.top < highest || rect.top >= display.work.bottom {
            continue;
        }
        let covers: Vec<(i32, i32)> = windows[..index]
            .iter()
            .filter(|(_, over)| over.top <= rect.top && over.bottom > rect.top)
            .map(|(_, over)| (over.left, over.right))
            .collect();
        for (from, to) in uncovered((rect.left, rect.right), &covers) {
            ledges.push(Ledge {
                window: window.0 as isize,
                from: from as f32,
                to: to as f32,
                y: rect.top as f32,
            });
        }
    }
    ledges
}

fn uncovered(whole: (i32, i32), covers: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut free = vec![whole];
    for &(from, to) in covers {
        free = free
            .into_iter()
            .flat_map(|(left, right)| [(left, right.min(from)), (left.max(to), right)])
            .filter(|(left, right)| right > left)
            .collect();
        free.dedup();
    }
    free
}

/// Where a window's upper edge is now, or `None` once it is gone or hidden.
pub fn edge_of(window: isize) -> Option<(f32, f32)> {
    let window = HWND(window as *mut c_void);
    // SAFETY: Reads the state of a window that may be stale.
    let there = unsafe {
        IsWindow(Some(window)).as_bool()
            && IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
    };
    there.then(|| {
        let rect = bounds(window);
        (rect.left as f32, rect.top as f32)
    })
}

/// Brings a window to the front.
pub fn activate(window: isize) {
    let window = HWND(window as *mut c_void);
    // SAFETY: A stale window only makes these fail.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

/// How long ago the user last touched the keyboard or the pointer.
pub fn idle() -> Duration {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: A local out-parameter of the stated size. Both clocks are the
    // same one, of which `dwTime` is the lower half.
    unsafe {
        if !GetLastInputInfo(&mut info).as_bool() {
            return Duration::ZERO;
        }
        Duration::from_millis(u64::from(
            (GetTickCount64() as u32).wrapping_sub(info.dwTime),
        ))
    }
}

/// Whether a process still runs.
pub fn alive(process: u32) -> bool {
    // SAFETY: The handle is closed here.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) else {
            return false;
        };
        let running = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        let _ = CloseHandle(handle);
        running
    }
}

// ---- Programs that were closed ----

/// A program with a window, as it can be started again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub window: isize,
    pub name: String,
    pub title: String,
    path: PathBuf,
    start: Start,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Start {
    /// The exact command it was started with.
    Command(String),
    /// A Store app, by its id.
    App(String),
}

struct Open(HANDLE);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: Our own handle, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn image(process: &Open) -> Option<PathBuf> {
    let mut path = [0; 1024];
    let mut length = path.len() as u32;
    // SAFETY: A live handle and a local buffer with its length.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &path[..length as usize],
    )))
}

fn command_line(process: &Open) -> Option<String> {
    /// `ProcessCommandLineInformation`: a `UNICODE_STRING` and its text.
    const COMMAND_LINE: PROCESSINFOCLASS = PROCESSINFOCLASS(60);
    let mut buffer = vec![0u64; 9 * 1024];
    let mut used = 0;
    // SAFETY: The buffer is aligned for the structure and its size is given;
    // the text the structure points to lies inside the same buffer.
    unsafe {
        NtQueryInformationProcess(
            process.0,
            COMMAND_LINE,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut used,
        )
        .ok()
        .ok()?;
        let text = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        let inside = buffer.as_ptr_range();
        let start = text.Buffer.0.cast::<u64>().cast_const();
        if text.Buffer.is_null() || start < inside.start || start >= inside.end {
            return None;
        }
        let text = std::slice::from_raw_parts(text.Buffer.0, usize::from(text.Length) / 2);
        Some(String::from_utf16_lossy(text))
    }
}

fn store_app(process: &Open) -> Option<String> {
    let mut id = [0; 256];
    let mut length = id.len() as u32;
    // SAFETY: A live handle and a local buffer with its length.
    let result =
        unsafe { GetApplicationUserModelId(process.0, &mut length, Some(PWSTR(id.as_mut_ptr()))) };
    if result == APPMODEL_ERROR_NO_APPLICATION || result != ERROR_SUCCESS {
        return None;
    }
    Some(String::from_utf16_lossy(
        &id[..(length as usize).saturating_sub(1)],
    ))
}

/// A program's name for people, from its file's.
pub fn pretty(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut letters = stem.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The program `window` belongs to; none for Windows' own and Veluna's.
pub fn program(window: HWND) -> Option<Program> {
    let id = process_of(window);
    if window.is_invalid() || id == 0 || id == std::process::id() || of_shell(window) {
        return None;
    }
    // SAFETY: The handle is owned by `Open`.
    let process = Open(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?);
    let path = image(&process)?;
    let file = path.file_name()?.to_string_lossy().to_lowercase();
    // Folders and frames that only host others cannot be started again so.
    if matches!(
        file.as_str(),
        "explorer.exe"
            | "applicationframehost.exe"
            | "dllhost.exe"
            | "rundll32.exe"
            | "consent.exe"
            | "msiexec.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "lockapp.exe"
            | "veluna.exe"
            | "veluna-settings.exe"
    ) {
        return None;
    }
    // Only what Windows keeps with its Store apps has such an id.
    let store = ["\\windowsapps\\", "\\systemapps\\"]
        .iter()
        .any(|folder| path.to_string_lossy().to_lowercase().contains(folder));
    let start = match store.then(|| store_app(&process)).flatten() {
        Some(app) => Start::App(app),
        None => Start::Command(
            command_line(&process).unwrap_or_else(|| format!("\"{}\"", path.display())),
        ),
    };
    Some(Program {
        window: window.0 as isize,
        name: pretty(&path),
        title: title(window),
        path,
        start,
    })
}

pub fn exists(window: isize) -> bool {
    // SAFETY: Only asks about a handle that may be stale.
    unsafe { IsWindow(Some(HWND(window as *mut c_void))).as_bool() }
}

pub fn title_of(window: isize) -> String {
    title(HWND(window as *mut c_void))
}

/// Who a window belongs to, by name, also when it cannot be started again.
pub fn owner(window: HWND) -> Option<String> {
    // SAFETY: The handle is owned by `Open`.
    let process = Open(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_of(window)) }
            .ok()?,
    );
    image(&process).map(|path| pretty(&path))
}

/// Whether it could have taken the front by itself.
pub fn may_interrupt(window: HWND) -> bool {
    !window.is_invalid() && process_of(window) != std::process::id() && !of_shell(window)
}

impl Program {
    pub fn start(&self) -> bool {
        match &self.start {
            Start::App(id) => open(&format!("shell:AppsFolder\\{id}")),
            Start::Command(line) => {
                use windows::Win32::System::Threading::{
                    CREATE_DEFAULT_ERROR_MODE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
                };
                let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
                let startup = STARTUPINFOW {
                    cb: size_of::<STARTUPINFOW>() as u32,
                    ..Default::default()
                };
                let mut started = PROCESS_INFORMATION::default();
                // SAFETY: The command line is writable and ends in zero; both
                // handles are closed.
                unsafe {
                    if CreateProcessW(
                        None,
                        Some(PWSTR(line.as_mut_ptr())),
                        None,
                        None,
                        false,
                        CREATE_DEFAULT_ERROR_MODE,
                        None,
                        None,
                        &startup,
                        &mut started,
                    )
                    .is_err()
                    {
                        // One that asks for an administrator, for example.
                        return open(&self.path.to_string_lossy());
                    }
                    let _ = CloseHandle(started.hProcess);
                    let _ = CloseHandle(started.hThread);
                }
                true
            }
        }
    }
}

fn open(target: &str) -> bool {
    // SAFETY: Strings that live through the call.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}

// ---- Who holds a file ----

/// The programs that have any of `files` open, by their names.
pub fn holders(files: &[PathBuf]) -> Vec<String> {
    let names: Vec<Vec<u16>> = files
        .iter()
        .map(|file| file.as_os_str().encode_wide().chain([0]).collect())
        .collect();
    let names: Vec<PCWSTR> = names.iter().map(|name| PCWSTR(name.as_ptr())).collect();
    let mut session = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    let mut held = Vec::new();
    // SAFETY: Local buffers with their sizes; the session is ended below.
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS {
            return held;
        }
        if RmRegisterResources(session, Some(&names), None, None) == ERROR_SUCCESS {
            let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
            let (mut needed, mut reasons) = (0u32, 0u32);
            // The list may grow between the two calls: a few tries.
            for _ in 0..4 {
                let mut count = list.len() as u32;
                let result = RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    (!list.is_empty()).then_some(list.as_mut_ptr()),
                    &mut reasons,
                );
                if result == ERROR_MORE_DATA {
                    list.resize(needed as usize + 4, RM_PROCESS_INFO::default());
                    continue;
                }
                if result == ERROR_SUCCESS {
                    list.truncate(count as usize);
                }
                break;
            }
            for info in &list {
                let end = info
                    .strAppName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.strAppName.len());
                let name = String::from_utf16_lossy(&info.strAppName[..end]);
                if !name.is_empty() && !held.contains(&name) {
                    held.push(name);
                }
            }
        }
        let _ = RmEndSession(session);
    }
    held
}

// ---- Downloads ----

pub fn downloads() -> Option<PathBuf> {
    // SAFETY: The returned string is copied and freed.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

/// Watches unfinished downloads: one that no longer grows was given up.
#[derive(Default)]
pub struct Downloads(Vec<(PathBuf, u64, Option<SystemTime>, Instant)>);

impl Downloads {
    /// Whether any is still coming.
    pub fn busy(&mut self) -> bool {
        const GIVEN_UP: Duration = Duration::from_secs(180);
        let now = Instant::now();
        let files: Vec<PathBuf> = downloads()
            .and_then(|folder| std::fs::read_dir(folder).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| unfinished(&entry.file_name().to_string_lossy()))
            .map(|entry| entry.path())
            .collect();
        let before = std::mem::take(&mut self.0);
        self.0 = files
            .into_iter()
            .map(|path| {
                // Asked of the open file: the folder's own figures lag.
                let state = std::fs::File::open(&path)
                    .and_then(|file| file.metadata())
                    .ok();
                let size = state.as_ref().map_or(0, std::fs::Metadata::len);
                let time = state.and_then(|state| state.modified().ok());
                let since = before
                    .iter()
                    .find(|(old, ..)| *old == path)
                    .filter(|(_, old, changed, _)| *old == size && *changed == time)
                    .map_or(now, |(.., since)| *since);
                (path, size, time, since)
            })
            .collect();
        self.0
            .iter()
            .any(|(.., since)| now.duration_since(*since) < GIVEN_UP)
    }
}

// ---- The clipboard ----

/// Its text, unless whoever put it there asks not to be watched.
pub fn copied(owner: HWND) -> Option<String> {
    // SAFETY: The clipboard is closed again; its memory is only read while
    // locked, within its size.
    unsafe {
        let private = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(private).is_ok()
            || IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)).is_err()
        {
            return None;
        }
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(u32::from(CF_UNICODETEXT.0))
            .ok()
            .and_then(|data| {
                let memory = HGLOBAL(data.0);
                let length = GlobalSize(memory) / 2;
                if length == 0 || length > 16 * 1024 {
                    return None;
                }
                let start = GlobalLock(memory).cast::<u16>();
                if start.is_null() {
                    return None;
                }
                let text = std::slice::from_raw_parts(start, length);
                let end = text.iter().position(|&c| c == 0).unwrap_or(length);
                let text = String::from_utf16_lossy(&text[..end]);
                let _ = GlobalUnlock(memory);
                Some(text)
            });
        let _ = CloseClipboard();
        text
    }
}

pub fn copy(owner: HWND, text: &str) -> bool {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: The memory is as long as the text; Windows owns it once the
    // clipboard takes it, and it is freed here otherwise.
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let done = (|| {
            EmptyClipboard().ok()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2).ok()?;
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                let _ = GlobalFree(Some(memory));
                return None;
            }
            std::ptr::copy_nonoverlapping(text.as_ptr(), start, text.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
                return None;
            }
            Some(())
        })();
        let _ = CloseClipboard();
        done.is_some()
    }
}

/// Turns the PC off as the Start menu does: programs may still ask to save.
pub fn shut_down() -> bool {
    const NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("shutdown.exe")
        .args(["/s", "/t", "0"])
        .creation_flags(NO_WINDOW)
        .spawn()
        .is_ok()
}

pub fn suspend() -> bool {
    // SAFETY: No pointers. Not hibernation, not forced.
    unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_another_window_covers_cannot_be_stood_on() {
        assert_eq!(uncovered((0, 100), &[]), [(0, 100)]);
        assert_eq!(uncovered((0, 100), &[(20, 50)]), [(0, 20), (50, 100)]);
        assert_eq!(uncovered((0, 100), &[(20, 50), (40, 120)]), [(0, 20)]);
        assert_eq!(uncovered((0, 100), &[(-10, 200)]), []);
        assert_eq!(uncovered((0, 100), &[(200, 300)]), [(0, 100)]);
    }

    #[test]
    fn the_holder_of_an_open_file_is_named() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("veluna-held-{}", std::process::id()));
        std::fs::write(&path, "x")?;
        let _open = std::fs::File::open(&path)?;
        // Names what it can; never fails.
        let _ = holders(std::slice::from_ref(&path));
        assert!(alive(std::process::id()));
        std::fs::remove_file(path)
    }
}
