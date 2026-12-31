//! The recognizer and its Uzbek, fetched once when the user asks for them:
//! from where their makers publish them, and only exactly the files that were
//! tried. 65 MB to fetch.

use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use super::Why;

pub const LIBRARY: &str = "vosk-0.3.45";
pub const MODEL: &str = "vosk-model-small-uz-0.22";

struct Part {
    folder: &'static str,
    address: &'static str,
    size: u64,
    sha256: [u8; 32],
    /// The file is unpacked into a folder of its own, not over what is there.
    whole: bool,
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

const PARTS: [Part; 2] = [
    Part {
        folder: LIBRARY,
        address: "https://files.pythonhosted.org/packages/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl",
        size: 13_997_596,
        sha256: hex("6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac"),
        whole: false,
    },
    Part {
        folder: MODEL,
        address: "https://alphacephei.com/vosk/models/vosk-model-small-uz-0.22.zip",
        size: 51_061_189,
        sha256: hex("ffb77328df64f222a3fac6e368e0baff9dc1258f11b6b5ca5deaa82e5f688e6a"),
        whole: true,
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

/// Takes it off the PC again.
#[allow(dead_code)]
pub fn remove() -> std::io::Result<()> {
    match folder() {
        Some(folder) if folder.exists() => fs::remove_dir_all(folder),
        _ => Ok(()),
    }
}

pub fn fetch(told: &dyn Fn(f32)) -> Result<(), Why> {
    let folder = folder().ok_or(Why::Disk)?;
    let disk = |error: std::io::Error| {
        veluna_shell::log::line(&format!("ear: {error}"));
        Why::Disk
    };
    fs::create_dir_all(&folder).map_err(disk)?;
    let all: u64 = PARTS.iter().map(|part| part.size).sum();
    let mut before = 0;
    for part in &PARTS {
        let start = before;
        let share = |bytes: u64| told((start + bytes) as f32 / all as f32);
        let place = folder.join(part.folder);
        if !place.exists() {
            let archive = folder.join(format!("{}.zip", part.folder));
            download(part, &archive, &share)?;
            let loose = folder.join(format!("{}.new", part.folder));
            let _ = fs::remove_dir_all(&loose);
            fs::create_dir_all(&loose).map_err(disk)?;
            let unpacked = unpack(&archive, &loose);
            let _ = fs::remove_file(&archive);
            unpacked?;
            // Both archives have one folder with what is needed in it.
            let inside = loose.join(if part.whole { part.folder } else { "vosk" });
            fs::rename(&inside, &place).map_err(disk)?;
            let _ = fs::remove_dir_all(&loose);
        }
        before += part.size;
        share(part.size);
    }
    if is_here() { Ok(()) } else { Err(Why::Broken) }
}

fn download(part: &Part, to: &Path, share: &dyn Fn(u64)) -> Result<(), Why> {
    let network = |error: String| {
        veluna_shell::log::line(&format!("ear: {error}"));
        Why::Network
    };
    let mut response = reqwest::blocking::Client::builder()
        .user_agent(concat!("Veluna/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60 * 60))
        .https_only(true)
        .build()
        .and_then(|client| client.get(part.address).send())
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| network(error.to_string()))?;
    let mut whole = Vec::with_capacity(part.size as usize);
    let mut piece = vec![0; 128 * 1024];
    let mut told = 0;
    loop {
        let count = response.read(&mut piece).map_err(|error| network(error.to_string()))?;
        if count == 0 {
            break;
        }
        whole.extend_from_slice(&piece[..count]);
        if whole.len() as u64 > part.size {
            return Err(Why::Broken);
        }
        if whole.len() - told > 400 * 1024 {
            told = whole.len();
            share(told as u64);
        }
    }
    let same = crate::update::sha256(&whole).is_ok_and(|hash| hash == part.sha256);
    if !same {
        veluna_shell::log::line(&format!("ear: {} is not the file it has to be ({} bytes)", part.folder, whole.len()));
        // Cut off on the way, most likely.
        return Err(if (whole.len() as u64) < part.size { Why::Network } else { Why::Broken });
    }
    fs::File::create(to).and_then(|mut file| file.write_all(&whole)).map_err(|_| Why::Disk)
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
        assert_eq!(PARTS[0].sha256[..3], [0x69, 0x94, 0xdd]);
        assert_eq!(PARTS[1].sha256[31], 0x6a);
        assert!(PARTS.iter().all(|part| part.address.starts_with("https://")));
    }

    /// The real files from the network, and a recording read out by a person:
    /// `VELUNA_EAR_WAV` is a 16 kHz one-channel WAV.
    #[test]
    #[ignore = "fetches 65 MB"]
    fn it_is_fetched_and_hears() -> anyhow::Result<()> {
        fetch(&|share| println!("{:.0}%", share * 100.0)).map_err(|why| anyhow::anyhow!("{why:?}"))?;
        assert!(is_here());
        let model = super::super::vosk::Model::load()?;
        let mut listener = model.listener().ok_or_else(|| anyhow::anyhow!("no listener"))?;
        if let Some(path) = std::env::var_os("VELUNA_EAR_WAV") {
            let bytes = fs::read(path)?;
            let samples: Vec<i16> =
                bytes[44..].as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two)).collect();
            let began = std::time::Instant::now();
            for piece in samples.chunks(1600) {
                if listener.accept(piece) {
                    println!("eshitdi: {}", listener.result());
                }
            }
            let last = listener.last();
            println!("eshitdi: {last} ({} ms)", began.elapsed().as_millis());
        }
        Ok(())
    }
}
