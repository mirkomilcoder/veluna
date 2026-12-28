//! A service of the user's own: Chat Completions, which most services and
//! local models speak, or Anthropic's Messages. Answers come as they are
//! written (server-sent events).

use std::{
    io::{BufRead, BufReader, Read},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    StatusCode, Url,
    blocking::{Client, RequestBuilder, Response},
    redirect::Policy,
};
use serde_json::{Value, json};
use veluna_config::{ApiFormat, Config};

use super::{Audience, Line, Problem, Told, key};

type Trouble = (Problem, String);

pub fn ready(config: &Config) -> bool {
    key::origin(&config.buddy_api_url).is_some() && !config.buddy_api_model.trim().is_empty()
}

fn local(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    )
}

/// `path` under the address the user gave, whatever slash it ends in.
fn endpoint(config: &Config, path: &str) -> Result<Url, Trouble> {
    let base = config.buddy_api_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err((Problem::Setup, String::new()));
    }
    // Anthropic's address is given with and without its version.
    let base = match config.buddy_api_format {
        ApiFormat::Anthropic => format!("{}/v1", base.trim_end_matches("/v1")),
        ApiFormat::Openai => base.to_owned(),
    };
    Url::parse(&format!("{base}/{path}"))
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some())
        .ok_or_else(|| (Problem::Setup, config.buddy_api_url.clone()))
}

fn client(within: Option<Duration>) -> Result<Client, Trouble> {
    Client::builder()
        .connect_timeout(Duration::from_secs(15))
        // An answer takes as long as it takes.
        .timeout(within)
        // A key never follows to another address.
        .redirect(Policy::none())
        .build()
        .map_err(|error| (Problem::Other, error.to_string()))
}

fn signed(config: &Config, url: &Url, request: RequestBuilder) -> Result<RequestBuilder, Trouble> {
    let request = match config.buddy_api_format {
        ApiFormat::Anthropic => request.header("anthropic-version", "2023-06-01"),
        ApiFormat::Openai => request,
    };
    let Some(secret) = key::load(&config.buddy_api_url) else {
        return Ok(request);
    };
    if url.scheme() != "https" && !local(url) {
        return Err((
            Problem::Unsafe,
            url.host_str().unwrap_or_default().to_owned(),
        ));
    }
    Ok(match config.buddy_api_format {
        ApiFormat::Anthropic => request.header("x-api-key", secret),
        ApiFormat::Openai => request.bearer_auth(secret),
    })
}

fn sent(request: RequestBuilder) -> Result<Response, Trouble> {
    let response = request
        .send()
        .map_err(|error| (Problem::Network, error.without_url().to_string()))?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let mut body = Vec::new();
    let _ = response.take(16 * 1024).read_to_end(&mut body);
    let problem = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Problem::Key,
        _ => Problem::Other,
    };
    Err((problem, format!("{status}: {}", reason(&body))))
}

/// The words in an error's body, however the service wraps them.
fn reason(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let words = serde_json::from_str::<Value>(&text).ok().and_then(|value| {
        let value = value.get(0).unwrap_or(&value).clone();
        ["/error/message", "/message", "/error", "/detail"]
            .iter()
            .find_map(|at| value.pointer(at)?.as_str().map(str::to_owned))
    });
    words.unwrap_or_else(|| text.chars().take(300).collect())
}

pub fn models(config: &Config) -> Result<Vec<String>, Trouble> {
    let url = endpoint(config, "models")?;
    let request = client(Some(Duration::from_secs(20)))?.get(url.clone());
    let response = sent(signed(config, &url, request)?)?;
    let mut body = Vec::new();
    response
        .take(8 * 1024 * 1024)
        .read_to_end(&mut body)
        .map_err(|error| (Problem::Network, error.to_string()))?;
    let value: Value =
        serde_json::from_slice(&body).map_err(|error| (Problem::Other, error.to_string()))?;
    let mut names: Vec<String> = value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|model| model["id"].as_str())
        .map(|name| name.trim_start_matches("models/").to_owned())
        .collect();
    names.sort_unstable();
    names.dedup();
    Ok(names)
}

fn body(config: &Config, lines: &[Line]) -> Value {
    // The last exchanges, from a user's line on: some services want that.
    let start = lines.len().saturating_sub(40);
    let lines = &lines[start..];
    let first = lines
        .iter()
        .position(|line| line.role == "user")
        .unwrap_or(0);
    let messages: Vec<Value> = lines[first..]
        .iter()
        .map(|line| json!({ "role": line.role, "content": line.text }))
        .collect();
    let mut body = json!({
        "model": config.buddy_api_model.trim(),
        "messages": messages,
        "stream": true,
    });
    if config.buddy_api_format == ApiFormat::Anthropic {
        // It has no default; every current model allows this much.
        body["max_tokens"] = json!(8192);
    }
    body
}

/// What one event says: text, an error, or the end.
#[derive(Debug, PartialEq)]
enum Said {
    Text(String),
    Failed(String),
    End,
    Nothing,
}

fn said(format: ApiFormat, data: &str) -> Said {
    if data == "[DONE]" {
        return Said::End;
    }
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return Said::Nothing;
    };
    if value.get("error").is_some_and(|error| !error.is_null()) {
        return Said::Failed(reason(data.as_bytes()));
    }
    let text = match format {
        ApiFormat::Anthropic => match value["type"].as_str() {
            Some("message_stop") => return Said::End,
            _ => &value["delta"]["text"],
        },
        ApiFormat::Openai => &value["choices"][0]["delta"]["content"],
    };
    text.as_str()
        .filter(|text| !text.is_empty())
        .map_or(Said::Nothing, |text| Said::Text(text.to_owned()))
}

/// Asks on a thread of its own; it ends by itself once the user stops it.
pub fn ask(config: Config, lines: Vec<Line>, listener: Arc<dyn Audience>) {
    std::thread::spawn(move || {
        let result = stream(&config, &lines, &*listener);
        listener.finish(result.err());
    });
}

fn stream(config: &Config, lines: &[Line], listener: &dyn Audience) -> Result<(), Trouble> {
    if !ready(config) {
        return Err((Problem::Setup, String::new()));
    }
    let path = match config.buddy_api_format {
        ApiFormat::Anthropic => "messages",
        ApiFormat::Openai => "chat/completions",
    };
    let url = endpoint(config, path)?;
    let request = client(None)?
        .post(url.clone())
        .header("content-type", "application/json")
        .body(body(config, lines).to_string());
    let response = sent(signed(config, &url, request)?)?;
    let mut any = false;
    for line in BufReader::new(response).lines() {
        if !listener.current() {
            return Ok(());
        }
        let line = line.map_err(|error| (Problem::Network, error.to_string()))?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        match said(config.buddy_api_format, data.trim()) {
            Said::Text(text) => {
                any = true;
                listener.tell(Told::Text { text });
            }
            Said::Failed(detail) => return Err((Problem::Other, detail)),
            Said::End => return Ok(()),
            Said::Nothing => {}
        }
    }
    if any {
        Ok(())
    } else {
        Err((Problem::Other, "no answer came".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(format: ApiFormat, url: &str) -> Config {
        Config {
            buddy_api_format: format,
            buddy_api_url: url.into(),
            buddy_api_model: "m".into(),
            ..Config::default()
        }
    }

    #[test]
    fn each_kind_of_service_is_understood() {
        let openai = r#"{"choices":[{"delta":{"content":"Sal"}}]}"#;
        assert_eq!(said(ApiFormat::Openai, openai), Said::Text("Sal".into()));
        assert_eq!(said(ApiFormat::Openai, "[DONE]"), Said::End);
        let anthropic =
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"om"}}"#;
        assert_eq!(
            said(ApiFormat::Anthropic, anthropic),
            Said::Text("om".into())
        );
        assert_eq!(
            said(ApiFormat::Anthropic, r#"{"type":"message_stop"}"#),
            Said::End
        );
        let error = r#"{"type":"error","error":{"message":"Overloaded"}}"#;
        assert_eq!(
            said(ApiFormat::Anthropic, error),
            Said::Failed("Overloaded".into())
        );
        assert_eq!(said(ApiFormat::Openai, ": ping"), Said::Nothing);
    }

    #[test]
    fn addresses_are_joined_whatever_way_they_are_written() -> Result<(), Trouble> {
        for url in ["https://api.anthropic.com", "https://api.anthropic.com/v1/"] {
            assert_eq!(
                endpoint(&config(ApiFormat::Anthropic, url), "messages")?.as_str(),
                "https://api.anthropic.com/v1/messages"
            );
        }
        assert_eq!(
            endpoint(
                &config(ApiFormat::Openai, "http://localhost:11434/v1/"),
                "models"
            )?
            .as_str(),
            "http://localhost:11434/v1/models"
        );
        assert!(endpoint(&config(ApiFormat::Openai, "file:///c:/x"), "models").is_err());
        Ok(())
    }

    #[test]
    fn a_conversation_starts_with_the_user() {
        let line = |role: &str| Line {
            role: role.into(),
            text: role.into(),
        };
        let lines = [
            line("assistant"),
            line("user"),
            line("assistant"),
            line("user"),
        ];
        let body = body(&config(ApiFormat::Anthropic, "https://x.y"), &lines);
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"].as_array().map(Vec::len), Some(3));
        assert!(body["max_tokens"].is_number());
    }
}
