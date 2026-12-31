use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::audio::{
    capture::CaptureRuntime, list_sources, start_capture, AudioChannel, AudioSources, MeterState,
    RunningCapture,
};
use crate::export;
use crate::metrics::{Metrics, MetricsSnapshot};
use crate::mt::{
    fetch_models, ping_provider, spawn_translation_worker, JobKind, ModelFetchResult, ModelCache,
    PingResult, ProviderConfig, ProviderError, TranslationJob, TranslationSink, TranslationWorker,
};
use crate::overlay;
use crate::settings::{
    provider_catalog, provider_info, OverlayConfig, ProviderInfo, Settings,
};
use crate::stt::{
    resolve_library, spawn_stt_worker, RunningStt, SttHandler, SttWord, TinyAsrEngine,
    TinyAsrSession,
};
use crate::transcript::{now_ms, TranscriptEvent, TranscriptSnapshot, TranscriptStore};
use crate::tts::{TtsNotifier, TtsService};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    pub phase: String,
    pub source_label: Option<String>,
    pub started_at_ms: Option<u64>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    pub audio_warning: Option<String>,
    pub stt_language: Option<String>,
    pub stt_model_languages: Vec<String>,
}

impl Default for SessionStatus {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            source_label: None,
            started_at_ms: None,
            error: None,
            warnings: Vec::new(),
            audio_warning: None,
            stt_language: None,
            stt_model_languages: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastEvent {
    pub level: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyInfo {
    pub toggle_overlay: String,
    pub toggle_click_through: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub provider_catalog: Vec<ProviderInfo>,
    pub audio_sources: AudioSources,
    pub transcript: TranscriptSnapshot,
    pub metrics: MetricsSnapshot,
    pub session: SessionStatus,
    pub overlay_visible: bool,
    pub app_version: String,
    pub data_dir: String,
    pub hotkeys: HotkeyInfo,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayStatePayload {
    pub config: OverlayConfig,
    pub transcript: TranscriptSnapshot,
    pub visible: bool,
}

pub struct PipelineHandle {
    capture: RunningCapture,
    stt: RunningStt,
}

impl PipelineHandle {
    pub fn stop(mut self) {
        self.capture.stop();
        self.stt.stop();
    }
}

struct AppNotifier {
    app: AppHandle,
}

impl TtsNotifier for AppNotifier {
    fn error(&self, message: String) {
        let _ = self.app.emit(
            "app-toast",
            ToastEvent {
                level: "error".to_string(),
                message,
            },
        );
    }

    fn speaking_changed(&self, speaking: bool) {
        let _ = self.app.emit("tts-state", speaking);
    }
}

pub struct AppState {
    pub app: AppHandle,
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub search_dirs: Vec<PathBuf>,
    pub settings: Arc<RwLock<Settings>>,
    pub http: reqwest::Client,
    pub model_cache: ModelCache,
    pub transcript: Mutex<TranscriptStore>,
    pub metrics: Arc<Metrics>,
    pub meter: Arc<MeterState>,
    pub duck_gain: Arc<AtomicU32>,
    pub current_channel: Mutex<Option<Arc<AudioChannel>>>,
    pub pipeline: tokio::sync::Mutex<Option<PipelineHandle>>,
    pub start_lock: tokio::sync::Mutex<()>,
    pub session_status: RwLock<SessionStatus>,
    pub session_id: AtomicU64,
    pub mt_tx: mpsc::UnboundedSender<TranslationJob>,
    pub mt_worker: Mutex<Option<TranslationWorker>>,
    pub tts: Arc<TtsService>,
}

impl AppState {
    pub fn new(
        app: AppHandle,
        data_dir: PathBuf,
        config_dir: PathBuf,
        resource_dir: Option<PathBuf>,
    ) -> Result<Arc<Self>, String> {
        let settings = load_settings(&data_dir, &config_dir);
        let settings = Arc::new(RwLock::new(settings));
        let http = crate::mt::default_client();
        let metrics = Metrics::new();
        let meter = Arc::new(MeterState::new());
        let duck_gain = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let notifier: Arc<dyn TtsNotifier> = Arc::new(AppNotifier { app: app.clone() });
        let mut search_dirs = vec![data_dir.clone()];
        if let Some(resource) = &resource_dir {
            search_dirs.push(resource.clone());
            search_dirs.push(resource.join("resources"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                search_dirs.push(parent.to_path_buf());
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            search_dirs.push(cwd);
        }
        let tts = TtsService::new(
            settings.clone(),
            notifier,
            duck_gain.clone(),
            search_dirs.clone(),
        )?;
        let (mt_tx, mt_rx) = mpsc::unbounded_channel();

        let state = Arc::new(Self {
            app,
            data_dir,
            config_dir,
            resource_dir,
            search_dirs,
            settings,
            http: http.clone(),
            model_cache: ModelCache::new(),
            transcript: Mutex::new(TranscriptStore::new()),
            metrics: metrics.clone(),
            meter,
            duck_gain,
            current_channel: Mutex::new(None),
            pipeline: tokio::sync::Mutex::new(None),
            start_lock: tokio::sync::Mutex::new(()),
            session_status: RwLock::new(SessionStatus::default()),
            session_id: AtomicU64::new(0),
            mt_tx,
            mt_worker: Mutex::new(None),
            tts,
        });

        let sink: Arc<dyn TranslationSink> = state.clone();
        let worker = spawn_translation_worker(http, mt_rx, sink);
        if let Ok(mut guard) = state.mt_worker.lock() {
            *guard = Some(worker);
        }
        crate::metrics::start_resource_monitor(metrics);
        Ok(state)
    }

    pub fn settings_snapshot(&self) -> Settings {
        match self.settings.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn status_snapshot(&self) -> SessionStatus {
        match self.session_status.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn set_session_status(&self, status: SessionStatus) {
        {
            match self.session_status.write() {
                Ok(mut guard) => *guard = status.clone(),
                Err(poisoned) => *poisoned.into_inner() = status.clone(),
            }
        }
        let _ = self.app.emit("session-status", status);
    }

    fn update_phase(&self, phase: &str) {
        let mut status = self.status_snapshot();
        status.phase = phase.to_string();
        self.set_session_status(status);
    }

    fn set_session_error(&self, message: String) {
        let mut status = SessionStatus::default();
        status.phase = "error".to_string();
        status.error = Some(message);
        self.set_session_status(status);
    }

    fn toast(&self, level: &str, message: String) {
        let _ = self.app.emit(
            "app-toast",
            ToastEvent {
                level: level.to_string(),
                message: message.clone(),
            },
        );
        if level == "warning" {
            let mut status = self.status_snapshot();
            if !status.warnings.contains(&message) {
                status.warnings.push(message);
                self.set_session_status(status);
            }
        }
    }

    pub fn emit_transcript_event(&self, event: &TranscriptEvent) {
        let _ = self.app.emit("transcript-event", event);
    }

    pub fn snapshot(&self) -> TranscriptSnapshot {
        match self.transcript.lock() {
            Ok(guard) => guard.snapshot(),
            Err(poisoned) => poisoned.into_inner().snapshot(),
        }
    }

    pub fn clear_transcript(&self) {
        {
            let mut store = match self.transcript.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.reset();
        }
        self.emit_transcript_event(&TranscriptEvent::Reset);
    }

    pub fn metrics_snapshot(&self) -> MetricsSnapshot {
        let (rms, peak) = self.meter.read();
        let (cpu_percent, memory_mb) = self.metrics.cpu_memory();
        let dropped_audio_samples = self
            .current_channel
            .lock()
            .map(|guard| {
                guard
                    .as_ref()
                    .map(|channel| channel.dropped_samples())
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        let started = self.metrics.session_started_at_ms.load(Ordering::Relaxed);
        let elapsed = if started > 0 {
            now_ms().saturating_sub(started) / 1000
        } else {
            0
        };
        MetricsSnapshot {
            rms,
            peak,
            cpu_percent,
            memory_mb,
            stt_latency_ms: self.metrics.stt_latency_ms.load(Ordering::Relaxed),
            mt_latency_ms: self.metrics.mt_latency_ms.load(Ordering::Relaxed),
            tts_queue_depth: self.tts.queue_depth(),
            tts_speaking: self.tts.is_speaking(),
            tts_dropped: self.tts.dropped_count(),
            dropped_audio_samples,
            session_elapsed_secs: elapsed,
            translation_requests: self.metrics.translation_requests.load(Ordering::Relaxed),
            translation_errors: self.metrics.translation_errors.load(Ordering::Relaxed),
        }
    }

    pub fn build_bootstrap(&self, audio_sources: AudioSources) -> Bootstrap {
        Bootstrap {
            settings: self.settings_snapshot(),
            provider_catalog: provider_catalog(),
            audio_sources,
            transcript: self.snapshot(),
            metrics: self.metrics_snapshot(),
            session: self.status_snapshot(),
            overlay_visible: overlay::is_overlay_visible(&self.app),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: self.data_dir.to_string_lossy().to_string(),
            hotkeys: HotkeyInfo {
                toggle_overlay: "Ctrl+Alt+Shift+O".to_string(),
                toggle_click_through: "Ctrl+Alt+Shift+C".to_string(),
            },
        }
    }

    fn extra_library_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.data_dir.join("native"), self.data_dir.clone()];
        if let Some(resource) = &self.resource_dir {
            dirs.push(resource.join("native"));
            dirs.push(resource.clone());
            dirs.push(resource.join("resources").join("native"));
            dirs.push(resource.join("resources"));
        }
        dirs
    }

    pub async fn start_session(self: &Arc<Self>) -> Result<(), String> {
        let _guard = self.start_lock.lock().await;
        self.stop_pipeline_locked().await;
        self.tts.stop_all();
        self.clear_transcript();
        self.metrics.reset_session_counters();
        self.meter.reset();
        self.duck_gain.store(1.0f32.to_bits(), Ordering::Relaxed);

        let settings = self.settings_snapshot();
        let sid = self.session_id.fetch_add(1, Ordering::SeqCst) + 1;
        let started_at = now_ms();
        let mut loading = SessionStatus::default();
        loading.phase = "loading".to_string();
        loading.source_label = Some(settings.audio.source.label());
        loading.stt_language = Some(settings.translation.source_language.clone());
        self.set_session_status(loading);

        let library_configured = settings.stt.library_path.clone();
        let extra_dirs = self.extra_library_dirs();
        let library_path = match resolve_library(&library_configured, &extra_dirs) {
            Ok(path) => path,
            Err(err) => {
                self.set_session_error(err.clone());
                return Err(err);
            }
        };
        let asr_path = match resolve_model_path(
            &settings.stt.asr_model_path,
            &self.data_dir,
            self.resource_dir.as_deref(),
            "asr",
            &settings.translation.source_language,
        ) {
            Ok(path) => path,
            Err(err) => {
                self.set_session_error(err.clone());
                return Err(err);
            }
        };
        let vad_path = match resolve_model_path(
            &settings.stt.vad_model_path,
            &self.data_dir,
            self.resource_dir.as_deref(),
            "vad",
            "",
        ) {
            Ok(path) => path,
            Err(err) => {
                self.set_session_error(err.clone());
                return Err(err);
            }
        };
        let threads = settings.audio.stt_threads;
        let language = settings.translation.source_language.clone();
        let beam = settings.audio.stt_beam;
        let low_cpu = settings.audio.stt_low_cpu;
        let jargon_context = settings.stt.jargon_context.clone();

        let load_result = tauri::async_runtime::spawn_blocking(move || -> Result<(TinyAsrSession, u32, Vec<String>), String> {
            let engine = TinyAsrEngine::load(&library_path, &asr_path, &vad_path, threads)?;
            let session = engine
                .model
                .create_session(&language, beam, low_cpu, &jargon_context)?;
            Ok((session, engine.chunk_ms(), engine.languages().to_vec()))
        })
        .await
        .map_err(|e| format!("TinyASR loader task failed: {e}"))?;

        let (session, chunk_ms, model_languages) = match load_result {
            Ok(value) => value,
            Err(err) => {
                self.set_session_error(err.clone());
                return Err(err);
            }
        };

        let channel = AudioChannel::new(30);
        self.current_channel.lock().unwrap().replace(channel.clone());

        let state_for_error = self.clone();
        let on_error: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |msg| {
            state_for_error.trigger_fatal_error(sid, format!("Audio capture error: {msg}"));
        });
        let runtime = CaptureRuntime {
            meter: self.meter.clone(),
            duck_gain: self.duck_gain.clone(),
            channel: channel.clone(),
            gain_db: settings.audio.gain_db,
            noise_gate_db: settings.audio.noise_gate_db,
            on_error,
        };
        let mut capture_start = match start_capture(
            &settings.audio.source,
            settings.audio.app_fallback_system,
            runtime,
        ) {
            Ok(start) => start,
            Err(err) => {
                self.current_channel.lock().unwrap().take();
                let message = format!("Cannot start audio capture: {err}");
                self.set_session_error(message.clone());
                return Err(message);
            }
        };

        let handler: Arc<dyn SttHandler> = self.clone();
        let stt = match spawn_stt_worker(Box::new(session), chunk_ms, channel.clone(), handler) {
            Ok(worker) => worker,
            Err(err) => {
                capture_start.handle.stop();
                self.current_channel.lock().unwrap().take();
                let message = format!("Cannot start speech recognition worker: {err}");
                self.set_session_error(message.clone());
                return Err(message);
            }
        };

        {
            let mut guard = self.pipeline.lock().await;
            *guard = Some(PipelineHandle {
                capture: capture_start.handle,
                stt,
            });
        }

        let mut status = SessionStatus::default();
        status.phase = "running".to_string();
        status.source_label = Some(settings.audio.source.label());
        status.started_at_ms = Some(started_at);
        status.stt_language = Some(settings.translation.source_language.clone());
        status.stt_model_languages = model_languages;
        status.audio_warning = capture_start.warning.clone();
        if let Some(warning) = capture_start.warning {
            status.warnings.push(warning.clone());
            let _ = self.app.emit(
                "app-toast",
                ToastEvent {
                    level: "warning".to_string(),
                    message: warning,
                },
            );
        }
        self.metrics
            .session_started_at_ms
            .store(started_at, Ordering::Relaxed);
        self.set_session_status(status);
        Ok(())
    }

    async fn stop_pipeline_locked(&self) {
        let handle = { self.pipeline.lock().await.take() };
        if let Some(handle) = handle {
            let _ = tauri::async_runtime::spawn_blocking(move || handle.stop()).await;
        }
        self.current_channel.lock().unwrap().take();
    }

    pub async fn stop_session(&self) {
        let _guard = self.start_lock.lock().await;
        let phase = self.status_snapshot().phase;
        if phase == "running" || phase == "loading" {
            self.update_phase("stopping");
        }
        let stop_started = Instant::now();
        self.stop_pipeline_locked().await;
        if let Ok(mut store) = self.transcript.lock() {
            if store.clear_draft() {
                self.emit_transcript_event(&TranscriptEvent::Draft { draft: None });
            }
        }
        self.tts.stop_all();
        self.meter.reset();
        self.metrics.session_started_at_ms.store(0, Ordering::Relaxed);
        let status = SessionStatus {
            phase: "idle".to_string(),
            ..SessionStatus::default()
        };
        self.set_session_status(status);
        if stop_started.elapsed().as_secs() > 3 {
            self.toast(
                "warning",
                "Session stop took longer than expected. Audio and STT workers were still shutting down."
                    .to_string(),
            );
        }
    }

    fn trigger_fatal_error(&self, sid: u64, message: String) {
        let phase = self.status_snapshot().phase;
        if phase != "running" && phase != "loading" {
            return;
        }
        let state = self.app.state::<Arc<AppState>>().inner().clone();
        tauri::async_runtime::spawn(async move {
            state.handle_fatal_error(sid, message).await;
        });
    }

    async fn handle_fatal_error(&self, sid: u64, message: String) {
        let _guard = self.start_lock.lock().await;
        if self.session_id.load(Ordering::SeqCst) != sid {
            return;
        }
        if self.status_snapshot().phase != "running" {
            return;
        }
        self.toast("error", message.clone());
        self.update_phase("stopping");
        self.stop_pipeline_locked().await;
        self.tts.stop_all();
        self.meter.reset();
        self.metrics.session_started_at_ms.store(0, Ordering::Relaxed);
        self.set_session_error(message);
    }

    pub fn update_settings(&self, mut new_settings: Settings) -> Result<Settings, String> {
        new_settings.sanitize();
        let old = self.settings_snapshot();
        save_settings(&self.config_dir, &new_settings)?;
        let enabled_changed = old.tts.enabled != new_settings.tts.enabled;
        {
            let mut guard = match self.settings.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *guard = new_settings.clone();
        }
        for id in old.translation.providers.keys() {
            let old_p = old.translation.provider_settings(id);
            let new_p = new_settings.translation.provider_settings(id);
            if old_p.base_url != new_p.base_url || old_p.api_key != new_p.api_key {
                self.model_cache.invalidate_provider(id);
            }
        }
        if enabled_changed {
            self.tts.set_enabled(new_settings.tts.enabled);
        }
        self.tts.refresh_config();
        overlay::apply_config(&self.app, &new_settings.overlay)?;
        Ok(new_settings)
    }

    pub fn update_overlay_config(&self, mut config: OverlayConfig) -> Result<OverlayConfig, String> {
        config.sanitize();
        let mut settings = self.settings_snapshot();
        settings.overlay = config.clone();
        settings.sanitize();
        save_settings(&self.config_dir, &settings)?;
        {
            let mut guard = match self.settings.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *guard = settings;
        }
        overlay::apply_config(&self.app, &config)?;
        Ok(config)
    }

    pub fn toggle_click_through(&self) -> Result<OverlayConfig, String> {
        let mut config = self.settings_snapshot().overlay;
        config.click_through = !config.click_through;
        self.update_overlay_config(config)
    }

    pub fn toggle_overlay(&self) -> Result<bool, String> {
        let config = self.settings_snapshot().overlay;
        overlay::toggle_overlay(&self.app, &config)
    }

    pub fn set_overlay_visible(&self, show: bool) -> Result<bool, String> {
        let config = self.settings_snapshot().overlay;
        overlay::show_overlay(&self.app, &config, show)
    }

    pub fn overlay_state(&self) -> OverlayStatePayload {
        OverlayStatePayload {
            config: self.settings_snapshot().overlay,
            transcript: self.snapshot(),
            visible: overlay::is_overlay_visible(&self.app),
        }
    }

    pub async fn fetch_models_for(
        &self,
        provider: String,
        force: bool,
    ) -> Result<ModelFetchResult, String> {
        let settings = self.settings_snapshot();
        let cfg = provider_connection_config(&settings, &provider)?;
        fetch_models(self.http.clone(), &self.model_cache, &provider, &cfg, force)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn ping_provider_for(&self, provider: String) -> PingResult {
        let settings = self.settings_snapshot();
        let cfg = match provider_connection_config(&settings, &provider) {
            Ok(cfg) => cfg,
            Err(err) => {
                return PingResult {
                    ok: false,
                    latency_ms: None,
                    error: Some(err),
                }
            }
        };
        let (ok, latency_ms, error) = ping_provider(self.http.clone(), &provider, &cfg).await;
        PingResult {
            ok,
            latency_ms,
            error,
        }
    }

    pub fn export_data(&self, format: &str) -> Result<(String, String), String> {
        let snapshot = self.snapshot();
        match format {
            "srt" => Ok((export::format_srt(&snapshot), "srt".to_string())),
            "txt" => Ok((export::format_txt(&snapshot), "txt".to_string())),
            "json" => Ok((export::format_json(&snapshot), "json".to_string())),
            other => Err(format!("Unsupported export format: {other}")),
        }
    }

    pub fn invalidate_models(&self) {
        self.model_cache.clear();
    }
}

fn model_search_dirs(data_dir: &Path, resource_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = vec![data_dir.join("models"), data_dir.to_path_buf()];
    if let Some(resource) = resource_dir {
        dirs.push(resource.join("models"));
        dirs.push(resource.to_path_buf());
        dirs.push(resource.join("resources").join("models"));
        dirs.push(resource.join("resources"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("models"));
            dirs.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("models"));
    }
    dirs
}

fn model_candidates_for_language(language: &str) -> Vec<String> {
    let base = language
        .trim()
        .to_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_string();
    let names: &[&str] = match base.as_str() {
        "en" | "ru" | "uk" => &["en-ru-uk.tzf", "en-es-it-pt.tzf", "en-fa.tzf", "en-km.tzf"],
        "es" | "it" | "pt" => &["en-es-it-pt.tzf"],
        "fr" | "de" => &["fr-de.tzf"],
        "fa" => &["en-fa.tzf"],
        "km" => &["en-km.tzf"],
        "vi" => &["vi.tzf"],
        "zh" => &["zh.tzf"],
        "ja" => &["ja.tzf"],
        "ko" => &["ko.tzf"],
        "hi" | "mr" | "ur" => &["hi-mr-ur.tzf"],
        "ta" | "te" | "kn" | "ml" => &["ta-te-kn-ml.tzf"],
        "tr" | "az" => &["tr-az.tzf"],
        "th" | "lo" => &["th-lo.tzf"],
        "id" | "ms" => &["id-ms.tzf"],
        "pl" | "cs" | "sk" => &["pl-cs-sk.tzf"],
        "nl" | "sv" | "no" | "da" | "is" | "af" => &["nl-sv-no-da-is-af.tzf"],
        "bg" | "sr" | "hr" | "bs" | "sl" | "mk" => &["bg-sr-hr-bs-sl-mk.tzf"],
        "hu" | "fi" | "et" => &["hu-fi-et.tzf"],
        "ka" | "hy" => &["ka-hy.tzf"],
        "kk" | "ky" => &["kk-ky.tzf"],
        "lt" | "lv" => &["lt-lv.tzf"],
        "ro" | "sq" => &["ro-sq.tzf"],
        "tt" | "ba" => &["tt-ba.tzf"],
        "gu" | "bn" | "pa" | "si" | "or" | "as" => &["gu-bn-pa-si-or-as.tzf", "bn.tzf"],
        "ar" => &["ar.tzf"],
        "el" => &["el.tzf"],
        "he" => &["he.tzf"],
        "mn" => &["mn.tzf"],
        "my" => &["my.tzf"],
        "tg" => &["tg.tzf"],
        "tk" => &["tk.tzf"],
        "yue" => &["yue.tzf"],
        "am" => &["am.tzf"],
        "be" => &["be.tzf"],
        "uz" => &["uz.tzf"],
        "ku" => &["ku.tzf"],
        _ => &[],
    };
    if names.is_empty() {
        if base.is_empty() {
            vec!["vi.tzf".to_string()]
        } else {
            vec![format!("{base}.tzf")]
        }
    } else {
        names.iter().map(|name| name.to_string()).collect()
    }
}

fn resolve_model_path(
    configured: &str,
    data_dir: &Path,
    resource_dir: Option<&Path>,
    kind: &str,
    language: &str,
) -> Result<PathBuf, String> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let path = PathBuf::from(trimmed);
        return Ok(if path.is_absolute() {
            path
        } else {
            data_dir.join(path)
        });
    }
    let dirs = model_search_dirs(data_dir, resource_dir);
    let names = if kind == "vad" {
        vec!["silero_vad.onnx".to_string(), "vad.onnx".to_string()]
    } else {
        model_candidates_for_language(language)
    };
    for dir in &dirs {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    let dir_list = dirs
        .iter()
        .take(4)
        .map(|dir| dir.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    if kind == "vad" {
        Err(format!(
            "Auto-detect could not find the Silero VAD model ({}). Searched: {}. Run scripts/setup-models.ps1, or set the VAD model path in Settings > Speech.",
            names.join(" / "),
            dir_list
        ))
    } else {
        Err(format!(
            "Auto-detect could not find a TinyASR model for source language '{}' (expected {}). Searched: {}. Run scripts/setup-models.ps1 -Languages {}, or set the ASR model path in Settings > Speech.",
            language,
            names.join(" / "),
            dir_list,
            language
        ))
    }
}

fn migrate_default_paths(settings: &mut Settings, data_dir: &Path) {
    let lib_name = if cfg!(windows) {
        "tinyasr.dll"
    } else if cfg!(target_os = "macos") {
        "libtinyasr.dylib"
    } else {
        "libtinyasr.so"
    };
    if Path::new(settings.stt.library_path.trim()) == data_dir.join("native").join(lib_name) {
        settings.stt.library_path.clear();
    }
    for model in ["en-ru-uk.tzf", "en.tzf", "vi.tzf"] {
        if Path::new(settings.stt.asr_model_path.trim()) == data_dir.join("models").join(model) {
            settings.stt.asr_model_path.clear();
        }
    }
    if Path::new(settings.stt.vad_model_path.trim())
        == data_dir.join("models").join("silero_vad.onnx")
    {
        settings.stt.vad_model_path.clear();
    }
    let default_vieneu = data_dir
        .join("vieneu")
        .join(if cfg!(windows) { "vieneu.exe" } else { "vieneu" });
    if Path::new(settings.tts.vieneu_path.trim()) == default_vieneu {
        settings.tts.vieneu_path.clear();
    }
    if settings.tts.host.trim() == "127.0.0.1" && settings.tts.port == 8080 {
        settings.tts.port = 18080;
    }
}

fn load_settings(data_dir: &Path, config_dir: &Path) -> Settings {
    let path = config_dir.join("settings.json");
    let mut settings = match std::fs::read_to_string(&path) {
        Ok(content) => {
            let trimmed = content.trim_start_matches('\u{feff}');
            serde_json::from_str::<Settings>(trimmed).unwrap_or_else(|_| {
                let _ = std::fs::rename(&path, config_dir.join("settings.broken.json"));
                Settings::with_defaults(data_dir)
            })
        }
        Err(_) => Settings::with_defaults(data_dir),
    };
    migrate_default_paths(&mut settings, data_dir);
    settings.sanitize();
    let _ = save_settings(config_dir, &settings);
    settings
}

fn save_settings(config_dir: &Path, settings: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(config_dir)
        .map_err(|e| format!("Cannot create settings directory {}: {e}", config_dir.display()))?;
    let path = config_dir.join("settings.json");
    let temp = config_dir.join("settings.json.tmp");
    let content = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Cannot serialize settings: {e}"))?;
    std::fs::write(&temp, content)
        .map_err(|e| format!("Cannot write settings file {}: {e}", temp.display()))?;
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&temp, &path)
        .map_err(|e| format!("Cannot replace settings file {}: {e}", path.display()))?;
    Ok(())
}

fn provider_connection_config(
    settings: &Settings,
    provider: &str,
) -> Result<ProviderConfig, String> {
    let info = provider_info(provider)
        .ok_or_else(|| format!("Unknown translation provider '{provider}'"))?;
    let ps = settings.translation.provider_settings(provider);
    let base_url = ps.effective_base_url(provider);
    if base_url.trim().is_empty() {
        return Err(format!(
            "Provider {} has no base URL configured.",
            info.name
        ));
    }
    if info.requires_api_key && ps.api_key.trim().is_empty() {
        return Err(format!(
            "{} requires an API key. Add it in Settings > Providers.",
            info.name
        ));
    }
    Ok(ProviderConfig {
        provider_id: provider.to_string(),
        base_url,
        api_key: ps.api_key.trim().to_string(),
        model: ps.model.trim().to_string(),
        temperature: settings.translation.temperature,
        source_language: settings.translation.source_language.clone(),
        target_language: settings.translation.target_language.clone(),
    })
}

pub fn provider_config_for(settings: &Settings, provider: &str) -> Result<ProviderConfig, String> {
    let info = provider_info(provider)
        .ok_or_else(|| format!("Unknown translation provider '{provider}'"))?;
    let mut cfg = provider_connection_config(settings, provider)?;
    if provider == "local" {
        if cfg.model.is_empty() {
            cfg.model = "local".to_string();
        }
        return Ok(cfg);
    }
    if cfg.model.is_empty() {
        return Err(format!(
            "No model is selected for {}. Use Refresh models in the provider selector and pick a model.",
            info.name
        ));
    }
    Ok(cfg)
}

impl AppState {
    fn handle_draft_text(&self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            let changed = match self.transcript.lock() {
                Ok(mut store) => store.clear_draft(),
                Err(poisoned) => poisoned.into_inner().clear_draft(),
            };
            if changed {
                self.emit_transcript_event(&TranscriptEvent::Draft { draft: None });
            }
            return;
        }
        let changed_draft = {
            let mut store = match self.transcript.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.upsert_draft_source(trimmed.to_string())
        };
        let Some(draft) = changed_draft else {
            return;
        };
        self.emit_transcript_event(&TranscriptEvent::Draft {
            draft: Some(draft),
        });

        let settings = self.settings_snapshot();
        if !settings.translation.partial_enabled {
            let updated = match self.transcript.lock() {
                Ok(mut store) => store.set_draft_status("disabled", None),
                Err(poisoned) => poisoned.into_inner().set_draft_status("disabled", None),
            };
            if let Some(updated) = updated {
                self.emit_transcript_event(&TranscriptEvent::Draft {
                    draft: Some(updated),
                });
            }
            return;
        }
        if settings
            .translation
            .source_language
            .eq_ignore_ascii_case(&settings.translation.target_language)
        {
            let updated = match self.transcript.lock() {
                Ok(mut store) => store.set_draft_status("done", Some(trimmed.to_string())),
                Err(poisoned) => poisoned
                    .into_inner()
                    .set_draft_status("done", Some(trimmed.to_string())),
            };
            if let Some(updated) = updated {
                self.emit_transcript_event(&TranscriptEvent::Draft {
                    draft: Some(updated),
                });
            }
            return;
        }
        let config = match provider_config_for(&settings, &settings.translation.provider) {
            Ok(config) => config,
            Err(message) => {
                let updated = match self.transcript.lock() {
                    Ok(mut store) => store.set_draft_error(message),
                    Err(poisoned) => poisoned.into_inner().set_draft_error(message),
                };
                if let Some(updated) = updated {
                    self.emit_transcript_event(&TranscriptEvent::Draft {
                        draft: Some(updated),
                    });
                }
                return;
            }
        };
        let (revision, draft) = {
            let mut store = match self.transcript.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match store.begin_draft_revision("debouncing") {
                Some(value) => value,
                None => return,
            }
        };
        self.emit_transcript_event(&TranscriptEvent::Draft {
            draft: Some(draft),
        });
        let job = TranslationJob {
            segment_id: None,
            revision,
            kind: JobKind::Partial,
            text: trimmed.to_string(),
            config,
            debounce_ms: settings.translation.partial_debounce_ms,
            max_retries: 0,
            queued_at_ms: now_ms(),
        };
        let _ = self.mt_tx.send(job);
    }

    fn handle_commit(&self, text: &str, start: f64, end: f64) {
        let segment = {
            let mut store = match self.transcript.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.create_segment(text.to_string(), start, end)
        };
        self.emit_transcript_event(&TranscriptEvent::Segment {
            segment: segment.clone(),
        });
        let settings = self.settings_snapshot();
        if settings
            .translation
            .source_language
            .eq_ignore_ascii_case(&settings.translation.target_language)
        {
            let updated = match self.transcript.lock() {
                Ok(mut store) => {
                    store.complete_local_segment(segment.id, text, "source equals target")
                }
                Err(poisoned) => poisoned.into_inner().complete_local_segment(
                    segment.id,
                    text,
                    "source equals target",
                ),
            };
            if let Some(updated) = updated {
                self.emit_transcript_event(&TranscriptEvent::Segment {
                    segment: updated,
                });
                if self.status_snapshot().phase == "running" {
                    self.tts.enqueue(
                        text.to_string(),
                        settings.translation.target_language.clone(),
                        false,
                    );
                }
            }
            return;
        }
        let config = match provider_config_for(&settings, &settings.translation.provider) {
            Ok(config) => config,
            Err(message) => {
                self.metrics
                    .translation_errors
                    .fetch_add(1, Ordering::Relaxed);
                let updated = match self.transcript.lock() {
                    Ok(mut store) => store.finish_translation(
                        segment.id,
                        1,
                        Err(message),
                        0,
                        "unconfigured",
                        "",
                    ),
                    Err(poisoned) => poisoned.into_inner().finish_translation(
                        segment.id,
                        1,
                        Err(message),
                        0,
                        "unconfigured",
                        "",
                    ),
                };
                if let Some(updated) = updated {
                    self.emit_transcript_event(&TranscriptEvent::Segment {
                        segment: updated,
                    });
                }
                return;
            }
        };
        self.metrics
            .translation_requests
            .fetch_add(1, Ordering::Relaxed);
        let job = TranslationJob {
            segment_id: Some(segment.id),
            revision: 1,
            kind: JobKind::Final,
            text: text.to_string(),
            config,
            debounce_ms: 0,
            max_retries: settings.translation.max_retries,
            queued_at_ms: now_ms(),
        };
        if self.mt_tx.send(job).is_err() {
            metrics_error(self, segment.id, "Translation worker is not running");
        }
    }
}

fn metrics_error(state: &AppState, segment_id: u64, message: &str) {
    state
        .metrics
        .translation_errors
        .fetch_add(1, Ordering::Relaxed);
    let updated = match state.transcript.lock() {
        Ok(mut store) => {
            store.finish_translation(segment_id, 1, Err(message.to_string()), 0, "", "")
        }
        Err(poisoned) => poisoned.into_inner().finish_translation(
            segment_id,
            1,
            Err(message.to_string()),
            0,
            "",
            "",
        ),
    };
    if let Some(updated) = updated {
        state.emit_transcript_event(&TranscriptEvent::Segment {
            segment: updated,
        });
    }
}

impl SttHandler for AppState {
    fn on_draft(&self, text: &str) {
        self.handle_draft_text(text);
    }

    fn on_latency(&self, ms: u64) {
        self.metrics
            .stt_latency_ms
            .store(ms, Ordering::Relaxed);
    }

    fn on_commit(&self, text: &str, start: f64, end: f64, _words: &[SttWord]) {
        self.handle_commit(text, start, end);
    }

    fn on_eou(&self, at: f64, _p: f64) {
        self.emit_transcript_event(&TranscriptEvent::Eou { at });
    }

    fn on_error(&self, message: String) {
        let sid = self.session_id.load(Ordering::SeqCst);
        self.trigger_fatal_error(sid, format!("Speech recognition stopped: {message}"));
    }

    fn on_finished(&self) {}
}

impl TranslationSink for AppState {
    fn on_delta(&self, job: &TranslationJob, full_text: &str) {
        if job.kind == JobKind::Final {
            let Some(id) = job.segment_id else { return };
            let updated = match self.transcript.lock() {
                Ok(mut store) => store.update_translation_text(id, job.revision, full_text),
                Err(poisoned) => poisoned
                    .into_inner()
                    .update_translation_text(id, job.revision, full_text),
            };
            if let Some(segment) = updated {
                self.metrics.mt_latency_ms.store(
                    now_ms().saturating_sub(job.queued_at_ms),
                    Ordering::Relaxed,
                );
                self.emit_transcript_event(&TranscriptEvent::Segment { segment });
            }
        } else {
            let updated = match self.transcript.lock() {
                Ok(mut store) => {
                    store.update_draft_translation(job.revision, full_text, "streaming")
                }
                Err(poisoned) => poisoned.into_inner().update_draft_translation(
                    job.revision,
                    full_text,
                    "streaming",
                ),
            };
            if let Some(draft) = updated {
                self.emit_transcript_event(&TranscriptEvent::Draft {
                    draft: Some(draft),
                });
            }
        }
    }

    fn on_complete(&self, job: &TranslationJob, result: Result<String, ProviderError>) {
        let latency_ms = now_ms().saturating_sub(job.queued_at_ms);
        if job.kind == JobKind::Final {
            let Some(id) = job.segment_id else { return };
            let result = match result {
                Ok(text) => {
                    self.metrics
                        .mt_latency_ms
                        .store(latency_ms, Ordering::Relaxed);
                    Ok(text)
                }
                Err(err) => {
                    if err.is_cancelled() {
                        return;
                    }
                    self.metrics
                        .translation_errors
                        .fetch_add(1, Ordering::Relaxed);
                    Err(err.to_string())
                }
            };
            let ok_text = result.as_ref().ok().cloned();
            let updated = match self.transcript.lock() {
                Ok(mut store) => store.finish_translation(
                    id,
                    job.revision,
                    result,
                    latency_ms,
                    &job.config.provider_id,
                    &job.config.model_or_local(),
                ),
                Err(poisoned) => poisoned.into_inner().finish_translation(
                    id,
                    job.revision,
                    result,
                    latency_ms,
                    &job.config.provider_id,
                    &job.config.model_or_local(),
                ),
            };
            if let Some(segment) = updated {
                self.emit_transcript_event(&TranscriptEvent::Segment { segment });
                if let Some(text) = ok_text {
                    if !text.trim().is_empty() && self.status_snapshot().phase == "running" {
                        self.tts.enqueue(
                            text,
                            job.config.target_language.clone(),
                            false,
                        );
                    }
                }
            }
        } else {
            let result = match result {
                Ok(text) => Ok(text),
                Err(err) => {
                    if err.is_cancelled() {
                        return;
                    }
                    Err(err.to_string())
                }
            };
            let updated = match self.transcript.lock() {
                Ok(mut store) => store.finish_draft_translation(job.revision, result),
                Err(poisoned) => poisoned
                    .into_inner()
                    .finish_draft_translation(job.revision, result),
            };
            if let Some(draft) = updated {
                self.emit_transcript_event(&TranscriptEvent::Draft {
                    draft: Some(draft),
                });
            }
        }
    }
}

pub async fn bootstrap_command(state: Arc<AppState>) -> Result<Bootstrap, String> {
    let sources = tauri::async_runtime::spawn_blocking(list_sources)
        .await
        .map_err(|e| format!("Audio discovery task failed: {e}"))?;
    Ok(state.build_bootstrap(sources))
}

pub async fn refresh_sources_command() -> Result<AudioSources, String> {
    tauri::async_runtime::spawn_blocking(list_sources)
        .await
        .map_err(|e| format!("Audio discovery task failed: {e}"))
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_default_paths_to_auto_detection() {
        let data_dir = Path::new("/tmp/live-trans-data");
        let mut settings = Settings::with_defaults(data_dir);
        settings.stt.library_path = data_dir
            .join("native")
            .join(if cfg!(windows) { "tinyasr.dll" } else { "libtinyasr.so" })
            .to_string_lossy()
            .to_string();
        settings.stt.asr_model_path = data_dir
            .join("models")
            .join("en-ru-uk.tzf")
            .to_string_lossy()
            .to_string();
        settings.stt.vad_model_path = data_dir
            .join("models")
            .join("silero_vad.onnx")
            .to_string_lossy()
            .to_string();
        settings.tts.vieneu_path = data_dir
            .join("vieneu")
            .join(if cfg!(windows) { "vieneu.exe" } else { "vieneu" })
            .to_string_lossy()
            .to_string();
        migrate_default_paths(&mut settings, data_dir);
        assert!(settings.stt.library_path.is_empty());
        assert!(settings.stt.asr_model_path.is_empty());
        assert!(settings.stt.vad_model_path.is_empty());
        assert!(settings.tts.vieneu_path.is_empty());
    }

    #[test]
    fn auto_resolves_model_by_language_and_vad_from_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("vi.tzf"), b"model").unwrap();
        std::fs::write(models.join("silero_vad.onnx"), b"vad").unwrap();
        let asr = resolve_model_path("", dir.path(), None, "asr", "vi").unwrap();
        assert_eq!(asr, models.join("vi.tzf"));
        let vad = resolve_model_path("", dir.path(), None, "vad", "").unwrap();
        assert_eq!(vad, models.join("silero_vad.onnx"));
        assert!(resolve_model_path("", dir.path(), None, "asr", "ja").is_err());
    }

    #[test]
    fn explicit_model_path_is_preserved_and_relative_paths_resolve_to_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        let abs = dir.path().join("custom.tzf");
        assert_eq!(
            resolve_model_path(abs.to_string_lossy().as_ref(), dir.path(), None, "asr", "vi")
                .unwrap(),
            abs
        );
        assert_eq!(
            resolve_model_path("models/custom.tzf", dir.path(), None, "asr", "vi").unwrap(),
            dir.path().join("models/custom.tzf")
        );
    }
}