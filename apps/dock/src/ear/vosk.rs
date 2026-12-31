//! Vosk (Apache 2.0), loaded from the folder it was fetched into. Only what
//! is needed of its C functions, by their names.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LoadLibraryExW,
    },
    core::{HSTRING, PCSTR},
};

type Pointer = *mut c_void;

#[derive(Clone, Copy)]
struct Calls {
    listener_new: unsafe extern "C" fn(Pointer, f32) -> Pointer,
    listener_free: unsafe extern "C" fn(Pointer),
    accept: unsafe extern "C" fn(Pointer, *const i16, c_int) -> c_int,
    result: unsafe extern "C" fn(Pointer) -> *const c_char,
    partial: unsafe extern "C" fn(Pointer) -> *const c_char,
    last: unsafe extern "C" fn(Pointer) -> *const c_char,
    reset: unsafe extern "C" fn(Pointer),
    model_free: unsafe extern "C" fn(Pointer),
    know: unsafe extern "C" fn(Pointer, Pointer),
    voices_free: unsafe extern "C" fn(Pointer),
}

pub struct Model {
    calls: Calls,
    model: Pointer,
    /// What tells one voice from another; null until it is here.
    voices: Pointer,
}

impl Model {
    pub fn load() -> Result<Self> {
        let folder = super::pack::folder().context("no folder")?;
        Self::load_from(&folder)
    }

    pub fn load_from(folder: &Path) -> Result<Self> {
        let library = folder.join(super::pack::LIBRARY).join("libvosk.dll");
        // SAFETY: The library stays loaded for the life of the process; the
        // names and types are those of its published header.
        unsafe {
            let module = LoadLibraryExW(
                &HSTRING::from(library.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
            .context("libvosk.dll did not load")?;
            macro_rules! call {
                ($name:literal) => {
                    std::mem::transmute(
                        GetProcAddress(module, PCSTR(concat!($name, "\0").as_ptr())).context($name)?,
                    )
                };
            }
            let quiet: unsafe extern "C" fn(c_int) = call!("vosk_set_log_level");
            quiet(-1);
            let calls = Calls {
                listener_new: call!("vosk_recognizer_new"),
                listener_free: call!("vosk_recognizer_free"),
                accept: call!("vosk_recognizer_accept_waveform_s"),
                result: call!("vosk_recognizer_result"),
                partial: call!("vosk_recognizer_partial_result"),
                last: call!("vosk_recognizer_final_result"),
                reset: call!("vosk_recognizer_reset"),
                model_free: call!("vosk_model_free"),
                know: call!("vosk_recognizer_set_spk_model"),
                voices_free: call!("vosk_spk_model_free"),
            };
            let model_new: unsafe extern "C" fn(*const c_char) -> Pointer = call!("vosk_model_new");
            // It opens files by names in the system's old encoding: from
            // inside the folder the name is plain whatever the user's is.
            std::env::set_current_dir(folder)?;
            let name = CString::new(super::pack::MODEL)?;
            let model = model_new(name.as_ptr());
            ensure!(!model.is_null(), "the model did not open");
            let voices_new: unsafe extern "C" fn(*const c_char) -> Pointer = call!("vosk_spk_model_new");
            let voices = if folder.join(super::pack::VOICES).is_dir() {
                voices_new(CString::new(super::pack::VOICES)?.as_ptr())
            } else {
                std::ptr::null_mut()
            };
            Ok(Self { calls, model, voices })
        }
    }

    /// Whether it can tell voices apart.
    pub fn knows_voices(&self) -> bool {
        !self.voices.is_null()
    }

    /// Whose voice this is, in numbers, and from how many hundredths of a
    /// second of it.
    pub fn print(&self, sound: &[i16]) -> Option<(Vec<f32>, u32)> {
        if self.voices.is_null() || sound.is_empty() {
            return None;
        }
        let mut listener = self.listener()?;
        // SAFETY: Both are the library's and outlive this.
        unsafe { (self.calls.know)(listener.listener, self.voices) };
        for piece in sound.chunks(super::RATE / 4) {
            listener.accept(piece);
        }
        // SAFETY: As in `last`.
        let text = unsafe { CStr::from_ptr((self.calls.last)(listener.listener)) }.to_string_lossy().into_owned();
        let whole: serde_json::Value = serde_json::from_str(&text).ok()?;
        let print = whole.get("spk")?.as_array()?.iter().filter_map(|one| Some(one.as_f64()? as f32)).collect();
        Some((print, whole.get("spk_frames")?.as_u64()? as u32))
    }

    /// All that is said in `sound`.
    pub fn words(&self, sound: &[i16]) -> String {
        let Some(mut listener) = self.listener().filter(|_| !sound.is_empty()) else {
            return String::new();
        };
        let mut all = String::new();
        for piece in sound.chunks(super::RATE / 4) {
            if listener.accept(piece) {
                super::join(&mut all, &listener.result());
            }
        }
        super::join(&mut all, &listener.last());
        all
    }

    pub fn listener(&self) -> Option<Listener<'_>> {
        // SAFETY: The model outlives the listener.
        let listener = unsafe { (self.calls.listener_new)(self.model, super::RATE as f32) };
        (!listener.is_null()).then_some(Listener { model: self, listener })
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: Made by the same library and freed once.
        unsafe {
            if !self.voices.is_null() {
                (self.calls.voices_free)(self.voices);
            }
            (self.calls.model_free)(self.model);
        }
    }
}

pub struct Listener<'a> {
    model: &'a Model,
    listener: Pointer,
}

impl Listener<'_> {
    /// Whether the sentence has come to its end.
    pub fn accept(&mut self, samples: &[i16]) -> bool {
        // SAFETY: Only reads the samples given.
        unsafe { (self.model.calls.accept)(self.listener, samples.as_ptr(), samples.len() as c_int) == 1 }
    }

    pub fn result(&mut self) -> String {
        // SAFETY: The text is the listener's and is copied before the next call.
        unsafe { words((self.model.calls.result)(self.listener), "text") }
    }

    pub fn partial(&mut self) -> String {
        // SAFETY: As above.
        unsafe { words((self.model.calls.partial)(self.listener), "partial") }
    }

    /// Forgets what it has heard.
    pub fn reset(&mut self) {
        // SAFETY: Made by the same library, not freed yet.
        unsafe { (self.model.calls.reset)(self.listener) };
    }

    /// What there is, though the sentence may not be over.
    pub fn last(&mut self) -> String {
        // SAFETY: As above.
        unsafe { words((self.model.calls.last)(self.listener), "text") }
    }
}

impl Drop for Listener<'_> {
    fn drop(&mut self) {
        // SAFETY: Made by the same library and freed once.
        unsafe { (self.model.calls.listener_free)(self.listener) };
    }
}

/// # Safety
/// `json` is null or a text that ends with a zero.
unsafe fn words(json: *const c_char, field: &str) -> String {
    if json.is_null() {
        return String::new();
    }
    // SAFETY: As the caller promises.
    let text = unsafe { CStr::from_ptr(json) }.to_string_lossy();
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|value| Some(value.get(field)?.as_str()?.trim().to_owned()))
        .unwrap_or_default()
}
