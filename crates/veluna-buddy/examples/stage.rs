//! Puts the buddy on the screen without the rest of Veluna, to try it:
//! `cargo run -p veluna-buddy --example stage -- <folder> [seconds] [uz|ru|en] [demo]`
//! With `demo` an AI asks for leave, then finishes. The folder holds its memory and what the AIs' hooks would write.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    use std::{path::PathBuf, time::Duration};
    use veluna_buddy::{
        art::Skin,
        win::{Buddy, Options},
        words::Tongue,
    };

    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().unwrap_or_else(|| ".".into()));
    let seconds = arguments
        .next()
        .and_then(|text| text.parse().ok())
        .unwrap_or(3600);
    let tongue = match arguments.next().as_deref() {
        Some("uz") => Tongue::Uzbek,
        Some("ru") => Tongue::Russian,
        _ => Tongue::English,
    };
    let demo = arguments.next().is_some();
    let options = Options {
        size: 3.0,
        weight: true,
        guard_focus: true,
        clean_links: true,
        welcome_back: true,
        calm: false,
        dark: true,
        tongue,
        skin: Skin::robot(),
        dock: None,
        offers: vec![veluna_buddy::link::Agent::Claude],
    };
    let buddy = Buddy::start(
        options,
        folder.join("buddy.json"),
        folder.join("buddy"),
        |request| println!("{request:?}"),
    )?;
    if demo {
        play(&folder.join("buddy"))?;
    }
    std::thread::sleep(Duration::from_secs(seconds));
    drop(buddy);
    println!("gone");
    Ok(())
}

/// What an AI's hooks would tell of a short piece of work.
#[cfg(windows)]
fn play(folder: &std::path::Path) -> std::io::Result<()> {
    use std::time::Duration;
    use veluna_buddy::link::{Agent, Ask, Desk};

    let desk = Desk::new(folder.to_owned());
    let event = |name: &str| {
        serde_json::json!({
            "session_id": "demo",
            "hook_event_name": name,
            "cwd": "C:\\work\\veluna",
            "tool_name": "Bash",
            "tool_input": {
                "command": "cargo test --workspace && git push origin main",
                "description": "Run the tests and publish",
            },
            "permission_suggestions": [{
                "type": "addRules",
                "rules": [{ "toolName": "Bash", "ruleContent": "cargo test:*" }],
                "behavior": "allow",
                "destination": "localSettings",
            }],
        })
    };
    std::thread::sleep(Duration::from_secs(4));
    desk.note(Agent::Claude, &event("UserPromptSubmit"), 0);
    std::thread::sleep(Duration::from_secs(3));
    let ask = Ask::from_event(
        Agent::Claude,
        &event("PermissionRequest"),
        std::process::id(),
        0,
    );
    desk.put_ask(&ask)?;
    let answer = loop {
        if let Some(answer) = desk.answered(&ask) {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    println!("answer: {answer:?}");
    desk.close_ask(&ask);
    desk.note(Agent::Claude, &event("PreToolUse"), 0);
    std::thread::sleep(Duration::from_secs(4));
    desk.note(Agent::Claude, &event("Stop"), 0);
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    println!("The buddy lives on Windows.");
}
