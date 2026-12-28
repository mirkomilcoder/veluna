//! Keys live only in Windows' Credential Manager: never in `config.json`, a
//! log, an error's words or a command line.

use std::fmt;

use windows::{
    Win32::{
        Foundation::{ERROR_NOT_FOUND, FILETIME},
        Security::Credentials::{
            CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
            CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use crate::{Fault, Service};

/// A key. It cannot be printed by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// What was pasted, without the spaces and line ends that come along.
    #[must_use]
    pub fn new(pasted: &str) -> Self {
        Self(pasted.split_whitespace().collect())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_empty() {
            "Key(none)"
        } else {
            "Key(…)"
        })
    }
}

fn target(service: Service) -> HSTRING {
    HSTRING::from(format!("Veluna/AI/{}", service.id()))
}

fn failed(error: &windows::core::Error) -> Fault {
    Fault::KeyStore(error.code().0)
}

fn missing(error: &windows::core::Error) -> bool {
    error.code() == ERROR_NOT_FOUND.to_hresult()
}

/// Keeps the key for this Windows user, replacing the one before.
pub fn save(service: Service, key: &Key) -> Result<(), Fault> {
    save_as(&target(service), key)
}

/// The kept key, if there is one.
pub fn load(service: Service) -> Result<Option<Key>, Fault> {
    load_from(&target(service))
}

/// Forgets it. With none kept there is nothing to do.
pub fn forget(service: Service) -> Result<(), Fault> {
    forget_at(&target(service))
}

fn save_as(target: &HSTRING, key: &Key) -> Result<(), Fault> {
    if key.is_empty() {
        return forget_at(target);
    }
    let mut blob = key.0.clone().into_bytes();
    let mut name = target.to_vec();
    name.push(0);
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        // Not roamed to the user's other PCs.
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: The name and the blob outlive the call, which copies them.
    let saved = unsafe { CredWriteW(&credential, 0) };
    blob.fill(0);
    saved.map_err(|error| failed(&error))
}

fn load_from(target: &HSTRING) -> Result<Option<Key>, Fault> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: On success `found` points to one credential, freed below; its
    // blob is read only up to its own size.
    unsafe {
        match CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut found) {
            Ok(()) => {}
            Err(error) if missing(&error) => return Ok(None),
            Err(error) => return Err(failed(&error)),
        }
        let credential = &*found;
        let blob: &[u8] = if credential.CredentialBlob.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
        };
        let key = Key::new(&String::from_utf8_lossy(blob));
        CredFree(found.cast());
        Ok((!key.is_empty()).then_some(key))
    }
}

fn forget_at(target: &HSTRING) -> Result<(), Fault> {
    // SAFETY: The name is a live, null-terminated string.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(error) if !missing(&error) => Err(failed(&error)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_replaced_and_forgotten() {
        // A name of its own: the real keys are left alone.
        let target = HSTRING::from(format!("Veluna/Test/{}", std::process::id()));
        assert_eq!(load_from(&target), Ok(None));
        save_as(&target, &Key::new("  sk-first\r\n")).unwrap();
        assert_eq!(load_from(&target).unwrap().unwrap().reveal(), "sk-first");
        save_as(&target, &Key::new("sk-second")).unwrap();
        assert_eq!(load_from(&target).unwrap().unwrap().reveal(), "sk-second");
        forget_at(&target).unwrap();
        assert_eq!(load_from(&target), Ok(None));
        forget_at(&target).unwrap();
    }

    #[test]
    fn a_key_does_not_print() {
        let key = Key::new("sk-secret");
        assert!(!format!("{key:?}").contains("secret"));
    }
}
