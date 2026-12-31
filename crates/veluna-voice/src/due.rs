//! What was promised for later: alarms, timers and reminders. Kept in a file
//! of the user's own, so that a PC that was off still tells what it missed.

use serde::{Deserialize, Serialize};

/// Later than this, an alarm has nobody to wake: it is told as missed.
pub const LATE: i64 = 15 * 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    /// Seconds since 1970.
    pub at: i64,
    #[serde(default)]
    pub what: String,
    /// It rings until it is answered.
    #[serde(default)]
    pub alarm: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct List(Vec<Due>);

impl List {
    pub fn add(&mut self, due: Due) {
        self.0.push(due);
        self.0.sort_by_key(|due| due.at);
    }

    /// Takes the first one whose time has come.
    pub fn take(&mut self, now: i64) -> Option<Due> {
        (self.0.first()?.at <= now).then(|| self.0.remove(0))
    }

    /// Seconds until the next one, at least one.
    #[must_use]
    pub fn next(&self, now: i64) -> Option<i64> {
        self.0.first().map(|due| (due.at - now).max(1))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_come_in_their_order_and_only_once() {
        let mut list = List::default();
        for (at, what) in [(300, "b"), (100, "a")] {
            list.add(Due { at, what: what.into(), alarm: false });
        }
        assert_eq!(list.next(40), Some(60));
        assert_eq!(list.take(99), None);
        assert_eq!(list.take(100).map(|due| due.what).as_deref(), Some("a"));
        assert_eq!(list.take(100), None);
        // The PC was off: what was missed is still there.
        assert_eq!(list.next(9000), Some(1));
        assert_eq!(list.take(9000).map(|due| due.what).as_deref(), Some("b"));
        assert!(list.is_empty());
    }

    #[test]
    fn the_file_is_a_plain_list() -> Result<(), serde_json::Error> {
        let list: List = serde_json::from_str(r#"[{"at":5,"what":"choy"}]"#)?;
        assert_eq!(list.next(1), Some(4));
        assert_eq!(serde_json::to_string(&list)?, r#"[{"at":5,"what":"choy","alarm":false}]"#);
        Ok(())
    }
}
