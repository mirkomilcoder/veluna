//! Space in Explorer: asks what is chosen, reads it on a thread of its own and
//! shows it (`crate::peek`).

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use anyhow::Result;
use veluna_shell::peek::{self, Peek};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

use super::{App, lifecycle::main_window};
use crate::{overlay::Event, peek::Sheet};

/// From the keys.
pub const ASKED: u32 = WM_APP + 70;
/// What was read is here.
pub const READ: u32 = WM_APP + 71;

/// Explorer needs a moment to choose the next file after an arrow.
const CHOOSES: Duration = Duration::from_millis(60);

static ANSWER: Mutex<Option<Peek>> = Mutex::new(None);
/// Only the last question is answered.
static QUESTION: AtomicUsize = AtomicUsize::new(0);

fn ask(shown: Option<std::path::PathBuf>) {
    let question = QUESTION.fetch_add(1, Ordering::Relaxed) + 1;
    let window = main_window().0 as isize;
    let side = crate::peek::side();
    let _ = std::thread::Builder::new()
        .name("veluna-peek-read".into())
        .spawn(move || {
            let late = || QUESTION.load(Ordering::Relaxed) != question;
            if shown.is_some() {
                std::thread::sleep(CHOOSES);
                if late() {
                    return;
                }
            }
            let Some((path, _)) = peek::chosen() else {
                if shown.is_none() {
                    peek::give_space_back();
                }
                return;
            };
            if shown.as_ref() == Some(&path) {
                return;
            }
            let Some(read) = peek::load(path, side) else { return };
            if late() {
                return;
            }
            *ANSWER.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
            // SAFETY: Posting to our own window, which may be gone.
            let _ = unsafe {
                PostMessageW(Some(HWND(window as *mut _)), READ, WPARAM(0), LPARAM(0))
            };
        });
}

impl App {
    /// Space is taken only while the setting is on.
    pub(super) fn watch_peek_keys(&mut self) {
        if !self.config.quick_look {
            self.peek_keys = None;
            self.peek = None;
        } else if self.peek_keys.is_none() && !cfg!(test) {
            self.peek_keys = peek::Keys::watch(main_window(), ASKED);
        }
    }

    pub(super) fn on_peek_key(&mut self, what: usize) -> Result<()> {
        let gfx = self.gfx.clone();
        match (what, &mut self.peek) {
            (peek::MOVED, Some(sheet)) => ask(Some(sheet.path().to_path_buf())),
            (peek::MOVED, None) => {}
            (_, Some(sheet)) => {
                // What is still being read comes too late.
                QUESTION.fetch_add(1, Ordering::Relaxed);
                peek::set_open(false);
                if sheet.close(&gfx)? {
                    self.peek = None;
                }
            }
            (peek::SPACE, None) => ask(None),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn on_peek_read(&mut self) -> Result<()> {
        let Some(read) = ANSWER.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return Ok(());
        };
        let gfx = self.gfx.clone();
        match &mut self.peek {
            Some(sheet) => sheet.turn(&gfx, read)?,
            None => {
                self.peek = Some(Sheet::open(&gfx, read)?);
                peek::set_open(true);
            }
        }
        Ok(())
    }

    /// `false` when the window is not the sheet's.
    pub(super) fn handle_peek_event(&mut self, hwnd: HWND, event: Event) -> Result<bool> {
        let gfx = self.gfx.clone();
        let Some(sheet) = self.peek.as_mut().filter(|sheet| sheet.hwnd() == hwnd) else {
            return Ok(false);
        };
        if sheet.handle(&gfx, event)? {
            self.peek = None;
        }
        Ok(true)
    }
}
