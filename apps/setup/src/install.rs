//! Puts the files in place, laid out as the dock's own updates
//! (`apps/dock/src/update.rs`) expect: new files wait in `yangi`, the ones
//! they replace stay in `oldingi`.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, ensure};

use crate::{payload, system, words::Stop};

/// What an installation consists of; nothing else in its folder is touched.
/// The same list as in the dock's `update.rs`.
pub const PARTS: [&str; 7] = [
    "veluna.exe",
    "veluna-settings.exe",
    "veluna_hook.dll",
    "WebView2Loader.dll",
    "wallpapers",
    "LICENSE",
    "ochir.ps1",
];
/// Without these a version is not whole.
const NEEDED: [&str; 4] = [PARTS[0], PARTS[1], PARTS[2], PARTS[3]];
const PREVIOUS: &str = "oldingi";
const STAGED: &str = "yangi";

/// Everything Setup writes to; tests bring their own.
pub struct Place {
    pub install: PathBuf,
    pub shortcut: PathBuf,
    /// Where the dock keeps its updates.
    pub updates: PathBuf,
    /// The key under HKCU in the list of installed programs.
    pub uninstall: String,
}

impl Place {
    pub fn of_this_user() -> Result<Self> {
        let folder = |name: &str| {
            let path = env::var_os(name).map(PathBuf::from);
            path.filter(|path| path.is_absolute())
                .with_context(|| format!("{name} topilmadi"))
        };
        let (local, roaming) = (folder("LOCALAPPDATA")?, folder("APPDATA")?);
        Ok(Self {
            install: local.join(r"Programs\Veluna"),
            shortcut: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Veluna.lnk"),
            updates: local.join(r"Veluna\yangilanish"),
            uninstall: r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Veluna".into(),
        })
    }
}

/// Installs `zip`, or leaves everything as it was.
pub fn install(place: &Place, zip: &[u8], report: &dyn Fn(f32)) -> Result<()> {
    let install = &place.install;
    // An update uses the same folders, and runs from its own.
    ensure!(
        system::running("veluna.exe", &place.updates).is_empty(),
        Stop::Updating
    );
    let dock = install.join(PARTS[0]);
    let fresh = !dock.exists();
    let staged = install.join(STAGED);
    let mut stopped = false;
    let done = (|| {
        // Everything slow comes first, while an old dock still runs.
        if staged.exists() {
            fs::remove_dir_all(&staged)?;
        }
        fs::create_dir_all(&staged).with_context(|| staged.display().to_string())?;
        payload::unpack(zip, Some(&staged), &|part| report(part * 0.8))?;
        ensure!(
            NEEDED.iter().all(|part| staged.join(part).is_file()),
            "paket to'liq emas"
        );
        stopped = system::stop(install)?;
        report(0.9);
        let brought = swap(install)?;
        let listed = system::shortcut(place).and_then(|()| system::list(place, size(install)));
        if let Err(error) = listed {
            put_back(install, &brought)?;
            if fresh {
                let _ = fs::remove_file(&place.shortcut);
                system::unlist(place);
            }
            return Err(error);
        }
        Ok(())
    })();
    if let Err(error) = done {
        let _ = fs::remove_dir_all(&staged);
        // Only if nothing is left in it.
        let _ = fs::remove_dir(install);
        if stopped && dock.exists() {
            system::start(&dock);
        }
        return Err(error);
    }
    // An update cut short earlier would bring its old files back.
    let _ = fs::remove_file(place.updates.join("jurnal.txt"));
    report(1.0);
    Ok(())
}

/// A virus scanner may hold a new file for a moment.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(error) if tries < 12 && matches!(error.raw_os_error(), Some(5 | 32)) => {
                tries += 1;
                thread::sleep(Duration::from_millis(250));
            }
            done => return done,
        }
    }
}

/// Moves the parts found in `from` to `to`, all of them or none.
fn move_parts(parts: &[&'static str], from: &Path, to: &Path) -> Result<()> {
    let mut moved: Vec<&str> = Vec::new();
    for &part in parts {
        if !from.join(part).exists() {
            continue;
        }
        if let Err(error) = rename(&from.join(part), &to.join(part)) {
            for back in moved {
                let _ = rename(&to.join(back), &from.join(back));
            }
            return Err(error).with_context(|| format!("{part} ko'chmadi"));
        }
        moved.push(part);
    }
    Ok(())
}

/// Swaps the staged files in and says which parts they were. The files they
/// replace are kept.
fn swap(install: &Path) -> Result<Vec<&'static str>> {
    let (previous, staged) = (install.join(PREVIOUS), install.join(STAGED));
    // The hook of the version before may still be loaded somewhere. The dock
    // removes folders of this name once it runs well.
    if previous.exists() && fs::remove_dir_all(&previous).is_err() {
        let aside = install.join(format!("{PREVIOUS}-{}", std::process::id()));
        rename(&previous, &aside)?;
    }
    fs::create_dir_all(&previous)?;
    let brought: Vec<&str> = PARTS
        .into_iter()
        .filter(|part| staged.join(part).exists())
        .collect();
    let swapped = move_parts(&brought, install, &previous).and_then(|()| {
        move_parts(&brought, &staged, install)
            .inspect_err(|_| drop(move_parts(&brought, &previous, install)))
    });
    // Nothing was there before: no empty folder either.
    let _ = fs::remove_dir(&previous);
    swapped?;
    let _ = fs::remove_dir_all(&staged);
    Ok(brought)
}

/// Undoes a whole swap.
fn put_back(install: &Path, brought: &[&'static str]) -> Result<()> {
    let (previous, failed) = (
        install.join(PREVIOUS),
        install.join(format!("yaroqsiz-{}", std::process::id())),
    );
    fs::create_dir_all(&failed)?;
    move_parts(brought, install, &failed)?;
    move_parts(brought, &previous, install)?;
    let _ = fs::remove_dir(&previous);
    let _ = fs::remove_dir_all(&failed);
    Ok(())
}

fn size(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(about) if about.is_dir() => size(&entry.path()),
            Ok(about) => about.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;
    use crate::payload::tests::zip;

    const FILE_SHARE_READ: u32 = 1;

    fn place(name: &str) -> Result<(PathBuf, Place)> {
        let root = env::temp_dir().join(format!("veluna-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        let place = Place {
            install: root.join(r"Programs\Veluna"),
            shortcut: root.join(r"menyu\Veluna.lnk"),
            updates: root.join("yangilanish"),
            uninstall: format!(r"Software\VelunaSetupSinov-{name}-{}", std::process::id()),
        };
        Ok((root, place))
    }

    fn release(text: &[u8]) -> Result<Vec<u8>> {
        zip(&[
            ("veluna.exe", text),
            ("veluna-settings.exe", text),
            ("veluna_hook.dll", text),
            ("WebView2Loader.dll", text),
            ("wallpapers/a.jpg", text),
            ("ochir.ps1", text),
        ])
    }

    #[test]
    fn a_first_install_and_one_over_it() -> Result<()> {
        let (root, place) = place("ustiga")?;
        let read = |part: &str| fs::read_to_string(place.install.join(part));
        install(&place, &release(b"one")?, &|_| ())?;
        assert_eq!(read("veluna.exe")?, "one");
        assert_eq!(read("wallpapers/a.jpg")?, "one");
        assert!(place.shortcut.is_file());
        assert!(!place.install.join(PREVIOUS).exists() && !place.install.join(STAGED).exists());
        assert_eq!(
            system::listed(&place, "InstallLocation"),
            Some(place.install.display().to_string())
        );
        fs::write(place.install.join("mine.txt"), "mine")?;
        fs::create_dir_all(&place.updates)?;
        fs::write(place.updates.join("jurnal.txt"), "almashish\nx")?;
        install(&place, &release(b"two")?, &|_| ())?;
        assert_eq!(read("wallpapers/a.jpg")?, "two");
        assert_eq!(read("oldingi/veluna.exe")?, "one", "kept as an update does");
        assert_eq!(read("mine.txt")?, "mine");
        assert!(!place.updates.join("jurnal.txt").exists());
        system::unlist(&place);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_failure_leaves_the_old_files() -> Result<()> {
        let (root, place) = place("qaytish")?;
        let read = |part: &str| fs::read_to_string(place.install.join(part));
        assert!(install(&place, &zip(&[("veluna.exe", b"x")])?, &|_| ()).is_err());
        assert!(!place.install.exists(), "nothing of a failed first install");
        install(&place, &release(b"one")?, &|_| ())?;
        // A folder where the shortcut goes: the last step fails.
        fs::remove_file(&place.shortcut)?;
        fs::create_dir_all(place.shortcut.join("x"))?;
        assert!(install(&place, &release(b"two")?, &|_| ()).is_err());
        assert_eq!(read("veluna.exe")?, "one");
        assert_eq!(read("wallpapers/a.jpg")?, "one");
        // A file that cannot be moved: the swap itself fails half way.
        fs::remove_dir_all(&place.shortcut)?;
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(place.install.join("ochir.ps1"))?;
        assert!(install(&place, &release(b"two")?, &|_| ()).is_err());
        drop(held);
        for part in ["veluna.exe", "wallpapers/a.jpg", "ochir.ps1"] {
            assert_eq!(read(part)?, "one", "{part}");
        }
        assert!(!place.install.join(STAGED).exists());
        system::unlist(&place);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    #[ignore = "VELUNA_ZIP: the release zip to install into a temporary folder"]
    fn a_real_release_installs() -> Result<()> {
        let (root, place) = place("haqiqiy")?;
        let zip = fs::read(env::var("VELUNA_ZIP")?)?;
        install(&place, &zip, &|_| ())?;
        install(&place, &zip, &|_| ())?;
        for part in PARTS {
            assert!(place.install.join(part).exists(), "{part}");
        }
        println!("{} KB", size(&place.install) / 1024);
        system::unlist(&place);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
