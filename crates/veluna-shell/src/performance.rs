//! Whether Veluna spares the PC: no blur behind its surfaces, no ornaments
//! that move on their own, and a calmer live wallpaper. Everything still
//! works; what is saved is what an old graphics chip pays for on every frame.

use std::sync::{
    OnceLock,
    atomic::{AtomicU8, Ordering},
};

use veluna_config::Performance;
use windows::Win32::{
    Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ADAPTER_FLAG, IDXGIFactory1,
    },
    System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

const AUTO: u8 = 0;
const FULL: u8 = 1;
const LIGHT: u8 = 2;
static CHOICE: AtomicU8 = AtomicU8::new(AUTO);

/// Each process of Veluna's sets what Settings says before it draws.
pub fn set(choice: Performance) {
    let stored = match choice {
        Performance::Auto => AUTO,
        Performance::Full => FULL,
        Performance::Light => LIGHT,
    };
    CHOICE.store(stored, Ordering::Relaxed);
}

/// Whether to draw what is cheap in place of what is pretty.
#[must_use]
pub fn light() -> bool {
    match CHOICE.load(Ordering::Relaxed) {
        FULL => false,
        LIGHT => true,
        _ => modest(),
    }
}

/// What this PC gets when the choice is left to Veluna.
#[must_use]
pub fn modest() -> bool {
    static MODEST: OnceLock<bool> = OnceLock::new();
    *MODEST.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(4, usize::from);
        is_modest(threads, memory_mb(), draws_in_software())
    })
}

/// Two threads leave none for the picture while an app is busy; under 4 GB
/// the blur's own memory is missed elsewhere.
fn is_modest(threads: usize, memory_mb: Option<u64>, software: bool) -> bool {
    threads <= 2 || software || memory_mb.is_some_and(|mb| mb < 3500)
}

fn memory_mb() -> Option<u64> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: Fills in a structure of ours whose size is set.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullTotalPhys >> 20)
}

/// No graphics driver: Windows draws everything with the processor.
fn draws_in_software() -> bool {
    // SAFETY: Plain queries on objects released on return.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        factory
            .EnumAdapters1(0)
            .and_then(|adapter| adapter.GetDesc1())
            .is_ok_and(|about| {
                DXGI_ADAPTER_FLAG(about.Flags as i32).0 & DXGI_ADAPTER_FLAG_SOFTWARE.0 != 0
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_office_pcs_are_spared_and_ordinary_ones_are_not() {
        // A Celeron G1840 with 8 GB; four threads with 8 GB; a laptop of 2020.
        assert!(is_modest(2, Some(8071), false));
        assert!(!is_modest(4, Some(8071), false));
        assert!(!is_modest(8, Some(7500), false));
        assert!(is_modest(4, Some(2000), false));
        assert!(is_modest(8, Some(16_000), true));
        assert!(!is_modest(4, None, false));
    }

    #[test]
    fn the_choice_wins_over_the_pc() {
        set(Performance::Light);
        assert!(light());
        set(Performance::Full);
        assert!(!light());
        set(Performance::Auto);
        assert_eq!(light(), modest());
    }
}
