//! How the user's days at the PC went: minutes at it, minutes late at night,
//! pauses, and how long each app was in front. Written only while the
//! guardian is on, only on this PC, and only names and minutes: no titles, no
//! addresses, no keys.

use std::{collections::BTreeMap, fs, path::PathBuf, time::Duration};

use serde::{Deserialize, Serialize};
use windows::Win32::{
    System::SystemInformation::{GetLocalTime, GetTickCount},
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

/// Older days are forgotten.
const DAYS: usize = 35;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Used {
    pub name: String,
    pub minutes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Day {
    /// Days since 1970; the hours before five belong to the day before.
    pub day: i64,
    pub minutes: u32,
    /// Of them, after the time to sleep.
    pub night: u32,
    pub pauses: u32,
    pub apps: BTreeMap<String, Used>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Log {
    /// The oldest first.
    pub days: Vec<Day>,
    /// How many words were said: none comes twice before all have.
    pub said: u32,
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna").join("activity.json"))
}

impl Log {
    #[must_use]
    pub fn load() -> Self {
        path()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let written = path().and_then(|path| {
            fs::create_dir_all(path.parent()?).ok()?;
            let fresh = path.with_extension("tmp");
            fs::write(&fresh, serde_json::to_vec(self).ok()?).ok()?;
            fs::rename(fresh, path).ok()
        });
        if written.is_none() {
            crate::log::line("activity: could not be written");
        }
    }

    /// Everything written so far, gone.
    pub fn forget() -> std::io::Result<()> {
        match path().map(fs::remove_file) {
            Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub fn day(&mut self, day: i64) -> &mut Day {
        let at = match self.days.binary_search_by_key(&day, |own| own.day) {
            Ok(at) => at,
            Err(at) => {
                self.days.insert(at, Day { day, ..Day::default() });
                let old = self.days.len().saturating_sub(DAYS);
                self.days.drain(..old.min(at));
                at - old.min(at)
            }
        };
        &mut self.days[at]
    }

    /// One minute more, with `app` (its id and its name) in front.
    pub fn minute(&mut self, day: i64, night: bool, app: Option<(&str, &str)>) {
        let day = self.day(day);
        day.minutes += 1;
        day.night += u32::from(night);
        if let Some((id, name)) = app {
            let used = day.apps.entry(id.to_owned()).or_default();
            used.minutes += 1;
            if used.name != name {
                name.clone_into(&mut used.name);
            }
        }
    }
}

/// How long nobody has touched the keyboard or the mouse.
#[must_use]
pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last` has its size set and lives for the call.
    unsafe {
        if GetLastInputInfo(&mut last).as_bool() {
            Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into())
        } else {
            Duration::ZERO
        }
    }
}

/// Minutes since midnight, and the day, in days since 1970, that this moment
/// belongs to: the hours before five are still the evening before.
#[must_use]
pub fn now() -> (u32, i64) {
    // SAFETY: Only reads the clock.
    let now = unsafe { GetLocalTime() };
    let clock = u32::from(now.wHour) * 60 + u32::from(now.wMinute);
    let day = civil(now.wYear.into(), now.wMonth.into(), now.wDay.into());
    (clock, day - i64::from(clock < 5 * 60))
}

fn civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_add_up_by_day_and_app_and_old_days_go() {
        assert_eq!(civil(1970, 1, 1), 0);
        assert_eq!(civil(2026, 12, 31), 20_818);
        let mut log = Log::default();
        log.minute(10, false, Some(("code.exe", "Code")));
        log.minute(10, true, Some(("code.exe", "Code")));
        log.minute(10, false, None);
        let day = log.day(10).clone();
        assert_eq!((day.minutes, day.night, day.apps["code.exe"].minutes), (3, 1, 2));
        for day in 11..80 {
            log.minute(day, false, None);
        }
        assert_eq!((log.days.len(), log.days[0].day), (DAYS, 45));
        // The clock was set back: an old day does not push out a new one.
        assert_eq!(log.day(2).day, 2);
        assert_eq!(log.days.last().map(|day| day.day), Some(79));
    }
}
