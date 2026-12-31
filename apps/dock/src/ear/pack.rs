//! The recognizers and their Uzbek, fetched when the user asks for them: from
//! where their makers publish them, and only exactly the files that were
//! tried. The small one is 65 MB, the large one 550.
//!
//! What was fetched before the network went is kept, and the rest is fetched
//! after it.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData,
};

use super::Why;

pub const LIBRARY: &str = "vosk-0.3.45";
pub const MODEL: &str = "vosk-model-small-uz-0.22";
/// Tells voices apart.
pub const VOICES: &str = "vosk-model-spk-0.4";
pub const ENGINE: &str = "whisper-b5907";
pub const STRONG_MODEL: &str = "uzbek-medium-q5.bin";
const CALL: &str = "call.json";
const OWNER: &str = "owner.json";

#[derive(Clone, Copy)]
enum Inside {
    /// One file, used as it is.
    File,
    /// An archive; what is needed is in this folder of it.
    Folder(&'static str),
}

struct Part {
    name: &'static str,
    address: &'static str,
    size: u64,
    sha256: [u8; 32],
    inside: Inside,
}

const fn hex(text: &str) -> [u8; 32] {
    const fn digit(one: u8) -> u8 {
        match one {
            b'0'..=b'9' => one - b'0',
            _ => one - b'a' + 10,
        }
    }
    let bytes = text.as_bytes();
    let mut out = [0; 32];
    let mut at = 0;
    while at < 32 {
        out[at] = digit(bytes[at * 2]) * 16 + digit(bytes[at * 2 + 1]);
        at += 1;
    }
    out
}

const LIGHT: [Part; 3] = [
    Part {
        name: LIBRARY,
        address: "https://files.pythonhosted.org/packages/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl",
        size: 13_997_596,
        sha256: hex("6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac"),
        inside: Inside::Folder("vosk"),
    },
    Part {
        name: MODEL,
        address: "https://alphacephei.com/vosk/models/vosk-model-small-uz-0.22.zip",
        size: 51_061_189,
        sha256: hex("ffb77328df64f222a3fac6e368e0baff9dc1258f11b6b5ca5deaa82e5f688e6a"),
        inside: Inside::Folder(MODEL),
    },
    Part {
        name: VOICES,
        address: "https://alphacephei.com/vosk/models/vosk-model-spk-0.4.zip",
        size: 13_869_103,
        sha256: hex("a74d8f51144484813e16af689bb0f916b7a111e2347f467c4933c1166097b5a7"),
        inside: Inside::Folder(VOICES),
    },
];

const STRONG: [Part; 2] = [
    Part {
        name: ENGINE,
        address: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
        size: 9_168_428,
        sha256: hex("ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"),
        inside: Inside::Folder("Release"),
    },
    Part {
        name: STRONG_MODEL,
        address: "https://huggingface.co/jurabeka/uzbek_stt_v1.cpp/resolve/main/ggml-uzbek-medium-q5_0.bin",
        size: 539_212_484,
        sha256: hex("50a20260328b81a998550d6dd9af37a4ca108e4fd9770cc8e37fa7386cf5a11e"),
        inside: Inside::File,
    },
];

pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna").join("voice"))
}

/// Whether it can listen without fetching anything.
pub fn is_here() -> bool {
    folder().is_some_and(|folder| {
        folder.join(LIBRARY).join("libvosk.dll").is_file() && folder.join(MODEL).join("am").join("final.mdl").is_file()
    })
}

/// Whether it can tell its owner from others.
pub fn knows_voices() -> bool {
    folder().is_some_and(|folder| folder.join(VOICES).is_dir())
}

pub fn is_strong_here() -> bool {
    folder().is_some_and(|folder| {
        folder.join(ENGINE).join("whisper-server.exe").is_file()
            && fs::metadata(folder.join(STRONG_MODEL)).is_ok_and(|file| file.len() == STRONG[1].size)
    })
}

/// How its owner calls it, once that was learned.
pub fn call() -> Option<veluna_voice::wake::Call> {
    serde_json::from_slice(&fs::read(folder()?.join(CALL)).ok()?).ok()
}

pub fn keep_call(call: &veluna_voice::wake::Call) -> std::io::Result<()> {
    let folder = folder().ok_or_else(|| std::io::Error::other("no folder"))?;
    fs::write(folder.join(CALL), serde_json::to_vec(call)?)
}

pub fn owner() -> Option<veluna_voice::owner::Owner> {
    serde_json::from_slice(&fs::read(folder()?.join(OWNER)).ok()?).ok()
}

/// `None` forgets whoever it was.
pub fn keep_owner(owner: Option<&veluna_voice::owner::Owner>) -> std::io::Result<()> {
    let path = folder().ok_or_else(|| std::io::Error::other("no folder"))?.join(OWNER);
    match owner {
        Some(owner) => fs::write(path, serde_json::to_vec(owner)?),
        None if path.exists() => fs::remove_file(path),
        None => Ok(()),
    }
}

/// Takes the small recognizer off the PC, to be fetched whole again.
pub fn remove_light() {
    if let Some(folder) = folder() {
        for part in &LIGHT {
            let _ = fs::remove_dir_all(folder.join(part.name));
        }
    }
}

pub fn fetch(strong: bool, told: &dyn Fn(f32)) -> Result<(), Why> {
    let folder = folder().ok_or(Why::Disk)?;
    let disk = |error: std::io::Error| {
        veluna_shell::log::line(&format!("ear: {error}"));
        Why::Disk
    };
    fs::create_dir_all(&folder).map_err(disk)?;
    let parts: &[Part] = if strong { &STRONG } else { &LIGHT };
    let all: u64 = parts.iter().map(|part| part.size).sum();
    let mut before = 0;
    for part in parts {
        let start = before;
        let share = |bytes: u64| told((start + bytes) as f32 / all as f32);
        let place = folder.join(part.name);
        if !place.exists() {
            let fetched = folder.join(format!("{}.part", part.name));
            download(part, &fetched, &share)?;
            match part.inside {
                Inside::File => fs::rename(&fetched, &place).map_err(disk)?,
                Inside::Folder(inside) => {
                    let loose = folder.join(format!("{}.new", part.name));
                    let _ = fs::remove_dir_all(&loose);
                    fs::create_dir_all(&loose).map_err(disk)?;
                    unpack(&fetched, &loose)?;
                    let _ = fs::remove_file(&fetched);
                    fs::rename(loose.join(inside), &place).map_err(disk)?;
                    let _ = fs::remove_dir_all(&loose);
                }
            }
        }
        before += part.size;
        share(part.size);
    }
    let here = if strong { is_strong_here() } else { is_here() };
    if here { Ok(()) } else { Err(Why::Broken) }
}

/// A sum that goes on as the bytes come.
struct Sum(BCRYPT_HASH_HANDLE);

impl Sum {
    fn new() -> Option<Self> {
        let mut sum = BCRYPT_HASH_HANDLE::default();
        // SAFETY: Windows keeps the state itself; the handle is destroyed once.
        unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut sum, None, None, 0) }.ok().ok()?;
        Some(Self(sum))
    }

    fn add(&mut self, bytes: &[u8]) {
        // SAFETY: Only reads the bytes.
        let _ = unsafe { BCryptHashData(self.0, bytes, 0) };
    }

    fn whole(self) -> [u8; 32] {
        let mut out = [0; 32];
        // SAFETY: The buffer is as large as this sum is.
        let _ = unsafe { BCryptFinishHash(self.0, &mut out, 0) };
        out
    }
}

impl Drop for Sum {
    fn drop(&mut self) {
        // SAFETY: Made by us and destroyed once.
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

fn download(part: &Part, to: &Path, share: &dyn Fn(u64)) -> Result<(), Why> {
    let network = |error: String| {
        veluna_shell::log::line(&format!("ear: {error}"));
        Why::Network
    };
    let mut sum = Sum::new().ok_or(Why::Broken)?;
    let mut piece = vec![0; 256 * 1024];
    // What is here from the last time counts, if it is not too much.
    let mut here = 0u64;
    if fs::metadata(to).is_ok_and(|file| file.len() <= part.size)
        && let Ok(mut file) = File::open(to)
    {
        while let Ok(count) = file.read(&mut piece)
            && count > 0
        {
            sum.add(&piece[..count]);
            here += count as u64;
        }
    } else {
        let _ = fs::remove_file(to);
    }
    if here < part.size {
        let mut request = reqwest::blocking::Client::builder()
            .user_agent(concat!("Veluna/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            // A slow line may take its time; a dead one does not.
            .timeout(Duration::from_secs(6 * 60 * 60))
            .https_only(true)
            .build()
            .map_err(|error| network(error.to_string()))?
            .get(part.address);
        if here > 0 {
            request = request.header("range", format!("bytes={here}-"));
        }
        let mut response = request
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| network(error.to_string()))?;
        if here > 0 && response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            // It begins again from the first byte.
            here = 0;
            sum = Sum::new().ok_or(Why::Broken)?;
            let _ = fs::remove_file(to);
        }
        let mut file = OpenOptions::new().create(true).append(true).open(to).map_err(|_| Why::Disk)?;
        let mut told = here;
        loop {
            let count = response.read(&mut piece).map_err(|error| network(error.to_string()))?;
            if count == 0 {
                break;
            }
            file.write_all(&piece[..count]).map_err(|_| Why::Disk)?;
            sum.add(&piece[..count]);
            here += count as u64;
            if here > part.size {
                break;
            }
            if here - told > part.size / 400 {
                told = here;
                share(here);
            }
        }
    }
    if here < part.size {
        return Err(Why::Network);
    }
    if here > part.size || sum.whole() != part.sha256 {
        veluna_shell::log::line(&format!("ear: {} is not the file it has to be ({here} bytes)", part.name));
        let _ = fs::remove_file(to);
        return Err(Why::Broken);
    }
    Ok(())
}

fn unpack(archive: &Path, to: &Path) -> Result<(), Why> {
    let system = std::env::var_os("SystemRoot").ok_or(Why::Disk)?;
    let done = Command::new(Path::new(&system).join("System32").join("tar.exe"))
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(to)
        .creation_flags(super::CREATE_NO_WINDOW)
        .status();
    if done.is_ok_and(|done| done.success()) { Ok(()) } else { Err(Why::Disk) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sums_are_whole() {
        assert_eq!(LIGHT[0].sha256[..3], [0x69, 0x94, 0xdd]);
        assert_eq!(LIGHT[1].sha256[31], 0x6a);
        assert!(LIGHT.iter().chain(&STRONG).all(|part| part.address.starts_with("https://")));
    }

    #[test]
    fn a_sum_in_pieces_is_the_sum_of_the_whole() -> anyhow::Result<()> {
        let mut sum = Sum::new().ok_or_else(|| anyhow::anyhow!("no sum"))?;
        sum.add(b"Hey ");
        sum.add(b"Veluna");
        assert_eq!(sum.whole(), crate::update::sha256(b"Hey Veluna")?);
        Ok(())
    }
}
