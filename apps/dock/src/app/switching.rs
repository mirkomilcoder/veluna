//! Opens Veluna's Alt+Tab switcher and Win+Tab overview, and brings what is
//! chosen in them to the front.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use anyhow::Result;
use veluna_shell::{
    switch_keys::{self, Command},
    system, tracker,
};
use windows::{
    UI::Composition::CompositionSurfaceBrush,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::{GetCursorPos, PostMessageW},
    },
};

use super::{App, Outside};
use crate::{
    overlay::Event,
    overview::{self, Item, Overview},
    switcher::{self, SwitchApp, Switcher},
};

/// Icons are drawn this large at 100 %.
const ICON: f32 = 92.0;

fn pointer_monitor() -> Option<system::Monitor> {
    let mut point = POINT::default();
    // SAFETY: Writes only the local point.
    unsafe { GetCursorPos(&mut point).ok()? };
    system::monitor_at(point).or_else(system::primary_monitor)
}

/// What the worker read, until the dock takes it.
static SPACES: Mutex<Option<Vec<overview::SpaceCard>>> = Mutex::new(None);
static READING_SPACES: AtomicBool = AtomicBool::new(false);

/// Reads the desktops on a thread of its own: Explorer is asked about every
/// window, and may take a second to answer while it is busy. `target` gets
/// `SPACES_READY`.
fn ask_spaces(target: HWND, front: Option<isize>) {
    if READING_SPACES.swap(true, Ordering::AcqRel) {
        return;
    }
    let target = target.0 as isize;
    let started = std::thread::Builder::new()
        .name("veluna-spaces".into())
        .spawn(move || {
            // SAFETY: Balanced on this thread; the window may be gone, and then
            // nothing is posted.
            unsafe {
                let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                let cards = spaces(front);
                if com {
                    CoUninitialize();
                }
                *SPACES.lock().unwrap_or_else(PoisonError::into_inner) = Some(cards);
                READING_SPACES.store(false, Ordering::Release);
                let _ = PostMessageW(
                    Some(HWND(target as *mut _)),
                    super::SPACES_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    if started.is_err() {
        READING_SPACES.store(false, Ordering::Release);
    }
}

/// The desktops without the apps on them, which takes no time.
fn bare_spaces() -> Vec<overview::SpaceCard> {
    let mut cards: Vec<_> = veluna_shell::desktops::list(None)
        .into_iter()
        .enumerate()
        .map(|(index, desktop)| overview::SpaceCard {
            name: desktop
                .name
                .unwrap_or_else(|| crate::strings::desktop_name(index + 1)),
            current: desktop.current,
            ids: Vec::new(),
        })
        .collect();
    if cards.is_empty() {
        cards.push(overview::SpaceCard {
            name: crate::strings::desktop_name(1),
            current: true,
            ids: Vec::new(),
        });
    }
    cards
}

/// The virtual desktops with the apps open on each; always at least one.
fn spaces(front: Option<isize>) -> Vec<overview::SpaceCard> {
    use veluna_shell::desktops;
    let mut cards: Vec<_> = desktops::list(front)
        .into_iter()
        .enumerate()
        .map(|(index, desktop)| {
            let name = desktop
                .name
                .unwrap_or_else(|| crate::strings::desktop_name(index + 1));
            (desktop.id, overview::SpaceCard { name, current: desktop.current, ids: Vec::new() })
        })
        .collect();
    if cards.len() < 2 {
        return vec![overview::SpaceCard {
            name: crate::strings::desktop_name(1),
            current: true,
            ids: Vec::new(),
        }];
    }
    // A tracker of its own: the dock's must not forget or learn windows here.
    for window in tracker::WindowTracker::default().list_with_workspaces(true) {
        if let Some(id) = desktops::of(window.hwnd)
            && let Some((_, card)) = cards.iter_mut().find(|(known, _)| *known == id)
            && !card.ids.contains(&window.app_id)
        {
            card.ids.push(window.app_id);
        }
    }
    cards.into_iter().map(|(_, card)| card).collect()
}

/// `windows` from the most recently used on: those in `recent` first, the
/// others in the order Windows stacks them.
fn by_use(windows: &[isize], recent: &[isize]) -> Vec<isize> {
    let mut sorted = windows.to_vec();
    sorted.sort_by_key(|hwnd| {
        recent
            .iter()
            .position(|known| known == hwnd)
            .unwrap_or(recent.len())
    });
    sorted
}

impl App {
    pub(super) fn watch_switch_keys(&mut self) {
        if !self.config.window_switcher {
            self.switch_keys = None;
        } else if self.switch_keys.is_none() {
            self.switch_keys =
                switch_keys::SwitchKeys::watch(self.input, super::SWITCH_COMMAND);
            if self.switch_keys.is_none() {
                veluna_shell::log::line("Alt+Tab: the keyboard hook could not be set");
            }
        }
    }

    /// Remembers in which order windows were used.
    pub(super) fn note_use(&mut self, hwnd: isize) {
        if self.windows.iter().any(|window| window.hwnd == hwnd) {
            self.recent.retain(|&known| {
                known != hwnd && self.windows.iter().any(|window| window.hwnd == known)
            });
            self.recent.insert(0, hwnd);
        }
    }

    fn windows_by_use(&self) -> Vec<(isize, String)> {
        let open: Vec<isize> = self
            .windows
            .iter()
            .filter(|window| !tracker::is_cloaked(HWND(window.hwnd as *mut _)))
            .map(|window| window.hwnd)
            .collect();
        by_use(&open, &self.recent)
            .into_iter()
            .filter_map(|hwnd| {
                let window = self.windows.iter().find(|window| window.hwnd == hwnd)?;
                Some((hwnd, window.app_id.clone()))
            })
            .collect()
    }

    fn icon_brushes(
        &mut self,
        ids: &[String],
        side: f32,
    ) -> Result<Vec<(String, CompositionSurfaceBrush)>> {
        let side = side.round().max(16.0) as u32;
        let mut brushes = Vec::new();
        for id in ids {
            if brushes.iter().any(|(known, _)| known == id) {
                continue;
            }
            let brush = match self.icons.get(id, "") {
                Some(visual) => self.gfx.icon_brush(&visual.icon, side)?,
                None => self.gfx.placeholder_brush(side, false)?,
            };
            brushes.push((id.clone(), brush));
        }
        Ok(brushes)
    }

    fn open_switcher(&mut self) -> Result<bool> {
        self.read_windows();
        self.note_use(tracker::foreground_window());
        let mut apps: Vec<SwitchApp> = Vec::new();
        for (hwnd, id) in self.windows_by_use() {
            if let Some(app) = apps.iter_mut().find(|app| app.id == id) {
                app.windows.push(hwnd);
                continue;
            }
            let name = self
                .icons
                .get(&id, "")
                .map(|visual| visual.name.clone())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| crate::assets::fallback_name(&id));
            apps.push(SwitchApp {
                id,
                name,
                windows: vec![hwnd],
            });
        }
        let Some(monitor) = pointer_monitor().filter(|_| !apps.is_empty()) else {
            return Ok(false);
        };
        self.close_card_popups();
        self.close_preview();
        self.switcher = Some(Switcher::open(&self.gfx, monitor, apps)?);
        Ok(true)
    }

    pub(super) fn switch_command(&mut self, command: Command) -> Result<Option<Outside>> {
        let gfx = self.gfx.clone();
        match command {
            Command::Next | Command::Previous | Command::SameApp => {
                if self.overview.is_some() {
                    self.overview = None;
                }
                let new = self.switcher.is_none();
                if new && !self.open_switcher()? {
                    return Ok(None);
                }
                // With the desktop in front, the first app is the last used.
                let front = tracker::foreground_window();
                let resting = new && !self.windows.iter().any(|window| window.hwnd == front);
                if let Some(switcher) = &mut self.switcher
                    && !(resting && command != Command::Previous)
                {
                    match command {
                        Command::SameApp => switcher.move_window(&gfx, 1)?,
                        Command::Previous => switcher.move_app(&gfx, -1)?,
                        _ => switcher.move_app(&gfx, 1)?,
                    }
                }
                Ok(None)
            }
            Command::Commit => {
                let chosen = self.switcher.take().and_then(|switcher| switcher.chosen());
                Ok(chosen.map(|hwnd| Outside::Activate(vec![hwnd])))
            }
            Command::Overview => self.toggle_overview(),
            Command::Notices => self.toggle_notices().map(|()| None),
            Command::Key { key, shift } => {
                if let Some(switcher) = &mut self.switcher {
                    let outcome = switcher.key(&gfx, key)?;
                    return self.after_switcher(outcome);
                }
                if let Some(overview) = &mut self.overview {
                    let outcome = overview.key(&gfx, key, shift)?;
                    return Ok(self.after_overview(outcome));
                }
                Ok(None)
            }
        }
    }

    fn after_switcher(&mut self, outcome: switcher::Outcome) -> Result<Option<Outside>> {
        match outcome {
            switcher::Outcome::Stay => {}
            switcher::Outcome::Cancel => self.switcher = None,
            switcher::Outcome::Show => {
                let (ids, scale) = match &self.switcher {
                    Some(switcher) => (switcher.ids(), switcher.scale()),
                    None => return Ok(None),
                };
                let start = std::time::Instant::now();
                let icons = self.icon_brushes(&ids, ICON * scale)?;
                if let Some(switcher) = &mut self.switcher {
                    switcher.show(&self.gfx, &icons)?;
                }
                let took = start.elapsed().as_millis();
                if took > 60 {
                    veluna_shell::log::line(&format!("Alt+Tab: {took} ms to appear"));
                }
            }
            switcher::Outcome::Choose(hwnd) => {
                self.switcher = None;
                return Ok(Some(Outside::Activate(vec![hwnd])));
            }
        }
        Ok(None)
    }

    fn after_overview(&mut self, outcome: overview::Outcome) -> Option<Outside> {
        match outcome {
            overview::Outcome::Stay => None,
            overview::Outcome::Activate(hwnd) => Some(Outside::Activate(vec![hwnd])),
            overview::Outcome::Space(space) => {
                self.overview = None;
                Some(Outside::Space(space))
            }
            overview::Outcome::Done => {
                self.overview = None;
                None
            }
        }
    }

    pub(super) fn toggle_overview(&mut self) -> Result<Option<Outside>> {
        let gfx = self.gfx.clone();
        if let Some(overview) = &mut self.overview {
            let outcome = overview.close(&gfx, None)?;
            return Ok(self.after_overview(outcome));
        }
        let Some(monitor) = pointer_monitor() else {
            return Ok(None);
        };
        self.switcher = None;
        self.close_card_popups();
        self.close_preview();
        self.read_windows();
        let several = system::monitor_rects().len() > 1;
        let screen = monitor.screen;
        let here = |hwnd: isize| {
            let bounds = tracker::visible_rect(hwnd).or_else(|| tracker::normal_rect(hwnd));
            bounds.is_some_and(|r| {
                let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                (screen.left..screen.right).contains(&x) && (screen.top..screen.bottom).contains(&y)
            })
        };
        // In the order Windows stacks them, so that nothing jumps in front of
        // anything as they start to move.
        let items: Vec<Item> = self
            .windows
            .iter()
            .filter(|window| !tracker::is_cloaked(HWND(window.hwnd as *mut _)))
            .filter(|window| !several || here(window.hwnd))
            .map(|window| Item {
                hwnd: window.hwnd,
                id: window.app_id.clone(),
                app: self
                    .icons
                    .peek(&window.app_id, "")
                    .map(|visual| visual.name.clone())
                    .unwrap_or_default(),
            })
            .collect();
        ask_spaces(self.input, items.first().map(|item| item.hwnd));
        let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        let icons = self.icon_brushes(&ids, 20.0 * monitor.scale)?;
        let mut above = vec![self.input];
        above.extend(self.overlay_windows());
        self.overview = Some(Overview::open(&gfx, monitor, items, bare_spaces(), icons, &above)?);
        Ok(None)
    }

    /// The desktops the overview asked for have been read.
    pub(super) fn spaces_ready(&mut self) -> Result<()> {
        let cards = SPACES.lock().unwrap_or_else(PoisonError::into_inner).take();
        let (Some(cards), Some(scale)) =
            (cards, self.overview.as_ref().map(Overview::scale))
        else {
            return Ok(());
        };
        let ids: Vec<String> = cards.iter().flat_map(|card| card.ids.iter().cloned()).collect();
        let icons = self.icon_brushes(&ids, 20.0 * scale)?;
        let gfx = self.gfx.clone();
        if let Some(overview) = &mut self.overview {
            overview.set_spaces(&gfx, cards, &icons)?;
        }
        Ok(())
    }

    /// Our own bar and dock.
    fn overlay_windows(&self) -> Vec<HWND> {
        self.menubar
            .iter()
            .flat_map(|bar| bar.bar_windows())
            .map(|window| HWND(window as *mut _))
            .collect()
    }

    /// Another window came to the front by itself: the overview is over.
    pub(super) fn overview_lost(&mut self) {
        let front = tracker::foreground_window();
        if self
            .overview
            .as_ref()
            .is_some_and(|overview| !overview.closing() && overview.front != front)
            && self.windows.iter().any(|window| window.hwnd == front)
        {
            self.overview = None;
        }
    }

    pub(super) fn on_desktop_frame(
        &mut self,
        step: crate::desktop_frame::Step,
        at: windows::Win32::Foundation::POINT,
        area: windows::Win32::Foundation::RECT,
    ) -> Result<()> {
        use crate::desktop_frame::{Frame, Step};
        match step {
            Step::Begins => self.desktop_frame = Some(Frame::begin(&self.gfx, at)?),
            Step::Moves(icons) => {
                if let Some(frame) = &mut self.desktop_frame {
                    frame.stretch(&self.gfx, at, icons)?;
                }
            }
            Step::Takes(icon) => {
                if let Some(frame) = &mut self.desktop_frame {
                    frame.take(&self.gfx, icon, area)?;
                }
            }
            Step::Leaves(icon) => {
                if let Some(frame) = &mut self.desktop_frame {
                    frame.leave(&self.gfx, icon)?;
                }
            }
            Step::Ends(_) => {
                let gone = match &mut self.desktop_frame {
                    Some(frame) => frame.end(&self.gfx)?,
                    None => false,
                };
                if gone {
                    self.desktop_frame = None;
                }
            }
        }
        Ok(())
    }

    pub(super) fn handle_overlay_event(
        &mut self,
        hwnd: HWND,
        event: Event,
    ) -> Result<Option<Outside>> {
        if self.handle_live_event(hwnd, event)?
            || self.handle_rest_event(hwnd, event)?
            || self.handle_peek_event(hwnd, event)? {
            return Ok(None);
        }
        if self
            .desktop_frame
            .as_ref()
            .is_some_and(|frame| frame.hwnd() == hwnd)
        {
            // Faded out, or the screens changed under it.
            if matches!(event, Event::Timer(_) | Event::Close) {
                self.desktop_frame = None;
            }
            return Ok(None);
        }
        let gfx = self.gfx.clone();
        if let Some(switcher) = self.switcher.as_mut().filter(|s| s.hwnd() == hwnd) {
            let outcome = switcher.handle(&gfx, event)?;
            return self.after_switcher(outcome);
        }
        if let Some(overview) = self.overview.as_mut().filter(|o| o.hwnd() == hwnd) {
            let outcome = overview.handle(&gfx, event)?;
            return Ok(self.after_overview(outcome));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::by_use;

    #[test]
    fn used_windows_come_first_and_the_rest_keep_their_order() {
        assert_eq!(by_use(&[1, 2, 3, 4], &[3, 9, 1]), [3, 1, 2, 4]);
        assert_eq!(by_use(&[1, 2], &[]), [1, 2]);
        assert!(by_use(&[], &[5]).is_empty());
    }
}
