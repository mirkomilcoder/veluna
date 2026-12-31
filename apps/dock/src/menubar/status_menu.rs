//! The speaker's and the battery's menus: where the sound goes, and the
//! power mode, as macOS's menu bar offers them. The taskbar's own flyouts
//! for both are hidden with the taskbar.

use windows::Win32::Foundation::{POINT, RECT};

use super::{Action, HEIGHT, MenuBar};

/// A status icon with a menu of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusMenu {
    /// The output and input devices.
    Sound,
    /// The power mode.
    Power,
    /// The user's phrases.
    Quotes,
}

impl MenuBar {
    /// The status icon with a menu under `x`, `y` on the bar, and where its
    /// menu hangs: centred under the icon, below the bar.
    pub fn status_menu_at(&self, x: f32, y: f32) -> Option<(StatusMenu, POINT)> {
        if y < 0.0 || y >= HEIGHT * self.look.as_ref().map_or(1.0, |look| look.scale) {
            return None;
        }
        self.zones
            .iter()
            .find(|(left, right, _)| x >= *left && x < *right)
            .and_then(|(left, right, action)| {
                let menu = match action {
                    Action::Sound => StatusMenu::Sound,
                    Action::Power => StatusMenu::Power,
                    Action::Quote => StatusMenu::Quotes,
                    _ => return None,
                };
                Some((
                    menu,
                    POINT {
                        x: self.bounds.left + ((left + right) * 0.5) as i32,
                        y: self.bounds.bottom + (6.0 * self.scale).round() as i32,
                    },
                ))
            })
    }

    /// The page of Veluna's control panel for the icon under `x`, `y`, that
    /// icon on screen, and the bar's scale.
    pub fn control_panel_at(
        &self,
        x: f32,
        y: f32,
    ) -> Option<(crate::control_panel::Page, RECT, f32)> {
        use crate::control_panel::Page;
        let scale = self.look.as_ref().map_or(1.0, |look| look.scale);
        if y < 0.0 || y >= HEIGHT * scale {
            return None;
        }
        self.zones.iter().find_map(|(left, right, action)| {
            let page = match action {
                // Everything these show is in the panel.
                Action::QuickSettings | Action::Sound | Action::Bluetooth | Action::Power => {
                    Page::Main
                }
                Action::Network => Page::Wifi,
                Action::HiddenIcons if veluna_shell::tray_icons::readable() => Page::Tray,
                Action::Notifications if veluna_shell::notices::readable() => Page::Notices,
                // Unless the user chose an app for it.
                Action::Clock
                    if self.clock_target.is_none() && veluna_shell::notices::readable() =>
                {
                    Page::Notices
                }
                _ => return None,
            };
            (x >= *left && x < *right).then(|| {
                (
                    page,
                    RECT {
                        left: self.bounds.left + *left as i32,
                        top: self.bounds.top,
                        right: self.bounds.left + *right as i32,
                        bottom: self.bounds.bottom,
                    },
                    scale,
                )
            })
        })
    }

    /// Where the notifications hang from: the bell, else the clock.
    pub fn notices_anchor(&self) -> Option<(RECT, f32)> {
        if !self.visible {
            return None;
        }
        let place = |wanted| self.zones.iter().find(|(.., action)| *action == wanted);
        let (left, right, _) =
            place(Action::Notifications).or_else(|| place(Action::Clock))?;
        Some((
            RECT {
                left: self.bounds.left + *left as i32,
                right: self.bounds.left + *right as i32,
                ..self.bounds
            },
            self.look.as_ref().map_or(1.0, |look| look.scale),
        ))
    }

    /// Marks the icon under `x` as the one whose panel is open; `None` clears
    /// the mark.
    pub fn mark_control_panel(&mut self, gfx: &crate::gfx::Gfx, x: Option<f32>) -> anyhow::Result<()> {
        let held = x.and_then(|x| {
            self.zones
                .iter()
                .find(|(left, right, _)| x >= *left && x < *right)
                .map(|(.., action)| *action)
        });
        let ours = |action: Action| {
            matches!(
                action,
                Action::QuickSettings
                    | Action::Sound
                    | Action::Bluetooth
                    | Action::Power
                    | Action::Network
                    | Action::HiddenIcons
                    | Action::Notifications
                    | Action::Clock
            )
        };
        if self.held == held || held.is_none() && !self.held.is_some_and(ours) {
            return Ok(());
        }
        self.held = held;
        self.refresh(gfx)
    }

    /// What the live island follows and where it goes; `None` before the
    /// first drawing.
    pub fn live_reading(&self) -> Option<(crate::live::Place, crate::live::Reading)> {
        use veluna_shell::status::Network;
        let look = self.look.as_ref()?;
        let place = crate::live::Place {
            bar: self.bounds,
            scale: self.scale,
            visible: self.visible && (!self.auto_hide || self.revealed),
            taken: self.triggers_span.width() > 0.0 || self.panel == Some(super::Island::Notice),
            align: self.widgets.live_align(),
            at: self.bounds.left
                + match self.widgets.live_align() {
                    0.0 => self.live_span.left,
                    1.0 => self.live_span.right,
                    _ => (self.live_span.left + self.live_span.right) / 2.0,
                }
                .round() as i32,
            notch: self.widgets.island_style == veluna_config::IslandStyle::Notch,
            // Only a click does something: a card that came by itself was in
            // the way. The song's and the AI plan's own islands may still open.
            hover_opens: false,
        };
        let reading = crate::live::Reading {
            volume: self.status.volume.map(|volume| (volume.percent, volume.muted)),
            battery: look.battery.map(|battery| (battery.percent, battery.charging)),
            network: match self.status.network {
                Network::Offline | Network::Airplane => None,
                Network::Ethernet => Some(false),
                Network::Wifi { .. } => Some(true),
            },
            bluetooth: self.status.bluetooth_on,
            // SAFETY: Reads the state of a key.
            caps: unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x14) } & 1 != 0,
            saver: look.battery.is_some_and(|battery| battery.saver),
            microphone: self.status.privacy.microphone,
            camera: self.status.privacy.camera,
            input: look.input.clone(),
            input_switches: self.language.switches,
        };
        Some((place, reading))
    }

    /// The players of this PC, shared with the control panel.
    pub fn media_watch(&self) -> Option<std::sync::Arc<crate::media::Watch>> {
        self.media.clone()
    }

    /// This bar and its copies on other displays.
    pub fn bar_windows(&self) -> Vec<isize> {
        std::iter::once(self)
            .chain(&self.mirrors)
            .map(|bar| bar.hwnd.0 as isize)
            .collect()
    }
}
