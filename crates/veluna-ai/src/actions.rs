//! Everything the assistant may do on this PC. There is no free command
//! line: what is not in [`Action`] cannot be asked for.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Call, Tool};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Music {
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Sleep,
    Restart,
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "name",
    content = "input",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    OpenApp { app: String },
    FindFiles { words: String },
    SetVolume { percent: u8 },
    SetBrightness { percent: u8 },
    ControlMusic { command: Music },
    StartTimer { minutes: u16, label: String },
    SetTheme { theme: Theme },
    TakeScreenshot {},
    Weather {},
    Calculate { expression: String },
    ReadClipboard {},
    ReplaceClipboard { text: String },
    RecycleFile { path: String },
    Power { command: Power },
}

/// Why the user is asked first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// It cannot be taken back, or stops other work.
    Serious,
    /// The user's own text would be sent to the service: it is shown first.
    LeavesThePc,
    /// The conversation holds text that nobody here wrote. It may be what is
    /// asking.
    AfterOutsideText,
}

impl Action {
    /// Reads a call. The words of the failure go back to the model.
    pub fn read(call: &Call) -> Result<Self, String> {
        let input: Value = serde_json::from_str(&call.input)
            .map_err(|_| "the input is not valid JSON".to_owned())?;
        let action: Self = serde_json::from_value(json!({ "name": call.name, "input": input }))
            .map_err(|error| error.to_string())?;
        action.check()?;
        Ok(action)
    }

    fn check(&self) -> Result<(), String> {
        let text = |text: &str, most: usize| {
            if text.trim().is_empty() {
                Err("the text is empty".to_owned())
            } else if text.chars().count() > most || text.contains('\0') {
                Err("the text is too long".to_owned())
            } else {
                Ok(())
            }
        };
        match self {
            Self::SetVolume { percent } | Self::SetBrightness { percent } if *percent > 100 => {
                Err("percent goes from 0 to 100".to_owned())
            }
            Self::StartTimer { minutes, .. } if !(1..=1440).contains(minutes) => {
                Err("minutes go from 1 to 1440".to_owned())
            }
            // A name to look up among the installed apps, never a path or a
            // command line.
            Self::OpenApp { app } if app.contains(['\\', '/', ':', '"', '|', '<', '>']) => {
                Err("give the app's name, not a path or a command".to_owned())
            }
            Self::OpenApp { app: words } | Self::FindFiles { words } => text(words, 200),
            Self::Calculate { expression } => text(expression, 500),
            Self::RecycleFile { path } => {
                text(path, 1000)?;
                full_path(path)
                    .then_some(())
                    .ok_or_else(|| "give the full path of one file".to_owned())
            }
            Self::ReplaceClipboard { text: new } => text(new, 100_000),
            _ => Ok(()),
        }
    }

    fn reason(&self) -> Option<Reason> {
        match self {
            Self::RecycleFile { .. } | Self::Power { .. } => Some(Reason::Serious),
            Self::ReadClipboard {} => Some(Reason::LeavesThePc),
            _ => None,
        }
    }

    /// Whether what it answers was written elsewhere: names of files count,
    /// since a download chooses its own.
    fn brings_outside_text(&self) -> bool {
        matches!(self, Self::ReadClipboard {} | Self::FindFiles { .. })
    }

    /// Changes nothing and tells nothing private.
    fn harmless(&self) -> bool {
        matches!(self, Self::Weather {} | Self::Calculate { .. })
    }
}

/// `C:\…`, without `..`, wildcards or a stream's `:`.
fn full_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == b":\\"
        && !path[3..].contains(['*', '?', ':', '/', '"', '|', '<', '>'])
        && !path[3..]
            .split('\\')
            .any(|part| part == ".." || part == ".")
}

/// Decides when the user is asked. One for each conversation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    outside: bool,
}

impl Gate {
    /// The user dropped a file or a page into the conversation.
    pub fn outside_text_came_in(&mut self) {
        self.outside = true;
    }

    /// Serious actions are asked for every time: a yes is never remembered.
    #[must_use]
    pub fn asks(&self, action: &Action) -> Option<Reason> {
        action
            .reason()
            .or_else(|| (self.outside && !action.harmless()).then_some(Reason::AfterOutsideText))
    }

    pub(crate) fn done(&mut self, action: &Action) {
        self.outside |= action.brings_outside_text();
    }
}

/// What the model is told it can do.
#[must_use]
pub fn catalogue() -> Vec<Tool> {
    let tool = |name, about, fields: Value| {
        let required: Vec<_> = fields
            .as_object()
            .map(|fields| fields.keys().cloned().collect())
            .unwrap_or_default();
        Tool {
            name,
            about,
            schema: json!({
                "type": "object",
                "properties": fields,
                "required": required,
                "additionalProperties": false,
            }),
        }
    };
    let text = |about: &str| json!({ "type": "string", "description": about });
    let percent = json!({ "type": "integer", "minimum": 0, "maximum": 100 });
    let one_of = |words: &[&str]| json!({ "type": "string", "enum": words });
    vec![
        tool(
            "open_app",
            "Opens an installed app, or switches to it if it is open.",
            json!({ "app": text("The app's name, as in the Start menu") }),
        ),
        tool(
            "find_files",
            "Finds the user's files by name.",
            json!({ "words": text("Words of the file's name") }),
        ),
        tool(
            "set_volume",
            "Sets the PC's volume.",
            json!({ "percent": percent.clone() }),
        ),
        tool(
            "set_brightness",
            "Sets the screen's brightness.",
            json!({ "percent": percent }),
        ),
        tool(
            "control_music",
            "Controls what is playing.",
            json!({ "command": one_of(&["play", "pause", "next", "previous"]) }),
        ),
        tool(
            "start_timer",
            "Tells the user when some minutes have passed.",
            json!({
                "minutes": { "type": "integer", "minimum": 1, "maximum": 1440 },
                "label": text("What it is for, in the user's language; may be empty"),
            }),
        ),
        tool(
            "set_theme",
            "Changes between the light and the dark look.",
            json!({ "theme": one_of(&["light", "dark", "auto"]) }),
        ),
        tool(
            "take_screenshot",
            "Saves a picture of the screen for the user. You do not see it.",
            json!({}),
        ),
        tool(
            "weather",
            "Tells the weather where the user is, now and in the next days.",
            json!({}),
        ),
        tool(
            "calculate",
            "Calculates an expression exactly.",
            json!({ "expression": text("For example: 15% of 80") }),
        ),
        tool(
            "read_clipboard",
            "Reads the text the user copied. Only when they ask about it.",
            json!({}),
        ),
        tool(
            "replace_clipboard",
            "Puts text on the clipboard, for the user to paste.",
            json!({ "text": text("The text") }),
        ),
        tool(
            "recycle_file",
            "Moves one file to the Recycle Bin. The user is asked first.",
            json!({ "path": text("The file's full path, as find_files gave it") }),
        ),
        tool(
            "power",
            "Sleeps, restarts or shuts down the PC. The user is asked first.",
            json!({ "command": one_of(&["sleep", "restart", "shutdown"]) }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, input: &str) -> Result<Action, String> {
        Action::read(&Call {
            id: "1".into(),
            name: name.into(),
            input: input.into(),
        })
    }

    #[test]
    fn every_action_of_the_catalogue_can_be_read() {
        for tool in catalogue() {
            let mut input = serde_json::Map::new();
            for (name, field) in tool.schema["properties"].as_object().unwrap() {
                let value = if let Some(words) = field["enum"].as_array() {
                    words[0].clone()
                } else if field["type"] == "integer" {
                    json!(5)
                } else if name == "path" {
                    json!("C:\\Users\\me\\a.txt")
                } else {
                    json!("word")
                };
                input.insert(name.clone(), value);
            }
            read(tool.name, &Value::Object(input).to_string()).unwrap();
        }
    }

    #[test]
    fn nothing_outside_the_list_gets_through() {
        for (name, input) in [
            ("run_command", r#"{"command":"format c:"}"#),
            ("open_app", r#"{"app":"C:\\Windows\\System32\\cmd.exe"}"#),
            ("open_app", r#"{"app":"ms-settings:about"}"#),
            ("open_app", r#"{"app":"Notepad","arguments":"x"}"#),
            ("open_app", r#"{"app":" "}"#),
            ("set_volume", r#"{"percent":101}"#),
            ("set_volume", r#"{"percent":-1}"#),
            ("start_timer", r#"{"minutes":0,"label":""}"#),
            ("power", r#"{"command":"format"}"#),
            ("recycle_file", r#"{"path":"C:\\"}"#),
            ("recycle_file", r#"{"path":"C:\\a\\..\\b"}"#),
            ("recycle_file", r#"{"path":"C:\\a\\*.txt"}"#),
            ("recycle_file", r#"{"path":"\\\\server\\a.txt"}"#),
            ("recycle_file", r#"{"path":"Ўзбек.txt"}"#),
            ("weather", "not json"),
        ] {
            assert!(read(name, input).is_err(), "{name} {input}");
        }
    }

    #[test]
    fn serious_actions_always_ask_and_everything_asks_after_outside_text() {
        let mut gate = Gate::default();
        let volume = Action::SetVolume { percent: 20 };
        let power = Action::Power {
            command: Power::Shutdown,
        };
        let copy = Action::ReadClipboard {};
        assert_eq!(gate.asks(&volume), None);
        assert_eq!(gate.asks(&power), Some(Reason::Serious));
        gate.done(&power);
        assert_eq!(gate.asks(&power), Some(Reason::Serious));
        assert_eq!(gate.asks(&copy), Some(Reason::LeavesThePc));
        gate.done(&copy);
        assert_eq!(gate.asks(&volume), Some(Reason::AfterOutsideText));
        assert_eq!(gate.asks(&power), Some(Reason::Serious));
        assert_eq!(gate.asks(&Action::Weather {}), None);
    }
}
