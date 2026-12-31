//! Gives the desktop's folders Veluna's icon where the user asked for it: glass
//! in the living wallpaper's colours, or the blue one.
//!
//! Windows draws its own yellow folder over one that has files, unless the
//! folder names an icon itself: a hidden `desktop.ini`, as Windows' own
//! "Change icon" writes. Only folders without one are touched, and what was
//! written here goes again when the user no longer wants it. The blue icon is
//! for those whose mark `design/ikonlar/papkalar-kok.ps1` left.

use std::{
    fs,
    io::Write,
    os::windows::{ffi::OsStrExt, fs::{MetadataExt, OpenOptionsExt}},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME,
            FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
            FindFirstChangeNotificationW, FindNextChangeNotification, SetFileAttributesW,
        },
        System::Threading::{
            CreateEventW, GetCurrentThread, INFINITE, SetEvent, SetThreadPriority,
            THREAD_PRIORITY_LOWEST, WaitForMultipleObjects,
        },
        UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath},
    },
    core::HSTRING,
};

/// Every icon of ours lies here, and only what names one of them is ours.
const ICONS: &str = r"%LOCALAPPDATA%\Veluna\ikonlar\";
const BLUE: &str = "papka-2";
/// A folder being filled changes many times; it is looked at once after it.
const SETTLE: Duration = Duration::from_secs(2);

/// One look of the glass: its name and the icon file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub name: &'static str,
    pub icon: &'static [u8],
}

fn ini(icon: &str) -> String {
    format!("[.ShellClassInfo]\r\nIconResource={ICONS}{icon}.ico,0\r\n")
}

fn icons() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|local| Path::new(&local).join(r"Veluna\ikonlar"))
}

/// Whether the user asked for blue folders here, long ago.
fn blue() -> bool {
    icons().is_some_and(|icons| icons.join("papkalar").exists() && icons.join("papka-2.ico").exists())
}

/// What the folders are to wear, and the bell that tells of a change.
struct Wish {
    look: Mutex<Option<Look>>,
    bell: isize,
}

impl Wish {
    fn look(&self) -> MutexGuard<'_, Option<Look>> {
        self.look.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn bell(&self) -> HANDLE {
        HANDLE(self.bell as *mut _)
    }
}

/// Looks after the desktop's folders for as long as Veluna runs, asleep until
/// something on the desktop changes or another look is asked for. Calling it
/// again with the same look costs nothing.
pub fn keep(look: Option<Look>) {
    static WISH: OnceLock<Option<Wish>> = OnceLock::new();
    let mut first = false;
    let wish = WISH.get_or_init(|| {
        first = true;
        // SAFETY: An event without a name, kept to the end of the program.
        let bell = unsafe { CreateEventW(None, false, false, None) }.ok()?;
        Some(Wish { look: Mutex::new(look), bell: bell.0 as isize })
    });
    let Some(wish) = wish else { return };
    if first {
        let _ = std::thread::Builder::new().name("veluna-folders".into()).spawn(|| watch(wish));
    } else if std::mem::replace(&mut *wish.look(), look) != look {
        // SAFETY: Our own event.
        let _ = unsafe { SetEvent(wish.bell()) };
    }
}

fn watch(wish: &Wish) {
    // SAFETY: This thread's own handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
    let Some(desktop) = desktop() else { return };
    // SAFETY: The string lives for the call; the handle is closed below.
    let Ok(change) = (unsafe {
        FindFirstChangeNotificationW(
            &HSTRING::from(desktop.as_path()),
            false,
            FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    }) else {
        return;
    };
    loop {
        let look = *wish.look();
        match look {
            Some(look) => {
                let ready = icons().is_some_and(|icons| {
                    let file = icons.join(format!("shisha-{}.ico", look.name));
                    file.exists()
                        || (fs::create_dir_all(&icons).is_ok() && fs::write(file, look.icon).is_ok())
                });
                if ready {
                    paint_all(&desktop, Some(&format!("shisha-{}", look.name)));
                }
            }
            None if blue() => paint_all(&desktop, Some(BLUE)),
            None => paint_all(&desktop, None),
        }
        // SAFETY: Both handles are open until the end.
        unsafe {
            let woken = WaitForMultipleObjects(&[change, wish.bell()], false, INFINITE);
            if woken == WAIT_OBJECT_0 {
                std::thread::sleep(SETTLE);
                if FindNextChangeNotification(change).is_err() {
                    break;
                }
            } else if woken.0 != WAIT_OBJECT_0.0 + 1 {
                break;
            }
        }
    }
    // SAFETY: Opened above, closed once.
    let _ = unsafe { FindCloseChangeNotification(change) };
}

fn desktop() -> Option<PathBuf> {
    // SAFETY: The shell allocates the string; it is freed once.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(path.0.cast()));
        text.ok().map(PathBuf::from)
    }
}

/// Every plain folder on the desktop gets `icon`; `None` takes ours away.
fn paint_all(place: &Path, icon: Option<&str>) {
    for entry in fs::read_dir(place).into_iter().flatten().flatten() {
        let Ok(data) = entry.metadata() else { continue };
        let special = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT;
        if data.is_dir() && data.file_attributes() & special.0 == 0 {
            let _ = paint(&entry.path(), data.file_attributes(), icon);
        }
    }
}

fn wide(text: &str) -> Vec<u8> {
    "\u{feff}"
        .encode_utf16()
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Whether a `desktop.ini` is one written here, whichever icon it names: a
/// file with a single line more was touched by someone else.
fn ours(text: &[u8]) -> bool {
    let (Some(head), Some(tail)) = (
        wide(&ini("")).strip_suffix(&wide(".ico,0\r\n")[2..]).map(<[u8]>::to_vec),
        wide(".ico,0\r\n").get(2..).map(<[u8]>::to_vec),
    ) else {
        return false;
    };
    text.len() < 512
        && text.strip_prefix(&head[..]).and_then(|rest| rest.strip_suffix(&tail[..])).is_some_and(|name| {
            name.chunks(2).all(|unit| {
                unit[1] == 0 && (unit[0].is_ascii_alphanumeric() || unit[0] == b'-')
            })
        })
}

/// Gives a folder with files the icon. An empty one may still be waiting for
/// its name, and gets it with its first file.
fn paint(folder: &Path, attributes: u32, icon: Option<&str>) -> std::io::Result<()> {
    let file = folder.join("desktop.ini");
    let known = match fs::read(&file) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let hidden = (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0;
    match (&known, icon) {
        // Someone else's file is left as it is.
        (Some(text), _) if !ours(text) => return Ok(()),
        (None, None) => return Ok(()),
        (Some(_), None) => fs::remove_file(&file)?,
        (Some(text), Some(icon)) => {
            let new = wide(&ini(icon));
            if *text == new {
                return Ok(());
            }
            // A hidden file is only opened for writing under its own attributes.
            fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .create(true)
                .attributes(hidden)
                .open(&file)?
                .write_all(&new)?;
        }
        (None, Some(icon)) => {
            if fs::read_dir(folder)?.next().is_none() {
                return Ok(());
            }
            // `create_new`: never over a file that came in between.
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .attributes(hidden)
                .open(&file)?
                .write_all(&wide(&ini(icon)))?;
            keep_out_of_commits(folder)?;
        }
    }
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let attributes = if icon.is_some() {
        attributes | FILE_ATTRIBUTE_READONLY.0
    } else {
        attributes & !FILE_ATTRIBUTE_READONLY.0
    };
    // SAFETY: The path ends in a zero and lives for the calls. Read-only on a
    // folder only tells the shell to look for `desktop.ini`.
    unsafe {
        let _ = SetFileAttributesW(
            windows::core::PCWSTR(path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(attributes),
        );
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            Some(path.as_ptr().cast()),
            None,
        );
    }
    Ok(())
}

fn keep_out_of_commits(folder: &Path) -> std::io::Result<()> {
    let info = folder.join(r".git\info");
    if !info.is_dir() {
        return Ok(());
    }
    let list = info.join("exclude");
    let has = fs::read_to_string(&list)
        .is_ok_and(|text| text.lines().any(|line| line.trim() == "desktop.ini"));
    if !has {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(list)?
            .write_all(b"\ndesktop.ini\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_with_files_and_no_icon_of_their_own_are_painted() {
        let place = std::env::temp_dir().join(format!("veluna-folders-{}", std::process::id()));
        for name in ["empty", "full", "own", r"code\.git\info"] {
            fs::create_dir_all(place.join(name)).unwrap();
        }
        fs::write(place.join(r"full\a.txt"), "a").unwrap();
        fs::write(place.join(r"own\desktop.ini"), "mine").unwrap();
        paint_all(&place, Some(BLUE));
        paint_all(&place, Some(BLUE));
        assert!(!place.join(r"empty\desktop.ini").exists());
        assert_eq!(fs::read_to_string(place.join(r"own\desktop.ini")).unwrap(), "mine");
        let written = fs::read(place.join(r"full\desktop.ini")).unwrap();
        assert_eq!(written[..4], [0xff, 0xfe, b'[', 0]);
        assert!(ours(&written) && !ours(b"mine"));
        // Another look goes over ours, and over nobody else's.
        paint_all(&place, Some("shisha-silver"));
        assert_eq!(fs::read(place.join(r"full\desktop.ini")).unwrap(), wide(&ini("shisha-silver")));
        assert_eq!(fs::read_to_string(place.join(r"own\desktop.ini")).unwrap(), "mine");
        let folder = fs::metadata(place.join("full")).unwrap().file_attributes();
        assert_ne!(folder & FILE_ATTRIBUTE_READONLY.0, 0);
        let list = fs::read_to_string(place.join(r"code\.git\info\exclude")).unwrap();
        assert_eq!(list.matches("desktop.ini").count(), 1);
        // Taken back: as if it had never been there.
        paint_all(&place, None);
        assert!(!place.join(r"full\desktop.ini").exists());
        assert!(place.join(r"own\desktop.ini").exists());
        let folder = fs::metadata(place.join("full")).unwrap().file_attributes();
        assert_eq!(folder & FILE_ATTRIBUTE_READONLY.0, 0);
        paint_all(&place, Some(BLUE));
        // Files can still be added, and the folder renamed and deleted.
        fs::write(place.join(r"full\b.txt"), "b").unwrap();
        fs::rename(place.join("full"), place.join("renamed")).unwrap();
        for name in ["renamed", "code"] {
            let mut free = fs::metadata(place.join(name)).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            free.set_readonly(false);
            fs::set_permissions(place.join(name), free).unwrap();
        }
        fs::remove_dir_all(&place).unwrap();
    }
}
