//! What Setup asks of Windows: the programs that run, the shortcut and the
//! list of installed programs.

use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE, HWND, LPARAM, WPARAM},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IPersistFile,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_DWORD,
                REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCreateKeyExW,
                RegDeleteTreeW, RegGetValueW, RegSetValueExW,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
            },
        },
        UI::{
            Shell::{IShellLinkW, ShellLink},
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, Owned, PWSTR},
};

use crate::{install::Place, words::Stop};

const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;
const PAGE: &str = "https://github.com/mirkomilcoder/veluna";
/// The dock closes well within this unless it waits for the user.
const PATIENCE: Duration = Duration::from_secs(15);

fn image(id: u32) -> Option<PathBuf> {
    let mut path = vec![0; 32 * 1024];
    let mut length = path.len() as u32;
    // SAFETY: The buffer holds `length` characters; the handle closes on drop.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let process = Owned::new(process);
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]).into())
}

fn within(path: &Path, folder: &Path) -> bool {
    let plain = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    plain(path).starts_with(plain(folder))
}

/// The processes called `name` whose program lies inside `folder`.
pub fn running(name: &str, folder: &Path) -> Vec<u32> {
    let mut found = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: The snapshot closes on drop and `entry` carries its size.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let list: Owned<HANDLE> = Owned::new(list);
        let mut next = Process32FirstW(*list, &mut entry);
        while next.is_ok() {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            let id = entry.th32ProcessID;
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name)
                && image(id).is_some_and(|path| within(&path, folder))
            {
                found.push(id);
            }
            next = Process32NextW(*list, &mut entry);
        }
    }
    found
}

fn gone(name: &str, folder: &Path, limit: Duration) -> bool {
    let start = Instant::now();
    while !running(name, folder).is_empty() {
        if start.elapsed() > limit {
            return false;
        }
        thread::sleep(Duration::from_millis(250));
    }
    true
}

unsafe extern "system" fn close_window(window: HWND, ids: LPARAM) -> BOOL {
    let mut id = 0;
    // SAFETY: `ids` is the list `stop` lends for the time of the call.
    unsafe {
        let ids = &*(ids.0 as *const Vec<u32>);
        GetWindowThreadProcessId(window, Some(&mut id));
        if ids.contains(&id) && IsWindowVisible(window).as_bool() {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    true.into()
}

/// Closes the Veluna installed in `install`, and says whether it ran. A copy
/// started from anywhere else is left alone.
pub fn stop(install: &Path) -> Result<bool> {
    let (dock, settings) = ("veluna.exe", "veluna-settings.exe");
    let ran = !running(dock, install).is_empty();
    if ran {
        Command::new(install.join(dock))
            .arg("--quit")
            .current_dir(env::temp_dir())
            .creation_flags(DETACHED)
            .spawn()?;
        if !gone(dock, install, PATIENCE) {
            bail!(Stop::Running);
        }
    }
    let ids = running(settings, install);
    if !ids.is_empty() {
        // SAFETY: The callback only uses `ids` during the call.
        let _ = unsafe { EnumWindows(Some(close_window), LPARAM(&raw const ids as isize)) };
        // One kept warm in the background has no window to ask.
        if !gone(settings, install, Duration::from_secs(2)) {
            for id in running(settings, install) {
                // SAFETY: A process of this installation, looked up just now.
                unsafe {
                    if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, id) {
                        let _ = TerminateProcess(*Owned::new(process), 1);
                    }
                }
            }
            if !gone(settings, install, Duration::from_secs(5)) {
                bail!(Stop::Running);
            }
        }
    }
    Ok(ran)
}

/// Starts the dock the way a click would: through Explorer, so that it never
/// gets more rights than the user's other programs.
pub fn start(dock: &Path) {
    let explorer = env::var_os("SystemRoot").map(|system| Path::new(&system).join("explorer.exe"));
    let started = explorer.is_some_and(|explorer| Command::new(explorer).arg(dock).spawn().is_ok());
    if !started {
        let _ = Command::new(dock).creation_flags(DETACHED).spawn();
    }
}

/// "Veluna" in the Start menu. It opens the settings, which start the dock
/// if it does not run.
pub fn shortcut(place: &Place) -> Result<()> {
    if let Some(menu) = place.shortcut.parent() {
        fs::create_dir_all(menu)?;
    }
    let target = HSTRING::from(place.install.join("veluna-settings.exe").as_path());
    // SAFETY: COM lives on this thread for as long as the objects do.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let saved = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&target)?;
            link.SetWorkingDirectory(&HSTRING::from(place.install.as_path()))?;
            link.SetDescription(&HSTRING::from("Veluna OS"))?;
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(place.shortcut.as_path()), true)
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        saved.context("Start menyu yorlig'i yozilmadi")
    }
}

fn set(key: HKEY, name: &str, kind: REG_VALUE_TYPE, value: &[u8]) -> Result<()> {
    // SAFETY: An open key and a value that outlives the call.
    unsafe { RegSetValueExW(key, &HSTRING::from(name), None, kind, Some(value)) }.ok()?;
    Ok(())
}

/// Adds Veluna to the list of installed programs.
pub fn list(place: &Place, bytes: u64) -> Result<()> {
    let install = place.install.display();
    let texts = [
        ("DisplayName", "Veluna".to_owned()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_owned()),
        ("Publisher", "Mirkomil Noraliyev".to_owned()),
        ("DisplayIcon", format!(r"{install}\veluna-settings.exe")),
        ("InstallLocation", install.to_string()),
        (
            "UninstallString",
            format!(
                "powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -WindowStyle Hidden \
                 -File \"{install}\\ochir.ps1\""
            ),
        ),
        ("URLInfoAbout", PAGE.to_owned()),
    ];
    let numbers = [
        ("NoModify", 1),
        ("NoRepair", 1),
        (
            "EstimatedSize",
            u32::try_from(bytes / 1024).unwrap_or(u32::MAX),
        ),
    ];
    let mut key = HKEY::default();
    // SAFETY: The key is written once and closes on drop.
    let key = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(&place.uninstall),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        Owned::new(key)
    };
    for (name, text) in texts {
        let wide: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        set(*key, name, REG_SZ, &wide)?;
    }
    for (name, number) in numbers {
        set(*key, name, REG_DWORD, &u32::to_le_bytes(number))?;
    }
    Ok(())
}

pub fn unlist(place: &Place) {
    // SAFETY: Removes only the key this installation made.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&place.uninstall)) };
}

fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: `value` and `size` describe one buffer.
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&value[..(size as usize / 2).saturating_sub(1)]))
}

#[cfg(test)]
pub fn listed(place: &Place, name: &str) -> Option<String> {
    text(HKEY_CURRENT_USER, &place.uninstall, name)
}

/// Whether the settings window has the WebView2 runtime it needs.
pub fn has_webview() -> bool {
    let id = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\WOW6432Node\{id}")),
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{id}")),
        (HKEY_CURRENT_USER, format!(r"Software\{id}")),
    ]
    .iter()
    .filter_map(|(root, key)| text(*root, key, "pv"))
    .any(|version| !version.is_empty() && version != "0.0.0.0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_inside_the_folder_count() -> Result<()> {
        let exe = env::current_exe()?;
        let (folder, name) = (
            exe.parent().context("folder")?,
            exe.file_name().context("name")?,
        );
        let name = name.to_string_lossy();
        assert!(running(&name, folder).contains(&std::process::id()));
        assert!(running(&name, &folder.join("other")).is_empty());
        assert!(!within(
            Path::new(r"C:\a\Veluna2\veluna.exe"),
            Path::new(r"C:\a\Veluna")
        ));
        assert!(within(
            Path::new(r"C:\A\VELUNA\veluna.exe"),
            Path::new(r"C:\a\Veluna")
        ));
        Ok(())
    }
}
