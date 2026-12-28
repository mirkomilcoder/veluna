//! What Claude Code and Codex tell Veluna. They run `veluna --claude-hook` or
//! `veluna --codex-hook` at their events. With the buddy connected, it hears
//! of each step and answers permission requests with the user's click; without
//! it, the hook only leaves small files for the menu bar's notices and never
//! answers anything.

use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use veluna_buddy::link::{Agent, Answer, Ask, Desk, fingerprint, project, reply, safe};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, FindWindowW, GetForegroundWindow, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_APP,
        },
    },
    core::{BOOL, PCWSTR},
};

/// Tells the dock that the notices changed.
pub const CHANGED: u32 = WM_APP + 40;
/// The command line that makes Veluna act as Claude Code's hook.
pub const FLAG: &str = "--claude-hook";
/// The same for Codex.
pub const CODEX_FLAG: &str = "--codex-hook";
/// Used by the uninstaller: takes the hooks out of both programs' settings.
pub const REMOVE_FLAG: &str = "--remove-claude-hooks";

/// How long a request for the user stays.
const ASK_SHOWN: Duration = Duration::from_secs(10);
/// How long a finished notice stays.
const DONE_SHOWN: Duration = Duration::from_secs(4);
/// Longer than anyone thinks about a request; then it is left to the AI's own
/// window. The hooks' time limit is a little over it.
const ANSWER_WITHIN: Duration = Duration::from_secs(590);
/// Set by the buddy's chat for the AIs it runs: those ask in the chat.
pub const CHAT_VARIABLE: &str = "VELUNA_CHAT";
const INPUT_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Permission,
    Question,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub key: String,
    pub session: String,
    pub kind: Kind,
    pub project: String,
    /// Tells apart the tool calls of a session.
    fingerprint: u64,
    /// The window Claude Code runs in, or zero.
    pub window: isize,
    created_ms: u64,
    expires_ms: u64,
}

fn directory() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna\\claude"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn ask_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("ask-{key}.json"))
}

/// Readers never see a half-written file.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

fn read_notices(dir: &Path) -> Vec<Notice> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("ask-") && name.ends_with(".json")
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_json::from_str(&text).ok())
        .collect()
}

fn remove(dir: &Path, key: &str) {
    let _ = std::fs::remove_file(ask_path(dir, key));
}

/// The notice to show: the newest. Expired ones are dropped.
pub fn pending() -> Option<Notice> {
    let dir = directory()?;
    pick(&dir, now_ms())
}

fn pick(dir: &Path, now: u64) -> Option<Notice> {
    let (expired, live): (Vec<_>, Vec<_>) = read_notices(dir)
        .into_iter()
        .partition(|notice| notice.expires_ms <= now);
    for notice in expired {
        remove(dir, &notice.key);
    }
    live.into_iter().max_by_key(|notice| notice.created_ms)
}

/// The notice to show now. With nowhere to show it, or with Claude Code
/// already in front, there is nothing to say and they are dropped.
pub fn next(shown: bool) -> Option<Notice> {
    let mut next = pending();
    while let Some(notice) = &next {
        if shown && !in_front(notice) {
            break;
        }
        dismiss(notice);
        next = pending();
    }
    next
}

/// Brings the window Claude Code runs in to the front, and closes the notice.
pub fn open(notice: &Notice) {
    if notice.window != 0 {
        veluna_shell::launcher::activate(&[notice.window]);
    }
    dismiss(notice);
}

/// Closes a notice.
pub fn dismiss(notice: &Notice) {
    if let Some(dir) = directory() {
        remove(&dir, &notice.key);
    }
}

/// Whether the user is already in the application where Claude Code runs.
pub fn in_front(notice: &Notice) -> bool {
    let process = |window: HWND| {
        let mut process = 0;
        // SAFETY: A stale or null handle only leaves `process` at zero.
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        process
    };
    // SAFETY: Takes no arguments and only returns a handle.
    let front = process(unsafe { GetForegroundWindow() });
    notice.window != 0 && front != 0 && front == process(HWND(notice.window as *mut _))
}

// ---- The hook: a short-lived process started by Claude Code ----

/// `veluna --claude-hook` and `--codex-hook`. It never fails the hook.
pub fn hook_main(agent: Agent) {
    let mut input = Vec::new();
    if std::io::stdin()
        .take(INPUT_LIMIT)
        .read_to_end(&mut input)
        .is_err()
    {
        return;
    }
    let text = String::from_utf8_lossy(&input);
    let Ok(event) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return;
    };
    if std::env::var_os(CHAT_VARIABLE).is_some() {
        return;
    }
    let Ok(Some(config)) = veluna_config::load(&veluna_config::default_path()) else {
        return;
    };
    if config.buddy_out() && connected(&config, agent) {
        tell_buddy(agent, &event);
    } else if agent == Agent::Claude && config.claude_notices() {
        handle(&event);
    }
}

const fn connected(config: &veluna_config::Config, agent: Agent) -> bool {
    match agent {
        Agent::Claude => config.buddy_claude,
        Agent::Codex => config.buddy_codex,
    }
}

/// The folder the buddy and the hooks share.
pub fn desk() -> Option<PathBuf> {
    veluna_buddy::link::Desk::shared_folder()
}

fn field<'a>(event: &'a Value, name: &str) -> &'a str {
    event.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Tells the buddy what the AI is doing, and waits for the user's answer to a
/// permission request. Claude Code asks in its own window at the same time:
/// whichever is answered first counts.
fn tell_buddy(agent: Agent, event: &Value) {
    let Some(desk) = desk().map(Desk::new) else {
        return;
    };
    let session = safe(field(event, "session_id"));
    let name = field(event, "hook_event_name");
    // Finding the window walks every process: only when it can have changed.
    let window = match name {
        "SessionStart" | "UserPromptSubmit" | "PermissionRequest" => host_window(),
        _ => 0,
    };
    desk.note(agent, event, window);
    match name {
        "PostToolUse" => {
            let ran = fingerprint(event);
            desk.withdraw(&session, |ask| ask.fingerprint == ran);
        }
        "Stop" | "UserPromptSubmit" => {
            desk.withdraw(&session, |_| true);
        }
        _ => {}
    }
    if !veluna_buddy::win::wake() || name != "PermissionRequest" || session.is_empty() {
        return;
    }
    let ask = Ask::from_event(agent, event, std::process::id(), window);
    if desk.put_ask(&ask).is_err() {
        return;
    }
    veluna_buddy::win::wake();
    let answer = wait_for_answer(&desk, &ask, Path::new(field(event, "transcript_path")));
    desk.close_ask(&ask);
    veluna_buddy::win::wake();
    if let Some(reply) = answer.and_then(|answer| reply(answer, agent, event)) {
        println!("{reply}");
    }
}

/// `None` once it was answered in the AI's own window, or nobody can answer.
fn wait_for_answer(desk: &Desk, ask: &Ask, transcript: &Path) -> Option<Answer> {
    const LOOK_EVERY: Duration = Duration::from_millis(120);
    let started = std::time::Instant::now();
    let mut transcript = Transcript::new(transcript);
    let mut turns = 0u32;
    while started.elapsed() < ANSWER_WITHIN {
        if let Some(answer) = desk.answered(ask) {
            return answer;
        }
        std::thread::sleep(LOOK_EVERY);
        turns += 1;
        if turns.is_multiple_of(8) && (transcript.refused() || !veluna_buddy::win::wake()) {
            return None;
        }
    }
    None
}

/// Claude Code's record of the conversation, read on from where it was when
/// the request came. A "no" in its own window ends no hook and starts none:
/// only this tells of it.
struct Transcript {
    file: Option<std::fs::File>,
    rest: Vec<u8>,
}

impl Transcript {
    fn new(path: &Path) -> Self {
        use std::io::Seek;
        let file = std::fs::File::open(path)
            .and_then(|mut file| file.seek(std::io::SeekFrom::End(0)).map(|_| file))
            .ok();
        Self {
            file,
            rest: Vec::new(),
        }
    }

    fn refused(&mut self) -> bool {
        const SIGNS: [&str; 2] = [
            "The user doesn't want to proceed with this tool use",
            "[Request interrupted by user",
        ];
        let Some(file) = &mut self.file else {
            return false;
        };
        if file.take(INPUT_LIMIT).read_to_end(&mut self.rest).is_err() {
            self.file = None;
            return false;
        }
        // Whole lines; the last may still be being written.
        let Some(end) = self.rest.iter().rposition(|&byte| byte == b'\n') else {
            return false;
        };
        let lines: Vec<u8> = self.rest.drain(..=end).collect();
        // Only what the conversation got from the user's side: the same words
        // also stand in instructions and files the record quotes.
        lines
            .split(|&byte| byte == b'\n')
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .filter(|line| line["type"] == "user")
            .filter_map(|line| line.pointer("/message/content")?.as_array().cloned())
            .flatten()
            .filter_map(|part| {
                let text = part.get("text").or_else(|| part.get("content"))?;
                text.as_str().map(str::to_owned)
            })
            .any(|text| SIGNS.iter().any(|sign| text.starts_with(sign)))
    }
}

fn handle(event: &Value) {
    let session = safe(field(event, "session_id"));
    let Some(dir) = directory() else {
        return;
    };
    if session.is_empty() {
        return;
    }
    let name = field(event, "hook_event_name");
    match name {
        "PermissionRequest" => {
            // Questions and plans also arrive as permission requests.
            let kind = match field(event, "tool_name") {
                "AskUserQuestion" | "ExitPlanMode" => Kind::Question,
                _ => Kind::Permission,
            };
            let key = format!("{session}-{}", std::process::id());
            show(&dir, event, key, session, kind, ASK_SHOWN);
        }
        "Stop" => {
            clear(&dir, &session, |_| true);
            let key = format!("{session}-done");
            show(&dir, event, key, session, Kind::Done, DONE_SHOWN);
        }
        // The user answered in Claude Code's own window, or moved on.
        "PostToolUse" | "UserPromptSubmit" => {
            let ran = (name == "PostToolUse").then(|| fingerprint(event));
            if clear(&dir, &session, |notice| {
                ran.is_none_or(|ran| notice.kind == Kind::Done || notice.fingerprint == ran)
            }) && let Some(dock) = dock_window()
            {
                notify(dock);
            }
        }
        _ => {}
    }
}

/// Drops this session's notices that match; whether there were any.
fn clear(dir: &Path, session: &str, matches: impl Fn(&Notice) -> bool) -> bool {
    let mut any = false;
    for notice in read_notices(dir) {
        if notice.session == session && matches(&notice) {
            remove(dir, &notice.key);
            any = true;
        }
    }
    any
}

fn show(dir: &Path, event: &Value, key: String, session: String, kind: Kind, shown: Duration) {
    let Some(dock) = dock_window() else {
        return;
    };
    let now = now_ms();
    let notice = Notice {
        key,
        session,
        kind,
        project: project(field(event, "cwd")),
        fingerprint: fingerprint(event),
        window: host_window(),
        created_ms: now,
        expires_ms: now + shown.as_millis() as u64,
    };
    if let Ok(text) = serde_json::to_string(&notice)
        && write_atomic(&ask_path(dir, &notice.key), &text).is_ok()
    {
        notify(dock);
    }
}

fn dock_window() -> Option<HWND> {
    // SAFETY: A static class name; the handle is only used to post messages.
    unsafe { FindWindowW(veluna_shell::dock_link::DOCK_WINDOW_CLASS, PCWSTR::null()).ok() }
}

fn notify(dock: HWND) {
    // SAFETY: Posting a message without data to another window.
    unsafe {
        let _ = PostMessageW(Some(dock), CHANGED, WPARAM(0), LPARAM(0));
    }
}

/// Every process with its parent and executable name.
fn processes() -> HashMap<u32, (u32, String)> {
    let mut processes = HashMap::new();
    // SAFETY: The snapshot handle is closed below; the entry carries its size.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return processes;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
            processes.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    processes
}

unsafe extern "system" fn titled_windows(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `found` is the vector `host_window` passes for this enumeration.
    unsafe {
        let found = &mut *(found.0 as *mut Vec<(u32, isize)>);
        if IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            found.push((process, window.0 as isize));
        }
    }
    BOOL(1)
}

/// The window of the closest ancestor that has one: the terminal, editor or
/// app Claude Code runs in.
fn host_window() -> isize {
    let mut windows: Vec<(u32, isize)> = Vec::new();
    // SAFETY: The vector outlives the synchronous enumeration.
    unsafe {
        let _ = EnumWindows(
            Some(titled_windows),
            LPARAM(&mut windows as *mut _ as isize),
        );
    }
    let processes = processes();
    let mut process = std::process::id();
    for _ in 0..10 {
        let Some((parent, _)) = processes.get(&process) else {
            break;
        };
        process = *parent;
        // Its windows are folders, not where Claude Code runs.
        if processes
            .get(&process)
            .is_none_or(|(_, name)| name == "explorer.exe")
        {
            break;
        }
        if let Some((_, window)) = windows.iter().find(|(owner, _)| *owner == process) {
            return *window;
        }
    }
    0
}

// ---- Claude Code's and Codex's settings ----

struct Hook {
    event: &'static str,
    /// In seconds.
    timeout: u64,
    /// The AI waits for its answer.
    waited: bool,
}

const fn hook(event: &'static str) -> Hook {
    Hook {
        event,
        timeout: 10,
        waited: false,
    }
}

/// What the menu bar's notices need. Claude Code waits for none of them.
const NOTICES: [Hook; 4] = [
    hook("PermissionRequest"),
    hook("Stop"),
    hook("PostToolUse"),
    hook("UserPromptSubmit"),
];

/// What the buddy needs. Only events both programs have had for long: a name
/// an old version does not know can make it refuse all of its settings.
const BUDDY: [Hook; 8] = [
    hook("SessionStart"),
    hook("UserPromptSubmit"),
    hook("PreToolUse"),
    Hook {
        event: "PermissionRequest",
        timeout: 600,
        waited: true,
    },
    hook("PostToolUse"),
    hook("PreCompact"),
    hook("Stop"),
    Hook {
        event: "SessionEnd",
        timeout: 3,
        waited: false,
    },
];

/// Where a program keeps its hooks, if it is installed.
fn settings_file(agent: Agent) -> Option<PathBuf> {
    let home = || std::env::var_os("USERPROFILE").map(PathBuf::from);
    let (folder, file) = match agent {
        Agent::Claude => (home()?.join(".claude"), "settings.json"),
        Agent::Codex => (
            match std::env::var_os("CODEX_HOME").filter(|folder| !folder.is_empty()) {
                Some(folder) => PathBuf::from(folder),
                None => home()?.join(".codex"),
            },
            "hooks.json",
        ),
    };
    folder.is_dir().then(|| folder.join(file))
}

/// The AIs that are on this PC and not connected to the buddy yet.
pub fn offers(config: &veluna_config::Config) -> Vec<Agent> {
    [Agent::Claude, Agent::Codex]
        .into_iter()
        .filter(|agent| !connected(config, *agent) && settings_file(*agent).is_some())
        .collect()
}

/// Adds or removes Veluna's hooks in both programs' settings, off the UI
/// thread. Nothing happens without those programs.
pub fn sync_settings(config: &veluna_config::Config) {
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let wanted = |agent| -> &'static [Hook] {
        if config.buddy_out() && connected(config, agent) {
            &BUDDY
        } else if agent == Agent::Claude && config.claude_notices() {
            &NOTICES
        } else {
            &[]
        }
    };
    let wanted = [
        (Agent::Claude, wanted(Agent::Claude)),
        (Agent::Codex, wanted(Agent::Codex)),
    ];
    let _ = std::thread::Builder::new()
        .name("veluna-claude-settings".into())
        .spawn(move || {
            // One change after another, never two at once.
            let _turn = BUSY.lock();
            for (agent, hooks) in wanted {
                apply_settings(agent, hooks);
            }
        });
}

/// `veluna --remove-claude-hooks`: nothing stays pointing at a deleted file.
pub fn remove_settings() {
    apply_settings(Agent::Claude, &[]);
    apply_settings(Agent::Codex, &[]);
    veluna_shell::log::flush();
}

fn apply_settings(agent: Agent, hooks: &[Hook]) {
    let Some(path) = settings_file(agent) else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy();
    let entries: Vec<(&str, Value)> = hooks
        .iter()
        .map(|hook| (hook.event, entry(agent, &exe, hook)))
        .collect();
    let who = agent.name();
    match edit_file(&path, &entries) {
        Ok(true) if hooks.is_empty() => {
            veluna_shell::log::line(&format!("{who}: hooks removed from its settings"));
        }
        Ok(true) => veluna_shell::log::line(&format!("{who}: hooks added to its settings")),
        Ok(false) => {}
        Err(error) => veluna_shell::log::line(&format!("{who}: {error}")),
    }
}

fn entry(agent: Agent, exe: &str, hook: &Hook) -> Value {
    let mut entry = match agent {
        Agent::Claude => json!({
            "type": "command",
            "command": exe,
            "args": [FLAG],
            "timeout": hook.timeout,
        }),
        // Codex takes a whole command line.
        Agent::Codex => json!({
            "type": "command",
            "command": format!("\"{exe}\" {CODEX_FLAG}"),
            "timeout": hook.timeout,
        }),
    };
    if !hook.waited {
        entry["async"] = Value::Bool(true);
    }
    entry
}

/// Whether the file changed. A file that is not a JSON object is left alone,
/// and the first change keeps a copy of it.
fn edit_file(path: &Path, entries: &[(&str, Value)]) -> Result<bool, String> {
    // Through a link (dotfiles kept elsewhere): the link itself stays.
    let path = &path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}".to_owned(),
        Err(error) => return Err(error.to_string()),
    };
    let mut root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|error| format!("its settings are not valid JSON: {error}"))?;
    let Some(object) = root.as_object_mut() else {
        return Err("its settings are not an object".into());
    };
    let before = object.clone();
    edit(object, entries)?;
    if *object == before {
        return Ok(false);
    }
    let backup = path.with_extension("json.bak-veluna");
    if path.exists() && !backup.exists() {
        std::fs::copy(path, backup).map_err(|error| error.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(&root).map_err(|error| error.to_string())?;
    text.push('\n');
    write_atomic(path, &text).map_err(|error| error.to_string())?;
    Ok(true)
}

fn ours(hook: &Value) -> bool {
    hook.get("args")
        .and_then(Value::as_array)
        .is_some_and(|args| args.iter().any(|arg| arg.as_str() == Some(FLAG)))
        || field(hook, "command").ends_with(CODEX_FLAG)
}

/// Takes Veluna's hooks out and puts `entries` back, after everyone else's.
fn edit(root: &mut Map<String, Value>, entries: &[(&str, Value)]) -> Result<(), String> {
    if let Some(hooks) = root.get_mut("hooks") {
        let events = hooks.as_object_mut().ok_or("\"hooks\" is not an object")?;
        let mut emptied = Vec::new();
        for (event, groups) in events.iter_mut() {
            let Some(groups) = groups.as_array_mut() else {
                continue;
            };
            let mut removed = false;
            groups.retain_mut(|group| {
                let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                    return true;
                };
                let count = list.len();
                list.retain(|hook| !ours(hook));
                removed |= list.len() != count;
                count == 0 || !list.is_empty()
            });
            if removed && groups.is_empty() {
                emptied.push(event.clone());
            }
        }
        for event in &emptied {
            events.shift_remove(event);
        }
        if !emptied.is_empty() && events.is_empty() {
            root.shift_remove("hooks");
        }
    }
    if entries.is_empty() {
        return Ok(());
    }
    let events = root
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or("\"hooks\" is not an object")?;
    for (event, hook) in entries {
        events
            .entry(*event)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| format!("hooks.{event} is not a list"))?
            .push(json!({ "hooks": [hook] }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};

    fn temporary(name: &str) -> Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("veluna-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn the_newest_notice_wins_and_expired_ones_are_dropped() -> Result<()> {
        let dir = temporary("claude-pick")?;
        let notice = |key: &str, kind, created_ms, expires_ms| Notice {
            key: key.into(),
            session: key.into(),
            kind,
            project: String::new(),
            fingerprint: 0,
            window: 0,
            created_ms,
            expires_ms,
        };
        for notice in [
            notice("done", Kind::Done, 30, 100),
            notice("late", Kind::Permission, 20, 100),
            notice("early", Kind::Permission, 10, 100),
            notice("old", Kind::Permission, 1, 50),
        ] {
            let text = serde_json::to_string(&notice)?;
            write_atomic(&ask_path(&dir, &notice.key), &text)?;
        }
        assert_eq!(pick(&dir, 60).context("no notice")?.key, "done");
        assert!(!ask_path(&dir, "old").exists());
        assert_eq!(pick(&dir, 100), None);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn the_hooks_are_added_once_and_removed_without_touching_the_rest() -> Result<()> {
        let dir = temporary("claude-settings")?;
        let path = dir.join("settings.json");
        let original = "{\n  \"model\": \"opus\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"mine.exe\"\n          }\n        ]\n      }\n    ]\n  },\n  \"env\": {}\n}\n";
        std::fs::write(&path, original)?;
        let entries = |agent, hooks: &[Hook]| -> Vec<(&'static str, Value)> {
            hooks
                .iter()
                .map(|hook| (hook.event, entry(agent, "C:\\Veluna\\veluna.exe", hook)))
                .collect()
        };
        let notices = entries(Agent::Claude, &NOTICES);
        assert!(edit_file(&path, &notices).map_err(anyhow::Error::msg)?);
        assert!(!edit_file(&path, &notices).map_err(anyhow::Error::msg)?);
        let added: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        assert_eq!(
            added["hooks"]["Stop"]
                .as_array()
                .context("no list")?
                .len(),
            2
        );
        assert_eq!(
            added["hooks"]["PermissionRequest"][0]["hooks"][0]["args"][0],
            FLAG
        );
        // The buddy's hooks take their place; Claude Code waits for one.
        for agent in [Agent::Claude, Agent::Codex] {
            assert!(edit_file(&path, &entries(agent, &BUDDY)).map_err(anyhow::Error::msg)?);
            let added: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            let hooks = added["hooks"].as_object().context("no hooks")?;
            assert_eq!(hooks.len(), BUDDY.len());
            for (event, groups) in hooks {
                let ours = groups
                    .as_array()
                    .and_then(|groups| groups.last())
                    .context("no hook")?;
                let waited = ours["hooks"][0]["async"] != true;
                assert_eq!(waited, event == "PermissionRequest", "{event}");
            }
        }
        assert!(edit_file(&path, &[]).map_err(anyhow::Error::msg)?);
        assert_eq!(std::fs::read_to_string(&path)?, original);
        // Without Veluna's hooks there is nothing to rewrite.
        assert!(!edit_file(&path, &[]).map_err(anyhow::Error::msg)?);
        std::fs::write(&path, "not json")?;
        assert!(edit_file(&path, &notices).is_err());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
    #[test]
    fn a_no_in_the_ais_own_window_is_noticed() -> Result<()> {
        use std::io::Write;
        let dir = temporary("claude-transcript")?;
        let path = dir.join("session.jsonl");
        let line = |kind: &str, content: &str| {
            json!({ "type": kind, "message": { "content": [
                { "type": "tool_result", "content": content },
            ] } })
            .to_string()
                + "\n"
        };
        let no = "The user doesn't want to proceed with this tool use. The tool";
        // An older refusal is not this one's.
        std::fs::write(&path, line("user", no))?;
        let mut transcript = Transcript::new(&path);
        assert!(!transcript.refused());
        let mut file = std::fs::OpenOptions::new().append(true).open(&path)?;
        let quoted = line("user", &format!("a file that says: {no}")) + &line("attachment", no);
        file.write_all(quoted.as_bytes())?;
        assert!(!transcript.refused());
        let refusal = line("user", no);
        let (first, second) = refusal.split_at(40);
        file.write_all(first.as_bytes())?;
        assert!(!transcript.refused());
        file.write_all(second.as_bytes())?;
        assert!(transcript.refused());
        assert!(!Transcript::new(Path::new("")).refused());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
