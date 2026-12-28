//! Claude, through Anthropic's Messages API with the user's own API key.
//! <https://platform.claude.com/docs/en/build-with-claude/streaming>

use serde_json::{Value, json};

use crate::{
    Assistant, Call, Fault, Finish, Model, Progress, Reply, Request, Service, Spent, Stop, Turn,
    keys::Key,
    wire::{End, Wire},
};

const ADDRESS: &str = "https://api.anthropic.com/v1";
/// This version refuses `temperature` and the like: none is sent.
const VERSION: &str = "2026-10-21";

pub struct Claude {
    wire: Wire,
    address: String,
    key: Key,
}

impl Claude {
    pub fn new(key: Key) -> Result<Self, Fault> {
        Self::build(ADDRESS, key, false)
    }

    #[cfg(test)]
    pub(crate) fn at(address: &str, key: Key) -> Result<Self, Fault> {
        Self::build(address, key, true)
    }

    fn build(address: &str, key: Key, local: bool) -> Result<Self, Fault> {
        if key.is_empty() {
            return Err(Fault::BadKey);
        }
        Ok(Self {
            wire: Wire::new(local, key.reveal())?,
            address: address.to_owned(),
            key,
        })
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .header("anthropic-version", VERSION)
            .bearer_auth(self.key.reveal())
    }
}

impl Assistant for Claude {
    fn service(&self) -> Service {
        Service::Claude
    }

    fn models(&self, stop: &Stop) -> Result<Vec<Model>, Fault> {
        let request = self
            .wire
            .get(&format!("{}/models?limit=1000", self.address));
        let list = self.wire.fetch(self.signed(request), stop)?;
        // Newest first already.
        Ok(list["data"]
            .as_array()
            .ok_or(Fault::NotFound)?
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str()?.to_owned();
                Some(Model {
                    name: model["display_name"].as_str().unwrap_or(&id).to_owned(),
                    longest_answer: model["max_tokens"]
                        .as_u64()
                        .and_then(|most| u32::try_from(most).ok())
                        .filter(|most| *most > 0),
                    id,
                })
            })
            .collect())
    }

    fn answer(
        &self,
        request: &Request<'_>,
        stop: &Stop,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Reply, Fault> {
        let body = serde_json::to_vec(&body(request)).map_err(|_| Fault::BadAddress)?;
        let send = self
            .signed(self.wire.post(&format!("{}/messages", self.address)))
            .header("content-type", "application/json")
            .body(body);
        let mut reading = Reading::default();
        let progress = std::cell::RefCell::new(progress);
        let end = self.wire.stream(
            send,
            stop,
            || (progress.borrow_mut())(Progress::Accepted),
            |data| {
                let Ok(event) = serde_json::from_str::<Value>(data) else {
                    return Ok(false);
                };
                if event["type"] == "error" {
                    return Err(self.wire.error(&event["error"]));
                }
                Ok(reading.take(&event, &mut **progress.borrow_mut()))
            },
        );
        match end {
            Ok(()) if reading.over => Ok(reading.reply()),
            // Closed without its last event: the answer is not whole.
            Ok(()) => Err(Fault::BrokeOff),
            Err(End::Stopped) => Ok(reading.stopped()),
            Err(End::Failed(fault)) => Err(fault),
        }
    }
}

fn body(request: &Request<'_>) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.longest_answer,
        "stream": true,
        "messages": request.turns.iter().filter_map(message).collect::<Vec<_>>(),
    });
    if !request.system.is_empty() {
        body["system"] = json!(request.system);
    }
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.about,
                    "input_schema": tool.schema,
                })
            })
            .collect();
    }
    body
}

fn message(turn: &Turn) -> Option<Value> {
    Some(match turn {
        Turn::User(text) => json!({ "role": "user", "content": text }),
        Turn::Assistant { blocks, .. } if !blocks.is_empty() => {
            json!({ "role": "assistant", "content": blocks })
        }
        // Empty text is refused.
        Turn::Assistant { text, .. } if text.trim().is_empty() => return None,
        Turn::Assistant { text, .. } => json!({ "role": "assistant", "content": text }),
        Turn::Results(results) => json!({
            "role": "user",
            "content": results
                .iter()
                .map(|result| json!({
                    "type": "tool_result",
                    "tool_use_id": result.call,
                    "content": result.text,
                    "is_error": result.failed,
                }))
                .collect::<Vec<_>>(),
        }),
    })
}

/// An answer being put together. Events and pieces not known here are passed
/// over: new ones may be added.
#[derive(Default)]
struct Reading {
    blocks: Vec<Value>,
    /// The words of the call that is arriving.
    input: String,
    calls: Vec<Call>,
    text: String,
    finish: Option<Finish>,
    spent: Spent,
    over: bool,
}

impl Reading {
    /// Whether that was the last event.
    fn take(&mut self, event: &Value, progress: &mut dyn FnMut(Progress)) -> bool {
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => self.usage(&event["message"]["usage"]),
            "content_block_start" => {
                let block = event["content_block"].clone();
                self.input.clear();
                if block["type"] == "tool_use" {
                    progress(Progress::Preparing(string(&block["name"])));
                } else if let Some(text) = block["text"].as_str().filter(|text| !text.is_empty()) {
                    self.text.push_str(text);
                    progress(Progress::Text(text.to_owned()));
                }
                self.blocks.push(block);
            }
            "content_block_delta" => self.add(&event["delta"], progress),
            "content_block_stop" => self.close(),
            "message_delta" => {
                self.usage(&event["usage"]);
                self.finish = match event["delta"]["stop_reason"].as_str() {
                    Some("tool_use") => Some(Finish::Calls),
                    Some("max_tokens" | "model_context_window_exceeded") => Some(Finish::Cut),
                    Some("refusal") => Some(Finish::Declined),
                    Some(_) => Some(Finish::Complete),
                    None => self.finish,
                };
            }
            "message_stop" => self.over = true,
            _ => {}
        }
        self.over
    }

    fn add(&mut self, delta: &Value, progress: &mut dyn FnMut(Progress)) {
        let Some(block) = self.blocks.last_mut() else {
            return;
        };
        let mut append = |field: &str| {
            let more = delta[field].as_str().unwrap_or_default();
            let whole = format!("{}{more}", block[field].as_str().unwrap_or_default());
            block[field] = Value::String(whole);
            more.to_owned()
        };
        match delta["type"].as_str().unwrap_or_default() {
            "text_delta" => {
                let more = append("text");
                self.text.push_str(&more);
                progress(Progress::Text(more));
            }
            // Kept only to be sent back as they came.
            "thinking_delta" => drop(append("thinking")),
            "signature_delta" => drop(append("signature")),
            "input_json_delta" => self
                .input
                .push_str(delta["partial_json"].as_str().unwrap_or_default()),
            _ => {}
        }
    }

    fn close(&mut self) {
        let input = std::mem::take(&mut self.input);
        let Some(block) = self.blocks.last_mut() else {
            return;
        };
        if block["type"] == "tool_use" {
            // An action without details sends none.
            let input = if input.trim().is_empty() {
                "{}".to_owned()
            } else {
                input
            };
            block["input"] = serde_json::from_str(&input)
                .ok()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            self.calls.push(Call {
                id: string(&block["id"]),
                name: string(&block["name"]),
                input,
            });
        }
    }

    /// The counts are running totals, so each replaces the one before.
    fn usage(&mut self, usage: &Value) {
        let count = |name: &str| usage[name].as_u64();
        if let Some(input) = count("input_tokens") {
            self.spent.input = input
                + count("cache_creation_input_tokens").unwrap_or(0)
                + count("cache_read_input_tokens").unwrap_or(0);
        }
        if let Some(output) = count("output_tokens") {
            self.spent.output = output;
        }
    }

    fn reply(mut self) -> Reply {
        let finish = self.finish.unwrap_or(Finish::Complete);
        if finish == Finish::Calls {
            self.blocks
                .retain(|block| block["type"] != "text" || block["text"] != "");
        } else {
            // A cut answer may end inside a call, which must not be done.
            self.calls.clear();
            self.blocks.clear();
        }
        Reply {
            text: self.text,
            calls: self.calls,
            blocks: self.blocks,
            finish,
            spent: self.spent,
        }
    }

    fn stopped(self) -> Reply {
        let spent = self.spent.at_least(&self.text);
        Reply {
            text: self.text,
            calls: Vec::new(),
            blocks: Vec::new(),
            finish: Finish::Stopped,
            spent,
        }
    }
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
