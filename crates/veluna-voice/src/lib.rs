//! What Veluna understands.
//!
//! No microphone, no window and no network here: words come in, and what to
//! do goes out. So it answers at once, works offline, and every phrase it is
//! meant to know is a test that runs on any computer.
//!
//! - [`words`]: Uzbek as people say and recognizers write it, evened out
//! - [`numbers`]: numbers in words and digits
//! - [`mod@when`]: moments, "ertaga ertalab yettida"
//! - [`mind`]: a sentence to an [`mind::Intent`]
//! - [`tools`]: the same intents as tools for an AI, with what each may do
//! - [`wake`]: whether Veluna was called
//! - [`owner`]: whether it was called by its owner
//! - [`reply`]: what it says back
//! - [`place`]: the app or the site a name stands for
//! - [`due`]: alarms and reminders
//! - [`sounds`]: a text as the sounds of a voice

pub mod due;
pub mod mind;
pub mod numbers;
pub mod owner;
pub mod place;
pub mod reply;
pub mod sounds;
pub mod spot;
pub mod tools;
pub mod wake;
pub mod when;
pub mod words;
