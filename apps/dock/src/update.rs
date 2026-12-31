//! Veluna's own updates. Every couple of minutes one small request asks which
//! release of `mirkomilcoder/veluna` is the newest; only a newer one is
//! downloaded, checked against the key built into this program and offered on
//! the live island. Nothing is installed without a click.
//!
//! The new version is put in place by its own `veluna.exe`, from where it was
//! unpacked. It keeps the old files, watches the new dock start, and puts the
//! old ones back if it does not come up healthy; that version is then never
//! offered again. A journal and an entry Windows runs at the next sign-in
//! finish or undo an update cut short by a power failure.

use std::{
    fs,
    io::{Read, Write as _},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use veluna_shell::{
    dock_link, log,
    updates::{self, State},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, LPARAM, WAIT_OBJECT_0, WPARAM},
        Security::Cryptography::{
            BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE,
            BCRYPT_SHA256_ALG_HANDLE, BCryptDestroyKey, BCryptHash, BCryptImportKeyPair,
            BCryptVerifySignature,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
            Threading::{
                OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{
            FindWindowW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL,
        },
    },
    core::{Owned, w},
};

pub const FLAG: &str = "--update-apply";
pub const RECOVER_FLAG: &str = "--update-recover";
const RELEASE: &str = "https://github.com/mirkomilcoder/veluna/releases/latest/download/";
/// The public half of the key that signs releases, as `BCryptImportKeyPair` reads it.
const KEY: &[u8] = include_bytes!("../../../assets/yangilanish.pub");
const MAX_MANIFEST: u64 = 16 * 1024;
const MAX_PACKAGE: u64 = 200 * 1024 * 1024;
/// A dock that answers this long after starting is a healthy one.
const SETTLED: Duration = Duration::from_secs(12);
/// The new dock has this long to become healthy.
const PATIENCE: Duration = Duration::from_secs(75);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED: u32 = 0x0000_0008 | 0x0000_0200;
/// What an installation consists of; nothing else in its folder is touched.
const PARTS: [&str; 7] = [
    "veluna.exe",
    "veluna-settings.exe",
    "veluna_hook.dll",
    "WebView2Loader.dll",
    "wallpapers",
    "LICENSE",
    "ochir.ps1",
];
/// Without these an unpacked version is not whole.
const NEEDED: [&str; 4] = [PARTS[0], PARTS[1], PARTS[2], PARTS[3]];
const PREVIOUS: &str = "oldingi";
/// Where the new files wait beside the old ones, on the same disk.
const STAGED: &str = "yangi";
/// What an update is doing: the folder, and whether files are being swapped
/// or the new version is being watched.
const JOURNAL: &str = "jurnal.txt";
const SWAPPING: &str = "almashish";
const WATCHING: &str = "kuzatish";

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    file: String,
    size: u64,
    sha256: String,
    signature: String,
}

struct Ready {
    version: String,
    folder: PathBuf,
}

static READY: Mutex<Option<Ready>> = Mutex::new(None);
static LOOKING: AtomicBool = AtomicBool::new(false);
/// The version whose offer was closed: quiet about it until the dock starts
/// again. A newer one is offered all the same.
static CLOSED: Mutex<Option<String>> = Mutex::new(None);
/// The version last tried after a glance, how often, and when.
static TRIED: Mutex<Option<(String, u32, Instant)>> = Mutex::new(None);

fn home() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").context("no LOCALAPPDATA")?;
    Ok(PathBuf::from(local).join("Veluna").join("yangilanish"))
}

/// Major, minor and patch; anything else is no version of ours.
fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| {
        (!part.is_empty() && part.len() < 6 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    });
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(parsed)
}

fn hex(text: &str) -> Option<Vec<u8>> {
    (text.len().is_multiple_of(2) && text.is_ascii())
        .then(|| {
            (0..text.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
                .collect()
        })
        .flatten()
}

pub(crate) fn sha256(bytes: &[u8]) -> Result<[u8; 32]> {
    let mut hash = [0; 32];
    // SAFETY: A pseudo handle and buffers that outlive the call.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) }.ok()?;
    Ok(hash)
}

/// Whether `signature` is ours for `message`.
fn signed(key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool> {
    let hash = sha256(message)?;
    let mut handle = BCRYPT_KEY_HANDLE::default();
    // SAFETY: Buffers outlive the calls and the key is destroyed once.
    unsafe {
        BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            key,
            0,
        )
        .ok()?;
        let status = BCryptVerifySignature(handle, None, &hash, signature, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(handle);
        Ok(status.is_ok())
    }
}

impl Manifest {
    /// Everything that decides what gets installed is under the signature.
    fn message(&self) -> String {
        format!(
            "veluna\n{}\n{}\n{}\n{}",
            self.version, self.file, self.size, self.sha256
        )
    }

    fn check(&self, key: &[u8]) -> Result<()> {
        ensure!(parse(&self.version).is_some(), "versiya noto'g'ri");
        ensure!(
            self.file == format!("Veluna-{}.zip", self.version),
            "fayl nomi noto'g'ri"
        );
        ensure!(self.size <= MAX_PACKAGE, "paket juda katta");
        let signature = hex(&self.signature).context("imzo o'qilmadi")?;
        ensure!(
            signed(key, self.message().as_bytes(), &signature)?,
            "imzo mos emas"
        );
        Ok(())
    }
}

fn refused(home: &Path, version: &str) -> bool {
    fs::read_to_string(home.join("yaroqsiz.txt"))
        .is_ok_and(|list| list.lines().any(|line| line == version))
}

/// Asks only for the newest release's number, and looks further when it is
/// newer than this version and than the one that waits already.
pub fn glance() {
    if LOOKING.load(Ordering::Acquire) {
        return;
    }
    let _ = thread::Builder::new()
        .name("veluna-update".into())
        .spawn(|| {
            veluna_shell::power::set_thread_efficiency(true);
            // Offline or refused: the next glance is minutes away.
            let Some(version) = newest() else { return };
            let waits = READY
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .and_then(|ready| parse(&ready.version));
            let own = parse(env!("CARGO_PKG_VERSION")).max(waits);
            if parse(&version) > own
                && !home().is_ok_and(|home| refused(&home, &version))
                && try_again(&version)
            {
                look();
            }
        });
}

/// The number of the newest release, from where GitHub sends for its files:
/// one request, and nothing is downloaded.
fn newest() -> Option<String> {
    let response = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("Veluna/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?
        .head(format!("{RELEASE}veluna.json"))
        .send()
        .ok()?;
    let place = response.headers().get(reqwest::header::LOCATION)?;
    version_in(place.to_str().ok()?).map(str::to_owned)
}

/// `0.4.0` in `…/releases/download/v0.4.0/veluna.json`.
fn version_in(place: &str) -> Option<&str> {
    let (_, rest) = place.split_once("/releases/download/v")?;
    let (version, _) = rest.split_once('/')?;
    parse(version).is_some().then_some(version)
}

/// A release that is not whole yet, or does not come through, is asked for
/// again after 2, 4, 8… minutes: a package is far too big for every glance.
fn try_again(version: &str) -> bool {
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    let times = match tried.as_ref() {
        Some((last, times, when)) if last == version => {
            if when.elapsed() < Duration::from_secs(110 << (times - 1).min(8)) {
                return false;
            }
            times + 1
        }
        _ => 1,
    };
    *tried = Some((version.to_owned(), times, Instant::now()));
    true
}

/// Looks for a newer version away from the window's thread.
pub fn look() {
    if LOOKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = thread::Builder::new()
        .name("veluna-update".into())
        .spawn(|| {
            veluna_shell::power::set_thread_efficiency(true);
            updates::set_state(State::Looking, "");
            match find() {
                Ok(Some(ready)) => {
                    log::line(&format!("update ready: {}", ready.version));
                    updates::set_state(State::Ready, &ready.version);
                    *READY.lock().unwrap_or_else(PoisonError::into_inner) = Some(ready);
                    // Offered now, not at the next click or minute.
                    let _ = dock_link::ask_update(dock_link::UPDATE_READY);
                }
                Ok(None) => {
                    log::line("update: this is the newest version");
                    updates::set_state(State::Newest, env!("CARGO_PKG_VERSION"));
                }
                Err(error) => {
                    log::line(&format!("update: {error:#}"));
                    // What was found before still waits.
                    let ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
                    match ready.as_ref() {
                        Some(ready) => updates::set_state(State::Ready, &ready.version),
                        None => updates::set_state(State::Failed, ""),
                    }
                }
            }
            LOOKING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        LOOKING.store(false, Ordering::Release);
    }
}

fn find() -> Result<Option<Ready>> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15 * 60))
        .user_agent(concat!("Veluna/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let fetch = |file: &str, limit: u64| -> Result<Option<Vec<u8>>> {
        let response = client
            .get(format!("{RELEASE}{file}"))
            .send()
            .map_err(reqwest::Error::without_url)?;
        // No release has been published yet.
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        ensure!(
            response.status().is_success(),
            "GitHub {} javobini berdi",
            response.status().as_u16()
        );
        let mut bytes = Vec::new();
        response.take(limit + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= limit, "javob juda katta");
        Ok(Some(bytes))
    };
    let Some(manifest) = fetch("veluna.json", MAX_MANIFEST)? else {
        return Ok(None);
    };
    let manifest: Manifest = serde_json::from_slice(&manifest)?;
    manifest.check(KEY)?;
    let home = home()?;
    if parse(&manifest.version) <= parse(env!("CARGO_PKG_VERSION"))
        || refused(&home, &manifest.version)
    {
        return Ok(None);
    }
    let folder = home.join(&manifest.version);
    let ready = |folder: PathBuf, version: String| {
        Ok(Some(Ready { version, folder }))
    };
    // Unpacked before and only waiting for the user's yes.
    let seal = folder.with_extension("tamom");
    if whole(&folder) && fs::read_to_string(&seal).is_ok_and(|sum| sum == manifest.sha256) {
        return ready(folder, manifest.version);
    }
    let package = fetch(&manifest.file, manifest.size)?.context("paket topilmadi")?;
    ensure!(package.len() as u64 == manifest.size, "paket to'liq emas");
    ensure!(
        Some(sha256(&package)?.to_vec()) == hex(&manifest.sha256),
        "paket buzilgan"
    );
    let _ = fs::remove_file(&seal);
    let loose = folder.with_extension("ochilmoqda");
    for old in [&folder, &loose] {
        if old.exists() {
            fs::remove_dir_all(old)?;
        }
    }
    fs::create_dir_all(&loose)?;
    let archive = folder.with_extension("zip");
    fs::write(&archive, &package)?;
    let system = std::env::var_os("SystemRoot").context("no SystemRoot")?;
    let unpacked = Command::new(Path::new(&system).join("System32").join("tar.exe"))
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&loose)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    let _ = fs::remove_file(&archive);
    ensure!(unpacked.success(), "paket ochilmadi");
    ensure!(whole(&loose), "paket to'liq emas");
    fs::rename(&loose, &folder)?;
    fs::write(&seal, &manifest.sha256)?;
    ready(folder, manifest.version)
}

fn whole(folder: &Path) -> bool {
    NEEDED.iter().all(|part| folder.join(part).is_file())
}

/// Finds a newer version that is already unpacked and only waits for the
/// user's yes, so that it is offered again as soon as the PC is back on.
pub fn recall() {
    let _ = thread::Builder::new()
        .name("veluna-update".into())
        .spawn(|| {
            let Some(ready) = home().ok().and_then(|home| waiting(&home)) else {
                return;
            };
            updates::set_state(State::Ready, &ready.version);
            READY
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert(ready);
        });
}

/// The newest unpacked version in `home`. A folder gets a version for its
/// name only once everything in it was checked.
fn waiting(home: &Path) -> Option<Ready> {
    let own = parse(env!("CARGO_PKG_VERSION"))?;
    fs::read_dir(home)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let version = entry.file_name().into_string().ok()?;
            let number = parse(&version).filter(|number| *number > own)?;
            let folder = entry.path();
            (whole(&folder) && !refused(home, &version))
                .then_some((number, Ready { version, folder }))
        })
        .max_by_key(|(number, _)| *number)
        .map(|(_, ready)| ready)
}

/// Not this one now: quiet about it until the next start. Settings goes on
/// offering it.
pub fn later() {
    let version = READY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|ready| ready.version.clone());
    *CLOSED.lock().unwrap_or_else(PoisonError::into_inner) = version;
}

/// The version to offer, when it is another one than is `shown`.
pub fn offer(shown: Option<&str>) -> Option<Option<String>> {
    let (ready, closed) = (READY.try_lock().ok()?, CLOSED.try_lock().ok()?);
    let version = ready
        .as_ref()
        .map(|ready| ready.version.as_str())
        .filter(|version| closed.as_deref() != Some(*version));
    (version != shown).then(|| version.map(str::to_owned))
}

/// The user asked for it: the new version takes over from here.
pub fn install() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = (|| -> Result<()> {
        let ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
        let ready = ready.as_ref().context("tayyor versiya yo'q")?;
        let exe = std::env::current_exe()?;
        let here = exe.parent().context("dastur papkasi yo'q")?;
        Command::new(ready.folder.join("veluna.exe"))
            .arg(FLAG)
            .arg(here)
            .creation_flags(DETACHED)
            .spawn()?;
        Ok(())
    })();
    if let Err(error) = started {
        log::line(&format!("update could not start: {error:#}"));
        STARTED.store(false, Ordering::Release);
    } else {
        // Nothing more to answer; the new version starts in a moment.
        later();
    }
}

/// Moves the parts found in `from` to `to`, all of them or none.
fn move_parts(parts: &[&'static str], from: &Path, to: &Path) -> Result<()> {
    let mut moved: Vec<&str> = Vec::new();
    for &part in parts {
        if !from.join(part).exists() {
            continue;
        }
        if let Err(error) = fs::rename(from.join(part), to.join(part)) {
            for back in moved {
                let _ = fs::rename(to.join(back), from.join(back));
            }
            return Err(error).with_context(|| format!("{part} ko'chmadi"));
        }
        moved.push(part);
    }
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        fs::copy(from, to)?;
        // On the disk itself before anything counts on it.
        fs::OpenOptions::new().write(true).open(to)?.sync_all()?;
    }
    Ok(())
}

/// Copies the new files beside the old ones. The dock still runs meanwhile.
fn stage(new: &Path, install: &Path) -> Result<()> {
    let staged = install.join(STAGED);
    if staged.exists() {
        fs::remove_dir_all(&staged)?;
    }
    fs::create_dir_all(&staged)?;
    PARTS
        .iter()
        .filter(|part| new.join(part).exists())
        .try_for_each(|part| copy_all(&new.join(part), &staged.join(part)))
        .context("yangi fayllar yozilmadi")
}

/// Swaps the staged files in by renaming, keeping the ones they replace. A
/// part the new version does not bring stays as it was.
fn swap(install: &Path) -> Result<()> {
    let (previous, staged) = (install.join(PREVIOUS), install.join(STAGED));
    if previous.exists() {
        // The hook of the version before may still be loaded somewhere.
        if fs::remove_dir_all(&previous).is_err() {
            let aside = install.join(format!("{PREVIOUS}-{}", std::process::id()));
            fs::rename(&previous, aside)?;
        }
    }
    fs::create_dir_all(&previous)?;
    let brought: Vec<&str> = PARTS
        .into_iter()
        .filter(|part| staged.join(part).exists())
        .collect();
    move_parts(&brought, install, &previous)?;
    if let Err(error) = move_parts(&brought, &staged, install) {
        move_parts(&brought, &previous, install)?;
        return Err(error);
    }
    let _ = fs::remove_dir_all(&staged);
    Ok(())
}

/// The old files again, from wherever the swap had got to; the failed ones
/// go to a folder of their own.
fn put_back(install: &Path) -> Result<()> {
    let previous = install.join(PREVIOUS);
    let failed = install.join(format!("yaroqsiz-{}", std::process::id()));
    fs::create_dir_all(&failed)?;
    let kept: Vec<&str> = PARTS
        .into_iter()
        .filter(|part| previous.join(part).exists())
        .collect();
    move_parts(&kept, install, &failed)?;
    move_parts(&kept, &previous, install)?;
    let _ = fs::remove_dir_all(&failed);
    let _ = fs::remove_dir_all(install.join(STAGED));
    Ok(())
}

fn dock_window() -> Option<windows::Win32::Foundation::HWND> {
    // SAFETY: Read-only lookup of a window by its class.
    unsafe { FindWindowW(veluna_shell::dock_link::DOCK_WINDOW_CLASS, None) }.ok()
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

/// The process a dock runs in, to know for certain when it has ended.
fn dock_process() -> Option<Owned<HANDLE>> {
    let window = dock_window()?;
    let mut id = 0;
    // SAFETY: Looks up the window's process and opens it; closed on drop.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut id));
        OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id)
            .ok()
            .map(|handle| Owned::new(handle))
    }
}

/// Asks the dock to quit and waits for its process to end.
fn stop_dock(limit: Duration) -> bool {
    let process = dock_process();
    crate::app::request_quit();
    match process {
        // SAFETY: A live handle of ours.
        Some(process) => unsafe {
            WaitForSingleObject(*process, limit.as_millis() as u32) == WAIT_OBJECT_0
        },
        None => wait_for(limit, || dock_window().is_none()),
    }
}

/// Closes the settings of `install`. They stay in memory for a while after
/// their window closes, and would open again as the version before.
fn close_settings(install: &Path) {
    let within = |id: u32| {
        veluna_shell::tracker::process_image(id).is_some_and(|image| {
            let image = Path::new(&image);
            image.parent().is_some_and(|folder| {
                folder.as_os_str().eq_ignore_ascii_case(install.as_os_str())
                    || folder.as_os_str().eq_ignore_ascii_case(install.join(PREVIOUS).as_os_str())
            }) && image.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PARTS[1]))
        })
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: The snapshot and each process close on drop, and `entry` says
    // its size. A choice in the settings is saved as it is made.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let list = Owned::new(list);
        let mut next = Process32FirstW(*list, &mut entry);
        while next.is_ok() {
            let id = entry.th32ProcessID;
            if within(id)
                && let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id)
            {
                let process = Owned::new(process);
                let _ = TerminateProcess(*process, 0);
                WaitForSingleObject(*process, 5_000);
            }
            next = Process32NextW(*list, &mut entry);
        }
    }
}

/// Marks this version as one that starts and answers, and clears away what
/// earlier updates left.
pub fn settle() {
    let _ = thread::Builder::new()
        .name("veluna-healthy".into())
        .spawn(|| {
            veluna_shell::power::set_thread_efficiency(true);
            let start = Instant::now();
            thread::sleep(SETTLED);
            // A slow computer gets as long as the update waits for it.
            while !answers() {
                if start.elapsed() > PATIENCE {
                    return;
                }
                thread::sleep(Duration::from_secs(2));
            }
            if let Ok(home) = home() {
                let _ = fs::create_dir_all(&home);
                let _ = fs::write(home.join("soglom.txt"), env!("CARGO_PKG_VERSION"));
                if wait_for(Duration::from_secs(30), || !home.join(JOURNAL).exists()) {
                    clear_old(&home);
                }
            }
        });
}

fn answers() -> bool {
    dock_window().is_some_and(|window| {
        // SAFETY: An empty message to our own window, with a time limit.
        unsafe {
            SendMessageTimeoutW(
                window,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                5_000,
                None,
            )
        }
        .0 != 0
    })
}

/// Removes unpacked versions no newer than this one and failed leftovers.
fn clear_old(home: &Path) {
    let here = parse(env!("CARGO_PKG_VERSION"));
    let names = |folder: &Path| {
        fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| (entry.path(), entry.file_name().to_string_lossy().into_owned()))
            .collect::<Vec<_>>()
    };
    for (path, name) in names(home) {
        let version = name.strip_suffix(".tamom").unwrap_or(&name);
        if parse(version).is_some_and(|version| Some(version) <= here) {
            let _ = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
        }
    }
    let exe = std::env::current_exe().ok();
    if let Some(install) = exe.as_deref().and_then(Path::parent) {
        for (path, name) in names(install) {
            if name.starts_with("oldingi-") || name.starts_with("yaroqsiz-") {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }
}

/// Writes what the update is at, or that it is over, for the next sign-in.
fn note(home: &Path, step: Option<(&str, &Path)>) -> Result<()> {
    let journal = home.join(JOURNAL);
    let Some((step, install)) = step else {
        let _ = fs::remove_file(&journal);
        run_at_sign_in(None);
        return Ok(());
    };
    let mut file = fs::File::create(&journal)?;
    write!(file, "{step}\n{}", install.display())?;
    file.sync_all()?;
    let exe = std::env::current_exe()?;
    run_at_sign_in(Some(&format!("\"{}\" {RECOVER_FLAG}", exe.display())));
    Ok(())
}

/// Windows runs it once at the next sign-in, even after a power failure.
fn run_at_sign_in(command: Option<&str>) {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce");
    // The mark keeps the entry until the command has ended.
    let name = w!("!VelunaYangilanish");
    // SAFETY: Static names, and a value that lives for the call.
    unsafe {
        if let Some(command) = command {
            let wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                (wide.len() * 2) as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
        }
    }
}

fn start(install: &Path) -> std::io::Result<Child> {
    Command::new(install.join("veluna.exe"))
        .current_dir(install)
        .creation_flags(DETACHED)
        .spawn()
}

/// Runs in the new version's own `veluna.exe`, from where it was unpacked.
pub fn apply(install: &Path) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let exe = std::env::current_exe()?;
    let new = exe.parent().context("dastur papkasi yo'q")?;
    ensure!(new != install, "yangi versiya o'z papkasidan ishlamaydi");
    ensure!(whole(new), "yangi versiya to'liq emas");
    ensure!(
        install.join("veluna.exe").is_file(),
        "Veluna o'rnatilgan papka topilmadi"
    );
    let home = home()?;
    // Everything slow comes first, while the old dock still runs.
    stage(new, install)?;
    let _ = fs::remove_file(home.join("soglom.txt"));
    // A dock busy with a dialog closes once the user has answered it; until
    // then nothing has changed.
    if !stop_dock(Duration::from_secs(5 * 60)) {
        let _ = fs::remove_dir_all(install.join(STAGED));
        bail!("eski dock yopilmadi; hech narsa o'zgarmadi");
    }
    close_settings(install);
    let swapped = note(&home, Some((SWAPPING, install)))
        .and_then(|()| swap(install))
        .and_then(|()| note(&home, Some((WATCHING, install))));
    if let Err(error) = swapped {
        log::line(&format!("update to {version}: {error:#}; kept the version before"));
        if !install.join("veluna.exe").exists() {
            put_back(install)?;
        }
        note(&home, None)?;
        start(install)?;
        log::flush();
        return Err(error);
    }
    watch(install, &home)
}

/// Starts the new version and keeps it only if it comes up healthy.
fn watch(install: &Path, home: &Path) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let mut dock = start(install);
    let healthy = dock.is_ok()
        && wait_for(PATIENCE + Duration::from_secs(10), || {
            fs::read_to_string(home.join("soglom.txt")).is_ok_and(|seen| seen == version)
        });
    if healthy {
        note(home, None)?;
        log::line(&format!("update: {version} installed"));
        log::flush();
        return Ok(());
    }
    log::line(&format!(
        "yangilanish: {version} sog'lom ishlamadi, eski versiya qaytariladi"
    ));
    let process = dock_process();
    if !stop_dock(Duration::from_secs(20))
        && let Some(process) = process
    {
        // SAFETY: The dock this update started, which does not answer.
        unsafe {
            let _ = TerminateProcess(*process, 1);
            WaitForSingleObject(*process, 5_000);
        }
    }
    if let Ok(dock) = &mut dock {
        // It may hang without ever having made a window.
        let _ = dock.kill();
        let _ = dock.wait();
    }
    let mut list = fs::read_to_string(home.join("yaroqsiz.txt")).unwrap_or_default();
    list.push_str(version);
    list.push('\n');
    let _ = fs::write(home.join("yaroqsiz.txt"), list);
    close_settings(install);
    let back = put_back(install);
    if back.is_ok() {
        note(home, None)?;
    }
    // Whatever is there now: some dock is better than none.
    start(install)?;
    log::flush();
    back
}

/// Finishes or undoes an update that a power failure or a sign-out cut short.
pub fn recover() -> Result<()> {
    let home = home()?;
    let Ok(journal) = fs::read_to_string(home.join(JOURNAL)) else {
        run_at_sign_in(None);
        return Ok(());
    };
    let (step, install) = journal.split_once('\n').context("jurnal buzilgan")?;
    let install = Path::new(install.trim());
    log::line(&format!("update was interrupted ({step}), going on"));
    if step == WATCHING && install.join("veluna.exe").is_file() {
        return watch(install, &home);
    }
    if !stop_dock(Duration::from_secs(20)) {
        bail!("dock yopilmadi");
    }
    put_back(install)?;
    note(&home, None)?;
    start(install)?;
    log::flush();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> Result<PathBuf> {
        let path = std::env::temp_dir().join(format!("veluna-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;
        Ok(path)
    }

    #[test]
    fn the_newest_version_is_read_from_the_address() {
        let place = "https://github.com/mirkomilcoder/veluna/releases/download/v0.4.10/veluna.json";
        assert_eq!(version_in(place), Some("0.4.10"));
        for other in ["", "https://github.com/login", "/releases/download/v1.2/x", "/releases/download/v1.2.3"] {
            assert_eq!(version_in(other), None);
        }
    }

    #[test]
    fn a_broken_release_is_not_downloaded_at_every_glance() {
        assert!(try_again("9.9.8"));
        assert!(!try_again("9.9.8"));
        assert!(try_again("9.9.9"));
    }

    #[test]
    fn a_closed_offer_stays_closed_only_for_that_version() {
        let wait = |version: &str| {
            *READY.lock().unwrap_or_else(PoisonError::into_inner) = Some(Ready {
                version: version.into(),
                folder: PathBuf::new(),
            });
        };
        wait("9.0.0");
        assert_eq!(offer(None), Some(Some("9.0.0".into())));
        later();
        assert_eq!(offer(Some("9.0.0")), Some(None));
        assert_eq!(offer(None), None);
        wait("9.0.1");
        assert_eq!(offer(None), Some(Some("9.0.1".into())));
    }

    /// Asks GitHub itself.
    #[test]
    #[ignore = "needs the internet"]
    fn github_tells_the_newest_version() {
        let start = Instant::now();
        let version = newest();
        println!("{version:?} in {:?}", start.elapsed());
        assert!(version.is_some());
    }

    #[test]
    fn versions_compare_by_number_and_odd_ones_are_none() {
        assert!(parse("0.1.51") > parse("0.1.50"));
        assert!(parse("0.2.0") > parse("0.1.99"));
        for odd in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1..3", "-1.2.3"] {
            assert_eq!(parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn an_unpacked_version_waits_for_the_next_start() -> Result<()> {
        let home = folder("home")?;
        assert!(waiting(&home).is_none());
        for (name, parts) in [
            ("0.0.1", &NEEDED[..]),
            ("90.0.1", &NEEDED[..]),
            ("90.0.10", &NEEDED[..]),
            ("90.0.11", &NEEDED[..1]),
            ("90.0.12", &NEEDED[..]),
            ("90.0.13.ochilmoqda", &NEEDED[..]),
        ] {
            for part in parts {
                let file = home.join(name).join(part);
                fs::create_dir_all(file.parent().context("no folder")?)?;
                fs::write(file, "")?;
            }
        }
        fs::write(home.join("yaroqsiz.txt"), "90.0.12\n")?;
        // Not an older one, one half unpacked, or one that failed before.
        assert_eq!(waiting(&home).map(|ready| ready.version).as_deref(), Some("90.0.10"));
        fs::remove_dir_all(home)?;
        Ok(())
    }

    #[test]
    fn a_signature_that_is_not_ours_is_refused() -> Result<()> {
        assert_eq!(KEY.len(), 72);
        assert_eq!(&KEY[..4], b"ECS1");
        let manifest = Manifest {
            version: "9.9.9".into(),
            file: "Veluna-9.9.9.zip".into(),
            size: 10,
            sha256: "00".repeat(32),
            signature: "11".repeat(64),
        };
        assert!(manifest.check(KEY).is_err());
        Ok(())
    }

    #[test]
    fn the_release_script_signs_what_the_dock_accepts() -> Result<()> {
        // Made with `ornatish/chiqar.ps1 -Sinov`.
        let manifest: Manifest = serde_json::from_slice(include_bytes!("update/sinov.json"))?;
        manifest.check(KEY)?;
        let mut other = manifest;
        other.sha256.replace_range(..2, "ff");
        assert!(other.check(KEY).is_err(), "changed after signing");
        Ok(())
    }

    #[test]
    fn a_failed_version_gives_the_old_files_back() -> Result<()> {
        let (new, install) = (folder("new")?, folder("install")?);
        for (place, text) in [(&new, "new"), (&install, "old")] {
            fs::write(place.join("veluna.exe"), text)?;
            fs::create_dir_all(place.join("wallpapers"))?;
            fs::write(place.join("wallpapers").join("a.jpg"), text)?;
        }
        fs::write(install.join("LICENSE"), "old")?;
        fs::write(install.join("mine.txt"), "mine")?;
        let read = |part: &str| fs::read_to_string(install.join(part));
        stage(&new, &install)?;
        swap(&install)?;
        assert_eq!(read("veluna.exe")?, "new");
        assert_eq!(read("wallpapers/a.jpg")?, "new");
        assert_eq!(read("LICENSE")?, "old", "not in the new version");
        put_back(&install)?;
        assert_eq!(read("veluna.exe")?, "old");
        assert_eq!(read("wallpapers/a.jpg")?, "old");
        assert_eq!(read("mine.txt")?, "mine");
        // And a second update over that works as the first.
        stage(&new, &install)?;
        swap(&install)?;
        assert_eq!(read("veluna.exe")?, "new");
        put_back(&install)?;
        // Cut short with the old files out and only some of the new ones in.
        stage(&new, &install)?;
        swap(&install)?;
        fs::remove_file(install.join("veluna.exe"))?;
        put_back(&install)?;
        assert_eq!(read("veluna.exe")?, "old");
        assert!(!install.join(STAGED).exists());
        fs::remove_dir_all(new)?;
        fs::remove_dir_all(install)?;
        Ok(())
    }
}
