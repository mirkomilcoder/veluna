//! What went wrong, in the few kinds a user can act on.

use std::time::Duration;

use serde_json::Value;

/// None of these carries the key: see `Fault::from_status`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("the key is not valid")]
    BadKey,
    #[error("the key is not allowed to do this")]
    NotAllowed,
    /// No credit, or a spending limit set at the service.
    #[error("the service has no credit left for this key")]
    NoCredit,
    #[error("too many questions at once")]
    TooMany { wait: Option<Duration> },
    #[error("the service is busy")]
    Busy,
    #[error("no internet")]
    Offline,
    /// The user's own server, on this PC, is not running.
    #[error("nothing answers at that address on this PC")]
    LocalServerOff,
    #[error("the service took too long")]
    TimedOut,
    #[error("the answer broke off")]
    BrokeOff,
    #[error("the model or the address was not found")]
    NotFound,
    #[error("the question is too long")]
    TooLong,
    #[error("the address is not valid")]
    BadAddress,
    /// The key would travel unencrypted.
    #[error("the address must start with https")]
    NotSecure,
    #[error("this month's limit is reached")]
    MonthlyLimit,
    #[error("the check was stopped")]
    Stopped,
    #[error("Windows could not keep the key ({0:#010x})")]
    KeyStore(i32),
    /// Something else; the service's own words, for the details.
    #[error("the service refused: {0}")]
    Refused(String),
}

impl Fault {
    /// Whether "Try again" can help without changing anything.
    #[must_use]
    pub fn worth_retrying(&self) -> bool {
        matches!(
            self,
            Self::TooMany { .. }
                | Self::Busy
                | Self::Offline
                | Self::LocalServerOff
                | Self::TimedOut
                | Self::BrokeOff
        )
    }

    /// Reads a refusal. `key` is taken out of the service's words: some
    /// servers repeat it in theirs.
    pub(crate) fn from_status(status: u16, wait: Option<Duration>, body: &str, key: &str) -> Self {
        let body: Value = serde_json::from_str(body).unwrap_or_default();
        Self::from_error(status, wait, &body["error"], key)
    }

    /// `error` as both services write it: Claude's `type` and
    /// `details.error_code`, OpenAI's `type` and `code`.
    pub(crate) fn from_error(
        status: u16,
        wait: Option<Duration>,
        error: &Value,
        key: &str,
    ) -> Self {
        let word = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let kind = word(&error["type"]);
        let code = word(&error["code"]);
        let detail = word(&error["details"]["error_code"]);
        if kind == "billing_error"
            || kind == "insufficient_quota"
            || code == "insufficient_quota"
            || detail == "enforced_spend_limit_reached"
        {
            return Self::NoCredit;
        }
        match (status, kind.as_str()) {
            (401, _) | (_, "authentication_error") => Self::BadKey,
            (402, _) => Self::NoCredit,
            (403, _) | (_, "permission_error") => Self::NotAllowed,
            (404, _) | (_, "not_found_error") => Self::NotFound,
            (413, _) | (_, "request_too_large") => Self::TooLong,
            (429, _) | (_, "rate_limit_error") => Self::TooMany { wait },
            (408 | 504, _) | (_, "timeout_error") => Self::TimedOut,
            (500.., _) | (_, "overloaded_error" | "api_error" | "server_error") => Self::Busy,
            _ if code == "context_length_exceeded" => Self::TooLong,
            _ => Self::Refused(clean(error, key)),
        }
    }
}

/// The service's message, short, without the key.
fn clean(error: &Value, key: &str) -> String {
    // Ollama sends the message itself as the error.
    let text = error["message"].as_str().or(error.as_str()).unwrap_or("");
    let text = if key.is_empty() {
        text.to_owned()
    } else {
        text.replace(key, "…")
    };
    text.chars().filter(|c| !c.is_control()).take(300).collect()
}
