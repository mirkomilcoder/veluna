//! Where Veluna's glass lies over the living wallpaper.
//!
//! The menu bar's capsules, the island and the Dock are drawn by the wallpaper
//! itself (`wallpaper/ipak.hlsl`, `panes`), so that the silk bends in their
//! edges and the island's light falls on it. The wallpaper is a process of its
//! own: this is the piece of memory both see. The dock writes the shapes, the
//! wallpaper answers whether it draws them. A shape it does not draw (another
//! screen, a window over it, no living wallpaper) keeps the glass of before.

use std::{
    cell::UnsafeCell,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicU32, Ordering, fence},
    },
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM},
        System::{
            Memory::{
                CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW,
                PAGE_READWRITE,
            },
            Threading::{CreateEventW, SetEvent},
        },
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::{HSTRING, Owned},
};

/// Which piece of glass. The first two are the island's: their light falls on
/// the silk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Slot {
    Island = 0,
    /// The focus timer's drop beside a song's island: not drawn by the
    /// wallpaper yet, but its light would fall like the island's.
    #[expect(dead_code)]
    Beside = 1,
    App = 2,
    Status = 3,
    Clock = 4,
    Dock = 5,
    /// The sheet that chooses icons on the desktop.
    Choice = 6,
}

pub const SLOTS: usize = 8;

/// A piece of glass in pixels of the primary screen, from its corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Shape {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// How soft what is behind it gets, in the design's pixels: 2 for the
    /// bar's clear capsules.
    pub frost: f32,
    /// 1 for the island's black glass, -1 for glass with light in it.
    pub black: f32,
    /// Moves there on a spring; without, it is there at once: whoever sends
    /// it moves it itself.
    pub springs: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Glass {
    /// `width` is 0 where there is none.
    pub shapes: [Shape; SLOTS],
    /// The island's light and how strong it is.
    pub glow: [f32; 4],
    /// Pixels to one of the design's.
    pub unit: f32,
    /// Goes up when something opens or closes: drops reach for each other.
    pub bursts: u32,
    /// The dock's window to tell when the answer changes.
    pub tell: isize,
}

/// The answer's lowest bit: the wallpaper draws glass at all. The bit of slot
/// `n` is `n + 1`: a window lies over that piece.
const DRAWS: u32 = 1;

#[repr(C)]
struct Memory {
    /// Odd while the glass is being written.
    turn: AtomicU32,
    answer: AtomicU32,
    glass: UnsafeCell<Glass>,
}

/// Told to the window in `Glass::tell`.
pub const CHANGED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 58;

pub struct Board {
    memory: *const Memory,
    /// Wakes a wallpaper that stands still.
    wake: Owned<HANDLE>,
    _map: Owned<HANDLE>,
}

// SAFETY: The memory is shared between processes by design: the counters are
// atomic, and the glass is written by one thread (behind `OURS`) and read with
// `turn` checked around it.
unsafe impl Send for Board {}
// SAFETY: As above.
unsafe impl Sync for Board {}

fn name(kind: &str, dock: u32) -> HSTRING {
    format!("Local\\Veluna.Glass.{kind}.{dock}").into()
}

impl Glass {
    /// Without the pieces a window lies over.
    pub fn seen(&self, covered: [bool; SLOTS]) -> Self {
        let mut seen = *self;
        for (shape, covered) in seen.shapes.iter_mut().zip(covered) {
            if covered {
                *shape = Shape::default();
            }
        }
        seen
    }
}

impl Board {
    fn make(dock: u32) -> Option<Self> {
        // SAFETY: Named objects of this session; the view is as large as the
        // structure, is filled with zeros by Windows and stays mapped.
        unsafe {
            let map = Owned::new(
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    size_of::<Memory>() as u32,
                    &name("Map", dock),
                )
                .ok()?,
            );
            Self::over(map, dock)
        }
    }

    /// The wallpaper's end of the board of this dock.
    pub fn open(dock: u32) -> Option<Self> {
        // SAFETY: As above.
        unsafe {
            let map =
                Owned::new(OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &name("Map", dock)).ok()?);
            Self::over(map, dock)
        }
    }

    /// # Safety
    /// `map` must be a mapping of at least `Memory`'s size.
    unsafe fn over(map: Owned<HANDLE>, dock: u32) -> Option<Self> {
        // SAFETY: Promised by the caller; a mapping is aligned to a page.
        unsafe {
            let view = MapViewOfFile(*map, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Memory>());
            if view.Value.is_null() {
                return None;
            }
            Some(Self {
                memory: view.Value.cast(),
                wake: Owned::new(CreateEventW(None, false, false, &name("Wake", dock)).ok()?),
                _map: map,
            })
        }
    }

    fn memory(&self) -> &Memory {
        // SAFETY: Mapped for the life of the process.
        unsafe { &*self.memory }
    }

    fn write(&self, glass: &Glass) {
        let memory = self.memory();
        let turn = memory.turn.load(Ordering::Relaxed);
        memory.turn.store(turn.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        // SAFETY: Only one thread writes (behind `OURS`); a reader in between
        // sees the odd turn and reads again.
        unsafe { memory.glass.get().write_volatile(*glass) };
        memory.turn.store(turn.wrapping_add(2), Ordering::Release);
        // SAFETY: Our own event.
        let _ = unsafe { SetEvent(*self.wake) };
    }

    /// What the dock last wrote, and its number; `None` in the middle of it.
    pub fn read(&self) -> Option<(u32, Glass)> {
        let memory = self.memory();
        for _ in 0..8 {
            let before = memory.turn.load(Ordering::Acquire);
            if before & 1 == 0 {
                // SAFETY: Plain numbers; a torn copy is thrown away below.
                let glass = unsafe { memory.glass.get().read_volatile() };
                fence(Ordering::Acquire);
                if memory.turn.load(Ordering::Relaxed) == before {
                    return Some((before, glass));
                }
            }
            std::hint::spin_loop();
        }
        None
    }

    pub fn wake(&self) -> HANDLE {
        *self.wake
    }

    /// The wallpaper's answer: whether it draws, and over which pieces a
    /// window lies.
    pub fn answer(&self, draws: bool, covered: [bool; SLOTS]) {
        let mut answer = u32::from(draws);
        for (slot, covered) in covered.into_iter().enumerate() {
            answer |= u32::from(covered) << (slot + 1);
        }
        if self.memory().answer.swap(answer, Ordering::AcqRel) == answer {
            return;
        }
        if let Some((_, glass)) = self.read().filter(|(_, glass)| glass.tell != 0) {
            // SAFETY: Posting to a window that is gone, or none, fails harmlessly.
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(glass.tell as *mut _)),
                    CHANGED,
                    WPARAM(1),
                    LPARAM(0),
                )
            };
        }
    }
}

struct Ours {
    board: Option<Board>,
    glass: Glass,
}

static OURS: OnceLock<Mutex<Ours>> = OnceLock::new();

fn change(edit: impl FnOnce(&mut Glass)) {
    let mut ours = OURS
        .get_or_init(|| {
            Mutex::new(Ours {
                board: (!cfg!(test)).then(|| Board::make(std::process::id())).flatten(),
                glass: Glass::default(),
            })
        })
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let before = ours.glass;
    edit(&mut ours.glass);
    if ours.glass != before
        && let Some(board) = &ours.board
    {
        board.write(&ours.glass);
    }
}

/// Makes the board before the wallpaper starts and looks for it.
pub fn ready() {
    change(|_| {});
}

pub fn unit(pixels: f32) {
    change(|glass| glass.unit = pixels);
}

pub fn listen(window: HWND) {
    change(|glass| glass.tell = window.0 as isize);
}

pub fn set(slot: Slot, shape: Option<Shape>) {
    change(|glass| glass.shapes[slot as usize] = shape.unwrap_or_default());
}

/// The light of what the island shows; no strength puts it out.
pub fn glow(color: [f32; 3], strength: f32) {
    change(|glass| {
        if strength > 0.0 {
            glass.glow = [color[0], color[1], color[2], strength];
        } else {
            // It fades in its own colour.
            glass.glow[3] = 0.0;
        }
    });
}

pub fn burst() {
    change(|glass| glass.bursts = glass.bursts.wrapping_add(1));
}

fn answer() -> u32 {
    OURS.get().map_or(0, |ours| {
        ours.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .board
            .as_ref()
            .map_or(0, |board| board.memory().answer.load(Ordering::Acquire))
    })
}

/// Whether the wallpaper draws glass now.
pub fn draws() -> bool {
    answer() & DRAWS != 0
}

/// Whether it draws this piece, with nothing between it and the eye.
pub fn shows(slot: Slot) -> bool {
    let answer = answer();
    answer & DRAWS != 0 && answer & (1 << (slot as u32 + 1)) == 0
}

/// The wallpaper has ended: nobody answers for it.
pub fn alone() {
    if let Some(ours) = OURS.get()
        && let Some(board) = &ours.lock().unwrap_or_else(PoisonError::into_inner).board
    {
        board.memory().answer.store(0, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_see_the_same_glass() {
        // A number no process has.
        let dock = u32::MAX - std::process::id();
        let ours = Board::make(dock);
        let theirs = Board::open(dock);
        let (Some(ours), Some(theirs)) = (ours, theirs) else {
            panic!("no shared memory");
        };
        let mut glass = Glass {
            unit: 1.25,
            ..Glass::default()
        };
        glass.shapes[Slot::Dock as usize].width = 900.0;
        let before = theirs.read().map(|(turn, _)| turn);
        ours.write(&glass);
        let (turn, seen) = theirs.read().unwrap_or_default();
        assert_eq!(seen, glass);
        assert_ne!(Some(turn), before);
        let mut covered = [false; SLOTS];
        covered[Slot::Dock as usize] = true;
        theirs.answer(true, covered);
        let answer = ours.memory().answer.load(Ordering::Acquire);
        assert_eq!(answer, DRAWS | 1 << (Slot::Dock as u32 + 1));
    }
}
