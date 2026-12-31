use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use libloading::Library;

use super::events::{parse_events, SttEvent};

const API_VERSION: u32 = 10;
const ERR_BUF_LEN: usize = 1024;

type VersionFn = unsafe extern "C" fn() -> u32;
type LoadFileFn = unsafe extern "C" fn(
    asr_path: *const c_char,
    vad_path: *const c_char,
    err: *mut c_char,
    err_len: usize,
) -> *mut c_void;
type FreeFn = unsafe extern "C" fn(*mut c_void);
type ChunkMsFn = unsafe extern "C" fn(*const c_void) -> u32;
type SetThreadsFn = unsafe extern "C" fn(*mut c_void, u32);
type LangCountFn = unsafe extern "C" fn(*const c_void) -> u32;
type LangFn = unsafe extern "C" fn(*const c_void, u32) -> *const c_char;
type SessionNewFn = unsafe extern "C" fn(
    models: *const c_void,
    lang: *const c_char,
    clock: Option<unsafe extern "C" fn() -> f64>,
    beam: u32,
    low_cpu: i32,
    err: *mut c_char,
    err_len: usize,
) -> *mut c_void;
type SessionPushFn =
    unsafe extern "C" fn(session: *mut c_void, pcm: *const f32, n: usize) -> *const c_char;
type SessionFinishFn = unsafe extern "C" fn(session: *mut c_void) -> *const c_char;
type SessionFreeFn = unsafe extern "C" fn(*mut c_void);
type SessionSetContextFn =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, *const c_char, f32);

struct TinyAsrApi {
    _library: Library,
    version: VersionFn,
    load_file: LoadFileFn,
    free: FreeFn,
    chunk_ms: ChunkMsFn,
    set_threads: SetThreadsFn,
    lang_count: LangCountFn,
    lang: LangFn,
    session_new: SessionNewFn,
    session_push: SessionPushFn,
    session_finish: SessionFinishFn,
    session_free: SessionFreeFn,
    session_set_context: SessionSetContextFn,
}

impl TinyAsrApi {
    fn load(path: &Path) -> Result<Self, String> {
        let library = unsafe { Library::new(path) }
            .map_err(|e| format!("Cannot load TinyASR library {}: {e}", path.display()))?;
        unsafe {
            let version = *library
                .get::<VersionFn>(b"tinyasr_version\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_version: {e}"))?;
            let load_file = *library
                .get::<LoadFileFn>(b"tinyasr_load_file\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_load_file: {e}"))?;
            let free = *library
                .get::<FreeFn>(b"tinyasr_free\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_free: {e}"))?;
            let chunk_ms = *library
                .get::<ChunkMsFn>(b"tinyasr_chunk_ms\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_chunk_ms: {e}"))?;
            let set_threads = *library
                .get::<SetThreadsFn>(b"tinyasr_set_threads\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_set_threads: {e}"))?;
            let lang_count = *library
                .get::<LangCountFn>(b"tinyasr_lang_count\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_lang_count: {e}"))?;
            let lang = *library
                .get::<LangFn>(b"tinyasr_lang\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_lang: {e}"))?;
            let session_new = *library
                .get::<SessionNewFn>(b"tinyasr_session_new\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_session_new: {e}"))?;
            let session_push = *library
                .get::<SessionPushFn>(b"tinyasr_session_push\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_session_push: {e}"))?;
            let session_finish = *library
                .get::<SessionFinishFn>(b"tinyasr_session_finish\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_session_finish: {e}"))?;
            let session_free = *library
                .get::<SessionFreeFn>(b"tinyasr_session_free\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_session_free: {e}"))?;
            let session_set_context = *library
                .get::<SessionSetContextFn>(b"tinyasr_session_set_context\0")
                .map_err(|e| format!("TinyASR library is missing tinyasr_session_set_context: {e}"))?;
            Ok(Self {
                _library: library,
                version,
                load_file,
                free,
                chunk_ms,
                set_threads,
                lang_count,
                lang,
                session_new,
                session_push,
                session_finish,
                session_free,
                session_set_context,
            })
        }
    }
}

fn library_file_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["tinyasr.dll", "libtinyasr.dll"]
    } else if cfg!(target_os = "macos") {
        &["libtinyasr.dylib", "tinyasr.dylib"]
    } else {
        &["libtinyasr.so", "tinyasr.so"]
    }
}

pub fn resolve_library(configured: &str, extra_dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let mut searched = Vec::new();
    let mut candidates: Vec<PathBuf> = Vec::new();

    if !configured.trim().is_empty() {
        let p = PathBuf::from(configured.trim());
        if p.is_file() {
            return Ok(p);
        }
        if p.is_dir() {
            for name in library_file_names() {
                candidates.push(p.join(name));
            }
        } else {
            candidates.push(p.clone());
        }
    }
    if let Ok(env_path) = std::env::var("LIVE_TRANS_TINYASR_LIB") {
        if !env_path.trim().is_empty() {
            let p = PathBuf::from(env_path.trim());
            if p.is_file() {
                return Ok(p);
            }
            if p.is_dir() {
                for name in library_file_names() {
                    candidates.push(p.join(name));
                }
            } else {
                candidates.push(p);
            }
        }
    }

    let mut dirs: Vec<PathBuf> = extra_dirs.to_vec();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
            dirs.push(parent.join("native"));
        }
    }
    dirs.push(PathBuf::from("native"));
    for dir in dirs {
        for name in library_file_names() {
            candidates.push(dir.join(name));
        }
    }

    for candidate in candidates {
        searched.push(candidate.display().to_string());
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "TinyASR runtime library was not found. Build tinyasr with the C API as a shared library and place it at one of: {}. You can also set the path in Settings > Speech models or LIVE_TRANS_TINYASR_LIB.",
        searched.join(", ")
    ))
}

struct ModelState {
    api: Arc<TinyAsrApi>,
    raw: *mut c_void,
}

unsafe impl Send for ModelState {}
unsafe impl Sync for ModelState {}

impl Drop for ModelState {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { (self.api.free)(self.raw) };
        }
    }
}

pub struct TinyAsrModel {
    state: Arc<ModelState>,
    languages: Vec<String>,
    chunk_ms: u32,
    version: u32,
}

unsafe impl Send for TinyAsrModel {}
unsafe impl Sync for TinyAsrModel {}

fn error_text(err: &[c_char]) -> String {
    unsafe { CStr::from_ptr(err.as_ptr()) }
        .to_string_lossy()
        .trim()
        .to_string()
}

impl TinyAsrModel {
    pub fn load(
        library_path: &Path,
        asr_path: &Path,
        vad_path: &Path,
        threads: u32,
    ) -> Result<Self, String> {
        if !asr_path.is_file() {
            return Err(format!(
                "TinyASR recognizer model not found at {}. Set the ASR model path in Settings > Speech models.",
                asr_path.display()
            ));
        }
        if !vad_path.is_file() {
            return Err(format!(
                "Silero VAD model not found at {}. Set the VAD model path in Settings > Speech models.",
                vad_path.display()
            ));
        }
        let api = Arc::new(TinyAsrApi::load(library_path)?);
        let version = unsafe { (api.version)() };
        if version < API_VERSION {
            return Err(format!(
                "TinyASR library reports API version {version}, but version {API_VERSION} or newer is required. Rebuild the shared library from the latest tinyasr source with --features c-api."
            ));
        }
        let asr_c = CString::new(asr_path.to_string_lossy().as_bytes())
            .map_err(|_| "ASR model path contains a NUL byte".to_string())?;
        let vad_c = CString::new(vad_path.to_string_lossy().as_bytes())
            .map_err(|_| "VAD model path contains a NUL byte".to_string())?;
        let mut err = [0 as c_char; ERR_BUF_LEN];
        let raw = unsafe {
            (api.load_file)(
                asr_c.as_ptr(),
                vad_c.as_ptr(),
                err.as_mut_ptr(),
                ERR_BUF_LEN,
            )
        };
        if raw.is_null() {
            let reason = error_text(&err);
            return Err(format!(
                "TinyASR failed to load models ({}, {}): {}",
                asr_path.display(),
                vad_path.display(),
                if reason.is_empty() {
                    "unknown error".to_string()
                } else {
                    reason
                }
            ));
        }
        if threads > 1 {
            unsafe { (api.set_threads)(raw, threads) };
        }
        let count = unsafe { (api.lang_count)(raw) };
        let mut languages = Vec::with_capacity(count as usize);
        for i in 0..count {
            let ptr = unsafe { (api.lang)(raw, i) };
            if !ptr.is_null() {
                let code = unsafe { CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .to_string();
                if !code.is_empty() {
                    languages.push(code);
                }
            }
        }
        let chunk_ms = unsafe { (api.chunk_ms)(raw) };
        Ok(Self {
            state: Arc::new(ModelState { api, raw }),
            languages,
            chunk_ms,
            version,
        })
    }

    pub fn languages(&self) -> &[String] {
        &self.languages
    }

    pub fn chunk_ms(&self) -> u32 {
        self.chunk_ms
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn create_session(
        self: &Arc<Self>,
        lang: &str,
        beam: u32,
        low_cpu: bool,
        context: &str,
    ) -> Result<TinyAsrSession, String> {
        if lang.trim().is_empty() {
            return Err("A source language is required for TinyASR recognition.".to_string());
        }
        let lang_c = CString::new(lang.trim().as_bytes())
            .map_err(|_| "Source language contains a NUL byte".to_string())?;
        let mut err = [0 as c_char; ERR_BUF_LEN];
        let raw = unsafe {
            (self.state.api.session_new)(
                self.state.raw,
                lang_c.as_ptr(),
                None,
                beam,
                if low_cpu { 1 } else { 0 },
                err.as_mut_ptr(),
                ERR_BUF_LEN,
            )
        };
        if raw.is_null() {
            let reason = error_text(&err);
            return Err(format!(
                "TinyASR cannot start a session for language '{}': {}. Model languages: {}",
                lang,
                if reason.is_empty() {
                    "unknown error".to_string()
                } else {
                    reason
                },
                if self.languages.is_empty() {
                    "none reported".to_string()
                } else {
                    self.languages.join(", ")
                }
            ));
        }
        if !context.trim().is_empty() {
            if let Ok(context_c) = CString::new(context.trim()) {
                unsafe {
                    (self.state.api.session_set_context)(
                        raw,
                        context_c.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        0.0,
                    );
                }
            }
        }
        Ok(TinyAsrSession {
            model: Arc::clone(self),
            raw,
        })
    }
}

pub struct TinyAsrSession {
    model: Arc<TinyAsrModel>,
    raw: *mut c_void,
}

unsafe impl Send for TinyAsrSession {}

impl TinyAsrSession {
    pub fn push(&mut self, samples: &[f32]) -> Result<Vec<SttEvent>, String> {
        if self.raw.is_null() {
            return Err("TinyASR session is closed".to_string());
        }
        let ptr = unsafe {
            (self.model.state.api.session_push)(
                self.raw,
                samples.as_ptr(),
                samples.len(),
            )
        };
        self.decode_result(ptr)
    }

    pub fn finish(&mut self) -> Result<Vec<SttEvent>, String> {
        if self.raw.is_null() {
            return Ok(Vec::new());
        }
        let ptr = unsafe { (self.model.state.api.session_finish)(self.raw) };
        self.decode_result(ptr)
    }

    fn decode_result(&self, ptr: *const c_char) -> Result<Vec<SttEvent>, String> {
        if ptr.is_null() {
            return Err("TinyASR returned no event payload".to_string());
        }
        let json = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .to_string();
        parse_events(&json)
    }
}

impl Drop for TinyAsrSession {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { (self.model.state.api.session_free)(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}

pub struct TinyAsrEngine {
    pub model: Arc<TinyAsrModel>,
}

impl TinyAsrEngine {
    pub fn load(
        library_path: &Path,
        asr_path: &Path,
        vad_path: &Path,
        threads: u32,
    ) -> Result<Self, String> {
        let model = Arc::new(TinyAsrModel::load(library_path, asr_path, vad_path, threads)?);
        Ok(Self { model })
    }

    pub fn chunk_ms(&self) -> u32 {
        self.model.chunk_ms().max(40)
    }

    pub fn languages(&self) -> &[String] {
        self.model.languages()
    }
}
