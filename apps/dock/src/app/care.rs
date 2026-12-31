//! The guardian at work: once a minute it looks whether somebody is at the PC
//! and what is in front, and speaks through the island. The same minute
//! remembers what is open, for after the PC was off, and notices that the
//! user has left.

use std::{
    collections::HashMap,
    time::Duration,
};

use anyhow::Result;
use veluna_config::Guardian;
use veluna_core::care::{Care as Mind, Minute, Reason, Rules, Say, is_night};
use veluna_shell::{
    activity::{self, Log},
    reopen::{self, Kept, Open},
    session, status, tracker,
};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{QUNS_PRESENTATION_MODE, SHQueryUserNotificationState},
        WindowsAndMessaging::{KillTimer, SetTimer},
    },
};

use super::App;
use crate::{
    care::{self, Pool, Word, filled, word},
    live::care::{Answer, Care, Subject},
    overlay::Event,
    rest::{Ends, Rest},
};

pub(super) const CARE_TIMER: usize = 36;
pub(super) const REOPEN_TIMER: usize = 40;
const MINUTE_MS: u32 = 60_000;
/// After the PC started: whatever starts by itself is there by then.
const REOPEN_MS: u32 = 18_000;
const REST: Duration = Duration::from_secs(5 * 60);
/// Nobody has touched anything for this long: they may have left.
const LEFT: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub(super) struct State {
    mind: Mind,
    log: Option<Log>,
    /// Minutes in front since the PC was started, by app.
    used: HashMap<String, u32>,
    names: HashMap<String, String>,
    /// Offered, in the order of its rows.
    offer: Vec<Open>,
    minutes: u32,
    locked: bool,
    asked_leaving: bool,
    /// The window of the app that had its time for today.
    over: Option<isize>,
    rest: Option<Rest>,
    /// Said last, to go on with it in the pause.
    said: u32,
}

/// The names in a line: "Chrome, VS Code +2".
fn listed(open: &[Open]) -> String {
    let names: Vec<&str> = open.iter().take(2).map(|own| own.name.as_str()).collect();
    let more = open.len().saturating_sub(2);
    if more > 0 { format!("{} +{more}", names.join(", ")) } else { names.join(", ") }
}

fn presents() -> bool {
    // SAFETY: Only reads a state.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_PRESENTATION_MODE)
}

impl App {
    /// Starts or stops the minute, as the settings are now.
    pub(super) fn sync_care(&mut self) {
        let config = &self.config;
        let wanted = config.guardian != Guardian::Off || config.reopen || config.notice_leaving;
        // SAFETY: A timer on our own window.
        unsafe {
            if wanted {
                SetTimer(Some(self.input), CARE_TIMER, MINUTE_MS, None);
            } else {
                let _ = KillTimer(Some(self.input), CARE_TIMER);
            }
        }
        if config.guardian == Guardian::Off {
            self.care.mind = Mind::default();
            self.care.log = None;
        }
        if !config.reopen {
            Kept::forget();
            self.care.offer.clear();
        }
    }

    /// As the dock starts: was the PC off since what was open was written?
    pub(super) fn recall_open(&mut self) {
        if !self.config.reopen {
            return;
        }
        let kept = Kept::load();
        if kept.is_from_before(reopen::started()) {
            self.care.offer = kept.open;
            // SAFETY: A timer on our own window.
            unsafe { SetTimer(Some(self.input), REOPEN_TIMER, REOPEN_MS, None) };
        } else {
            // Veluna itself was started again: the count goes on.
            self.care.used = kept.open.into_iter().map(|own| (own.id, own.minutes)).collect();
        }
    }

    pub(super) fn offer_reopening(&mut self) -> Result<()> {
        // SAFETY: A timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.input), REOPEN_TIMER);
        }
        let running: Vec<String> = self.windows.iter().map(|window| window.app_id.clone()).collect();
        let kept = Kept { open: std::mem::take(&mut self.care.offer), ..Kept::default() };
        let offer = kept.worth(&running);
        if offer.is_empty() {
            return Ok(());
        }
        let line = filled(Word::ReopenLine, "{apps}", &listed(&offer));
        let mut asks = Care::new(Subject::Reopen, word(Word::ReopenTitle).to_owned(), line, 25)
            .answer(Answer::Yes, word(Word::OpenAll))
            .answer(Answer::Choose, word(Word::Choose))
            .answer(Answer::No, word(Word::No));
        asks.pick = word(Word::Open).to_owned();
        asks.rows = offer.iter().map(|own| (own.name.clone(), true)).collect();
        self.care.offer = offer;
        self.ask(asks)?;
        Ok(())
    }

    /// Through the island, if there is one.
    pub(super) fn ask(&mut self, asks: Care) -> Result<bool> {
        let gfx = self.gfx.clone();
        match &mut self.live {
            Some(live) => live.say_care(&gfx, asks).map(|()| true),
            None => Ok(false),
        }
    }

    pub(super) fn care_locked(&mut self, locked: bool) {
        self.care.locked = locked;
        self.care.asked_leaving = false;
        if locked {
            // Whatever it asked, nobody is there to answer.
            self.care.rest = None;
            let gfx = self.gfx.clone();
            if let Some(live) = &mut self.live {
                let _ = live.hush(&gfx, |subject| !matches!(subject, Subject::Reopen | Subject::Reminder));
            }
        } else {
            care::back();
        }
    }

    /// Windows says good-bye.
    pub(super) fn care_ends(&mut self) {
        if let Some(log) = &self.care.log {
            log.save();
        }
        if self.config.reopen {
            let mut kept = Kept::load();
            if kept.started != 0 {
                kept.ended = true;
                kept.save();
            }
        }
    }

    pub(super) fn name_of(&mut self, id: &str) -> String {
        if let Some(name) = self.care.names.get(id) {
            return name.clone();
        }
        let name = veluna_shell::names::display_name(id);
        self.care.names.insert(id.to_owned(), name.clone());
        name
    }

    /// Writes what is open on a thread of its own.
    fn remember_open(&mut self) {
        let windows = self.windows.clone();
        let windows = windows
            .into_iter()
            .map(|window| reopen::Window {
                name: self.name_of(&window.app_id),
                hwnd: window.hwnd,
                id: window.app_id,
            })
            .collect();
        let used = self.care.used.clone();
        let _ = std::thread::Builder::new().name("veluna-open".into()).spawn(move || {
            let open = reopen::describe(windows, &used);
            Kept { started: reopen::started(), ended: false, open }.save();
        });
    }

    pub(super) fn care_minute(&mut self) -> Result<()> {
        if self.care.locked {
            // Away from it is a pause, too.
            self.care.mind.minute(&self.rules(), Minute::default());
            return Ok(());
        }
        let idle = activity::idle();
        let front = tracker::foreground_window();
        let app = self
            .windows
            .iter()
            .find(|window| window.hwnd == front)
            .map(|window| window.app_id.clone());
        let full = veluna_shell::system::window_screen(front).is_some_and(tracker::foreground_is_fullscreen);
        let privacy = status::privacy();
        // A film or a game is time at the screen, whatever the hands do.
        let present = idle < Duration::from_secs(60) || full && idle < Duration::from_secs(2 * 3600);
        // In a game people talk as well: that is no call.
        let busy = privacy.camera || presents() || privacy.microphone && !full;
        if present && let Some(app) = &app {
            *self.care.used.entry(app.clone()).or_default() += 1;
        }
        self.care.minutes += 1;
        // Not over what was there before the PC was off, until that is offered.
        if self.config.reopen && self.care.minutes % 2 == 1 {
            self.remember_open();
        }
        if self.config.notice_leaving {
            self.notice_leaving(idle, full || busy)?;
        }
        if self.config.guardian == Guardian::Off || self.care.rest.is_some() {
            return Ok(());
        }
        let (clock, day) = activity::now();
        let rules = self.rules();
        let night = is_night(clock, rules.night);
        let name = app.as_ref().map(|app| self.name_of(app));
        let limit = app.as_ref().and_then(|app| self.config.guardian_limits.get(app)).copied();
        let log = self.care.log.get_or_insert_with(Log::load);
        if present {
            log.minute(day, night, app.as_deref().zip(name.as_deref()));
        }
        if self.care.minutes.is_multiple_of(5) {
            log.save();
        }
        let today = app
            .as_ref()
            .and_then(|app| log.day(day).apps.get(app))
            .map_or(0, |used| used.minutes);
        let over = limit.is_some_and(|limit| today >= limit);
        self.care.over = over.then_some(front);
        let minute = Minute { present, clock, busy, over };
        match self.care.mind.minute(&rules, minute) {
            Say::Nothing => Ok(()),
            Say::Advise(Reason::Limit, _) => {
                let name = name.unwrap_or_default();
                let title = filled(Word::LimitTitle, "{app}", &name);
                let line = filled(Word::LimitLine, "{minutes}", &today.to_string());
                self.ask(
                    Care::new(Subject::Advice(Reason::Limit), title, line, 16)
                        .answer(Answer::Yes, word(Word::Fine))
                        .answer(Answer::Later, word(Word::Later)),
                )?;
                Ok(())
            }
            Say::Advise(reason, _) => {
                let (title, line) = self.next_word(Pool::at(clock, night));
                let first = if reason == Reason::Night { Word::Sleep } else { Word::Pause };
                let asks = Care::new(Subject::Advice(reason), title.to_owned(), line.to_owned(), 16)
                    .answer(Answer::Yes, word(first))
                    .answer(Answer::Later, word(Word::Later));
                if !self.ask(asks)?
                    && self.can_perform()
                    && let Some(place) = self.dock_edge()
                {
                    // Without an island, the companion yawns.
                    self.perform(crate::mascot::Act::Rest, place);
                }
                Ok(())
            }
            Say::Warn(reason) => {
                let (title, line) = match reason {
                    Reason::Long => (word(Word::WarnLong).to_owned(), word(Word::WarnLongLine)),
                    Reason::Night => (word(Word::WarnNight).to_owned(), word(Word::WarnNightLine)),
                    Reason::Limit => (
                        filled(Word::LimitTitle, "{app}", &name.unwrap_or_default()),
                        word(Word::WarnLimitLine),
                    ),
                };
                let first = match reason {
                    Reason::Long => Word::Pause,
                    Reason::Night => Word::Sleep,
                    Reason::Limit => Word::Fine,
                };
                let asks = Care::new(Subject::Warning(reason), title, line.to_owned(), 60)
                    .answer(Answer::Yes, word(first))
                    .answer(Answer::Urgent, word(Word::Urgent));
                // Nothing begins without having been said.
                self.ask(asks)?;
                Ok(())
            }
        }
    }

    /// What it says when a pause is due, said now.
    pub(super) fn care_try(&mut self) -> Result<()> {
        let (clock, _) = activity::now();
        let night = is_night(clock, self.config.guardian_night);
        let (title, line) = self.next_word(Pool::at(clock, night));
        self.ask(
            Care::new(Subject::Advice(Reason::Long), title.to_owned(), line.to_owned(), 16)
                .answer(Answer::Yes, word(Word::Pause))
                .answer(Answer::Later, word(Word::Later)),
        )?;
        Ok(())
    }

    fn rules(&self) -> Rules {
        Rules {
            full: self.config.guardian == Guardian::Full,
            every: self.config.guardian_every,
            night: self.config.guardian_night,
        }
    }

    fn next_word(&mut self, pool: Pool) -> (&'static str, &'static str) {
        let log = self.care.log.get_or_insert_with(Log::load);
        self.care.said = log.said;
        log.said = log.said.wrapping_add(1);
        care::say(pool, self.care.said)
    }

    fn notice_leaving(&mut self, idle: Duration, stays: bool) -> Result<()> {
        if idle < LEFT {
            self.care.asked_leaving = false;
            return Ok(());
        }
        if stays || self.care.asked_leaving || self.live.as_ref().is_some_and(crate::live::LiveIsland::is_asking) {
            return Ok(());
        }
        self.care.asked_leaving = true;
        self.ask(
            Care::new(Subject::Away, word(Word::AwayTitle).to_owned(), word(Word::AwayLine).to_owned(), 20)
                .answer(Answer::Yes, word(Word::Yes))
                .answer(Answer::No, word(Word::No)),
        )?;
        Ok(())
    }

    fn begin_rest(&mut self, forced: bool) -> Result<()> {
        let (clock, _) = activity::now();
        let gfx = self.gfx.clone();
        let pool = Pool::at(clock, false);
        self.care.rest = Some(Rest::new(&gfx, REST, forced, pool, self.care.said)?);
        Ok(())
    }

    pub(super) fn care_answered(&mut self, subject: Subject, answer: Answer, picked: &[usize]) -> Result<()> {
        match (subject, answer) {
            (Subject::Reminder, answer) => self.reminder_answered(answer),
            (Subject::Reopen, Answer::Yes) => {
                let offer = std::mem::take(&mut self.care.offer);
                let wanted = offer
                    .into_iter()
                    .enumerate()
                    .filter(|(index, _)| picked.contains(index))
                    .map(|(_, own)| own)
                    .collect();
                reopen::open(wanted);
            }
            (Subject::Reopen, _) => self.care.offer.clear(),
            (Subject::Away, Answer::Yes | Answer::Silence) => care::leave(),
            (Subject::Away, _) => {}
            (_, Answer::Urgent) => self.care.mind.urgent(),
            (_, Answer::Later) => self.care.mind.later(),
            (Subject::Advice(Reason::Night), Answer::Yes)
            | (Subject::Warning(Reason::Night), Answer::Yes | Answer::Silence) => {
                if let Err(error) = session::lock() {
                    veluna_shell::log::line(&format!("guardian: could not lock: {error}"));
                }
            }
            (Subject::Advice(Reason::Limit), Answer::Yes)
            | (Subject::Warning(Reason::Limit), Answer::Yes | Answer::Silence) => {
                if let Some(window) = self.care.over.take() {
                    veluna_shell::launcher::minimize(&[window]);
                }
            }
            (Subject::Advice(Reason::Long), Answer::Yes)
            | (Subject::Warning(Reason::Long), Answer::Yes) => self.begin_rest(false)?,
            (Subject::Warning(Reason::Long), Answer::Silence) => self.begin_rest(true)?,
            _ => {}
        }
        Ok(())
    }

    /// `false` when the window is not the pause's.
    pub(super) fn handle_rest_event(&mut self, hwnd: HWND, event: Event) -> Result<bool> {
        let gfx = self.gfx.clone();
        let Some(rest) = self.care.rest.as_mut().filter(|rest| rest.hwnd() == hwnd) else {
            return Ok(false);
        };
        match rest.handle(&gfx, event)? {
            Ends::Stays => {}
            Ends::Rested => {
                self.care.rest = None;
                self.care.mind.rested();
                let (_, day) = activity::now();
                if let Some(log) = &mut self.care.log {
                    log.day(day).pauses += 1;
                    log.save();
                }
            }
            Ends::Early => {
                let forced = self.care.rest.take().is_some_and(|rest| rest.is_forced());
                if forced {
                    self.care.mind.urgent();
                } else {
                    self.care.mind.later();
                }
            }
            Ends::Closed => self.care.rest = None,
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_are_named_and_the_rest_counted() {
        let own = |name: &str| Open { name: name.into(), ..Open::default() };
        assert_eq!(listed(&[own("Chrome")]), "Chrome");
        assert_eq!(listed(&[own("Chrome"), own("VS Code"), own("Telegram"), own("Word")]), "Chrome, VS Code +2");
    }
}
