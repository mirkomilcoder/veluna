//! OpenAI, and every server that speaks its chat format: Ollama, LM Studio
//! and others. <https://platform.openai.com/docs/api-reference/chat>

use serde_json::{Value, json};

use crate::{
    Assistant, Call, Fault, Finish, Model, Progress, Reply, Request, Service, Spent, Stop, Turn,
    address::Address,
    keys::Key,
    wire::{End, Wire},
};

const ADDRESS: &str = "https://api.openai.com/v1";
/// OpenAI's list also has models that do not chat, and does not say which.
const NOT_CHAT: [&str; 10] = [
    "embedding",
    "whisper",
    "tts",
    "dall-e",
    "image",
    "audio",
    "realtime",
    "moderation",
    "transcribe",
    "sora",
];
/// Calls of one answer; a server that sends a higher place is not believed.
const MOST_CALLS: usize = 32;

pub struct OpenAi {
    wire: Wire,
    address: Address,
    key: Key,
    service: Service,
}

impl OpenAi {
    pub fn new(key: Key) -> Result<Self, Fault> {
        if key.is_empty() {
            return Err(Fault::BadKey);
        }
        Self::build(ADDRESS, key, Service::OpenAi)
    }

    /// Another server. Those on this PC usually want no key.
    pub fn at(address: &str, key: Key) -> Result<Self, Fault> {
        Self::build(address, key, Service::Other)
    }

    fn build(address: &str, key: Key, service: Service) -> Result<Self, Fault> {
        let address = Address::read(address)?;
        Ok(Self {
            wire: Wire::new(address.on_this_pc, key.reveal())?,
            address,
            key,
            service,
        })
    }

    fn signed(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.key.is_empty() {
            request
        } else {
            request.bearer_auth(self.key.reveal())
        }
    }

    fn body(&self, request: &Request<'_>) -> Value {
        let mut messages = Vec::new();
        if !request.system.is_empty() {
            messages.push(json!({ "role": "system", "content": request.system }));
        }
        for turn in request.turns {
            add_messages(turn, &mut messages);
        }
        let limit = match self.service {
            Service::OpenAi => "max_completion_tokens",
            _ => "max_tokens",
        };
        let mut body = json!({
            "model": request.model,
            limit: request.longest_answer,
            "stream": true,
            "stream_options": { "include_usage": true },
            "messages": messages,
        });
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|tool| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": tool.name,
                            "description": tool.about,
                            "parameters": tool.schema,
                        },
                    })
                })
                .collect();
        }
        body
    }
}

impl Assistant for OpenAi {
    fn service(&self) -> Service {
        self.service
    }

    fn models(&self, stop: &Stop) -> Result<Vec<Model>, Fault> {
        let request = self.wire.get(&self.address.join("models"));
        let list = self.wire.fetch(self.signed(request), stop)?;
        let mut models: Vec<(u64, Model)> = list["data"]
            .as_array()
            .ok_or(Fault::NotFound)?
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str()?.to_owned();
                let created = model["created"].as_u64().unwrap_or(0);
                Some((
                    created,
                    Model {
                        name: id.clone(),
                        id,
                        longest_answer: None,
                    },
                ))
            })
            .filter(|(_, model)| {
                self.service != Service::OpenAi
                    || !NOT_CHAT.iter().any(|word| model.id.contains(word))
            })
            .collect();
        models.sort_by_key(|(created, _)| std::cmp::Reverse(*created));
        Ok(models.into_iter().map(|(_, model)| model).collect())
    }

    fn answer(
        &self,
        request: &Request<'_>,
        stop: &Stop,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Reply, Fault> {
        let body = serde_json::to_vec(&self.body(request)).map_err(|_| Fault::BadAddress)?;
        let send = self
            .signed(self.wire.post(&self.address.join("chat/completions")))
            .header("content-type", "application/json")
            .body(body);
        let mut reading = Reading::default();
        let progress = std::cell::RefCell::new(progress);
        let end = self.wire.stream(
            send,
            stop,
            || (progress.borrow_mut())(Progress::Accepted),
            |data| {
                if data.trim() == "[DONE]" {
                    return Ok(true);
                }
                let Ok(event) = serde_json::from_str::<Value>(data) else {
                    return Ok(false);
                };
                if !event["error"].is_null() {
                    return Err(self.wire.error(&event["error"]));
                }
                reading.take(&event, &mut **progress.borrow_mut());
                Ok(false)
            },
        );
        match end {
            // Some servers close without `[DONE]`, but all say why they end.
            Ok(()) if reading.finish.is_some() => Ok(reading.reply()),
            Ok(()) => Err(Fault::BrokeOff),
            Err(End::Stopped) => Ok(reading.stopped()),
            Err(End::Failed(fault)) => Err(fault),
        }
    }
}

fn add_messages(turn: &Turn, messages: &mut Vec<Value>) {
    match turn {
        Turn::User(text) => messages.push(json!({ "role": "user", "content": text })),
        Turn::Assistant { text, calls, .. } => {
            if text.is_empty() && calls.is_empty() {
                return;
            }
            let mut message = json!({ "role": "assistant", "content": text });
            if !calls.is_empty() {
                message["tool_calls"] = calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": { "name": call.name, "arguments": call.input },
                        })
                    })
                    .collect();
            }
            messages.push(message);
        }
        Turn::Results(results) => messages.extend(results.iter().map(
            |result| json!({ "role": "tool", "tool_call_id": result.call, "content": result.text }),
        )),
    }
}

#[derive(Default)]
struct Reading {
    text: String,
    calls: Vec<Call>,
    finish: Option<Finish>,
    spent: Spent,
}

impl Reading {
    fn take(&mut self, event: &Value, progress: &mut dyn FnMut(Progress)) {
        // The last piece carries the count, with no choice in it.
        let usage = &event["usage"];
        if let Some(input) = usage["prompt_tokens"].as_u64() {
            self.spent.input = input;
            self.spent.output = usage["completion_tokens"].as_u64().unwrap_or(0);
        }
        let choice = &event["choices"][0];
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str().filter(|text| !text.is_empty()) {
            self.text.push_str(text);
            progress(Progress::Text(text.to_owned()));
        }
        for piece in delta["tool_calls"].as_array().into_iter().flatten() {
            self.add_call(piece, progress);
        }
        match choice["finish_reason"].as_str() {
            Some("length") => self.finish = Some(Finish::Cut),
            Some("content_filter") => self.finish = Some(Finish::Declined),
            Some(_) => self.finish = Some(Finish::Complete),
            None => {}
        }
    }

    fn add_call(&mut self, piece: &Value, progress: &mut dyn FnMut(Progress)) {
        // Ollama has sent whole calls without a place: each is a new one.
        let place = piece["index"]
            .as_u64()
            .map_or(self.calls.len(), |place| place as usize);
        if place >= MOST_CALLS {
            return;
        }
        while self.calls.len() <= place {
            let id = format!("call_{}", self.calls.len());
            self.calls.push(Call {
                id,
                name: String::new(),
                input: String::new(),
            });
        }
        let call = &mut self.calls[place];
        if let Some(id) = piece["id"].as_str().filter(|id| !id.is_empty()) {
            call.id = id.to_owned();
        }
        if let Some(name) = piece["function"]["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            && call.name.is_empty()
        {
            call.name = name.to_owned();
            progress(Progress::Preparing(call.name.clone()));
        }
        if let Some(more) = piece["function"]["arguments"].as_str() {
            call.input.push_str(more);
        }
    }

    fn reply(mut self) -> Reply {
        let mut finish = self.finish.unwrap_or(Finish::Complete);
        self.calls.retain(|call| !call.name.is_empty());
        // Some servers say "stop" even when they ask for an action.
        if finish != Finish::Complete {
            self.calls.clear();
        } else if !self.calls.is_empty() {
            finish = Finish::Calls;
        }
        for call in &mut self.calls {
            if call.input.trim().is_empty() {
                call.input = "{}".to_owned();
            }
        }
        // A server that does not count still has a use to show.
        let spent = self.spent.at_least(&self.text);
        Reply {
            text: self.text,
            calls: self.calls,
            blocks: Vec::new(),
            finish,
            spent,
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
