//! Windows Hello, asked for something that should not be done in passing.

use windows::{
    Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    },
    Win32::{Foundation::HWND, System::WinRT::IUserConsentVerifierInterop},
    core::HSTRING,
};
use windows_future::IAsyncOperation;

use crate::desktop_icons::Mta;

/// Whether the user showed who they are; `None` when this PC cannot ask. Waits
/// for the answer: not for a thread with a window.
#[must_use]
pub fn ask(owner: isize, reason: &str) -> Option<bool> {
    let _com = Mta::enter();
    let there = UserConsentVerifier::CheckAvailabilityAsync().ok()?.join().ok()?;
    if there != UserConsentVerifierAvailability::Available {
        return None;
    }
    let interop: IUserConsentVerifierInterop =
        windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>().ok()?;
    // SAFETY: The window is the caller's own and outlives the question.
    let asked: IAsyncOperation<UserConsentVerificationResult> = unsafe {
        interop.RequestVerificationForWindowAsync(HWND(owner as *mut _), &HSTRING::from(reason))
    }
    .ok()?;
    Some(asked.join().ok()? == UserConsentVerificationResult::Verified)
}
