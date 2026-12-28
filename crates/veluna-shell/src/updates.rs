//! What came of the last look for an update, written down for Settings to show.

use std::time::{SystemTime, UNIX_EPOCH};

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
