//! Opens and closes Veluna's control panel from the menu bar's icons and the
//! dock's status card.

use anyhow::Result;
use veluna_core::frame::DockEdge;
use windows::Win32::Foundation::{HWND, POINT, RECT};

use super::App;
use crate::control_panel::{ControlPanel, Event, Page, Place, Side, full, notices, tray_size};

/// The screen that shows `anchor`.
fn screen_of(anchor: RECT) -> RECT {
    let center = POINT {
        x: (anchor.left + anchor.right) / 2,
        y: (anchor.top + anchor.bottom) / 2,
    };
    veluna_shell::system::monitor_rects()
        .into_iter()
        .find(|screen| {
            (screen.left..screen.right).contains(&center.x)
                && (screen.top..screen.bottom).contains(&center.y)
        })
        .unwrap_or(anchor)
}

impl App {
    /// A second click on the same icon closes the panel, and one on the other
    /// icon changes its page.
    pub(super) fn toggle_control_panel(
        &mut self,
        page: Page,
        anchor: RECT,
        dock: Option<DockEdge>,
        scale: f32,
    ) -> Result<()> {
        if let Some(panel) = &mut self.control_panel {
            if panel.page() == page {
                self.close_control_panel();
                return Ok(());
            }
            // The hidden icons and the notifications have panels of their own.
            if !page.alone() && !panel.page().alone() {
                return panel.show_page(&self.gfx, page);
            }
            self.close_control_panel();
        }
        let tray = match page {
            Page::Tray | Page::Main => veluna_shell::tray_icons::hidden().unwrap_or_default(),
            _ => Vec::new(),
        };
        self.close_card_popups();
        let screen = screen_of(anchor);
        // What is left between what was clicked and the edge of the screen.
        let room = match dock {
            None => screen.bottom - anchor.bottom,
            Some(DockEdge::Bottom) => anchor.top - screen.top,
            Some(_) => screen.bottom - screen.top,
        } as f32 / scale - 22.0;
        let place = Place {
            anchor,
            screen,
            side: dock.map_or(Side::Below, Side::Dock),
            scale,
            size: match page {
                Page::Tray => tray_size(tray.len()),
                Page::Notices => notices::size(room),
                _ => full(room),
            },
        };
        let media = self.menubar.as_ref().and_then(|bar| bar.media_watch());
        match ControlPanel::open(&self.gfx, place, page, media, tray) {
            Ok(panel) => self.control_panel = Some(panel),
            Err(error) => {
                crate::recovery::graphics_error(&error);
                veluna_shell::log::line(&format!("open control panel: {error:#}"));
            }
        }
        Ok(())
    }

    /// Win+N: under the bell, or the clock, of the menu bar.
    pub(super) fn toggle_notices(&mut self) -> Result<()> {
        let anchor = self.menubar.as_ref().and_then(|bar| bar.notices_anchor());
        match anchor.filter(|_| veluna_shell::notices::readable()) {
            Some((anchor, scale)) => {
                self.toggle_control_panel(Page::Notices, anchor, None, scale)?;
                self.notices_seen()
            }
            None => {
                veluna_shell::launcher::open_notifications();
                Ok(())
            }
        }
    }

    /// The list is open: nothing in it is new any more.
    pub(super) fn notices_seen(&mut self) -> Result<()> {
        let open = |panel: &ControlPanel| panel.page() == Page::Notices;
        if !self.control_panel.as_ref().is_some_and(open) {
            return Ok(());
        }
        if let Some(badges) = &self.app_badges {
            self.dock_status.saw(badges.toasts().latest_id);
            self.refresh_dock_status_snapshot();
        }
        let gfx = self.gfx.clone();
        match &mut self.menubar {
            Some(bar) => bar.mark_notifications_seen(&gfx),
            None => Ok(()),
        }
    }

    pub(super) fn close_control_panel(&mut self) {
        if self.control_panel.take().is_some() {
            let gfx = self.gfx.clone();
            if let Some(bar) = &mut self.menubar {
                let cleared = bar
                    .bar_windows()
                    .into_iter()
                    .try_for_each(|window| {
                        bar.with_bar(&gfx, window, |bar| bar.mark_control_panel(&gfx, None))
                            .map(|_| ())
                    });
                if let Err(error) = cleared {
                    veluna_shell::log::line(&format!("menu bar: {error:#}"));
                }
            }
            self.queue_weather_graphics_trim();
        }
    }

    pub(super) fn handle_control_panel_event(&mut self, hwnd: HWND, event: Event) -> Result<()> {
        let Some(panel) = self
            .control_panel
            .as_mut()
            .filter(|panel| panel.hwnd() == hwnd)
        else {
            return Ok(());
        };
        if panel.handle(&self.gfx, event)? {
            self.close_control_panel();
            self.hide_if_unused()?;
        }
        Ok(())
    }
}
