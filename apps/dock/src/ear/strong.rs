//! The large recognizer: Whisper (medium, 5 bits) taught Uzbek, run by
//! whisper.cpp's own server in a process of its own. It answers only this
//! PC, on a port nobody else is told, and ends with the ear.

use std::{
    net::TcpListener,
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    },
};

use super::{CREATE_NO_WINDOW, RATE, pack};

/// Ends its process with this one, however this one ends.
struct Job(HANDLE);

impl Job {
    fn holding(child: &Child) -> Result<Self> {
        // SAFETY: Our own unnamed job and the live child's handle.
        unsafe {
            let job = Self(CreateJobObjectW(None, None)?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: Owned here and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct Strong {
    child: Child,
    _job: Job,
    address: String,
    client: reqwest::blocking::Client,
}

impl Strong {
    /// Starts it; it reads its half a gigabyte while one goes on.
    pub fn start() -> Result<Self> {
        let folder = pack::folder().context("no folder")?;
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        // Leaves the PC room to breathe.
        let threads = std::thread::available_parallelism().map_or(4, |all| (all.get() * 2 / 3).clamp(2, 8));
        let child = Command::new(folder.join(pack::ENGINE).join("whisper-server.exe"))
            .arg("-m")
            .arg(folder.join(pack::STRONG_MODEL))
            .args(["--host", "127.0.0.1", "--port", &port.to_string(), "-l", "uz", "-nt", "-ac", "512"])
            .args(["-t", &threads.to_string()])
            .current_dir(folder.join(pack::ENGINE))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let job = Job::holding(&child)?;
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { child, _job: job, address: format!("http://127.0.0.1:{port}"), client })
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// The words of a recording. Waits for it, some seconds on a slow PC.
    pub fn hear(&mut self, sound: &[i16]) -> Result<String> {
        const EDGE: &str = "veluna-7f3a91c4d2";
        // Only as much of its half minute as was spoken, or it takes as long
        // for a word as for a speech.
        let frames = (sound.len() * 50 / RATE + 128).clamp(256, 1500);
        let mut body = Vec::with_capacity(sound.len() * 2 + 1024);
        for (name, value) in [
            ("response_format", "json"),
            ("temperature", "0.0"),
            ("temperature_inc", "0.0"),
            ("language", "uz"),
            ("audio_ctx", &frames.to_string()),
        ] {
            body.extend_from_slice(
                format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&wav(sound));
        body.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
        let began = Instant::now();
        let response = loop {
            let sent = self
                .client
                .post(format!("{}/inference", self.address))
                .header("content-type", format!("multipart/form-data; boundary={EDGE}"))
                .body(body.clone())
                .send();
            match sent {
                Ok(response) => break response,
                // Still reading its model.
                Err(error) if error.is_connect() && began.elapsed() < Duration::from_secs(12) && self.is_alive() => {
                    std::thread::sleep(Duration::from_millis(150));
                }
                Err(error) => return Err(error.into()),
            }
        };
        ensure!(response.status().is_success(), "{}", response.status());
        let answer: serde_json::Value = serde_json::from_slice(&response.bytes()?)?;
        Ok(clean(answer["text"].as_str().unwrap_or_default()))
    }
}

/// Without what it writes for silence and noise: "[MUSIQA]", "(kulgi)".
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = 0;
    for letter in text.chars() {
        match letter {
            '[' | '(' => inside += 1,
            ']' | ')' => inside = (inside - 1).max(0),
            letter if inside == 0 => out.push(letter),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ',', ' ', '-']).to_owned()
}

pub fn wav(sound: &[i16]) -> Vec<u8> {
    let bytes = sound.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(RATE as u32).to_le_bytes());
    out.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for one in sound {
        out.extend_from_slice(&one.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_not_taken_for_words() {
        assert_eq!(clean(" [MUSIQA] "), "");
        assert_eq!(clean("telegramni och. (kulgi)"), "telegramni och");
    }

    #[test]
    fn a_recording_has_its_head() {
        let whole = wav(&[1, -1]);
        assert_eq!(whole.len(), 48);
        assert_eq!(&whole[..4], b"RIFF");
        assert_eq!(whole[44..], [1, 0, 255, 255]);
    }
}
