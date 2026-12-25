//! Keeps the live island (`crate::live`) in step with the menu bar.

use anyhow::Result;
use windows::Win32::Foundation::HWND;

use super::App;
use crate::{
    live::{LiveIsland, Outcome},
    overlay::Event,
};

impl App {
    /// After every event: compares the bar's last readings, asks nothing.
    pub(super) fn sync_live(&mut self) -> Result<()> {
        self.wallpaper.keep(self.config.live_wallpaper);
        crate::desktop_menu::set_enabled(self.config.desktop_menu, super::lifecycle::main_window());
        let seen = self
            .menubar
            .as_ref()
            .filter(|_| self.config.menu_bar_island)
            .and_then(crate::menubar::MenuBar::live_reading);
        // Windows' own volume flyout stands in while ours cannot be seen.
        veluna_shell::osd::take_over(seen.as_ref().is_some_and(|(place, _)| place.visible));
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
        }
        Ok(true)
    }
}
