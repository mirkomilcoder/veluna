//! Windows' virtual desktops: which there are, which one a window is on, and
//! moving between them. The list comes from where Explorer keeps it; changes
//! go through Windows' own keyboard shortcuts, the only stable way there is.

use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::{
            Input::KeyboardAndMouse::{
                VIRTUAL_KEY, VK_D, VK_F4, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_RIGHT,
            },
            Shell::{IVirtualDesktopManager, VirtualDesktopManager},
        },
    },
    core::{GUID, HSTRING},
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
/// More than anyone uses; bounds what is read.
const MOST: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desktop {
    pub id: GUID,
    /// The name the user gave it.
    pub name: Option<String>,
    pub current: bool,
}

fn value(key: &str, name: &str, text: bool) -> Option<Vec<u8>> {
    let mut data = vec![0u8; MOST * 16];
    let mut size = data.len() as u32;
    // SAFETY: The buffer and its size live for the call.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            if text { RRF_RT_REG_SZ } else { RRF_RT_REG_BINARY },
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    data.truncate(size as usize);
    Some(data)
}

/// The identifiers Explorer writes one after the other.
fn parse(bytes: &[u8]) -> Vec<GUID> {
    bytes
        .as_chunks::<16>()
        .0
        .iter()
        .map(|b| {
            GUID::from_values(
                u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                u16::from_le_bytes([b[4], b[5]]),
                u16::from_le_bytes([b[6], b[7]]),
                [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
            )
        })
        .collect()
}

fn name(id: &GUID) -> Option<String> {
    let text = value(&format!(r"{KEY}\Desktops\{{{id:?}}}"), "Name", true)?;
    let wide: Vec<u16> = text
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    let name = String::from_utf16_lossy(&wide);
    (!name.trim().is_empty()).then_some(name)
}

/// The desktops from left to right; empty when there is only one, which
/// Explorer may not write down. `front`: a window that is being seen.
#[must_use]
pub fn list(front: Option<isize>) -> Vec<Desktop> {
    let ids = value(KEY, "VirtualDesktopIDs", false).map_or_else(Vec::new, |bytes| parse(&bytes));
    let current = front
        .and_then(of)
        .filter(|id| ids.contains(id))
        .or_else(|| {
            value(KEY, "CurrentVirtualDesktop", false)
                .and_then(|bytes| parse(&bytes).first().copied())
        })
        .or_else(|| ids.first().copied());
    ids.into_iter()
        .map(|id| Desktop {
            name: name(&id),
            current: Some(id) == current,
            id,
        })
        .collect()
}

/// The desktop a window is on. Needs COM on the calling thread.
#[must_use]
pub fn of(hwnd: isize) -> Option<GUID> {
    // SAFETY: A documented in-process object, used on this thread only.
    let id = unsafe {
        let manager: IVirtualDesktopManager =
            CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok()?;
        manager.GetWindowDesktopId(HWND(hwnd as *mut _)).ok()?
    };
    (id != GUID::zeroed()).then_some(id)
}

/// Moves `steps` desktops to the right, or to the left when negative.
pub fn go(steps: i32) {
    let key = if steps < 0 { VK_LEFT } else { VK_RIGHT };
    for _ in 0..steps.unsigned_abs().min(MOST as u32) {
        shortcut(key);
    }
}

/// Makes a new desktop and goes to it.
pub fn create() {
    shortcut(VK_D);
}

/// Closes the desktop in front; its windows move to its neighbour.
pub fn close_current() {
    shortcut(VK_F4);
}

fn shortcut(key: VIRTUAL_KEY) {
    crate::launcher::press(&[VK_LCONTROL, VK_LWIN, key]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_read_as_explorer_writes_them() {
        let mut bytes = vec![
            0x78, 0x56, 0x34, 0x12, 0xBC, 0x9A, 0xF0, 0xDE, 1, 2, 3, 4, 5, 6, 7, 8,
        ];
        let id = GUID::from_u128(0x12345678_9ABC_DEF0_0102_030405060708);
        assert_eq!(parse(&bytes), [id]);
        // A cut one is left out.
        bytes.extend([1, 2, 3]);
        assert_eq!(parse(&bytes), [id]);
        assert!(parse(&[]).is_empty());
    }

    #[test]
    fn at_most_one_desktop_is_the_current_one() {
        assert!(list(None).iter().filter(|desktop| desktop.current).count() <= 1);
    }
}
