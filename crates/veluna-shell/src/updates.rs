//! When Veluna last looked for an update. Kept in `HKCU\Software\Veluna`
//! (which the uninstaller removes), so it looks once a day however often the
//! computer is restarted or the dock relaunched. What came of it is written
//! down too, for Settings to show.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::{
    Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_QWORD,
        RRF_RT_REG_QWORD, RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
    },
    core::{PCWSTR, w},
};

const VELUNA_KEY: PCWSTR = w!(r"Software\Veluna");
const LAST_CHECK: PCWSTR = w!("LastUpdateCheck");

/// What the last look for an update came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Looking,
    /// Nothing newer than what is installed.
    Newest,
    /// A newer version is downloaded, checked and waits for a yes.
    Ready,
    Failed,
}

impl State {
    const ALL: [(Self, &str); 4] = [
        (Self::Looking, "looking"),
        (Self::Newest, "newest"),
        (Self::Ready, "ready"),
        (Self::Failed, "failed"),
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(state, _)| *state == self)
            .map_or("", |(_, name)| name)
    }
}

fn state_file() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(std::path::PathBuf::from(local).join("Veluna").join("yangilanish").join("holat.txt"))
}

fn read_state_text(text: &str) -> Option<(State, String, u64)> {
    let mut lines = text.lines();
    let name = lines.next()?;
    let (state, _) = State::ALL.into_iter().find(|(_, known)| *known == name)?;
    let version = lines.next()?.to_owned();
    Some((state, version, lines.next()?.parse().ok()?))
}

/// Notes what the look came to, and when.
pub fn set_state(state: State, version: &str) {
    if let Some(file) = state_file() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, format!("{}\n{version}\n{}\n", state.name(), now_seconds()));
    }
}

/// What the last look came to, about which version, and when (Unix seconds).
#[must_use]
pub fn state() -> Option<(State, String, u64)> {
    read_state_text(&std::fs::read_to_string(state_file()?).ok()?)
}

#[must_use]
pub fn seconds_since(moment: u64) -> u64 {
    now_seconds().saturating_sub(moment)
}

/// Whether version `one` (as in "1.2.3") is newer than `other`.
#[must_use]
pub fn newer(one: &str, other: &str) -> bool {
    let numbers = |text: &str| -> Option<Vec<u32>> {
        text.split('.').map(|part| part.parse().ok()).collect()
    };
    matches!((numbers(one), numbers(other)), (Some(one), Some(other)) if one > other)
}

/// How long until the next look is due, `every` after the last one: zero if
/// it is due now, or if Veluna never looked.
#[must_use]
pub fn due_in(every: Duration) -> Duration {
    let Some(last) = last_check() else {
        return Duration::ZERO;
    };
    let now = now_seconds();
    // A clock set back past the last look would postpone it for that long.
    if last > now {
        return Duration::ZERO;
    }
    every.saturating_sub(Duration::from_secs(now - last))
}

/// Records that Veluna looked for an update now.
pub fn mark_checked() {
    let value = now_seconds().to_le_bytes();
    let mut key = HKEY::default();
    // SAFETY: The key is closed before returning; `value` lives through the call.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            VELUNA_KEY,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .is_err()
        {
            return;
        }
        let _ = RegSetValueExW(key, LAST_CHECK, None, REG_QWORD, Some(&value));
        let _ = RegCloseKey(key);
    }
}

fn last_check() -> Option<u64> {
    let mut value = 0u64;
    let mut size = size_of::<u64>() as u32;
    // SAFETY: `value` and `size` describe a valid 8-byte buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            VELUNA_KEY,
            LAST_CHECK,
            RRF_RT_REG_QWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(value)
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_look_came_to_reads_back() {
        for (state, name) in State::ALL {
            assert_eq!(state.name(), name);
            let text = format!("{name}\n1.2.3\n77\n");
            assert_eq!(read_state_text(&text), Some((state, "1.2.3".into(), 77)));
        }
        assert!(newer("0.3.10", "0.3.9") && newer("1.0.0", "0.9.9"));
        assert!(!newer("0.3.4", "0.3.4") && !newer("0.3.3", "0.3.4") && !newer("", "0.3.4"));
        assert_eq!(read_state_text("ready\n"), None);
        assert_eq!(read_state_text("else\n\n1\n"), None);
    }
}
