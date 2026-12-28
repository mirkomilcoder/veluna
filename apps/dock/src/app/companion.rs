//! Optional lively mascot between events. One one-shot deadline per act;
//! none while hidden, disabled or resting in reduced motion. It lives on the
//! dock and now and then visits the menu bar (see `mascot::companion`).

use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{LPARAM, POINT, WPARAM},
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, PostMessageW, SetTimer},
};

use super::{App, COMPANION_TIMER, Outside};
use crate::{
    claude::{self, Kind, Notice},
    mascot::{
        Character, Place,
        companion::{Companion, Entrance, Next, Poke},
        mood::Mood,
    },
    menu::{self, Entry, MenuItem},
    strings,
};

/// The pointer came over the companion or clicked it (see
/// `mascot::companion::create_hit_window`).
pub(crate) fn companion_poke(poke: Poke) {
    super::with_app("mascot", |app| {
        app.poke_companion(poke);
        Ok(())
    });
}

/// A right-click on the companion.
pub(crate) fn companion_menu() {
    super::with_app_then("mascot menu", |app| Ok(app.companion_menu_request()));
}

/// What the menu needs, read while the app state is at hand.
pub(crate) struct MenuRequest {
    gfx: crate::gfx::Gfx,
    look: crate::appearance::Look,
    character: Character,
    notice: Option<Notice>,
}

const OPEN_CLAUDE: u32 = 1;
const SETTINGS: u32 = 2;
const HIDE: u32 = 3;
const FIRST_CHARACTER: u32 = 10;

/// In the order of `Strings::companion_names`.
const CHARACTERS: [(Character, &str); 7] = [
    (Character::Santa, "santa"),
    (Character::Crab, "crab"),
    (Character::Cat, "cat"),
    (Character::Fox, "fox"),
    (Character::Capybara, "capybara"),
    (Character::Mochi, "mochi"),
    (Character::Girl, "girl"),
];

fn menu_rows(current: Character, notice: bool) -> Vec<MenuItem> {
    let text = strings::text();
    let looks = CHARACTERS
        .iter()
        .zip(text.companion_names)
        .zip(FIRST_CHARACTER..)
        .map(|((&(character, _), name), command)| {
            Entry::choice(command, name, character == current).into()
        })
        .collect();
    let mut rows: Vec<MenuItem> = Vec::new();
    if notice {
        rows.push(Entry::action(OPEN_CLAUDE, '\u{E8A7}', text.companion_open_claude).into());
        rows.push(MenuItem::Separator);
    }
    rows.push(Entry::submenu('\u{E790}', text.companion_look, looks).into());
    rows.push(Entry::action(SETTINGS, '\u{E713}', text.system_veluna_settings).into());
    rows.push(MenuItem::Separator);
    rows.push(Entry::action(HIDE, '\u{ED1A}', text.companion_hide).into());
    rows
}

/// Shows the menu and does what was chosen, with the app state released.
pub(super) fn run_menu(request: MenuRequest) -> Option<Outside> {
    let mut at = POINT::default();
    // SAFETY: Writes only to the point.
    unsafe { GetCursorPos(&mut at).ok()? };
    let rows = menu_rows(request.character, request.notice.is_some());
    let chosen = menu::show_at_pointer(
        &request.gfx,
        super::lifecycle::main_window(),
        &rows,
        at,
        request.look,
    )?;
    let patch = match chosen {
        OPEN_CLAUDE => {
            if let Some(notice) = &request.notice {
                claude::open(notice);
                super::menu_bar_claude_changed();
            }
            return None;
        }
        SETTINGS => {
            return Some(Outside::OpenSettings {
                page: crate::shell_work::SettingsPage::Any,
                point: at,
            });
        }
        HIDE => ("mascotAlwaysVisible", serde_json::Value::Bool(false)),
        other => {
            let place = other.checked_sub(FIRST_CHARACTER)? as usize;
            ("mascotCharacter", CHARACTERS.get(place)?.1.into())
        }
    };
    super::with_app("mascot choice", |app| {
        let patch = serde_json::Map::from_iter([(patch.0.to_owned(), patch.1)]);
        let saved = veluna_config::update_preferences(&veluna_config::default_path(), patch)?;
        app.apply_saved_config(saved)
    });
    None
}

#[derive(Default)]
pub(super) struct State {
    view: Option<Companion>,
    due: Option<Instant>,
    retry_after: Option<Instant>,
    locked: bool,
    /// It is visiting the menu bar.
    on_bar: bool,
    /// How it comes on screen next time it is built.
    entrance: Entrance,
    /// When it may next visit the menu bar. Kept here, not in the view: the
    /// view is rebuilt whenever the dock hides or is used.
    next_trip: Option<Instant>,
    /// The wake-up armed for that visit while nothing shows (the dock hidden).
    wake: Option<Instant>,
    /// A retained Alt+Tab view: deadlines shift by the time spent hidden.
    paused_at: Option<Instant>,
    /// Claude Code's notice on screen, which it acts out.
    notice: Option<Notice>,
}

fn mood_of(notice: &Notice) -> Mood {
    match notice.kind {
        Kind::Permission => Mood::Permission,
        Kind::Question => Mood::Question,
        Kind::Done => Mood::Done,
    }
}

impl State {
    fn mood(&self) -> Option<Mood> {
        self.notice.as_ref().map(mood_of)
    }
}

/// Between two visits to the menu bar.
const TRIP_EVERY: Duration = Duration::from_secs(90);

impl App {
    pub(super) fn suspend_companion(&mut self) {
        let active = self.companion.view.take().is_some()
            || self.companion.due.is_some()
            || self.companion.wake.is_some()
            || self.companion.paused_at.is_some();
        self.companion.paused_at = None;
        self.companion.wake = None;
        self.companion.due = None;
        if active {
            // SAFETY: This timer belongs to our UI window/thread.
            unsafe {
                let _ = KillTimer(Some(self.input), COMPANION_TIMER);
            }
        }
    }

    /// Just turned on in Settings: it says hello on the dock.
    pub(super) fn greet_companion(&mut self) {
        self.companion.entrance = Entrance::Greet;
        self.companion.on_bar = false;
        // Its first round shows the menu bar walk.
        self.companion.next_trip = Some(Instant::now());
        self.companion.retry_after = None;
        self.suspend_companion();
    }

    /// No system reads or visual mutations for an unchanged, visible companion.
    /// The existing render path gives immediate hide/show and geometry updates.
    pub(super) fn sync_companion(&mut self) {
        let wanted = self.config.mascot
            && self.config.mascot_always_visible
            && !self.companion.locked
            && !self.fullscreen
            && self.mascot.is_none()
            && !self.menu_open
            && !self.card_popup_open();
        if self.switching {
            if wanted {
                self.pause_companion();
            } else {
                self.suspend_companion();
            }
            return;
        }
        // On the dock it needs the dock at rest and left alone.
        let dock_ready = self.moving_since.is_none()
            && self.slide.target == 0.0
            && self.slide.value == 0.0
            && self.slide.is_settled()
            && !self.hovering
            && self.amount.value == 0.0
            && self.press.is_none()
            && self.drag.is_none()
            && !self.drag_over
            && self.preview.is_none()
            && self.group_view.is_none()
            && self.folder_stack.is_none();
        let walkway = self.menubar.as_ref().and_then(|bar| {
            bar.walkway()
                .map(|(rect, scale)| (rect, scale, bar.window()))
        });
        if self.companion.on_bar && walkway.is_none() {
            if wanted && self.companion.paused_at.is_some() {
                // Keep the retained clocks stopped until there is safe space.
                return;
            }
            // The bar hid (automatic or intelligent hiding, full screen) or
            // filled up: back to the dock at once, with a hop.
            self.companion.on_bar = false;
            self.companion.entrance = Entrance::Arrive;
        }
        let motion = companion_motion();
        let trip_due = self
            .companion
            .next_trip
            .is_some_and(|at| Instant::now() >= at);
        if wanted
            && !self.companion.on_bar
            && !dock_ready
            && motion
            && trip_due
            && walkway.is_some()
        {
            // The dock is hidden (a window covers it, say) but the bar shows:
            // the mascot visits the bar on its own now and then.
            self.companion.on_bar = true;
            self.companion.entrance = Entrance::Arrive;
        }
        let context = if !wanted {
            None
        } else if self.companion.on_bar {
            walkway.map(|(rect, scale, bar)| {
                let place = Place::Bar {
                    left: rect.left,
                    right: rect.right,
                    top: rect.top,
                    bottom: rect.bottom,
                };
                (place, scale, Some(bar))
            })
        } else if dock_ready {
            self.dock_edge()
                .zip(self.stage.as_ref().map(|stage| stage.scale))
                // Owned by the dock's input window: always above the dock.
                .map(|(place, scale)| (place, scale, Some(self.input)))
        } else {
            None
        };
        let character = self.config.mascot_character;
        let Some((place, scale, owner)) = context else {
            self.suspend_companion();
            if wanted && motion {
                self.wake_companion_for_trip();
            }
            return;
        };
        self.companion.wake = None;
        match self.reuse_companion(place, scale) {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                self.companion_failed(&error);
                return;
            }
        }
        self.suspend_companion();
        if self
            .companion
            .retry_after
            .is_some_and(|after| Instant::now() < after)
        {
            return;
        }
        let entrance = std::mem::take(&mut self.companion.entrance);
        let built = (|| -> anyhow::Result<_> {
            let mut view = Companion::new(&self.gfx, character, place, scale, entrance, owner)?;
            let mut delay = view.set_motion(companion_motion())?;
            if let Some(mood) = self.companion.mood() {
                delay = view.set_mood(&self.gfx, Some(mood))?;
            }
            Ok((view, delay))
        })();
        match built {
            Ok((view, delay)) => {
                self.companion.view = Some(view);
                self.companion.retry_after = None;
                self.arm_companion(delay);
            }
            Err(error) => {
                // Not on the bar after all (too little room there): the dock.
                if self.companion.on_bar {
                    self.companion.on_bar = false;
                    self.companion.entrance = Entrance::Arrive;
                    veluna_shell::log::line(&format!("menu bar mascot: {error:#}"));
                    return self.sync_companion();
                }
                self.companion_failed(&error);
            }
        }
    }

    fn pause_companion(&mut self) {
        if self.companion.paused_at.is_some()
            || (self.companion.view.is_none()
                && self.companion.wake.is_none()
                && self.companion.due.is_none())
        {
            return;
        }
        let at = Instant::now();
        if let Some(view) = self.companion.view.as_mut() {
            if let Err(error) = view.pause() {
                self.companion_failed(&error);
                return;
            }
            self.companion.paused_at = Some(at);
        } else {
            self.companion.due = None;
        }
        self.companion.wake = None;
        // No timer or catch-up work while the switcher covers this companion.
        unsafe {
            let _ = KillTimer(Some(self.input), COMPANION_TIMER);
        }
    }

    fn reuse_companion(&mut self, place: Place, scale: f32) -> anyhow::Result<bool> {
        let Some(view) = self
            .companion
            .view
            .as_mut()
            .filter(|view| view.matches(self.config.mascot_character, place, scale))
        else {
            return Ok(false);
        };
        if view.on_bar() && !view.reflow_bar(place)? {
            self.pause_companion();
            return Ok(true);
        }
        if let Some(at) = self.companion.paused_at {
            let now = Instant::now();
            let wait = self
                .companion
                .due
                .map(|due| due.saturating_duration_since(at));
            view.resume()?;
            self.companion.paused_at = None;
            self.companion.next_trip = self
                .companion
                .next_trip
                .map(|due| now + due.saturating_duration_since(at));
            self.arm_companion(wait);
            // What came or went under the switcher.
            self.show_companion_mood()?;
        }
        Ok(true)
    }

    /// Nothing shows (the dock is hidden): one timer, at the next visit to
    /// the menu bar, and none again for the same visit.
    fn wake_companion_for_trip(&mut self) {
        let now = Instant::now();
        let mut at = *self
            .companion
            .next_trip
            .get_or_insert_with(|| now + TRIP_EVERY);
        if at <= now {
            // Due, but the bar does not show or has no room: a bit later.
            at = now + Duration::from_secs(30);
            self.companion.next_trip = Some(at);
        }
        if self.companion.wake == Some(at) {
            return;
        }
        self.companion.wake = Some(at);
        let wait = at.saturating_duration_since(Instant::now());
        // SAFETY: Only our UI thread arms this window's timer; companion_tick
        // kills it and runs `sync_companion`, which starts the visit.
        unsafe {
            SetTimer(
                Some(self.input),
                COMPANION_TIMER,
                wait.as_millis().clamp(10, u128::from(u32::MAX)) as u32,
                None,
            );
        }
    }

    fn arm_companion(&mut self, delay: Option<Duration>) {
        self.companion.due = delay.map(|delay| Instant::now() + delay);
        // SAFETY: Only our UI thread arms/removes this window's timer. WM_TIMER
        // is repeating at the API level; companion_tick kills it before work.
        unsafe {
            let _ = KillTimer(Some(self.input), COMPANION_TIMER);
            if let Some(delay) = delay
                && SetTimer(
                    Some(self.input),
                    COMPANION_TIMER,
                    delay.as_millis().clamp(10, u128::from(u32::MAX)) as u32,
                    None,
                ) == 0
            {
                self.companion_failed(&anyhow::anyhow!("could not schedule the mascot"));
            }
        }
    }

    fn companion_failed(&mut self, error: &anyhow::Error) {
        self.suspend_companion();
        // Never retry a broken graphics/window resource on each render frame.
        self.companion.retry_after = Some(Instant::now() + Duration::from_secs(60));
        veluna_shell::log::line(&format!("permanent mascot: {error:#}"));
    }

    pub(super) fn companion_tick(&mut self) -> anyhow::Result<()> {
        // SAFETY: Our own timer; stale queued messages do not advance an act.
        unsafe {
            let _ = KillTimer(Some(self.input), COMPANION_TIMER);
        }
        // Whatever this tick was for, the timer is gone now.
        self.companion.wake = None;
        self.sync_companion();
        if self.companion.paused_at.is_some() || self.switching {
            return Ok(());
        }
        let Some(due) = self.companion.due else {
            return Ok(());
        };
        if let Some(remaining) = due.checked_duration_since(Instant::now()) {
            self.arm_companion(Some(remaining));
            return Ok(());
        }
        let next_trip = *self
            .companion
            .next_trip
            .get_or_insert_with(|| Instant::now() + TRIP_EVERY);
        let result = self.companion.view.as_mut().map(|view| {
            view.set_trip_due(Instant::now() >= next_trip);
            view.advance(&self.gfx)
        });
        match result {
            Some(Ok(Next::Wait(delay))) => {
                self.arm_companion((delay != Duration::MAX).then_some(delay));
            }
            Some(Ok(Next::Travel)) => self.travel_companion(),
            Some(Err(error)) => self.companion_failed(&error),
            None => {}
        }
        Ok(())
    }

    /// Claude Code's notice came, changed or went: the companion acts it out
    /// wherever it is, and nothing changes while it shows the same.
    pub(super) fn act_out_notice(&mut self) {
        let notice = match &self.menubar {
            Some(bar) => bar.shown_notice(),
            None => self.dock_moments.notice.as_ref().map(|shown| shown.notice()),
        }
        .cloned();
        if self.companion.notice == notice {
            return;
        }
        self.companion.notice = notice;
        if let Err(error) = self.show_companion_mood() {
            self.companion_failed(&error);
        }
    }

    fn show_companion_mood(&mut self) -> anyhow::Result<()> {
        let mood = self.companion.mood();
        let Some(view) = self
            .companion
            .view
            .as_mut()
            .filter(|view| !view.is_paused() && view.mood() != mood)
        else {
            return Ok(());
        };
        let delay = view.set_mood(&self.gfx, mood)?;
        self.arm_companion(delay);
        Ok(())
    }

    fn companion_menu_request(&self) -> Option<Outside> {
        if self.companion.paused_at.is_some() || self.switching || self.menu_open {
            return None;
        }
        let look = self.stage.as_ref()?.key.look;
        Some(Outside::CompanionMenu(Box::new(MenuRequest {
            gfx: self.gfx.clone(),
            look,
            character: self.config.mascot_character,
            notice: self.companion.notice.clone(),
        })))
    }

    fn poke_companion(&mut self, poke: Poke) {
        if self.companion.paused_at.is_some() || self.switching {
            return;
        }
        if let Some(notice) = self.companion.notice.clone() {
            // As the notice's own button: only opens where Claude Code runs.
            if poke == Poke::Click {
                claude::open(&notice);
                // Once this click is over: the bar redraws itself.
                // SAFETY: A message without data to our own window.
                unsafe {
                    let _ = PostMessageW(
                        Some(self.input),
                        claude::CHANGED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            return;
        }
        let Some(view) = &mut self.companion.view else {
            return;
        };
        match view.react(&self.gfx, poke) {
            // Its next act waits until the reaction is over.
            Ok(Some(time)) => {
                let until = Instant::now() + time;
                if self.companion.due.is_none_or(|due| due < until) {
                    self.arm_companion(Some(time));
                }
            }
            Ok(None) => {}
            Err(error) => self.companion_failed(&error),
        }
    }

    /// It left the dock for the menu bar, or the bar for the dock: it shows
    /// up there. With no room in the bar now, it comes back to the dock.
    fn travel_companion(&mut self) {
        let to_bar = !self.companion.on_bar
            && self
                .menubar
                .as_ref()
                .is_some_and(|bar| bar.walkway().is_some());
        if !to_bar {
            // Back from the bar, or no room there: the next visit later.
            self.companion.next_trip = Some(Instant::now() + TRIP_EVERY);
        }
        self.companion.on_bar = to_bar;
        self.companion.entrance = Entrance::Arrive;
        self.suspend_companion();
        self.sync_companion();
    }

    /// Called by the existing power/settings notification path, never per
    /// animation frame. Saver and reduced-motion changes cancel the patrol.
    pub(super) fn refresh_companion_motion(&mut self) {
        if self.companion.paused_at.is_some()
            && self
                .companion
                .view
                .as_ref()
                .is_some_and(|view| view.motion() != companion_motion())
        {
            self.suspend_companion();
            self.sync_companion();
            return;
        }
        if let Some(view) = &mut self.companion.view {
            let enabled = companion_motion();
            if view.motion() != enabled {
                if !enabled && view.on_bar() {
                    // Still, it waits on the dock rather than in the bar.
                    self.companion.on_bar = false;
                    self.suspend_companion();
                    self.sync_companion();
                    return;
                }
                let mood = self.companion.notice.as_ref().map(mood_of);
                let delay = view.set_motion(enabled).and_then(|delay| match mood {
                    Some(mood) => view.set_mood(&self.gfx, Some(mood)),
                    None => Ok(delay),
                });
                match delay {
                    Ok(delay) => self.arm_companion(delay),
                    Err(error) => self.companion_failed(&error),
                }
            }
        }
    }

    pub(super) fn companion_locked(&mut self, locked: bool) {
        self.companion.locked = locked;
        self.suspend_companion();
        if !locked {
            self.sync_companion();
        }
    }
}

fn companion_motion() -> bool {
    veluna_shell::system::animations_enabled() && !veluna_shell::system::sparing()
}

#[cfg(test)]
mod tests;
