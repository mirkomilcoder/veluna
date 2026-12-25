//! Keeps the desktop's folders blue where the user chose Veluna's folder icon.
//!
//! Windows draws its own yellow folder over one that has files, unless the
//! folder names an icon itself: a hidden `desktop.ini`, as Windows' own
//! "Change icon" writes. Only folders without one are touched, only while
//! `design/ikonlar/papkalar-kok.ps1` left its mark, which `-Qaytar` removes.

use std::{
    fs,
    io::Write,
    os::windows::{ffi::OsStrExt, fs::{MetadataExt, OpenOptionsExt}},
    path::{Path, PathBuf},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::WAIT_OBJECT_0,
        Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME,
            FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
            FindFirstChangeNotificationW, FindNextChangeNotification, SetFileAttributesW,
        },
        System::Threading::{
            GetCurrentThread, INFINITE, SetThreadPriority, THREAD_PRIORITY_LOWEST,
            WaitForSingleObject,
        },
        UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath},
    },
    core::HSTRING,
};

const INI: &str = "[.ShellClassInfo]\r\nIconResource=%LOCALAPPDATA%\\Veluna\\ikonlar\\papka-2.ico,0\r\n";
/// A folder being filled changes many times; it is looked at once after it.
const SETTLE: Duration = Duration::from_secs(2);

/// Whether the user asked for blue folders here.
fn wanted() -> bool {
    std::env::var_os("LOCALAPPDATA").is_some_and(|local| {
        let icons = Path::new(&local).join(r"Veluna\ikonlar");
        icons.join("papkalar").exists() && icons.join("papka-2.ico").exists()
    })
}

/// Looks after the desktop's folders for as long as Veluna runs, asleep until
/// something on the desktop changes.
pub fn keep() {
    if !wanted() {
        return;
    }
    let _ = std::thread::Builder::new().name("veluna-folders".into()).spawn(|| {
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
        while wanted() {
            paint_all(&desktop);
            // SAFETY: The handle is open until the end.
            unsafe {
                if WaitForSingleObject(change, INFINITE) != WAIT_OBJECT_0 {
                    break;
                }
                std::thread::sleep(SETTLE);
                if FindNextChangeNotification(change).is_err() {
                    break;
                }
            }
        }
        // SAFETY: Opened above, closed once.
        let _ = unsafe { FindCloseChangeNotification(change) };
    });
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

fn paint_all(place: &Path) {
    for entry in fs::read_dir(place).into_iter().flatten().flatten() {
        let Ok(data) = entry.metadata() else { continue };
        let special = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT;
        if data.is_dir() && data.file_attributes() & special.0 == 0 {
            let _ = paint(&entry.path(), data.file_attributes());
        }
    }
}

/// Gives a folder with files the icon. An empty one shows it without help,
/// and may still be waiting for its name.
fn paint(folder: &Path, attributes: u32) -> std::io::Result<()> {
    let ini = folder.join("desktop.ini");
    if ini.exists() || fs::read_dir(folder)?.next().is_none() {
        return Ok(());
    }
    let text: Vec<u8> = "\u{feff}"
        .encode_utf16()
        .chain(INI.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    // `create_new`: never over a file that came in between.
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes((FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0)
        .open(&ini)?
        .write_all(&text)?;
    // Not into the user's commits.
    let info = folder.join(r".git\info");
    if info.is_dir() {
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
    }
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: The path ends in a zero and lives for the calls. Read-only on a
    // folder only tells the shell to look for `desktop.ini`.
    unsafe {
        let _ = SetFileAttributesW(
            windows::core::PCWSTR(path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(attributes) | FILE_ATTRIBUTE_READONLY,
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
        paint_all(&place);
        paint_all(&place);
        assert!(!place.join(r"empty\desktop.ini").exists());
        assert_eq!(fs::read_to_string(place.join(r"own\desktop.ini")).unwrap(), "mine");
        let written = fs::read(place.join(r"full\desktop.ini")).unwrap();
        assert_eq!(written[..4], [0xff, 0xfe, b'[', 0]);
        let folder = fs::metadata(place.join("full")).unwrap().file_attributes();
        assert_ne!(folder & FILE_ATTRIBUTE_READONLY.0, 0);
        let list = fs::read_to_string(place.join(r"code\.git\info\exclude")).unwrap();
        assert_eq!(list.matches("desktop.ini").count(), 1);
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
