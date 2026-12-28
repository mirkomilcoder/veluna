//! Whole conversations against a made-up service on this PC: no real key and
//! no internet.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    Assistant, Claude, Fault, Finish, Ledger, OpenAi, Progress, Service, Spent, Stop, Turn,
    actions::{Action, Reason},
    chat::{Answer, Chat, Desk, Done},
    keys::Key,
};

const KEY: &str = "sk-test-0123456789";

struct Asked {
    /// The request line and the headers, in small letters.
    head: String,
    body: Value,
}

enum Say {
    Status(u16, &'static str, String),
    /// Events, each sent on its own.
    Events(Vec<String>),
    /// Events, then silence with the connection open.
    Hang(Vec<String>),
    /// Events, then the connection closes in the middle.
    Break(Vec<String>),
}

/// Answers one connection after another, and tells what each asked. The
/// second channel hears when the client leaves a silent answer.
fn service(answers: Vec<Say>) -> (String, Receiver<Asked>, Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (tell, asked) = mpsc::channel();
    let (tell_left, left) = mpsc::channel();
    thread::spawn(move || {
        for say in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = tell.send(read(&stream));
            match say {
                Say::Status(status, header, body) => {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\n{header}connection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
                Say::Events(events) => {
                    start(&mut stream, &events);
                    let _ = stream.write_all(b"0\r\n\r\n");
                }
                Say::Break(events) => start(&mut stream, &events),
                Say::Hang(events) => {
                    start(&mut stream, &events);
                    // Ends when the client closes.
                    let _ = stream.read(&mut [0; 16]);
                    let _ = tell_left.send(());
                }
            }
        }
    });
    (address, asked, left)
}

fn start(stream: &mut TcpStream, events: &[String]) {
    let _ = stream.write_all(
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n",
    );
    for event in events {
        let text = format!("data: {event}\n\n");
        let _ = write!(stream, "{:x}\r\n{text}\r\n", text.len());
        let _ = stream.flush();
    }
}

fn read(stream: &TcpStream) -> Asked {
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        let line = line.to_lowercase();
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        head.push_str(&line);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    Asked {
        head,
        body: serde_json::from_slice(&body).unwrap_or_default(),
    }
}

fn claude(address: &str) -> Claude {
    Claude::at(address, Key::new(KEY)).unwrap()
}

fn claude_text(words: &[&str], reason: &str) -> Vec<String> {
    let mut events = vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":25,"cache_read_input_tokens":5,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"ping"}),
    ];
    events.extend(words.iter().map(
        |word| json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":word}}),
    ));
    events.extend([
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"something_new"}),
        json!({"type":"message_delta","delta":{"stop_reason":reason},"usage":{"output_tokens":15}}),
        json!({"type":"message_stop"}),
    ]);
    events.iter().map(Value::to_string).collect()
}

/// An answer that thinks, says a word, and asks for actions.
fn claude_calls(calls: &[(&str, &str, &str)]) -> Vec<String> {
    let mut events = vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hm"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"abc"}}),
        json!({"type":"content_block_stop","index":0}),
    ];
    for (place, (id, name, input)) in calls.iter().enumerate() {
        let index = place + 1;
        events.push(json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}));
        let (a, b) = input.split_at(input.len() / 2);
        for half in [a, b] {
            events.push(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":half}}));
        }
        events.push(json!({"type":"content_block_stop","index":index}));
    }
    events.push(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":20}}));
    events.push(json!({"type":"message_stop"}));
    events.iter().map(Value::to_string).collect()
}

/// A screen that keeps what it is told, and answers as it was set to.
#[derive(Default)]
struct Screen {
    text: String,
    asked: Vec<Reason>,
    did: Vec<Action>,
    yes: bool,
    /// Stops when this many letters have arrived.
    stop_at: Option<(usize, Stop)>,
}

impl Desk for Screen {
    fn progress(&mut self, progress: Progress) {
        if let Progress::Text(text) = progress {
            self.text.push_str(&text);
        }
        if let Some((letters, stop)) = &self.stop_at
            && self.text.len() >= *letters
        {
            stop.stop();
        }
    }

    fn allows(&mut self, _: &Action, reason: Reason, _: &Stop) -> bool {
        self.asked.push(reason);
        self.yes
    }

    fn perform(&mut self, action: &Action) -> Result<Done, String> {
        self.did.push(action.clone());
        let undo =
            matches!(action, Action::SetVolume { .. }).then_some(Action::SetVolume { percent: 70 });
        Ok(Done {
            text: "ok".into(),
            undo,
        })
    }
}

fn ledger(limit: Option<u64>) -> Ledger {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "veluna-chat-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(name).join("usage.json");
    let _ = std::fs::remove_file(&path);
    Ledger::new(path, limit)
}

fn answer(
    chat: &mut Chat,
    assistant: &dyn Assistant,
    ledger: &Ledger,
    screen: &mut Screen,
    stop: &Stop,
) -> Result<Answer, Fault> {
    chat.answer(assistant, ("the-model", 1000), ledger, screen, stop)
}

fn asking(question: &str) -> Chat {
    let mut chat = Chat::new("You help.".into());
    chat.ask(question.into());
    chat
}

#[test]
fn claude_answers_as_it_writes() {
    let (address, asked, _) = service(vec![Say::Events(claude_text(
        &["Sal", "om 🦀"],
        "end_turn",
    ))]);
    let (mut chat, mut screen, ledger) = (asking("Salom"), Screen::default(), ledger(None));
    let got = answer(
        &mut chat,
        &claude(&address),
        &ledger,
        &mut screen,
        &Stop::default(),
    );
    assert_eq!(got.unwrap().finish, Finish::Complete);
    assert_eq!(screen.text, "Salom 🦀");
    // The running totals replace each other; cached input counts too.
    assert_eq!(
        ledger.spent(Service::Claude),
        Spent {
            input: 30,
            output: 15
        }
    );
    let asked = asked.recv().unwrap();
    assert!(asked.head.starts_with("post /messages "));
    assert!(asked.head.contains("anthropic-version: 2026-10-21"));
    assert!(asked.head.contains(&format!("authorization: bearer {KEY}")));
    assert_eq!(asked.body["system"], "You help.");
    assert_eq!(
        asked.body["messages"],
        json!([{"role":"user","content":"Salom"}])
    );
    // This version of the API refuses it.
    assert!(asked.body.get("temperature").is_none());
}

#[test]
fn an_action_is_done_and_its_result_goes_back() {
    let (address, asked, _) = service(vec![
        Say::Events(claude_calls(&[("t1", "set_volume", r#"{"percent":20}"#)])),
        Say::Events(claude_text(&["Tayyor"], "end_turn")),
    ]);
    let (mut chat, mut screen) = (asking("Ovozni 20 qil"), Screen::default());
    let got = answer(
        &mut chat,
        &claude(&address),
        &ledger(None),
        &mut screen,
        &Stop::default(),
    )
    .unwrap();
    assert_eq!(screen.did, [Action::SetVolume { percent: 20 }]);
    assert!(screen.asked.is_empty());
    assert_eq!(got.done[0].1.undo, Some(Action::SetVolume { percent: 70 }));
    asked.recv().unwrap();
    let messages = &asked.recv().unwrap().body["messages"];
    // Claude's own turn goes back unchanged, thinking and all.
    assert_eq!(
        messages[1]["content"],
        json!([
            {"type":"thinking","thinking":"hm","signature":"abc"},
            {"type":"tool_use","id":"t1","name":"set_volume","input":{"percent":20}},
        ])
    );
    assert_eq!(
        messages[2]["content"],
        json!([{"type":"tool_result","tool_use_id":"t1","content":"ok","is_error":false}])
    );
}

#[test]
fn a_no_is_kept_and_unknown_actions_are_refused() {
    let (address, asked, _) = service(vec![
        Say::Events(claude_calls(&[
            ("t1", "power", r#"{"command":"shutdown"}"#),
            ("t2", "run_command", r#"{"command":"del *"}"#),
        ])),
        Say::Events(claude_text(&["Mayli"], "end_turn")),
    ]);
    let (mut chat, mut screen) = (asking("O'chir"), Screen::default());
    answer(
        &mut chat,
        &claude(&address),
        &ledger(None),
        &mut screen,
        &Stop::default(),
    )
    .unwrap();
    assert_eq!(screen.asked, [Reason::Serious]);
    assert!(screen.did.is_empty());
    asked.recv().unwrap();
    let results = &asked.recv().unwrap().body["messages"][2]["content"];
    assert_eq!(results.as_array().unwrap().len(), 2);
    assert_eq!(results[0]["is_error"], true);
    assert_eq!(results[1]["is_error"], true);
}

#[test]
fn copied_text_cannot_give_orders_by_itself() {
    let (address, _asked, _) = service(vec![
        Say::Events(claude_calls(&[("t1", "read_clipboard", "")])),
        Say::Events(claude_calls(&[("t2", "set_volume", r#"{"percent":100}"#)])),
        Say::Events(claude_text(&["…"], "end_turn")),
    ]);
    let (mut chat, mut screen) = (
        asking("Nusxani qisqartir"),
        Screen {
            yes: true,
            ..Screen::default()
        },
    );
    answer(
        &mut chat,
        &claude(&address),
        &ledger(None),
        &mut screen,
        &Stop::default(),
    )
    .unwrap();
    assert_eq!(
        screen.asked,
        [Reason::LeavesThePc, Reason::AfterOutsideText]
    );
}

#[test]
fn a_stop_is_immediate_keeps_the_text_and_closes_the_connection() {
    let mut events = claude_text(&["Bir ", "ikki "], "end_turn");
    events.truncate(5);
    let (address, _asked, left) = service(vec![
        Say::Hang(events),
        Say::Events(claude_text(&["Yana"], "end_turn")),
    ]);
    let (mut chat, stop) = (asking("Sana"), Stop::default());
    let mut screen = Screen {
        stop_at: Some((9, stop.clone())),
        ..Screen::default()
    };
    let ledger = ledger(None);
    let began = Instant::now();
    let got = answer(&mut chat, &claude(&address), &ledger, &mut screen, &stop).unwrap();
    assert_eq!(got.finish, Finish::Stopped);
    assert!(began.elapsed() < Duration::from_secs(2));
    left.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(&chat.turns[1], Turn::Assistant { text, .. } if text == "Bir ikki "));
    assert!(ledger.spent(Service::Claude).output >= 2);
    // The conversation goes on from there.
    chat.ask("Davom et".into());
    answer(
        &mut chat,
        &claude(&address),
        &ledger,
        &mut screen,
        &Stop::default(),
    )
    .unwrap();
    assert!(screen.text.ends_with("Yana"));
}

#[test]
fn a_stop_from_another_thread_ends_a_silent_wait() {
    let (address, _asked, _) = service(vec![Say::Hang(Vec::new())]);
    let (mut chat, stop) = (asking("?"), Stop::default());
    let other = stop.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        other.stop();
    });
    let began = Instant::now();
    let got = answer(
        &mut chat,
        &claude(&address),
        &ledger(None),
        &mut Screen::default(),
        &stop,
    );
    assert_eq!(got.unwrap().finish, Finish::Stopped);
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[test]
fn each_failure_is_told_apart() {
    let error =
        |kind: &str| json!({"type":"error","error":{"type":kind,"message":"m"}}).to_string();
    let cases = [
        (401, "", error("authentication_error"), Fault::BadKey),
        (402, "", error("billing_error"), Fault::NoCredit),
        (403, "", error("permission_error"), Fault::NotAllowed),
        (404, "", error("not_found_error"), Fault::NotFound),
        (413, "", error("request_too_large"), Fault::TooLong),
        (429, "retry-after: 7\r\n", error("rate_limit_error"),
            Fault::TooMany { wait: Some(Duration::from_secs(7)) }),
        (429, "", json!({"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"}}}).to_string(),
            Fault::NoCredit),
        (429, "", json!({"error":{"type":"insufficient_quota","code":"insufficient_quota"}}).to_string(),
            Fault::NoCredit),
        (529, "", error("overloaded_error"), Fault::Busy),
        (503, "", "<html>".into(), Fault::Busy),
        (302, "location: http://127.0.0.1:1/\r\n", String::new(), Fault::NotFound),
        (400, "", json!({"error":{"type":"invalid_request_error","message":format!("bad {KEY}")}}).to_string(),
            Fault::Refused("bad …".into())),
    ];
    for (status, header, body, fault) in cases {
        let (address, _asked, _) = service(vec![Say::Status(status, header, body)]);
        let mut chat = asking("?");
        let got = answer(
            &mut chat,
            &claude(&address),
            &ledger(None),
            &mut Screen::default(),
            &Stop::default(),
        );
        assert_eq!(got, Err(fault), "{status}");
        // As it was: "Try again" asks the same.
        assert_eq!(chat.turns.len(), 1);
    }
}

#[test]
fn an_answer_that_breaks_off_is_not_taken_for_whole() {
    let mut half = claude_text(&["Yar"], "end_turn");
    half.truncate(4);
    let busy = json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}});
    let mut failing = half.clone();
    failing.push(busy.to_string());
    for (say, fault) in [
        (Say::Break(half.clone()), Fault::BrokeOff),
        (Say::Events(half), Fault::BrokeOff),
        (Say::Events(failing), Fault::Busy),
    ] {
        let (address, _asked, _) = service(vec![say]);
        let got = answer(
            &mut asking("?"),
            &claude(&address),
            &ledger(None),
            &mut Screen::default(),
            &Stop::default(),
        );
        assert_eq!(got, Err(fault));
    }
}

#[test]
fn a_server_that_is_off_and_a_full_month_are_told_apart() {
    // A free port: nothing listens there any more.
    let address = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    let off = OpenAi::at(&address, Key::default()).unwrap();
    assert_eq!(off.models(&Stop::default()), Err(Fault::LocalServerOff));
    let got = answer(
        &mut asking("?"),
        &off,
        &ledger(Some(0)),
        &mut Screen::default(),
        &Stop::default(),
    );
    assert_eq!(got, Err(Fault::MonthlyLimit));
}

#[test]
fn a_cut_answer_never_runs_its_half_call() {
    let mut events = claude_calls(&[("t1", "set_volume", r#"{"percent":20}"#)]);
    let last = events.len() - 2;
    events[last] =
        json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{}}).to_string();
    let (address, _asked, _) = service(vec![Say::Events(events)]);
    let mut screen = Screen::default();
    let got = answer(
        &mut asking("?"),
        &claude(&address),
        &ledger(None),
        &mut screen,
        &Stop::default(),
    );
    assert_eq!(got.unwrap().finish, Finish::Cut);
    assert!(screen.did.is_empty());
}

#[test]
fn a_model_going_in_circles_is_ended() {
    let again = || Say::Events(claude_calls(&[("t", "weather", "{}")]));
    let (address, _asked, _) = service((0..9).map(|_| again()).collect());
    let mut screen = Screen::default();
    let got = answer(
        &mut asking("?"),
        &claude(&address),
        &ledger(None),
        &mut screen,
        &Stop::default(),
    );
    assert_eq!(got.unwrap().finish, Finish::Cut);
    assert_eq!(screen.did.len(), 8);
}

#[test]
fn an_openai_style_server_streams_text_calls_and_counts() {
    let piece = |delta: Value, finish: Value| {
        json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}],"usage":null})
            .to_string()
    };
    let (address, asked, _) = service(vec![
        Say::Events(vec![
            piece(json!({"role":"assistant","content":""}), Value::Null),
            piece(
                json!({"tool_calls":[{"index":0,"id":"c1","function":{"name":"set_volume","arguments":""}}]}),
                Value::Null,
            ),
            piece(
                json!({"tool_calls":[{"index":0,"function":{"arguments":"{\"percent\""}}]}),
                Value::Null,
            ),
            piece(
                json!({"tool_calls":[{"index":0,"function":{"arguments":":5}"}}]}),
                Value::Null,
            ),
            piece(json!({}), json!("tool_calls")),
            json!({"choices":[],"usage":{"prompt_tokens":40,"completion_tokens":9}}).to_string(),
            "[DONE]".into(),
        ]),
        // Closes without `[DONE]` and without a count.
        Say::Events(vec![
            piece(json!({"content":"Tayyor!!"}), Value::Null),
            piece(json!({}), json!("stop")),
        ]),
    ]);
    let local = OpenAi::at(&address, Key::default()).unwrap();
    let (mut chat, mut screen, ledger) = (asking("5 qil"), Screen::default(), ledger(None));
    let got = answer(&mut chat, &local, &ledger, &mut screen, &Stop::default());
    assert_eq!(got.unwrap().finish, Finish::Complete);
    assert_eq!(screen.did, [Action::SetVolume { percent: 5 }]);
    assert_eq!(
        ledger.spent(Service::Other),
        Spent {
            input: 40,
            output: 11
        }
    );
    let first = asked.recv().unwrap();
    assert!(first.head.starts_with("post /v1/chat/completions "));
    assert!(!first.head.contains("authorization"));
    assert_eq!(first.body["messages"][0]["role"], "system");
    let messages = &asked.recv().unwrap().body["messages"];
    assert_eq!(
        messages[2]["tool_calls"][0]["function"]["arguments"],
        "{\"percent\":5}"
    );
    assert_eq!(
        messages[3],
        json!({"role":"tool","tool_call_id":"c1","content":"ok"})
    );
}

#[test]
fn the_models_come_from_the_service() {
    let list = json!({"data":[
        {"id":"claude-b","display_name":"Claude B","max_tokens":64000},
        {"id":"claude-a","display_name":"Claude A","max_tokens":null},
    ],"has_more":false});
    let (address, asked, _) = service(vec![Say::Status(200, "", list.to_string())]);
    let models = claude(&address).models(&Stop::default()).unwrap();
    assert_eq!(models[0].name, "Claude B");
    assert_eq!(models[0].longest_answer, Some(64000));
    assert_eq!(models[1].longest_answer, None);
    assert!(
        asked
            .recv()
            .unwrap()
            .head
            .starts_with("get /models?limit=1000 ")
    );
    let (address, ..) = service(vec![Say::Status(200, "", "<html>hello</html>".into())]);
    let page = OpenAi::at(&address, Key::default()).unwrap();
    assert_eq!(page.models(&Stop::default()), Err(Fault::NotFound));
}
