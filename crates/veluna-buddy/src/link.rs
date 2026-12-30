//! How the AIs reach the buddy: Claude Code and Codex run Veluna as a hook,
//! which leaves small files here; the buddy reads them, and writes the
//! user's answer to a request for the hook to pass on.
//!
//! Nothing is ever allowed without a click of the user: with no answer the
//! hook says nothing, and the AI asks in its own window as always.

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Agent {
    #[default]
    Claude,
    Codex,
}

impl Agent {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
        }
    }
}

/// What a session is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Doing {
    /// Open, waiting for the user's words.
    Idle,
    Thinking,
    Editing,
    Running,
    Reading,
    Searching,
    Browsing,
    Delegating,
    Tidying,
    Done,
}

impl Doing {
    #[must_use]
    pub const fn busy(self) -> bool {
        !matches!(self, Self::Idle | Self::Done)
    }

    /// From the name of the tool it uses.
    #[must_use]
    pub fn with(tool: &str) -> Self {
        match tool {
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch" | "write_text" => Self::Editing,
            "Bash" | "PowerShell" | "BashOutput" | "Monitor" => Self::Running,
            "Read" | "NotebookRead" | "see_screen" => Self::Reading,
            "Grep" | "Glob" | "LS" | "ToolSearch" => Self::Searching,
            "WebSearch" | "WebFetch" => Self::Browsing,
            "Task" | "Agent" => Self::Delegating,
            _ if tool.starts_with("mcp__") => Self::Browsing,
            _ => Self::Thinking,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub agent: Agent,
    pub project: String,
    pub doing: Doing,
    /// When the user last asked for something, and when it last did anything.
    pub started_ms: u64,
    pub updated_ms: u64,
    /// The window it runs in, or zero.
    pub window: isize,
}

/// A request for the user's leave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub key: String,
    pub session: String,
    pub agent: Agent,
    pub project: String,
    pub tool: String,
    /// All of what it wants to do: never shortened here.
    pub detail: String,
    /// Why, in its own words.
    pub reason: String,
    /// `false` for questions and plans, answered in the AI's own window.
    pub answerable: bool,
    /// What "always" would add; empty when it offers nothing.
    pub always: String,
    pub fingerprint: u64,
    pub window: isize,
    /// The hook waiting for the answer.
    pub process: u32,
    pub created_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Allow,
    Always,
    Deny,
    /// The user would rather answer in the AI's own window.
    Elsewhere,
}

#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Only these characters become part of a file name.
#[must_use]
pub fn safe(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect()
}

/// The folder it works in, by its name.
#[must_use]
pub fn project(cwd: &str) -> String {
    cwd.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn field<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Tells apart the tool calls of a session.
#[must_use]
pub fn fingerprint(event: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    field(event, "tool_name").hash(&mut hasher);
    event
        .get("tool_input")
        .map(Value::to_string)
        .hash(&mut hasher);
    hasher.finish()
}

/// What a tool is about to do, whole: the command, the file and its new
/// text, or every argument of a tool Veluna does not know.
#[must_use]
pub fn detail(tool: &str, input: &Value) -> String {
    let text = |name| field(input, name);
    let whole = || match serde_json::to_string_pretty(input) {
        Ok(text) if text != "null" => text,
        _ => String::new(),
    };
    match tool {
        "Bash" | "PowerShell" | "apply_patch" if !text("command").is_empty() => {
            text("command").to_owned()
        }
        "Write" if !text("file_path").is_empty() => {
            format!("{}\n\n{}", text("file_path"), text("content"))
        }
        "Edit" if !text("file_path").is_empty() => {
            let signed = |sign: &str, text: &str| {
                text.lines()
                    .map(|line| format!("{sign} {line}\n"))
                    .collect::<String>()
            };
            format!(
                "{}\n\n{}{}",
                text("file_path"),
                signed("-", text("old_string")),
                signed("+", text("new_string"))
            )
            .trim_end()
            .to_owned()
        }
        "Read" if !text("file_path").is_empty() => text("file_path").to_owned(),
        "WebFetch" if !text("url").is_empty() => text("url").to_owned(),
        "WebSearch" if !text("query").is_empty() => text("query").to_owned(),
        _ => whole(),
    }
}

/// The rules an "always" would add to this project, as Claude Code writes
/// them. Only new "allow" rules: a mode that asks nothing more is never
/// offered from here.
fn always_rules(event: &Value) -> Vec<Value> {
    event
        .get("permission_suggestions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|update| {
            field(update, "type") == "addRules" && field(update, "behavior") == "allow"
        })
        .cloned()
        .collect()
}

fn describe_rules(updates: &[Value]) -> String {
    updates
        .iter()
        .filter_map(|update| update.get("rules")?.as_array())
        .flatten()
        .map(|rule| match field(rule, "ruleContent") {
            "" => field(rule, "toolName").to_owned(),
            content => format!("{}({content})", field(rule, "toolName")),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl Ask {
    /// From a `PermissionRequest` event.
    #[must_use]
    pub fn from_event(agent: Agent, event: &Value, process: u32, window: isize) -> Self {
        let session = safe(field(event, "session_id"));
        let tool = field(event, "tool_name").to_owned();
        let input = event.get("tool_input").unwrap_or(&Value::Null);
        let always = if agent == Agent::Claude {
            describe_rules(&always_rules(event))
        } else {
            String::new()
        };
        Self {
            key: format!("{session}-{process}"),
            detail: detail(&tool, input),
            reason: field(input, "description").to_owned(),
            answerable: !matches!(tool.as_str(), "AskUserQuestion" | "ExitPlanMode"),
            always,
            fingerprint: fingerprint(event),
            project: project(field(event, "cwd")),
            session,
            agent,
            tool,
            window,
            process,
            created_ms: now_ms(),
        }
    }
}

/// What the hook prints for `answer`; nothing leaves the question to the AI.
#[must_use]
pub fn reply(answer: Answer, agent: Agent, event: &Value) -> Option<Value> {
    let decision = match answer {
        Answer::Allow => json!({ "behavior": "allow" }),
        Answer::Always => {
            let rules = always_rules(event);
            if agent == Agent::Claude && !rules.is_empty() {
                json!({ "behavior": "allow", "updatedPermissions": rules })
            } else {
                json!({ "behavior": "allow" })
            }
        }
        Answer::Deny => json!({
            "behavior": "deny",
            "message": "The user denied this from Veluna.",
        }),
        Answer::Elsewhere => return None,
    };
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": decision,
        }
    }))
}

/// Readers never see a half-written file.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// The folder the hook and the buddy share.
#[derive(Clone, Debug)]
pub struct Desk(PathBuf);

impl Desk {
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// The one that Veluna's programs and the hooks share.
    #[must_use]
    pub fn shared_folder() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Veluna\buddy"))
    }

    #[must_use]
    pub fn shared() -> Option<Self> {
        Self::shared_folder().map(Self::new)
    }

    fn all<T: for<'a> Deserialize<'a>>(&self, prefix: &str) -> Vec<T> {
        fs::read_dir(&self.0)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.starts_with(prefix) && name.ends_with(".json")
            })
            .filter_map(|entry| fs::read_to_string(entry.path()).ok())
            .filter_map(|text| serde_json::from_str(&text).ok())
            .collect()
    }

    fn path(&self, kind: &str, key: &str) -> PathBuf {
        self.0.join(format!("{kind}-{}.json", safe(key)))
    }

    fn put<T: Serialize>(&self, kind: &str, key: &str, value: &T) -> std::io::Result<()> {
        write_atomic(&self.path(kind, key), &serde_json::to_string(value)?)
    }

    fn remove(&self, kind: &str, key: &str) -> bool {
        fs::remove_file(self.path(kind, key)).is_ok()
    }

    /// Sessions that did something lately. One whose window was closed says
    /// no goodbye: after `silence` it is forgotten.
    #[must_use]
    pub fn sessions(&self, now: u64, silence: Duration) -> Vec<Session> {
        let (mut live, old): (Vec<Session>, Vec<Session>) =
            self.all("work").into_iter().partition(|session: &Session| {
                now.saturating_sub(session.updated_ms) < silence.as_millis() as u64
            });
        for session in old {
            self.remove("work", &session.id);
        }
        live.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms).then(a.id.cmp(&b.id)));
        live
    }

    pub fn put_session(&self, session: &Session) -> std::io::Result<()> {
        self.put("work", &session.id, session)
    }

    pub fn end_session(&self, id: &str) {
        self.remove("work", id);
    }

    /// Open requests, the oldest first. `alive` tells whether a hook still
    /// waits: one answered in the AI's own window is gone.
    #[must_use]
    pub fn asks(&self, alive: impl Fn(u32) -> bool) -> Vec<Ask> {
        let (mut open, gone): (Vec<Ask>, Vec<Ask>) = self
            .all("wait")
            .into_iter()
            .partition(|ask: &Ask| alive(ask.process));
        for ask in gone {
            self.remove("wait", &ask.key);
            self.remove("said", &ask.key);
        }
        open.sort_by(|a, b| a.created_ms.cmp(&b.created_ms).then(a.key.cmp(&b.key)));
        open
    }

    pub fn put_ask(&self, ask: &Ask) -> std::io::Result<()> {
        self.put("wait", &ask.key, ask)
    }

    pub fn answer(&self, ask: &Ask, answer: Answer) -> std::io::Result<()> {
        self.put("said", &ask.key, &answer)
    }

    /// The hook's side: the user's answer, `Some(None)` once the request was
    /// withdrawn, or `None` while there is none.
    #[must_use]
    pub fn answered(&self, ask: &Ask) -> Option<Option<Answer>> {
        if let Ok(text) = fs::read_to_string(self.path("said", &ask.key))
            && let Ok(answer) = serde_json::from_str(&text)
        {
            return Some(Some(answer));
        }
        (!self.path("wait", &ask.key).exists()).then_some(None)
    }

    pub fn close_ask(&self, ask: &Ask) {
        self.remove("wait", &ask.key);
        self.remove("said", &ask.key);
    }

    /// Withdraws a session's requests that match; whether there were any.
    pub fn withdraw(&self, session: &str, matches: impl Fn(&Ask) -> bool) -> bool {
        let mut any = false;
        for ask in self.all::<Ask>("wait") {
            if ask.session == session && matches(&ask) {
                any |= self.remove("wait", &ask.key);
            }
        }
        any
    }

    /// Records what an event says about its session.
    pub fn note(&self, agent: Agent, event: &Value, window: isize) {
        let id = safe(field(event, "session_id"));
        if id.is_empty() {
            return;
        }
        let name = field(event, "hook_event_name");
        if name == "SessionEnd" {
            self.end_session(&id);
            self.withdraw(&id, |_| true);
            return;
        }
        let before: Option<Session> = fs::read_to_string(self.path("work", &id))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        let now = now_ms();
        let doing = match name {
            "SessionStart" => Doing::Idle,
            "PreToolUse" => Doing::with(field(event, "tool_name")),
            "PreCompact" => Doing::Tidying,
            "Stop" => Doing::Done,
            _ => Doing::Thinking,
        };
        // Hooks run side by side: a late one does not wake a finished turn.
        if let Some(before) = &before
            && before.doing == Doing::Done
            && matches!(name, "PostToolUse" | "PreToolUse")
            && now.saturating_sub(before.updated_ms) < 1500
        {
            return;
        }
        let session = Session {
            project: project(field(event, "cwd")),
            agent,
            doing,
            started_ms: match &before {
                Some(before) if name != "UserPromptSubmit" => before.started_ms,
                _ => now,
            },
            updated_ms: now,
            window: if window != 0 {
                window
            } else {
                before.as_ref().map_or(0, |before| before.window)
            },
            id,
        };
        let _ = self.put_session(&session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(name: &str) -> Desk {
        let folder =
            std::env::temp_dir().join(format!("veluna-buddy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Desk::new(folder)
    }

    fn request(command: &str) -> Value {
        json!({
            "session_id": "abc/../123",
            "cwd": "C:\\Users\\me\\loyiha\\",
            "hook_event_name": "PermissionRequest",
            "tool_name": "Bash",
            "tool_input": { "command": command, "description": "Cleans up" },
            "permission_suggestions": [
                {
                    "type": "addRules",
                    "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }],
                    "behavior": "allow",
                    "destination": "localSettings"
                },
                { "type": "setMode", "mode": "bypassPermissions", "destination": "session" }
            ]
        })
    }

    #[test]
    fn a_request_is_shown_whole_and_its_answer_reaches_the_hook() -> std::io::Result<()> {
        let desk = desk("ask");
        let long = "echo ".to_owned() + &"x".repeat(5000) + " && rm -rf /";
        let event = request(&long);
        let ask = Ask::from_event(Agent::Claude, &event, 42, 7);
        assert_eq!(ask.detail, long);
        assert_eq!(
            (ask.project.as_str(), ask.session.as_str()),
            ("loyiha", "abc123")
        );
        assert_eq!(ask.always, "Bash(npm test)");
        desk.put_ask(&ask)?;
        assert_eq!(desk.answered(&ask), None);
        assert_eq!(desk.asks(|_| true), std::slice::from_ref(&ask));
        desk.answer(&ask, Answer::Deny)?;
        assert_eq!(desk.answered(&ask), Some(Some(Answer::Deny)));
        desk.close_ask(&ask);
        assert_eq!(desk.answered(&ask), Some(None));
        // A hook that no longer runs waits for nothing.
        desk.put_ask(&ask)?;
        assert!(desk.asks(|_| false).is_empty());
        assert!(desk.asks(|_| true).is_empty());
        Ok(())
    }

    #[test]
    fn always_adds_the_offered_rule_and_never_a_mode_that_asks_nothing() -> std::io::Result<()> {
        let event = request("npm test");
        let reply = reply(Answer::Always, Agent::Claude, &event)
            .ok_or_else(|| std::io::Error::other("no reply"))?;
        let decision = &reply["hookSpecificOutput"]["decision"];
        assert_eq!(decision["behavior"], "allow");
        assert_eq!(
            decision["updatedPermissions"].as_array().map(Vec::len),
            Some(1)
        );
        assert!(!reply.to_string().contains("bypassPermissions"));
        assert_eq!(super::reply(Answer::Elsewhere, Agent::Claude, &event), None);
        Ok(())
    }

    #[test]
    fn a_session_goes_from_the_question_through_its_tools_to_done() {
        let desk = desk("work");
        let event = |name: &str, tool: &str| json!({ "session_id": "s1", "cwd": "/home/me/app", "hook_event_name": name, "tool_name": tool });
        let doing = || {
            desk.sessions(now_ms(), Duration::from_secs(60))
                .first()
                .map(|session| session.doing)
        };
        desk.note(Agent::Claude, &event("SessionStart", ""), 5);
        assert_eq!(doing(), Some(Doing::Idle));
        desk.note(Agent::Claude, &event("UserPromptSubmit", ""), 0);
        assert_eq!(doing(), Some(Doing::Thinking));
        desk.note(Agent::Claude, &event("PreToolUse", "Edit"), 0);
        assert_eq!(doing(), Some(Doing::Editing));
        desk.note(Agent::Claude, &event("Stop", ""), 0);
        assert_eq!(doing(), Some(Doing::Done));
        // The last tool's hook arrives after the end.
        desk.note(Agent::Claude, &event("PostToolUse", "Edit"), 0);
        assert_eq!(doing(), Some(Doing::Done));
        let kept = desk.sessions(now_ms(), Duration::from_secs(60));
        assert_eq!(kept[0].window, 5);
        assert!(
            desk.sessions(now_ms() + 61_000, Duration::from_secs(60))
                .is_empty()
        );
        desk.note(Agent::Claude, &event("UserPromptSubmit", ""), 0);
        desk.note(Agent::Claude, &event("SessionEnd", ""), 0);
        assert_eq!(doing(), None);
    }

    #[test]
    fn an_edit_shows_its_file_and_both_texts() {
        let shown = detail(
            "Edit",
            &json!({ "file_path": "a.rs", "old_string": "one\ntwo", "new_string": "three" }),
        );
        assert_eq!(shown, "a.rs\n\n- one\n- two\n+ three");
        assert!(detail("mcp__db__drop", &json!({ "table": "users" })).contains("users"));
    }
}
