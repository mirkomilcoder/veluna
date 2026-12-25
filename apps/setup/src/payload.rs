//! The release zip this program carries. `ornatish/chiqar.ps1` appends it to
//! the finished exe, followed by a footer: the magic and the zip's length
//! (little endian, 8 bytes each).

use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use flate2::{Crc, read::DeflateDecoder};

use crate::{install::PARTS, words::Stop};

const MAGIC: &[u8; 8] = b"VELUNAZ1";
const FOOTER: u64 = 16;
const MAX_PACKAGE: u64 = 200 * 1024 * 1024;
const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;

/// The zip at the end of `program`.
pub fn read(program: &mut (impl Read + Seek)) -> Result<Vec<u8>> {
    let end = program.seek(SeekFrom::End(0))?;
    let start = end.checked_sub(FOOTER).ok_or(Stop::Empty)?;
    program.seek(SeekFrom::Start(start))?;
    let (mut magic, mut length) = ([0; 8], [0; 8]);
    program.read_exact(&mut magic)?;
    program.read_exact(&mut length)?;
    let length = u64::from_le_bytes(length);
    ensure!(&magic == MAGIC && length <= MAX_PACKAGE, Stop::Empty);
    let from = start.checked_sub(length).ok_or(Stop::Empty)?;
    program.seek(SeekFrom::Start(from))?;
    let mut zip = Vec::new();
    program.take(length).read_to_end(&mut zip)?;
    ensure!(zip.len() as u64 == length, Stop::Empty);
    Ok(zip)
}

/// Where a name in the zip goes inside the folder it is unpacked to, or
/// `None` if it could end up anywhere else.
fn inside(name: &str) -> Option<PathBuf> {
    let name = name.strip_suffix('/').unwrap_or(name);
    let plain = |part: &str| {
        let stem = part.split('.').next().unwrap_or(part).trim_end();
        let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
            .iter()
            .any(|device| stem.eq_ignore_ascii_case(device))
            || (["COM", "LPT"].iter().any(|port| {
                stem.get(..3)
                    .is_some_and(|start| start.eq_ignore_ascii_case(port))
            }) && stem.chars().count() == 4);
        // A part of nothing but dots is one that ends with a dot.
        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && !part.contains(|c: char| c.is_control() || r#"\:*?"<>|"#.contains(c))
            && !device
    };
    name.split('/')
        .all(plain)
        .then(|| name.split('/').collect())
}

struct Entry {
    path: PathBuf,
    folder: bool,
    deflated: bool,
    crc: u32,
    packed: usize,
    size: u64,
    header: usize,
}

fn slice(zip: &[u8], at: usize, length: usize) -> Result<&[u8]> {
    at.checked_add(length)
        .and_then(|end| zip.get(at..end))
        .context("paket kesilgan")
}

fn number(zip: &[u8], at: usize, bytes: usize) -> Result<usize> {
    let bytes = slice(zip, at, bytes)?;
    Ok(bytes
        .iter()
        .rev()
        .fold(0, |all, byte| (all << 8) | usize::from(*byte)))
}

/// The zip's own list of what it holds, every name checked.
fn entries(zip: &[u8]) -> Result<Vec<Entry>> {
    let last = zip.len().checked_sub(22).context("paket kesilgan")?;
    let end = (last.saturating_sub(0xFFFF)..=last)
        .rev()
        .find(|&at| {
            zip[at..].starts_with(b"PK\x05\x06")
                && number(zip, at + 20, 2).is_ok_and(|comment| at + 22 + comment == zip.len())
        })
        .context("paket zip emas")?;
    let count = number(zip, end + 10, 2)?;
    let mut at = number(zip, end + 16, 4)?;
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        ensure!(
            slice(zip, at, 4)? == b"PK\x01\x02",
            "paket ro'yxati buzilgan"
        );
        let method = number(zip, at + 10, 2)?;
        ensure!(
            number(zip, at + 8, 2)? & 1 == 0 && matches!(method, 0 | 8),
            "paket siqilishi noma'lum"
        );
        let lengths = [
            number(zip, at + 28, 2)?,
            number(zip, at + 30, 2)?,
            number(zip, at + 32, 2)?,
        ];
        let name = std::str::from_utf8(slice(zip, at + 46, lengths[0])?)?;
        let path = inside(name).with_context(|| format!("paketda yaroqsiz nom: {name:?}"))?;
        ensure!(
            PARTS.iter().any(|part| path.starts_with(part)),
            "paketda ortiqcha fayl: {name:?}"
        );
        list.push(Entry {
            path,
            folder: name.ends_with('/'),
            deflated: method == 8,
            crc: number(zip, at + 16, 4)? as u32,
            packed: number(zip, at + 20, 4)?,
            size: number(zip, at + 24, 4)? as u64,
            header: number(zip, at + 42, 4)?,
        });
        at += 46 + lengths.iter().sum::<usize>();
    }
    let size: u64 = list.iter().map(|entry| entry.size).sum();
    ensure!(size <= MAX_UNPACKED, "paket juda katta");
    Ok(list)
}

/// Unpacks into `to`, or only checks everything when there is no folder.
/// `report` hears how much is done, from 0 to 1.
pub fn unpack(zip: &[u8], to: Option<&Path>, report: &dyn Fn(f32)) -> Result<()> {
    let list = entries(zip)?;
    let total = list.iter().map(|entry| entry.size).sum::<u64>().max(1);
    let mut done = 0;
    let mut buffer = vec![0; 256 * 1024];
    for entry in &list {
        let path = to.map(|to| to.join(&entry.path));
        if entry.folder {
            if let Some(path) = path {
                fs::create_dir_all(path)?;
            }
            continue;
        }
        let at = entry.header;
        ensure!(slice(zip, at, 4)? == b"PK\x03\x04", "paket buzilgan");
        let data = at + 30 + number(zip, at + 26, 2)? + number(zip, at + 28, 2)?;
        let packed = slice(zip, data, entry.packed)?;
        let mut source: Box<dyn Read> = if entry.deflated {
            Box::new(DeflateDecoder::new(packed))
        } else {
            Box::new(packed)
        };
        let mut file = match &path {
            Some(path) => {
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder)?;
                }
                // The folder is new: a file already there is a second one of
                // the same name.
                Some(fs::File::create_new(path).with_context(|| path.display().to_string())?)
            }
            None => None,
        };
        let (mut crc, mut size) = (Crc::new(), 0);
        loop {
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            ensure!(
                size <= entry.size,
                "paket buzilgan: {}",
                entry.path.display()
            );
            crc.update(&buffer[..read]);
            if let Some(file) = &mut file {
                file.write_all(&buffer[..read])?;
            }
            report((done + size) as f32 / total as f32);
        }
        ensure!(
            size == entry.size && crc.sum() == entry.crc,
            "paket buzilgan: {}",
            entry.path.display()
        );
        if let Some(file) = file {
            // On the disk itself before anything counts on it.
            file.sync_all()?;
        }
        done += size;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use std::io::Cursor;

    use flate2::{Compression, write::DeflateEncoder};

    use super::*;

    /// A zip as tar.exe makes them, small enough to write by hand.
    pub fn zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>> {
        let (mut body, mut list) = (Vec::new(), Vec::new());
        for (name, content) in files {
            let mut crc = Crc::new();
            crc.update(content);
            let mut packer = DeflateEncoder::new(Vec::new(), Compression::fast());
            packer.write_all(content)?;
            let packed = packer.finish()?;
            let mut about = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
            for number in [crc.sum(), packed.len() as u32, content.len() as u32] {
                about.extend(number.to_le_bytes());
            }
            about.extend((name.len() as u16).to_le_bytes());
            about.extend([0, 0]);
            let at = body.len() as u32;
            body.extend(b"PK\x03\x04");
            body.extend(&about);
            body.extend(name.as_bytes());
            body.extend(packed);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&about);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let (at, count) = (body.len() as u32, (files.len() as u16).to_le_bytes());
        let length = list.len() as u32;
        body.extend(list);
        body.extend(b"PK\x05\x06\0\0\0\0");
        body.extend([count, count].concat());
        body.extend(length.to_le_bytes());
        body.extend(at.to_le_bytes());
        body.extend([0, 0]);
        Ok(body)
    }

    fn program(zip: &[u8], length: u64) -> Cursor<Vec<u8>> {
        let mut program = b"MZ the program itself".to_vec();
        program.extend(zip);
        program.extend(MAGIC);
        program.extend(length.to_le_bytes());
        Cursor::new(program)
    }

    #[test]
    fn the_footer_finds_the_zip() -> Result<()> {
        assert_eq!(read(&mut program(b"the zip", 7))?, b"the zip");
        Ok(())
    }

    #[test]
    fn a_program_without_a_whole_zip_says_so() {
        let mut cut = program(b"the zip", 7).into_inner();
        cut.pop();
        for mut odd in [
            Cursor::new(Vec::new()),
            Cursor::new(b"MZ just the program, nothing after it".to_vec()),
            Cursor::new(cut),
            program(b"the zip", 5000),
            program(b"the zip", u64::MAX),
        ] {
            let error = read(&mut odd).err().and_then(|error| error.downcast().ok());
            assert_eq!(error, Some(Stop::Empty));
        }
    }

    #[test]
    fn names_that_leave_the_folder_are_refused() {
        for good in [
            "veluna.exe",
            "wallpapers/",
            "wallpapers/a b.jpg",
            "a/b/c",
            "..a",
            "Console",
        ] {
            assert!(inside(good).is_some(), "{good}");
        }
        for bad in [
            "",
            "/",
            "..",
            ".",
            "../a",
            "a/../../b",
            "a/..",
            "/a",
            "a//b",
            "C:/a",
            "C:a",
            "a\\..\\b",
            "\\\\server\\a",
            "a:b",
            "a.",
            "a /b",
            "nul",
            "NUL.txt",
            "a/com1.log",
            "a\0b",
            "...",
        ] {
            assert!(inside(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn an_escaping_or_foreign_file_stops_everything() -> Result<()> {
        for bad in ["../evil.exe", "wallpapers/../../evil.exe", "evil.exe"] {
            let zip = zip(&[("veluna.exe", b"new"), (bad, b"x")])?;
            assert!(unpack(&zip, None, &|_| ()).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn a_damaged_file_is_noticed() -> Result<()> {
        let mut zip = zip(&[("veluna.exe", b"new"), ("LICENSE", b"text")])?;
        unpack(&zip, None, &|_| ())?;
        let name = zip
            .windows(7)
            .position(|part| part == b"LICENSE")
            .context("name")?;
        zip[name + 7 + 2] ^= 1;
        assert!(unpack(&zip, None, &|_| ()).is_err());
        Ok(())
    }
}
