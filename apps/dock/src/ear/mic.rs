//! The microphone Windows uses for speech, as the recognizer wants it: one
//! channel, 16 000 times a second. Windows itself turns it into that.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};

use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, HANDLE, WAIT_OBJECT_0},
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AudioCategory_Speech,
            AudioClientProperties, IAudioCaptureClient, IAudioClient, IAudioClient2, IMMDeviceEnumerator,
            MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eCapture, eCommunications,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
    core::{Interface, Owned, Result},
};

use super::{RATE, Why};

/// Until `open` is false. Each piece is what came since the last one.
pub fn capture(open: &AtomicBool, out: &Sender<std::result::Result<Vec<i16>, Why>>) -> std::result::Result<(), Why> {
    #[cfg(debug_assertions)]
    if let Some(recording) = std::env::var_os("VELUNA_EAR_WAV") {
        return played(&recording, open, out);
    }
    listen(open, out).map_err(|error| {
        veluna_shell::log::line(&format!("microphone: {error}"));
        if error.code() == E_ACCESSDENIED { Why::Denied } else { Why::NoMicrophone }
    })
}

/// A recording instead of the microphone, as fast as it was spoken, for a PC
/// without one (`tools/quloq_sinovi.py`).
#[cfg(debug_assertions)]
fn played(
    recording: &std::ffi::OsStr,
    open: &AtomicBool,
    out: &Sender<std::result::Result<Vec<i16>, Why>>,
) -> std::result::Result<(), Why> {
    let bytes = std::fs::read(recording).map_err(|_| Why::NoMicrophone)?;
    let mut samples: Vec<i16> = bytes
        .get(44..)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|two| i16::from_le_bytes(*two))
        .collect();
    samples.resize(samples.len() + RATE * 12, 0);
    for piece in samples.chunks(RATE / 16) {
        if !open.load(Ordering::Acquire) || out.send(Ok(piece.to_vec())).is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(62));
    }
    Ok(())
}

fn listen(open: &AtomicBool, out: &Sender<std::result::Result<Vec<i16>, Why>>) -> Result<()> {
    // SAFETY: The thread is this function's own; every buffer is given back
    // before the next one is asked for, and the event outlives the stream.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        // As speech, so that the driver takes away what it can of the noise.
        if let Ok(client) = client.cast::<IAudioClient2>() {
            let _ = client.SetClientProperties(&AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                eCategory: AudioCategory_Speech,
                ..Default::default()
            });
        }
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        let event: Owned<HANDLE> = Owned::new(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(*event)?;
        let packets: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        // Some fifteen pieces a second are enough for the eye.
        let mut piece: Vec<i16> = Vec::with_capacity(RATE / 10);
        while open.load(Ordering::Acquire) {
            if WaitForSingleObject(*event, 300) != WAIT_OBJECT_0 {
                continue;
            }
            while packets.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                packets.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    piece.resize(piece.len() + frames as usize, 0);
                } else {
                    piece.extend_from_slice(std::slice::from_raw_parts(data.cast::<i16>(), frames as usize));
                }
                packets.ReleaseBuffer(frames)?;
            }
            if piece.len() >= RATE / 16 && out.send(Ok(std::mem::take(&mut piece))).is_err() {
                break;
            }
        }
        let _ = client.Stop();
        Ok(())
    }
}
