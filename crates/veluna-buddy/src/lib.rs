//! Veluna's buddy: a small creature that lives on the desktop, shows what
//! the AIs working on this PC are doing, asks for the user's leave on their
//! behalf, and can be petted, carried, thrown and talked to.
//!
//! What it looks like and does is plain Rust and runs anywhere (`art`,
//! `clips`, `physics`, `brain`, `link`, `tidy`); `win` puts it on the screen.

pub mod art;
pub mod brain;
pub mod clips;
mod face;
pub mod link;
pub mod physics;
pub mod pose;
pub mod raster;
pub mod tidy;
#[cfg(windows)]
pub mod win;
pub mod words;
