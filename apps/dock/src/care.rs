//! What the guardian says, in the language chosen, and leaving the PC: the
//! music stops and the screen locks, and it goes on when the user is back.

use std::sync::{Mutex, PoisonError};

use veluna_core::care::turn;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::media::complete;

#[path = "care/words.rs"]
pub mod words;

pub use words::{Word, advice, filled, word};

/// Which advice: by the hour, and by what is the matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    Morning,
    Day,
    Night,
}

impl Pool {
    #[must_use]
    pub fn at(clock: u32, night: bool) -> Self {
        if night {
            Self::Night
        } else if (5 * 60..11 * 60).contains(&clock) {
            Self::Morning
        } else {
            Self::Day
        }
    }
}

/// The `said`th word of the pool, title and line.
#[must_use]
pub fn say(pool: Pool, said: u32) -> (&'static str, &'static str) {
    let all = advice(pool);
    all[turn(said, all.len())]
}

/// The players stopped by `leave`, to go on when the user is back.
static STOPPED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Stops what plays and locks the screen. Nothing is closed.
pub fn leave() {
    let started = std::thread::Builder::new().name("veluna-leave".into()).spawn(|| {
        let mut stopped = Vec::new();
        if let Some(sessions) = sessions() {
            for session in sessions {
                let plays = session
                    .GetPlaybackInfo()
                    .and_then(|info| info.PlaybackStatus())
                    .is_ok_and(|status| status == Playback::Playing);
                if plays
                    && let Ok(id) = session.SourceAppUserModelId()
                    && session.TryPauseAsync().ok().and_then(complete).unwrap_or(false)
                {
                    stopped.push(id.to_string());
                }
            }
        }
        *STOPPED.lock().unwrap_or_else(PoisonError::into_inner) = stopped;
        if let Err(error) = veluna_shell::session::lock() {
            veluna_shell::log::line(&format!("leave: could not lock: {error}"));
        }
    });
    if started.is_err() {
        let _ = veluna_shell::session::lock();
    }
}

/// Unlocked: what `leave` stopped goes on.
pub fn back() {
    let stopped = std::mem::take(&mut *STOPPED.lock().unwrap_or_else(PoisonError::into_inner));
    if stopped.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("veluna-back".into()).spawn(move || {
        for session in sessions().into_iter().flatten() {
            if session
                .SourceAppUserModelId()
                .is_ok_and(|id| stopped.contains(&id.to_string()))
            {
                let _ = session.TryPlayAsync().ok().and_then(complete);
            }
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    Pause,
    Resume,
    Next,
    Previous,
}

/// Tells what plays now, or what played last.
pub fn player(act: Player) {
    let _ = std::thread::Builder::new().name("veluna-player".into()).spawn(move || {
        let all = sessions().unwrap_or_default();
        let plays = |session: &windows::Media::Control::GlobalSystemMediaTransportControlsSession| {
            session
                .GetPlaybackInfo()
                .and_then(|info| info.PlaybackStatus())
                .is_ok_and(|status| status == Playback::Playing)
        };
        let Some(session) = all.iter().find(|session| plays(session)).or(all.first()) else {
            return;
        };
        let asked = match act {
            Player::Pause => session.TryPauseAsync(),
            Player::Resume => session.TryPlayAsync(),
            Player::Next => session.TrySkipNextAsync(),
            Player::Previous => session.TrySkipPreviousAsync(),
        };
        let _ = asked.ok().and_then(complete);
    });
}

fn sessions() -> Option<Vec<windows::Media::Control::GlobalSystemMediaTransportControlsSession>> {
    // SAFETY: The thread is this module's own and ends with its work.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let manager = complete(Manager::RequestAsync().ok()?)?;
    Some(manager.GetSessions().ok()?.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hour_chooses_the_words() {
        assert_eq!(Pool::at(8 * 60, false), Pool::Morning);
        assert_eq!(Pool::at(15 * 60, false), Pool::Day);
        assert_eq!(Pool::at(60, true), Pool::Night);
    }

    #[test]
    fn no_word_comes_twice_in_a_row() {
        for pool in [Pool::Morning, Pool::Day, Pool::Night] {
            for said in 0..60 {
                assert_ne!(say(pool, said), say(pool, said + 1));
            }
        }
    }
}
