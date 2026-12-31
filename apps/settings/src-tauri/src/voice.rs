//! What the ear has on this PC, for the settings. The dock's `ear::pack` keeps
//! it and fetches it; here it is only looked at.

use std::{fs, path::PathBuf};

use serde::Serialize;
use veluna_shell::dock_link;

/// As in `apps/dock/src/ear/pack.rs`: names and sizes of what is fetched.
const LIGHT: [(&str, u64); 3] =
    [("vosk-0.3.45", 13_997_596), ("vosk-model-small-uz-0.22", 51_061_189), ("vosk-model-spk-0.4", 13_869_103)];
const STRONG: [(&str, u64); 2] = [("whisper-b5907", 9_168_428), ("uzbek-medium-q5.bin", 539_212_484)];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceState {
    light: bool,
    strong: bool,
    taught: bool,
    light_part: f32,
    strong_part: f32,
}

fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Veluna").join("voice"))
}

/// Whether all of it is here, and how much of it is.
fn there(folder: &std::path::Path, parts: &[(&str, u64)]) -> (bool, f32) {
    let all: u64 = parts.iter().map(|(_, size)| size).sum();
    let mut have = 0;
    let mut whole = true;
    for (name, size) in parts {
        if folder.join(name).exists() {
            have += size;
        } else {
            whole = false;
            have += fs::metadata(folder.join(format!("{name}.part"))).map_or(0, |file| file.len().min(*size));
        }
    }
    (whole, have as f32 / all as f32)
}

#[tauri::command]
pub fn voice_state() -> VoiceState {
    let folder = folder().unwrap_or_default();
    let (_, light_part) = there(&folder, &LIGHT);
    // It hears without the last one, which only tells voices apart.
    let (light, _) = there(&folder, &LIGHT[..2]);
    let (strong, strong_part) = there(&folder, &STRONG);
    VoiceState { light, strong, taught: folder.join("call.json").is_file(), light_part, strong_part }
}

/// The island does it: it has the microphone and shows how it goes.
#[tauri::command]
pub fn voice_do(what: &str) -> Result<(), String> {
    let order = match what {
        "fetch" => dock_link::VOICE_FETCH,
        "fetchStrong" => dock_link::VOICE_FETCH_STRONG,
        "teach" => dock_link::VOICE_TEACH,
        "listen" => dock_link::VOICE_LISTEN,
        "setup" => dock_link::VOICE_SETUP,
        _ => return Err("unknown".into()),
    };
    dock_link::ask_update(order).then_some(()).ok_or_else(|| "no dock".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_it_is_half() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!("veluna-voice-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("a"))?;
        fs::write(folder.join("b.part"), [0; 5])?;
        assert_eq!(there(&folder, &[("a", 10), ("b", 10)]), (false, 0.75));
        fs::rename(folder.join("b.part"), folder.join("b"))?;
        assert_eq!(there(&folder, &[("a", 10), ("b", 10)]), (true, 1.0));
        fs::remove_dir_all(folder)
    }
}
