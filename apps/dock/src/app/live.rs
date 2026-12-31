//! Keeps the live island (`crate::live`) in step with the menu bar.

use anyhow::Result;
use windows::Win32::Foundation::HWND;

use super::App;
use crate::{
    live::{LiveIsland, Outcome},
    overlay::Event,
};

/// There is something to `happenings::take`.
pub(super) const HAPPENED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 59;

impl App {
    pub(super) fn on_happenings(&mut self) -> Result<()> {
        let happenings = veluna_shell::happenings::take();
        let gfx = self.gfx.clone();
        match &mut self.live {
            Some(live) => live.hear(&gfx, happenings),
            None => Ok(()),
        }
    }

    /// After every event: compares the bar's last readings, asks nothing.
    pub(super) fn sync_live(&mut self) -> Result<()> {
        crate::search_worker::keep();
        if self.config.live_wallpaper {
            crate::glass_board::listen(super::lifecycle::main_window());
        }
        self.wallpaper.keep(self.config.live_wallpaper);
        // The wallpaper began or ended, or its light turned into another: the
        // bar, the Dock and the icons go with it.
        static SEEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
        let seen = usize::from(crate::glass_board::draws())
            | crate::living_tiles::look(&self.config).map_or(0, |look| look + 1) << 1;
        // Costs nothing while the look is the same.
        veluna_shell::folder_look::keep(crate::living_tiles::folder(&self.config));
        if SEEN.swap(seen, std::sync::atomic::Ordering::Relaxed) != seen {
            let gfx = self.gfx.clone();
            if let Some(bar) = &mut self.menubar {
                bar.wall_read(&gfx)?;
            }
            self.glass_changed()?;
        }
        crate::desktop_menu::set_enabled(self.config.desktop_menu, super::lifecycle::main_window());
        let seen = self
            .menubar
            .as_ref()
            .filter(|_| self.config.menu_bar_island)
            .and_then(crate::menubar::MenuBar::live_reading);
        // Windows' own volume flyout stands in while ours cannot be seen.
        veluna_shell::osd::take_over(seen.as_ref().is_some_and(|(place, _)| place.visible));
        veluna_shell::happenings::listen(
            super::lifecycle::main_window().0 as isize,
            HAPPENED,
            seen.is_some() && self.config.menu_bar_island_news,
        );
        let Some((place, reading)) = seen else {
            self.live = None;
            return Ok(());
        };
        let gfx = self.gfx.clone();
        let bar = self.menubar.as_ref().map(crate::menubar::MenuBar::window);
        if self.live.as_ref().is_some_and(|live| live.outgrown(&place)) {
            self.live = None;
        }
        let free = place.visible;
        match &mut self.live {
            Some(live) => {
                live.follow(&gfx, place, reading)?;
                if free && let Some(version) = crate::update::offer(live.offered()) {
                    live.offer(&gfx, version)?;
                }
                if let Some(bar) = bar {
                    live.stay_above(bar);
                }
                Ok(())
            }
            None => {
                self.live = Some(LiveIsland::new(&gfx, place, reading)?);
                Ok(())
            }
        }
    }

    /// `false` when the window is not the island's.
    pub(super) fn handle_live_event(&mut self, hwnd: HWND, event: Event) -> Result<bool> {
        let gfx = self.gfx.clone();
        let Some(live) = self.live.as_mut().filter(|live| live.hwnd() == hwnd) else {
            return Ok(false);
        };
        match live.handle(&gfx, event)? {
            Outcome::Stay => {}
            Outcome::Gone => self.live = None,
            Outcome::Install => crate::update::install(),
            Outcome::Ask => crate::search_worker::open_under_island(),
            Outcome::Open(target) => crate::live::news::open(target),
            Outcome::Voice(act) => self.voice_act(act)?,
            Outcome::Care(subject, answer, picked) => {
                self.care_answered(subject, answer, &picked)?;
            }
        }
        Ok(true)
    }
}
