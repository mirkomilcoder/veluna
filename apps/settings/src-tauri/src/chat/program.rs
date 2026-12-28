//! Claude Code and Codex, run without their terminal windows. Both use the
//! account the user signed in to there.

use std::{
    env,
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

use serde_json::{Value, json};
use veluna_buddy::link::{Agent, Answer, detail, reply};

use super::{Audience, Problem, Told, is_file, write_line};

const NO_WINDOW: u32 = 0x0800_0000;
/// Tells Veluna's own hooks that this chat shows the requests itself.
const CHAT_VARIABLE: &str = "VELUNA_CHAT";

type Trouble = (Problem, String);

/// The program's file: on the PATH, or where its installers put it.
pub fn find(agent: Agent) -> Option<PathBuf> {
    let name = match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
    };
    let known = [
        ("USERPROFILE", r".local\bin"),
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
        ("LOCALAPPDATA", r"Programs\OpenAI\Codex\bin"),
        ("LOCALAPPDATA", "pnpm"),
    ]
    .into_iter()
    .filter_map(|(variable, folder)| Some(PathBuf::from(env::var_os(variable)?).join(folder)));
    env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .filter(|folder| folder.is_absolute())
        .chain(known)
        .flat_map(|folder| ["exe", "cmd"].map(|kind| folder.join(format!("{name}.{kind}"))))
        .find(|path| is_file(path))
}

fn command(agent: Agent, folder: &Path) -> Result<Command, Trouble> {
    let program = find(agent).ok_or((Problem::Missing, String::new()))?;
    let mut command = Command::new(program);
    command
        .current_dir(folder)
        .env(CHAT_VARIABLE, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW);
    Ok(command)
}

type Input = Arc<Mutex<Option<ChildStdin>>>;
/// The requests the user has not answered, with what the program sent.
type Asked = Arc<Mutex<Vec<(String, Value)>>>;

/// A program at work. Dropped, it ends.
pub struct Running {
    child: Child,
    input: Input,
    asked: Asked,
    /// Who hears the present answer.
    listener: Arc<Mutex<Arc<dyn Audience>>>,
    /// Goes on with the conversation; Codex runs once for each answer.
    stays: bool,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.input
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // npm's `.cmd` runs the program as a child of its own: all of them go.
        let tree = Command::new("taskkill.exe")
            .args(["/T", "/F", "/PID", &self.child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .status();
        if tree.is_err() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Running {
    /// The next message to the same process; `false` if it has ended.
    pub fn say(&mut self, text: &str, listener: &Arc<dyn Audience>) -> bool {
        if !self.stays || !matches!(self.child.try_wait(), Ok(None)) {
            return false;
        }
        *self.listener.lock().unwrap_or_else(PoisonError::into_inner) = Arc::clone(listener);
        send(&self.input, &message(text))
    }

    pub fn answer(&mut self, id: &str, answer: Answer) {
        let request = {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(at) = asked.iter().position(|(own, _)| own == id) else {
                return;
            };
            asked.remove(at).1
        };
        send(&self.input, &answered(id, &request, answer));
    }
}

fn send(input: &Input, value: &Value) -> bool {
    input
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
        .is_some_and(|input| write_line(input, value).is_ok())
}

fn message(text: &str) -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": text } })
}

/// Claude Code's answer to a permission request.
fn answered(id: &str, request: &Value, answer: Answer) -> Value {
    let event = json!({ "permission_suggestions": request["permission_suggestions"] });
    let mut decision = reply(answer, Agent::Claude, &event)
        .and_then(|reply| reply.pointer("/hookSpecificOutput/decision").cloned())
        .unwrap_or_else(|| json!({ "behavior": "deny", "message": "The user did not answer." }));
    if decision["behavior"] == "allow" {
        decision["updatedInput"] = request["input"].clone();
    }
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": id, "response": decision },
    })
}

/// Starts Claude Code with the first message.
pub fn claude(
    folder: &Path,
    session: Option<&str>,
    text: &str,
    listener: &Arc<dyn Audience>,
) -> Result<Running, Trouble> {
    let mut command = command(Agent::Claude, folder)?;
    command.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
        "default",
    ]);
    if let Some(session) = session {
        command.args(["--resume", session]);
    }
    let running = start(command, listener, true, claude_says)?;
    if send(&running.input, &message(text)) {
        Ok(running)
    } else {
        Err((Problem::Other, "it ended at once".into()))
    }
}

/// Runs Codex for one answer. It may read files but not change them: it has
/// no way to ask for leave here.
pub fn codex(
    folder: &Path,
    session: Option<&str>,
    text: &str,
    listener: &Arc<dyn Audience>,
) -> Result<Running, Trouble> {
    let mut command = command(Agent::Codex, folder)?;
    command.args([
        "exec",
        "--json",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
    ]);
    if let Some(session) = session {
        command.args(["resume", session]);
    }
    command.arg("-");
    let running = start(command, listener, false, codex_says)?;
    let mut input = running
        .input
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    use std::io::Write;
    if let Some(input) = &mut input {
        let _ = input.write_all(text.as_bytes());
    }
    // Closed here: Codex begins once it has the whole message.
    drop(input);
    Ok(running)
}

/// What a line of the program's output does; `Some` once the answer ended.
type Hear = fn(&Value, &dyn Audience, &Asked, &Input) -> Option<Result<(), Trouble>>;

fn start(
    mut command: Command,
    listener: &Arc<dyn Audience>,
    stays: bool,
    hear: Hear,
) -> Result<Running, Trouble> {
    let mut child = command
        .spawn()
        .map_err(|error| (Problem::Other, error.to_string()))?;
    let input: Input = Arc::new(Mutex::new(child.stdin.take()));
    let (output, errors) = (child.stdout.take(), child.stderr.take());
    let asked: Asked = Arc::default();
    let hears = Arc::new(Mutex::new(Arc::clone(listener)));
    let running = Running {
        child,
        input: Arc::clone(&input),
        asked: Arc::clone(&asked),
        listener: Arc::clone(&hears),
        stays,
    };
    let trouble = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(errors) = errors {
            let _ = errors.take(64 * 1024).read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).trim().to_owned()
    });
    std::thread::spawn(move || {
        let present = || Arc::clone(&hears.lock().unwrap_or_else(PoisonError::into_inner));
        let mut open = true;
        for line in output
            .into_iter()
            .flat_map(|output| BufReader::new(output).lines())
        {
            let Ok(line) = line else {
                break;
            };
            let Ok(value) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let listener = present();
            match hear(&value, &*listener, &asked, &input) {
                Some(result) => {
                    open = false;
                    listener.finish(result.err());
                }
                None => open = true,
            }
        }
        if open {
            // It ended without an end: what it complained about is why.
            let words = trouble.join().unwrap_or_default();
            present().finish(Some(explain(&words)));
        }
    });
    Ok(running)
}

/// Sorts a program's own words about what went wrong.
fn explain(words: &str) -> Trouble {
    let lower = words.to_lowercase();
    let signed_out = [
        "/login",
        "log in",
        "login",
        "not signed in",
        "sign in",
        "authentication",
        "unauthorized",
        "401",
    ];
    let problem = if signed_out.iter().any(|sign| lower.contains(sign)) {
        Problem::SignIn
    } else {
        Problem::Other
    };
    // Its last words tell most.
    let skip = words.chars().count().saturating_sub(400);
    (problem, words.chars().skip(skip).collect())
}

fn claude_says(
    value: &Value,
    listener: &dyn Audience,
    asked: &Asked,
    input: &Input,
) -> Option<Result<(), Trouble>> {
    let of_helper = value["parent_tool_use_id"].is_string();
    match value["type"].as_str()? {
        "system" if value["subtype"] == "init" => {
            listener.session(value["session_id"].as_str().unwrap_or_default());
        }
        "stream_event" if !of_helper => {
            let event = &value["event"];
            if let Some(text) = event["delta"]["text"].as_str() {
                listener.tell(Told::Text { text: text.into() });
            } else if event["type"] == "content_block_start"
                && event["content_block"]["type"] == "text"
            {
                listener.tell(Told::Break);
            }
        }
        "assistant" => {
            for part in value["message"]["content"].as_array().into_iter().flatten() {
                if part["type"] == "tool_use" {
                    let name = part["name"].as_str().unwrap_or_default();
                    listener.tell(Told::Tool {
                        name: name.into(),
                        detail: detail(name, &part["input"]),
                    });
                }
            }
        }
        "control_request" => {
            let id = value["request_id"].as_str().unwrap_or_default().to_owned();
            let request = &value["request"];
            if request["subtype"] != "can_use_tool" {
                return None;
            }
            let tool = request["tool_name"].as_str().unwrap_or_default();
            if tool == "AskUserQuestion" {
                // The chat is the place to ask: in words.
                send(
                    input,
                    &json!({
                        "type": "control_response",
                        "response": { "subtype": "success", "request_id": id, "response": {
                            "behavior": "deny",
                            "message": "Ask the user this in plain text, in your reply.",
                        }},
                    }),
                );
                return None;
            }
            let event = json!({ "permission_suggestions": request["permission_suggestions"] });
            let always = reply(Answer::Always, Agent::Claude, &event).is_some_and(|reply| {
                reply
                    .pointer("/hookSpecificOutput/decision/updatedPermissions")
                    .is_some()
            });
            asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((id.clone(), request.clone()));
            listener.tell(Told::Ask {
                id,
                tool: tool.into(),
                detail: detail(tool, &request["input"]),
                reason: request["description"].as_str().unwrap_or_default().into(),
                always,
            });
        }
        "control_cancel_request" => {
            let id = value["request_id"].as_str().unwrap_or_default();
            asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(own, _)| own != id);
            listener.tell(Told::Settled { id: id.into() });
        }
        "result" => {
            return Some(if value["is_error"] == true {
                let words = value["result"]
                    .as_str()
                    .or_else(|| value["subtype"].as_str())
                    .unwrap_or_default();
                Err(explain(words))
            } else {
                Ok(())
            });
        }
        _ => {}
    }
    None
}

fn codex_says(
    value: &Value,
    listener: &dyn Audience,
    _asked: &Asked,
    _input: &Input,
) -> Option<Result<(), Trouble>> {
    let item = &value["item"];
    match value["type"].as_str()? {
        "thread.started" => listener.session(value["thread_id"].as_str().unwrap_or_default()),
        "item.started" if item["type"] == "command_execution" => {
            listener.tell(Told::Tool {
                name: "Bash".into(),
                detail: item["command"].as_str().unwrap_or_default().into(),
            });
        }
        "item.completed" if item["type"] == "agent_message" => {
            listener.tell(Told::Break);
            listener.tell(Told::Text {
                text: item["text"].as_str().unwrap_or_default().into(),
            });
        }
        "turn.completed" => return Some(Ok(())),
        "turn.failed" => {
            let words = value["error"]["message"].as_str().unwrap_or_default();
            return Some(Err(explain(words)));
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_allowed_tool_runs_with_exactly_what_was_shown() {
        let request = json!({
            "input": { "command": "npm test" },
            "permission_suggestions": [
                { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }],
                  "behavior": "allow", "destination": "localSettings" },
                { "type": "setMode", "mode": "acceptEdits", "destination": "session" },
            ],
        });
        let decision = |answer| answered("7", &request, answer)["response"]["response"].clone();
        assert_eq!(
            decision(Answer::Allow),
            json!({ "behavior": "allow", "updatedInput": { "command": "npm test" } })
        );
        assert_eq!(
            decision(Answer::Always)["updatedPermissions"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );
        for answer in [Answer::Deny, Answer::Elsewhere] {
            assert_eq!(decision(answer)["behavior"], "deny");
        }
    }

    #[test]
    fn a_missing_sign_in_is_told_apart() {
        assert_eq!(
            explain("Invalid API key · Please run /login").0,
            Problem::SignIn
        );
        assert_eq!(explain("disk full").0, Problem::Other);
    }

    /// Hears a real program, for the tests below.
    #[derive(Default)]
    struct Ear {
        heard: Mutex<Vec<Told>>,
        name: Mutex<String>,
        end: Mutex<Option<Option<Trouble>>>,
    }

    impl Audience for Ear {
        fn current(&self) -> bool {
            true
        }
        fn tell(&self, told: Told) {
            self.heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(told);
        }
        fn session(&self, id: &str) {
            *self.name.lock().unwrap_or_else(PoisonError::into_inner) = id.into();
        }
        fn finish(&self, problem: Option<Trouble>) {
            *self.end.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem);
        }
    }

    impl Ear {
        fn wait<T>(&self, mut found: impl FnMut(&Self) -> Option<T>) -> Option<T> {
            for _ in 0..600 {
                if let Some(found) = found(self) {
                    return Some(found);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            None
        }
        fn asked(&self) -> Option<String> {
            let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
            heard.iter().find_map(|told| match told {
                Told::Ask { id, .. } => Some(id.clone()),
                _ => None,
            })
        }
        fn ended(&self) -> Option<Option<Trouble>> {
            self.end
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
        fn words(&self) -> String {
            let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
            heard
                .iter()
                .filter_map(|told| match told {
                    Told::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect()
        }
    }

    #[test]
    #[ignore = "talks to the Claude Code that is signed in on this PC"]
    fn claude_code_asks_waits_and_remembers() -> Result<(), Trouble> {
        let folder = env::temp_dir().join(format!("veluna-chat-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let ear = Arc::new(Ear::default());
        let hears: Arc<dyn Audience> = Arc::clone(&ear) as _;
        let mut claude = claude(
            &folder,
            None,
            "Run this command exactly, once: touch plum.txt",
            &hears,
        )?;
        let id = ear.wait(Ear::asked).unwrap_or_default();
        assert!(!folder.join("plum.txt").exists(), "it waits for the answer");
        claude.answer(&id, Answer::Allow);
        assert_eq!(ear.wait(Ear::ended), Some(None), "{}", ear.words());
        assert!(folder.join("plum.txt").exists());
        // The same process goes on.
        let second = Arc::new(Ear::default());
        let hears: Arc<dyn Audience> = Arc::clone(&second) as _;
        let question = "Which fruit was in the file's name? Answer with one word.";
        assert!(claude.say(question, &hears));
        assert_eq!(second.wait(Ear::ended), Some(None));
        assert!(second.words().to_lowercase().contains("plum"));
        // And so does a new one, by the conversation's name.
        drop(claude);
        let third = Arc::new(Ear::default());
        let hears: Arc<dyn Audience> = Arc::clone(&third) as _;
        let name = ear
            .name
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let _claude = super::claude(&folder, Some(&name), question, &hears)?;
        assert_eq!(third.wait(Ear::ended), Some(None));
        assert!(third.words().to_lowercase().contains("plum"));
        let _ = std::fs::remove_dir_all(folder);
        Ok(())
    }
}
