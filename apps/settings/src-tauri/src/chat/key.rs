//! The user's key for their own service. Windows encrypts it for this account
//! (DPAPI); it belongs to one address and is never sent to another.

use std::path::PathBuf;

use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
use windows::core::w;

fn path() -> Option<PathBuf> {
    Some(super::folder()?.join("buddy-key.bin"))
}

/// Scheme, host and port: what a key belongs to.
pub fn origin(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url.trim()).ok()?;
    let origin = url.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

pub fn save(url: &str, key: &str) -> std::io::Result<()> {
    let path = path().ok_or_else(|| std::io::Error::other("no folder"))?;
    if key.is_empty() {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let origin = origin(url).ok_or_else(|| std::io::Error::other("no address"))?;
    let secret = protect(format!("{origin}\n{key}").as_bytes()).map_err(std::io::Error::other)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, secret)
}

/// The key for `url`, if there is one for just that address.
pub fn load(url: &str) -> Option<String> {
    let plain = unprotect(&std::fs::read(path()?).ok()?).ok()?;
    let text = String::from_utf8(plain).ok()?;
    let (owner, key) = text.split_once('\n')?;
    (origin(url)? == owner).then(|| key.to_owned())
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Copies what Windows returned and gives its memory back.
fn take(blob: &CRYPT_INTEGER_BLOB) -> Vec<u8> {
    // SAFETY: Windows filled the blob with memory of that size, freed once.
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
        bytes
    }
}

fn protect(bytes: &[u8]) -> windows::core::Result<Vec<u8>> {
    let mut result = CRYPT_INTEGER_BLOB::default();
    // SAFETY: The input lives through the call, which only reads it.
    unsafe {
        CryptProtectData(
            &blob(bytes),
            w!("Veluna"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut result,
        )?;
    }
    Ok(take(&result))
}

fn unprotect(bytes: &[u8]) -> windows::core::Result<Vec<u8>> {
    let mut result = CRYPT_INTEGER_BLOB::default();
    // SAFETY: As in `protect`.
    unsafe {
        CryptUnprotectData(
            &blob(bytes),
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut result,
        )?;
    }
    Ok(take(&result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_belongs_to_its_address_and_is_not_stored_as_text() -> windows::core::Result<()> {
        assert_eq!(
            origin("https://api.example.com/v1/").as_deref(),
            Some("https://api.example.com")
        );
        assert_ne!(origin("https://a.com/x"), origin("http://a.com/x"));
        assert_ne!(origin("http://localhost:1"), origin("http://localhost:2"));
        assert_eq!(origin("not an address"), None);
        let secret = protect(b"sk-secret")?;
        assert!(!secret.windows(6).any(|part| part == b"secret"));
        assert_eq!(unprotect(&secret)?, b"sk-secret");
        Ok(())
    }
}
