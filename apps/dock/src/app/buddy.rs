//! The buddy (see `veluna_buddy`): the mascot that lives on the desktop, in a
//! thread of its own. The dock starts and stops it, tells it the settings and
//! where the dock is, and passes on the moments the dock's mascot would act.

use veluna_buddy::{
    art::Skin,
    win::{Buddy, Moment, Options, Request},
    words::Tongue,
};
use veluna_config::{BuddySize, Language};
use veluna_core::frame::DockEdge;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use super::App;
use crate::{claude, mascot::Act, strings};

/// What its options follow; compared at every render, so nothing here asks
/// Windows anything.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    size: BuddySize,
    weight: bool,
    guard_focus: bool,
    clean_links: bool,
    welcome_back: bool,
    calm: bool,
    dark: bool,
    language: Language,
    dock: Option<[i32; 4]>,
    connected: (bool, bool),
}

#[derive(Default)]
pub(super) struct State {
    handle: Option<Buddy>,
    told: Option<Key>,
    calm: bool,
    /// It could not start; not tried again until the settings change.
    failed: bool,
}

const fn moment(act: Act) -> Moment {
    match act {
        Act::Fresh | Act::Charging | Act::BatteryFull | Act::Online | Act::Updated => Moment::Good,
        Act::Nervous | Act::BatteryLow | Act::Unplugged => Moment::Worried,
        Act::Exhausted | Act::Offline => Moment::Bad,
        Act::Sleepy => Moment::Tired,
        Act::Greeting => Moment::Hello,
        Act::Tidy => Moment::Tidied,
        Act::Rest => Moment::Rest,
    }
}

impl App {
    /// The settings changed: starts, stops or tells it.
    pub(super) fn apply_buddy_setting(&mut self) {
        self.buddy.failed = false;
        self.buddy.calm = !super::companion::companion_motion();
        self.sync_buddy();
    }

    pub(super) const fn buddy_out(&self) -> bool {
        self.buddy.handle.is_some()
    }

    fn buddy_key(&self) -> Key {
        let resting = self.slide.target == 0.0 && self.slide.value.abs() < 0.01;
        let dock = self
            .stage
            .as_ref()
            .filter(|stage| {
                resting && !self.fullscreen && stage.frame.edge == DockEdge::Bottom
            })
            .map(|stage| {
                let zone = stage.rest_zone;
                [zone.left, zone.top, zone.right, zone.bottom]
            });
        Key {
            size: self.config.buddy_size,
            weight: self.config.buddy_weight,
            guard_focus: self.config.buddy_focus_guard,
            clean_links: self.config.buddy_clean_links,
            welcome_back: self.config.buddy_welcome_back,
            calm: self.buddy.calm,
            dark: !crate::appearance::light(),
            language: strings::language(),
            dock,
            connected: (self.config.buddy_claude, self.config.buddy_codex),
        }
    }

    /// Cheap when nothing changed: called with every render.
    pub(super) fn sync_buddy(&mut self) {
        // Tests drive the dock without windows of other threads.
        if cfg!(test) || self.buddy.failed {
            return;
        }
        if !self.config.buddy_out() {
            self.buddy.handle = None;
            self.buddy.told = None;
            return;
        }
        let key = self.buddy_key();
        if self.buddy.told == Some(key) {
            return;
        }
        let options = Options {
            size: match key.size {
                BuddySize::Small => 2.0,
                BuddySize::Medium => 3.0,
                BuddySize::Large => 4.0,
            },
            weight: key.weight,
            guard_focus: key.guard_focus,
            clean_links: key.clean_links,
            welcome_back: key.welcome_back,
            calm: key.calm,
            dark: key.dark,
            tongue: match key.language {
                Language::Uz => Tongue::Uzbek,
                Language::Ru => Tongue::Russian,
                _ => Tongue::English,
            },
            skin: Skin::robot(),
            dock: key.dock,
            offers: claude::offers(&self.config),
        };
        self.buddy.told = Some(key);
        if let Some(buddy) = &self.buddy.handle {
            buddy.update(options);
            return;
        }
        let Some(desk) = claude::desk() else {
            self.buddy.failed = true;
            return;
        };
        // Beside the folder the hooks write in, not inside.
        let memory = desk.with_file_name("buddy.json");
        match Buddy::start(options, memory, desk, answer) {
            Ok(buddy) => {
                self.suspend_companion();
                self.buddy.handle = Some(buddy);
            }
            Err(error) => {
                veluna_shell::log::line(&format!("the buddy could not start: {error}"));
                self.buddy.failed = true;
                self.buddy.told = None;
            }
        }
    }

    /// Energy saver or Windows' animations changed.
    pub(super) fn refresh_buddy_motion(&mut self) {
        self.buddy.calm = !super::companion::companion_motion();
        self.sync_buddy();
    }

    pub(super) fn buddy_locked(&self, locked: bool) {
        if let Some(buddy) = &self.buddy.handle {
            buddy.locked(locked);
        }
    }

    /// Acts a moment out in the mascot's place; `false` when it is not there.
    pub(super) fn buddy_acts(&self, act: Act) -> bool {
        self.buddy.handle.as_ref().is_some_and(|buddy| {
            buddy.react(moment(act));
            true
        })
    }
}

/// What the buddy asks for, on its own thread.
fn answer(request: Request) {
    let result = match request {
        Request::Chat { x, y, files } => settings(
            std::iter::once(format!("--chat={x},{y}"))
                .chain(files.iter().map(|file| format!("--file={}", file.display()))),
        ),
        Request::Settings => settings(["--section".to_owned(), "buddy".to_owned()]),
        Request::Save(key, value) => {
            let patch = serde_json::Map::from_iter([(key.to_owned(), value)]);
            veluna_config::update_preferences(&veluna_config::default_path(), patch)
                .map(|_| veluna_shell::dock_link::notify_config_changed())
                .map_err(|error| error.to_string())
        }
        Request::Log(text) => {
            veluna_shell::log::line(&format!("buddy: {text}"));
            Ok(())
        }
    };
    if let Err(error) = result {
        veluna_shell::log::line(&format!("buddy: {error}"));
    }
}

fn settings(arguments: impl IntoIterator<Item = String>) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("veluna-settings.exe");
    let child = std::process::Command::new(program)
        .args(arguments)
        .spawn()
        .map_err(|error| error.to_string())?;
    // SAFETY: Lets the program just started come to the front.
    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
    Ok(())
}
