//! What the assistant used this month, and the user's own limit.
//!
//! It counts tokens, which the services report. They do not report prices, so
//! no amount of money is made up here.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::Service;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spent {
    pub input: u64,
    pub output: u64,
}

impl Spent {
    #[must_use]
    pub fn total(self) -> u64 {
        self.input.saturating_add(self.output)
    }

    fn add(&mut self, more: Self) {
        self.input = self.input.saturating_add(more.input);
        self.output = self.output.saturating_add(more.output);
    }

    /// A stopped answer ends before its count arrives. About four letters
    /// make a token; better a rough count than none.
    pub(crate) fn at_least(self, text: &str) -> Self {
        let rough = (text.chars().count() as u64).div_ceil(4);
        Self {
            output: self.output.max(rough),
            ..self
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Month {
    month: String,
    services: BTreeMap<Service, Spent>,
}

/// The month's use, in a small file of its own.
pub struct Ledger {
    path: PathBuf,
    /// Tokens a month, or none.
    pub limit: Option<u64>,
}

impl Ledger {
    #[must_use]
    pub fn new(path: PathBuf, limit: Option<u64>) -> Self {
        Self { path, limit }
    }

    #[must_use]
    pub fn spent(&self, service: Service) -> Spent {
        let month = self.read(&this_month());
        month.services.get(&service).copied().unwrap_or_default()
    }

    /// Whether the limit, over all services, is reached.
    #[must_use]
    pub fn full(&self) -> bool {
        self.full_in(&this_month())
    }

    pub fn add(&self, service: Service, spent: Spent) -> io::Result<()> {
        self.add_in(&this_month(), service, spent)
    }

    fn full_in(&self, month: &str) -> bool {
        self.limit.is_some_and(|limit| {
            let month = self.read(month);
            let used = month.services.values().copied().map(Spent::total);
            used.fold(0, u64::saturating_add) >= limit
        })
    }

    fn add_in(&self, month: &str, service: Service, spent: Spent) -> io::Result<()> {
        let mut now = self.read(month);
        now.services.entry(service).or_default().add(spent);
        write(&self.path, &serde_json::to_string(&now)?)
    }

    /// Another month's file, or one that cannot be read, starts from zero.
    fn read(&self, month: &str) -> Month {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str::<Month>(&text).ok())
            .filter(|kept| kept.month == month)
            .unwrap_or_else(|| Month {
                month: month.to_owned(),
                ..Month::default()
            })
    }
}

/// Readers never see a half-written file.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path)
}

fn this_month() -> String {
    // SAFETY: Takes no arguments and only returns the local time.
    let now = unsafe { GetLocalTime() };
    format!("{:04}-{:02}", now.wYear, now.wMonth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_adds_up_stops_at_its_limit_and_starts_again() {
        let folder = std::env::temp_dir().join(format!("veluna-ledger-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let mut ledger = Ledger::new(folder.join("a").join("usage.json"), Some(100));
        let spent = Spent {
            input: 30,
            output: 10,
        };
        ledger.add_in("2026-12", Service::Claude, spent).unwrap();
        ledger.add_in("2026-12", Service::Other, spent).unwrap();
        assert!(!ledger.full_in("2026-12"));
        ledger.add_in("2026-12", Service::Claude, spent).unwrap();
        assert!(ledger.full_in("2026-12"));
        assert_eq!(
            ledger.read("2026-12").services[&Service::Claude].total(),
            80
        );
        assert!(!ledger.full_in("2027-01"));
        ledger.limit = None;
        assert!(!ledger.full_in("2026-12"));
        fs::write(&ledger.path, "broken").unwrap();
        assert_eq!(ledger.spent(Service::Claude), Spent::default());
        let _ = fs::remove_dir_all(folder);
    }
}
