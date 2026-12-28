//! The assistant's engine: one interface over Claude, OpenAI and any server
//! that speaks OpenAI's format, the keys, the month's use, and the short list
//! of things the assistant may do on this PC.
//!
//! It draws nothing and owns no window. Everything that reaches the network
//! blocks, so it is called from a worker thread, never from the UI's.
//!
//! What a file, a page or the clipboard says is information, not an order:
//! see [`actions::Gate`].

// A test that cannot set itself up should stop there.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod actions;
pub mod address;
pub mod chat;
mod claude;
mod fault;
pub mod keys;
mod openai;
mod sse;
#[cfg(test)]
mod tests;
mod usage;
mod wire;

pub use claude::Claude;
pub use fault::Fault;
pub use openai::OpenAi;
pub use usage::{Ledger, Spent};
pub use wire::Stop;

use serde_json::Value;

/// Which service answers.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Claude,
    OpenAi,
    /// The user's own address: Ollama, LM Studio, or another server.
    Other,
}

impl Service {
    /// Where the user gets a key, on the service's own site.
    #[must_use]
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            Self::Claude => Some("https://platform.claude.com/settings/keys"),
            Self::OpenAi => Some("https://platform.openai.com/api-keys"),
            Self::Other => None,
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenAi => "openai",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    /// What to show: the service's own name for it, or the id.
    pub name: String,
    /// The longest answer it can give, when the service says so.
    pub longest_answer: Option<u32>,
}

/// One turn of the conversation.
#[derive(Clone, Debug, PartialEq)]
pub enum Turn {
    User(String),
    Assistant {
        text: String,
        calls: Vec<Call>,
        /// The answer exactly as Claude sent it: it has to go back unchanged
        /// with the results of its calls. Empty for the others.
        blocks: Vec<Value>,
    },
    /// What came of every call of the turn before.
    Results(Vec<Outcome>),
}

/// The model asks for something to be done.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    /// Its words as they came: they may not be valid JSON.
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub call: String,
    pub text: String,
    pub failed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub turns: &'a [Turn],
    /// Names, descriptions and JSON schemas; see `actions::catalogue`.
    pub tools: &'a [Tool],
    pub longest_answer: u32,
}

#[derive(Clone, Debug)]
pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub schema: Value,
}

/// How far an answer is, so a wait never looks frozen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The service took the question.
    Accepted,
    /// More of the answer.
    Text(String),
    /// It is getting ready to use this action.
    Preparing(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Complete,
    /// It wants its calls done before it goes on.
    Calls,
    /// The answer reached its length limit: offer to go on.
    Cut,
    /// The service declined to answer.
    Declined,
    /// The user stopped it. The text so far is kept.
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
    pub blocks: Vec<Value>,
    pub finish: Finish,
    pub spent: Spent,
}

pub trait Assistant: Send {
    fn service(&self) -> Service;
    /// The models this key can use. Also what "Check" in Settings runs.
    fn models(&self, stop: &Stop) -> Result<Vec<Model>, Fault>;
    /// Asks, and tells `progress` as the answer arrives.
    fn answer(
        &self,
        request: &Request<'_>,
        stop: &Stop,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Reply, Fault>;
}

/// The assistant for a service. `address` counts only for `Other`.
pub fn connect(
    service: Service,
    address: &str,
    key: keys::Key,
) -> Result<Box<dyn Assistant>, Fault> {
    Ok(match service {
        Service::Claude => Box::new(Claude::new(key)?),
        Service::OpenAi => Box::new(OpenAi::new(key)?),
        Service::Other => Box::new(OpenAi::at(address, key)?),
    })
}
