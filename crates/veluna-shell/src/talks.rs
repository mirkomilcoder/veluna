//! What was said with Veluna's mind, by voice and in the chat: one small file
//! for each conversation, on this PC only. The island and the settings are two
//! processes, so each reads the files again whenever it needs them.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// More than this is not sent to the AI again, nor kept.
const LINES: usize = 80;
/// The oldest conversations go when there are more.
const TALKS: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// "user" or "assistant".
    pub role: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    /// When it began, in milliseconds since 1970: its file's name.
    pub id: u64,
    pub lines: Vec<Line>,
}

/// A conversation in the list of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Brief {
    pub id: u64,
    pub title: String,
    /// The one that goes on now.
    pub current: bool,
}

pub struct Talks {
    folder: PathBuf,
}

impl Talks {
    #[must_use]
    pub fn here() -> Self {
        let folder = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        Self::of(&folder.join("Veluna").join("talks"))
    }

    #[must_use]
    pub fn of(folder: &Path) -> Self {
        Self { folder: folder.to_owned() }
    }

    fn path(&self, id: u64) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    fn write(&self, name: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        // Readers never see half of it.
        let fresh = name.with_extension(format!("{}.new", std::process::id()));
        fs::write(&fresh, bytes)?;
        fs::rename(fresh, name)
    }

    fn current_id(&self) -> Option<u64> {
        fs::read_to_string(self.folder.join("current")).ok()?.trim().parse().ok()
    }

    fn read(&self, id: u64) -> Option<Talk> {
        let talk: Talk = serde_json::from_slice(&fs::read(self.path(id)).ok()?).ok()?;
        Some(Talk { id, ..talk })
    }

    /// The one that goes on, or a new one.
    #[must_use]
    pub fn current(&self) -> Talk {
        let id = self.current_id().unwrap_or_else(|| self.begin());
        self.read(id).unwrap_or(Talk { id, lines: Vec::new() })
    }

    /// Whatever is said next is a conversation of its own.
    pub fn begin(&self) -> u64 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |since| since.as_millis() as u64);
        self.open(now);
        now
    }

    /// Goes on with an old one.
    pub fn open(&self, id: u64) {
        if let Err(error) = self.write(&self.folder.join("current"), id.to_string().as_bytes()) {
            crate::log::line(&format!("talks: {error}"));
        }
    }

    pub fn keep(&self, talk: &mut Talk) {
        let extra = talk.lines.len().saturating_sub(LINES);
        talk.lines.drain(..extra);
        let kept = serde_json::to_vec(talk)
            .map_err(io::Error::other)
            .and_then(|bytes| self.write(&self.path(talk.id), &bytes));
        if let Err(error) = kept {
            crate::log::line(&format!("talks: {error}"));
        }
    }

    /// Adds a question and its answer to the one that goes on.
    pub fn add(&self, asked: &str, answered: &str) {
        let mut talk = self.current();
        for (role, text) in [("user", asked), ("assistant", answered)] {
            talk.lines.push(Line { role: role.into(), text: text.into() });
        }
        self.keep(&mut talk);
    }

    pub fn forget(&self, id: u64) {
        let _ = fs::remove_file(self.path(id));
        if self.current_id() == Some(id) {
            self.begin();
        }
    }

    /// The newest first; what is over the limit goes for good.
    #[must_use]
    pub fn all(&self) -> Vec<Brief> {
        let current = self.current_id();
        let mut ids: Vec<u64> = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| file.file_name().to_str()?.strip_suffix(".json")?.parse().ok())
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        for old in ids.iter().skip(TALKS) {
            let _ = fs::remove_file(self.path(*old));
        }
        ids.iter()
            .take(TALKS)
            .filter_map(|&id| {
                let talk = self.read(id)?;
                let first = talk.lines.iter().find(|line| line.role == "user")?;
                Some(Brief {
                    id,
                    title: first.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect(),
                    current: current == Some(id),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_one_leaves_the_old_one_where_it_was() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("veluna-talks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let talks = Talks::of(&folder);
        let first = talks.current().id;
        talks.add("salom", "Salom!");
        talks.add("qalaysan", "Yaxshi.");
        assert_eq!(talks.current().lines.len(), 4);
        talks.open(first + 5);
        assert!(talks.current().lines.is_empty());
        // One without a word is not in the list.
        assert_eq!(talks.all().len(), 1);
        talks.add("ob-havo", "Iliq.");
        let all = talks.all();
        assert_eq!(all.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["ob-havo", "salom"]);
        assert!(all[0].current && !all[1].current);
        talks.open(first);
        assert_eq!(talks.current().lines[3].text, "Yaxshi.");
        talks.forget(first);
        assert_ne!(talks.current().id, first);
        assert_eq!(talks.all().len(), 1);
        fs::remove_dir_all(folder)
    }
}
