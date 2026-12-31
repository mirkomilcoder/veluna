//! Remembers what was open, so that after the PC was off, on purpose or not,
//! it can be opened again: the apps, the folders, and the files an app was
//! started with. Browsers bring their own tabs back when asked to.
//!
//! Kept in one small file on this PC and written over each time.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use windows::{
    Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS},
    Win32::{
        Foundation::{CloseHandle, HLOCAL, HWND, LocalFree, UNICODE_STRING},
        System::{
            Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance},
            SystemInformation::GetTickCount64,
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            Variant::VARIANT,
        },
        UI::{
            Shell::{CommandLineToArgvW, IShellWindows, IWebBrowser2, PathCreateFromUrlW, ShellWindows},
            WindowsAndMessaging::GetWindowThreadProcessId,
        },
    },
    core::{HSTRING, Interface, PWSTR},
};

use crate::{browser_profiles, desktop_icons::Mta, launcher};

/// More would be a pile, not a place to go on from.
const MOST: usize = 12;
/// The clock drifts and is set: the same start is not told to the second.
const SAME_START: u64 = 180;
/// Music is only worth its place when it was listened to for this long.
const LISTENED: u32 = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Open {
    /// The app as the dock knows it.
    pub id: String,
    pub name: String,
    /// The folder or the file it had open, if that is known.
    pub path: Option<String>,
    /// How long it was in front.
    pub minutes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    /// When this PC was started, in seconds since 1970.
    pub started: u64,
    /// Windows said good-bye: the next start is a new one, whatever the clock
    /// says (a fast start continues the old one's).
    pub ended: bool,
    pub open: Vec<Open>,
}

/// A window to be remembered.
#[derive(Clone, Debug)]
pub struct Window {
    pub hwnd: isize,
    pub id: String,
    pub name: String,
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna").join("open.json"))
}

/// When this PC was started, in seconds since 1970.
#[must_use]
pub fn started() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    // SAFETY: No arguments.
    let up = Duration::from_millis(unsafe { GetTickCount64() });
    now.saturating_sub(up).as_secs()
}

impl Kept {
    #[must_use]
    pub fn load() -> Self {
        file()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let written = file().and_then(|path| {
            fs::create_dir_all(path.parent()?).ok()?;
            let fresh = path.with_extension("tmp");
            fs::write(&fresh, serde_json::to_vec(self).ok()?).ok()?;
            fs::rename(fresh, path).ok()
        });
        if written.is_none() {
            crate::log::line("reopen: could not be written");
        }
    }

    /// Nothing is kept any more.
    pub fn forget() {
        if let Some(path) = file() {
            let _ = fs::remove_file(path);
        }
    }

    /// Whether the PC was off since this was written.
    #[must_use]
    pub fn is_from_before(&self, started: u64) -> bool {
        self.started != 0 && (self.ended || self.started.abs_diff(started) > SAME_START)
    }

    /// What is worth offering, the longest used first; not what is open
    /// already.
    #[must_use]
    pub fn worth(&self, open: &[String]) -> Vec<Open> {
        let mut worth: Vec<Open> = self
            .open
            .iter()
            .filter(|own| own.path.is_some() || !open.contains(&own.id))
            .filter(|own| !is_music(&own.id) || own.minutes >= LISTENED)
            .cloned()
            .collect();
        worth.sort_by_key(|own| std::cmp::Reverse(own.minutes));
        worth.truncate(MOST);
        worth
    }
}

fn program(id: &str) -> String {
    let id = id.to_lowercase();
    id.rsplit(['\\', '/']).next().unwrap_or(&id).trim_end_matches(".exe").to_owned()
}

fn is_music(id: &str) -> bool {
    let program = program(id);
    ["spotify", "aimp", "winamp", "foobar2000", "yandexmusic", "яндекс музыка", "itunes", "applemusic", "zunemusic", "musicbee", "deezer", "tidal"]
        .iter()
        .any(|player| program.contains(player))
}

/// What Veluna itself, Windows' own tools and whatever goes away by itself
/// are called: nobody goes on from there.
fn passes(id: &str) -> bool {
    let program = program(id);
    program.starts_with("veluna")
        || ["taskmgr", "regedit", "mmc", "msiexec", "setup", "installer", "uninstall", "snippingtool", "screenclip", "winlogon", "consent", "applicationframehost"]
            .iter()
            .any(|own| program.contains(own))
}

/// The same windows as what can be opened again. Asks Explorer and looks at
/// processes: not for a thread that draws.
#[must_use]
pub fn describe(windows: Vec<Window>, used: &HashMap<String, u32>) -> Vec<Open> {
    let _com = Mta::enter();
    let folders = folders();
    let mut open: Vec<Open> = Vec::new();
    for Window { hwnd, id, name } in windows {
        if passes(&id) {
            continue;
        }
        let minutes = used.get(&id).copied().unwrap_or(0);
        let explorer = program(&id) == "explorer";
        let path = if explorer {
            // Without a folder of its own it is a dialog, or "This PC".
            let Some(folder) = folders.get(&hwnd) else { continue };
            Some(folder.clone())
        } else {
            opened_with(hwnd)
        };
        let name = match &path {
            Some(path) if explorer => Path::new(path)
                .file_name()
                .map_or_else(|| path.clone(), |own| own.to_string_lossy().into_owned()),
            _ => name,
        };
        let own = Open { id, name, path, minutes };
        // Several windows of one app come back with it.
        if !open.iter().any(|other| other.id == own.id && (other.path == own.path || own.path.is_none())) {
            open.push(own);
        }
    }
    open
}

/// The folders open in Explorer, by window.
fn folders() -> HashMap<isize, String> {
    let mut folders = HashMap::new();
    // SAFETY: COM calls on a thread in an apartment; every pointer passed
    // lives through its synchronous call.
    unsafe {
        let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_LOCAL_SERVER) else {
            return folders;
        };
        for index in 0..windows.Count().unwrap_or(0) {
            let Ok(window) = windows.Item(&VARIANT::from(index)).and_then(|found| found.cast::<IWebBrowser2>()) else {
                continue;
            };
            let (Ok(hwnd), Ok(address)) = (window.HWND(), window.LocationURL()) else {
                continue;
            };
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            let told = PathCreateFromUrlW(
                &HSTRING::from(address.to_string()),
                PWSTR(path.as_mut_ptr()),
                &mut length,
                0,
            );
            let path = String::from_utf16_lossy(&path[..(length as usize).min(path.len())]);
            if told.is_ok() && Path::new(&path).is_dir() {
                folders.insert(hwnd.0, path);
            }
        }
    }
    folders
}

/// The file the window's program was started with.
fn opened_with(hwnd: isize) -> Option<String> {
    let mut pid = 0;
    // SAFETY: A window that is gone has no process.
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    file_of(&command_line(pid)?)
}

fn file_of(line: &str) -> Option<String> {
    let mut count = 0;
    // SAFETY: Windows allocates the list as one block, freed once after the
    // words are copied.
    let words: Vec<String> = unsafe {
        let list = CommandLineToArgvW(&HSTRING::from(line), &mut count);
        if list.is_null() {
            return None;
        }
        let words = std::slice::from_raw_parts(list, count.max(0) as usize)
            .iter()
            .filter_map(|word| word.to_string().ok())
            .collect();
        LocalFree(Some(HLOCAL(list.cast())));
        words
    };
    words.into_iter().skip(1).find(|word| {
        let path = Path::new(word);
        path.is_absolute()
            && path.is_file()
            && !path.extension().is_some_and(|own| {
                ["exe", "dll", "lnk", "js", "asar"].iter().any(|not| own.eq_ignore_ascii_case(not))
            })
    })
}

fn command_line(pid: u32) -> Option<String> {
    const COMMAND_LINE: PROCESSINFOCLASS = PROCESSINFOCLASS(60);
    // SAFETY: The buffer is as long as is said and aligned for what Windows
    // writes at its start; the text it points to lies in the same buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u64; 8192];
        let mut length = 0;
        let told = NtQueryInformationProcess(
            process,
            COMMAND_LINE,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut length,
        );
        let _ = CloseHandle(process);
        if told.is_err() {
            return None;
        }
        let text = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        if text.Buffer.is_null() {
            return None;
        }
        let letters = std::slice::from_raw_parts(text.Buffer.0, usize::from(text.Length / 2));
        Some(String::from_utf16_lossy(letters))
    }
}

/// Opens them one after another on a thread of its own: all at once would
/// make the PC, just started, stand still.
pub fn open(all: Vec<Open>) {
    let started = std::thread::Builder::new().name("veluna-reopen".into()).spawn(move || {
        let _com = Mta::enter();
        for (index, own) in all.into_iter().enumerate() {
            if index > 0 {
                std::thread::sleep(Duration::from_millis(700));
            }
            let opened = if let Some(profile) = browser_profiles::Profile::parse(&own.id) {
                let words = format!("{} --restore-last-session", profile.arguments());
                launcher::open_with_words(&profile.executable, &words)
            } else {
                match &own.path {
                    Some(path) if Path::new(path).is_dir() => launcher::open(path),
                    Some(path) if Path::new(path).is_file() => {
                        launcher::open_with(&own.id, std::slice::from_ref(path))
                    }
                    _ if keeps_tabs(&own.id) => {
                        launcher::open_with_words(&own.id, "--restore-last-session")
                    }
                    _ => launcher::open(&own.id),
                }
            };
            if let Err(error) = opened {
                crate::log::line(&format!("reopen: {}: {error}", own.name));
            }
        }
    });
    if started.is_err() {
        crate::log::line("reopen: no thread");
    }
}

/// Browsers built on Chromium, which take the same word for it.
fn keeps_tabs(id: &str) -> bool {
    ["chrome", "msedge", "brave", "vivaldi", "opera", "browser", "chromium"].contains(&program(id).as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(id: &str, minutes: u32) -> Open {
        Open { id: id.into(), name: id.into(), path: None, minutes }
    }

    #[test]
    fn the_longest_used_come_first_and_a_song_only_when_it_was_heard() {
        let kept = Kept {
            started: 1000,
            ended: false,
            open: vec![own("c:\\a\\notepad.exe", 2), own("c:\\a\\spotify.exe", 5), own("c:\\a\\code.exe", 90), own("telegram.exe", 40)],
        };
        let names: Vec<_> = kept.worth(&["telegram.exe".into()]).into_iter().map(|own| own.minutes).collect();
        assert_eq!(names, [90, 2]);
        let heard = Kept { open: vec![own("spotify.exe", 45)], ..kept.clone() };
        assert_eq!(heard.worth(&[]).len(), 1);
    }

    #[test]
    fn only_a_new_start_of_the_pc_asks() {
        let kept = Kept { started: 1_000_000, ..Kept::default() };
        assert!(!kept.is_from_before(1_000_020));
        assert!(kept.is_from_before(1_004_000));
        assert!(Kept { ended: true, ..kept }.is_from_before(1_000_020), "a fast start");
        assert!(!Kept::default().is_from_before(5), "nothing was written yet");
    }

    #[test]
    fn what_goes_away_by_itself_is_not_kept() {
        for no in ["C:\\x\\Veluna-Setup.exe", "c:\\windows\\system32\\taskmgr.exe", "c:\\x\\veluna-settings.exe"] {
            assert!(passes(no), "{no}");
        }
        assert!(!passes("c:\\x\\code.exe"));
        assert!(keeps_tabs("c:\\program files\\google\\chrome\\application\\chrome.exe"));
        assert!(!keeps_tabs("c:\\x\\firefox.exe"));
    }

    #[test]
    fn a_process_tells_how_it_was_started() {
        let line = command_line(std::process::id()).expect("our own");
        assert!(!line.is_empty());
        let file = std::env::current_exe().expect("us").with_file_name("hisobot 1.txt");
        std::fs::write(&file, "x").expect("a file");
        let named = file.display().to_string();
        assert_eq!(file_of(&format!("\"C:\\a b\\notepad.exe\" \"{named}\"")), Some(named));
        assert_eq!(file_of("code.exe --type=renderer"), None);
        let _ = std::fs::remove_file(file);
    }
}
