use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
#[cfg(windows)]
use std::path::Path;
use std::time::Duration;

use reqwest::Client;
use serde_json::json;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::player::{spawn_player, PlayerCommand, PlayerHandle};
use super::queue::{EnqueueDecision, TtsItem, TtsQueue};
use crate::mt::providers::default_client;
use crate::settings::{Settings, TtsFallback, TtsPolicy, TtsProviderKind};

pub trait TtsNotifier: Send + Sync + 'static {
    fn error(&self, message: String);
    fn speaking_changed(&self, speaking: bool);
}

pub enum TtsCommand {
    Enqueue { item: TtsItem, force: bool },
    SetEnabled(bool),
    RefreshConfig,
    StopAll,
    Shutdown,
}

struct ActiveSynth {
    handle: JoinHandle<Option<Result<Vec<u8>, String>>>,
    cancel: CancellationToken,
}

pub struct TtsService {
    tx: mpsc::UnboundedSender<TtsCommand>,
    enabled: Arc<AtomicBool>,
    speaking: Arc<AtomicBool>,
    queue_depth: Arc<AtomicUsize>,
    dropped: Arc<AtomicU64>,
    duck_gain: Arc<AtomicU32>,
    duck_enabled: Arc<AtomicBool>,
    settings: Arc<RwLock<Settings>>,
    player: Mutex<Option<PlayerHandle>>,
    worker: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl TtsService {
    pub fn new(
        settings: Arc<RwLock<Settings>>,
        notifier: Arc<dyn TtsNotifier>,
        duck_gain: Arc<AtomicU32>,
        search_dirs: Vec<PathBuf>,
    ) -> Result<Arc<Self>, String> {
        let search_dirs = Arc::new(search_dirs);
        let speaking = Arc::new(AtomicBool::new(false));
        let enabled = Arc::new(AtomicBool::new(
            settings
                .read()
                .map(|s| s.tts.enabled)
                .unwrap_or(false),
        ));
        let queue_depth = Arc::new(AtomicUsize::new(0));
        let dropped = Arc::new(AtomicU64::new(0));
        let duck_enabled = Arc::new(AtomicBool::new(
            settings
                .read()
                .map(|s| s.tts.mic_ducking)
                .unwrap_or(true),
        ));

        let player = spawn_player(speaking.clone(), notifier.clone())?;
        let player_tx = player.tx.clone();
        let (tx, rx) = mpsc::unbounded_channel();
        let client = default_client();
        let vieneu_child: Arc<tokio::sync::Mutex<Option<tokio::process::Child>>> =
            Arc::new(tokio::sync::Mutex::new(None));

        let worker = tauri::async_runtime::spawn(worker_loop(
            rx,
            settings.clone(),
            notifier,
            player_tx,
            enabled.clone(),
            queue_depth.clone(),
            dropped.clone(),
            client,
            vieneu_child,
            search_dirs.clone(),
        ));

        {
            let speaking = speaking.clone();
            let duck_gain = duck_gain.clone();
            let duck_enabled = duck_enabled.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let duck = if duck_enabled.load(Ordering::Relaxed) && speaking.load(Ordering::Relaxed) {
                        0.0f32
                    } else {
                        1.0f32
                    };
                    duck_gain.store(duck.to_bits(), Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
            });
        }

        Ok(Arc::new(Self {
            tx,
            settings,
            enabled,
            speaking,
            queue_depth,
            dropped,
            duck_gain,
            duck_enabled,
            player: Mutex::new(Some(player)),
            worker: Mutex::new(Some(worker)),
        }))
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
        let _ = self.tx.send(TtsCommand::SetEnabled(enabled));
    }

    pub fn enqueue(&self, text: String, target_language: String, force: bool) {
        if text.trim().is_empty() {
            return;
        }
        if !force && !self.enabled.load(Ordering::SeqCst) {
            return;
        }
        let _ = self.tx.send(TtsCommand::Enqueue {
            item: TtsItem {
                text: text.trim().to_string(),
                target_language,
            },
            force,
        });
    }

    pub fn stop_all(&self) {
        let _ = self.tx.send(TtsCommand::StopAll);
    }

    pub fn refresh_config(&self) {
        let duck = match self.settings.read() {
            Ok(guard) => guard.tts.mic_ducking,
            Err(poisoned) => poisoned.into_inner().tts.mic_ducking,
        };
        self.duck_enabled.store(duck, Ordering::SeqCst);
        if !duck {
            self.duck_gain.store(1.0f32.to_bits(), Ordering::Relaxed);
        }
        let _ = self.tx.send(TtsCommand::RefreshConfig);
    }

    pub fn set_ducking_enabled(&self, enabled: bool) {
        self.duck_enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.duck_gain.store(1.0f32.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking.load(Ordering::Relaxed)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn queue_depth(&self) -> usize {
        self.queue_depth.load(Ordering::Relaxed)
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(TtsCommand::Shutdown);
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                handle.abort();
            }
        }
        if let Ok(mut guard) = self.player.lock() {
            if let Some(player) = guard.take() {
                player.shutdown();
            }
        }
    }
}

fn snapshot(settings: &Arc<RwLock<Settings>>) -> Settings {
    match settings.read() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn apply_command(
    cmd: TtsCommand,
    queue: &mut TtsQueue,
    active: &mut Option<ActiveSynth>,
    settings: &Arc<RwLock<Settings>>,
    player_tx: &std::sync::mpsc::Sender<PlayerCommand>,
    enabled: &Arc<AtomicBool>,
    dropped: &Arc<AtomicU64>,
) -> bool {
    match cmd {
        TtsCommand::Enqueue { item, force } => {
            if !force && !enabled.load(Ordering::SeqCst) {
                return true;
            }
            let current = snapshot(settings);
            queue.set_config(current.tts.policy.clone(), current.tts.max_pending);
            let policy = current.tts.policy.clone();
            let decision = queue.enqueue(item);
            match decision {
                EnqueueDecision::Queued => {}
                EnqueueDecision::RejectedFull { .. } => {
                    dropped.fetch_add(1, Ordering::Relaxed);
                }
                EnqueueDecision::DroppedOld { dropped: items } => {
                    dropped.fetch_add(items.len() as u64, Ordering::Relaxed);
                }
                EnqueueDecision::ReplacedLatest { dropped: items } => {
                    dropped.fetch_add(items.len() as u64, Ordering::Relaxed);
                }
            }
            if policy == TtsPolicy::ReplaceLatest {
                if let Some(a) = active.take() {
                    a.cancel.cancel();
                    a.handle.abort();
                }
                let _ = player_tx.send(PlayerCommand::Stop);
            }
        }
        TtsCommand::SetEnabled(value) => {
            enabled.store(value, Ordering::SeqCst);
            if !value {
                queue.clear();
                if let Some(a) = active.take() {
                    a.cancel.cancel();
                    a.handle.abort();
                }
                let _ = player_tx.send(PlayerCommand::Stop);
            }
        }
        TtsCommand::RefreshConfig => {
            let current = snapshot(settings);
            queue.set_config(current.tts.policy.clone(), current.tts.max_pending);
            let _ = player_tx.send(PlayerCommand::SetVolume(current.tts.volume));
        }
        TtsCommand::StopAll => {
            queue.clear();
            if let Some(a) = active.take() {
                a.cancel.cancel();
                a.handle.abort();
            }
            let _ = player_tx.send(PlayerCommand::Stop);
        }
        TtsCommand::Shutdown => {
            queue.clear();
            if let Some(a) = active.take() {
                a.cancel.cancel();
                a.handle.abort();
            }
            let _ = player_tx.send(PlayerCommand::Shutdown);
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
async fn worker_loop(
    mut rx: mpsc::UnboundedReceiver<TtsCommand>,
    settings: Arc<RwLock<Settings>>,
    notifier: Arc<dyn TtsNotifier>,
    player_tx: std::sync::mpsc::Sender<PlayerCommand>,
    enabled: Arc<AtomicBool>,
    queue_depth: Arc<AtomicUsize>,
    dropped: Arc<AtomicU64>,
    client: Client,
    vieneu_child: Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    search_dirs: Arc<Vec<PathBuf>>,
) {
    let initial = snapshot(&settings);
    let mut queue = TtsQueue::new(initial.tts.policy.clone(), initial.tts.max_pending);
    let mut active: Option<ActiveSynth> = None;
    let mut channel_open = true;
    let mut shutting_down = false;

    enum Event {
        Cmd(Option<TtsCommand>),
        Synth(Option<Result<Vec<u8>, String>>),
    }

    while !shutting_down {
        while let Ok(cmd) = rx.try_recv() {
            if !apply_command(
                cmd,
                &mut queue,
                &mut active,
                &settings,
                &player_tx,
                &enabled,
                &dropped,
            ) {
                shutting_down = true;
                break;
            }
        }
        if shutting_down {
            break;
        }

        if active.is_none() {
            if let Some(item) = queue.pop() {
                active = Some(spawn_synth(
                    item,
                    &settings,
                    &client,
                    &vieneu_child,
                    &search_dirs,
                ));
            }
        }
        queue_depth.store(
            queue.len() + usize::from(active.is_some()),
            Ordering::Relaxed,
        );

        if !channel_open && active.is_none() && queue.is_empty() {
            break;
        }

        let has_active = active.is_some();
        let event = tokio::select! {
            cmd = rx.recv(), if channel_open => Event::Cmd(cmd),
            res = async {
                match active.as_mut() {
                    Some(a) => (&mut a.handle).await.unwrap_or_else(|e| {
                        Some(Err(format!("TTS synthesis task failed: {e}")))
                    }),
                    None => None,
                }
            }, if has_active => Event::Synth(res),
        };

        match event {
            Event::Cmd(Some(cmd)) => {
                if !apply_command(
                    cmd,
                    &mut queue,
                    &mut active,
                    &settings,
                    &player_tx,
                    &enabled,
                    &dropped,
                ) {
                    shutting_down = true;
                }
            }
            Event::Cmd(None) => channel_open = false,
            Event::Synth(result) => {
                active = None;
                if let Some(result) = result {
                    match result {
                        Ok(wav) => {
                            let volume = snapshot(&settings).tts.volume;
                            let _ = player_tx.send(PlayerCommand::Play { wav, volume });
                        }
                        Err(err) => notifier.error(format!("TTS: {err}")),
                    }
                }
            }
        }
    }
    queue_depth.store(0, Ordering::Relaxed);
}

fn spawn_synth(
    item: TtsItem,
    settings: &Arc<RwLock<Settings>>,
    client: &Client,
    vieneu_child: &Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    search_dirs: &Arc<Vec<PathBuf>>,
) -> ActiveSynth {
    let settings_snapshot = snapshot(settings);
    let cancel = CancellationToken::new();
    let cancel_task = cancel.clone();
    let client = client.clone();
    let child = vieneu_child.clone();
    let search_dirs = search_dirs.clone();
    let handle = tokio::spawn(async move {
        let result = synthesize(
            &client,
            &item.text,
            &item.target_language,
            &settings_snapshot,
            &cancel_task,
            &child,
            &search_dirs,
        )
        .await;
        if cancel_task.is_cancelled() {
            None
        } else {
            Some(result)
        }
    });
    ActiveSynth { handle, cancel }
}

async fn synthesize(
    client: &Client,
    text: &str,
    target_language: &str,
    settings: &Settings,
    cancel: &CancellationToken,
    vieneu_child: &Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    search_dirs: &[PathBuf],
) -> Result<Vec<u8>, String> {
    let tts = &settings.tts;
    let lang = if target_language.trim().is_empty() {
        settings.translation.target_language.as_str()
    } else {
        target_language.trim()
    };
    let lang_base = lang.split(['-', '_']).next().unwrap_or(lang).to_lowercase();
    let mut errors: Vec<String> = Vec::new();
    let mut primary_tried = false;

    match tts.provider {
        TtsProviderKind::Vieneu => {
            if lang_base == "vi" {
                primary_tried = true;
                match synth_vieneu(client, text, settings, cancel, vieneu_child, search_dirs).await {
                    Ok(wav) => return Ok(wav),
                    Err(err) => errors.push(format!("VieNeu-TTS: {err}")),
                }
            } else {
                errors.push(format!(
                    "VieNeu-TTS skipped for target language '{lang}' because it is optimized for Vietnamese"
                ));
            }
        }
        TtsProviderKind::OpenAiCompatible => {
            primary_tried = true;
            match synth_openai_compatible(client, text, settings, "configured TTS provider", cancel)
                .await
            {
                Ok(wav) => return Ok(wav),
                Err(err) => errors.push(format!("OpenAI-compatible TTS: {err}")),
            }
        }
        TtsProviderKind::System => {
            primary_tried = true;
            match synth_system(text, cancel).await {
                Ok(wav) => return Ok(wav),
                Err(err) => errors.push(format!("System TTS: {err}")),
            }
        }
    }

    match tts.fallback {
        TtsFallback::None => {}
        TtsFallback::OpenAiCompatible => {
            if !(primary_tried && tts.provider == TtsProviderKind::OpenAiCompatible) {
                match synth_openai_compatible(
                    client,
                    text,
                    settings,
                    "fallback OpenAI-compatible provider",
                    cancel,
                )
                .await
                {
                    Ok(wav) => return Ok(wav),
                    Err(err) => errors.push(format!("Fallback OpenAI-compatible TTS: {err}")),
                }
            }
        }
        TtsFallback::System => {
            if !(primary_tried && tts.provider == TtsProviderKind::System) {
                match synth_system(text, cancel).await {
                    Ok(wav) => return Ok(wav),
                    Err(err) => errors.push(format!("Fallback system TTS: {err}")),
                }
            }
        }
    }

    Err(format!(
        "no TTS provider could synthesize speech. {}",
        errors.join(" | ")
    ))
}

fn validate_wav(bytes: &[u8], provider: &str) -> Result<Vec<u8>, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(format!(
            "{provider} returned {} bytes that are not a valid WAV file",
            bytes.len()
        ));
    }
    Ok(bytes.to_vec())
}

fn client_base(host: &str, port: u16) -> String {
    let host = host.trim();
    let host = if host.is_empty() || host == "0.0.0.0" || host == "::" {
        "127.0.0.1"
    } else {
        host
    };
    format!("http://{host}:{port}")
}

fn vieneu_binary_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["vieneu.exe", "vieneu"]
    } else {
        &["vieneu", "vieneu.exe"]
    }
}

pub fn resolve_vieneu_binary(
    configured: &str,
    search_dirs: &[PathBuf],
) -> Result<PathBuf, String> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let path = PathBuf::from(trimmed);
        if path.is_file() {
            return Ok(path);
        }
        if path.is_relative() {
            for dir in search_dirs {
                let candidate = dir.join(&path);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
        return Err(format!(
            "VieNeu-TTS binary was not found at the configured path '{trimmed}'."
        ));
    }

    if let Ok(env_bin) = std::env::var("VIENEU_BIN") {
        let trimmed_env = env_bin.trim();
        if !trimmed_env.is_empty() {
            let path = PathBuf::from(trimmed_env);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    if let Ok(env_home) = std::env::var("VIENEU_HOME") {
        let home = PathBuf::from(env_home.trim());
        for name in vieneu_binary_names() {
            let candidate = home.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in vieneu_binary_names() {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }

    let mut dirs: Vec<PathBuf> = search_dirs.to_vec();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd);
    }
    for dir in dirs {
        for name in vieneu_binary_names() {
            for candidate in [
                dir.join(name),
                dir.join("vieneu").join(name),
                dir.join("bin").join(name),
            ] {
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    Err(
        "VieNeu-TTS binary was not found automatically. Add it to PATH, place it in the app data folder (vieneu/vieneu.exe), in application resources, or next to the application, or run scripts/setup-vieneu.ps1. You can also override the path in Settings > TTS."
            .to_string(),
    )
}

async fn health_ok(client: &Client, base: &str) -> bool {
    matches!(
        client
            .get(format!("{base}/health"))
            .timeout(Duration::from_millis(900))
            .send()
            .await,
        Ok(response) if response.status().is_success()
    )
}

async fn ensure_vieneu_server(
    client: &Client,
    settings: &Settings,
    cancel: &CancellationToken,
    vieneu_child: &Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    search_dirs: &[PathBuf],
) -> Result<String, String> {
    let tts = &settings.tts;
    let base = client_base(&tts.host, tts.port);
    if health_ok(client, &base).await {
        return Ok(base);
    }
    if !tts.auto_spawn {
        return Err(format!(
            "server is not reachable at {base} and automatic startup is disabled. Start 'vieneu serve --host {} --port {}' manually or enable auto-spawn.",
            tts.host, tts.port
        ));
    }
    let binary = resolve_vieneu_binary(&tts.vieneu_path, search_dirs)
        .map_err(|err| format!("server is not reachable at {base} and {err}"))?;
    let bind_host = if tts.host.trim().is_empty()
        || tts.host.trim() == "0.0.0.0"
        || tts.host.trim() == "::"
    {
        "127.0.0.1"
    } else {
        tts.host.trim()
    };
    if let Err(err) = std::net::TcpListener::bind((bind_host, tts.port)) {
        return Err(format!(
            "server is not reachable at {base} and port {} on {bind_host} is unavailable: {err}. Choose another port in Settings > TTS.",
            tts.port
        ));
    }

    let log_path = std::env::temp_dir().join(format!("live-trans-vieneu-{}.log", std::process::id()));
    let mut guard = vieneu_child.lock().await;
    let mut spawn_new = true;
    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(Some(_)) => {
                *guard = None;
            }
            Ok(None) => spawn_new = false,
            Err(_) => {
                *guard = None;
            }
        }
    }
    if spawn_new {
        let log_file = std::fs::File::create(&log_path)
            .map_err(|e| format!("cannot create VieNeu-TTS log file {}: {e}", log_path.display()))?;
        let log_err = log_file
            .try_clone()
            .map_err(|e| format!("cannot prepare VieNeu-TTS log file: {e}"))?;
        let mut cmd = Command::new(&binary);
        cmd.arg("serve")
            .arg("--host")
            .arg(&tts.host)
            .arg("--port")
            .arg(tts.port.to_string())
            .arg("--model")
            .arg(tts.vieneu_model.trim())
            .arg("--idle-timeout")
            .arg("120")
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_err))
            .kill_on_drop(true);
        if let Some(parent) = binary.parent() {
            if parent.is_dir() {
                cmd.current_dir(parent);
            }
        }
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }
        let child = cmd.spawn().map_err(|e| {
            format!(
                "cannot start VieNeu-TTS binary {}: {e}",
                binary.display()
            )
        })?;
        *guard = Some(child);
    }
    drop(guard);

    for _ in 0..100 {
        if cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }
        if health_ok(client, &base).await {
            return Ok(base);
        }
        tokio::select! {
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
        }
    }
    Err(format!(
        "VieNeu-TTS did not become ready at {base} within 30 seconds. Check the server log at {}.",
        log_path.display()
    ))
}

async fn synth_vieneu(
    client: &Client,
    text: &str,
    settings: &Settings,
    cancel: &CancellationToken,
    vieneu_child: &Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    search_dirs: &[PathBuf],
) -> Result<Vec<u8>, String> {
    let base = ensure_vieneu_server(client, settings, cancel, vieneu_child, search_dirs).await?;
    let tts = &settings.tts;
    let body = json!({
        "model": "tts-1",
        "input": text,
        "voice": tts.voice.trim(),
        "response_format": "wav",
        "speed": tts.speed
    });
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".to_string()),
        res = client
            .post(format!("{base}/v1/audio/speech"))
            .timeout(Duration::from_secs(180))
            .json(&body)
            .send() => res.map_err(|e| format!("request failed: {}", e.without_url())),
    }?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!(
            "server returned HTTP {}: {}",
            status.as_u16(),
            body.chars().take(300).collect::<String>()
        ));
    }
    let bytes = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".to_string()),
        res = response.bytes() => res.map_err(|e| format!("cannot read response: {}", e.without_url())),
    }?;
    validate_wav(&bytes, "VieNeu-TTS")
}

async fn synth_openai_compatible(
    client: &Client,
    text: &str,
    settings: &Settings,
    label: &str,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, String> {
    let tts = &settings.tts;
    let base = tts.fallback_base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err(format!(
            "{label} has no base URL configured. Set it in Settings > Speech models."
        ));
    }
    let body = json!({
        "model": tts.fallback_model.trim(),
        "input": text,
        "voice": tts.fallback_voice.trim(),
        "response_format": "wav"
    });
    let mut request = client
        .post(format!("{base}/audio/speech"))
        .timeout(Duration::from_secs(120))
        .json(&body);
    if !tts.fallback_api_key.trim().is_empty() {
        request = request.bearer_auth(tts.fallback_api_key.trim());
    }
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".to_string()),
        res = request.send() => res.map_err(|e| format!("request failed: {}", e.without_url())),
    }?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(format!(
            "provider returned HTTP {}: {}",
            status.as_u16(),
            body.chars().take(300).collect::<String>()
        ));
    }
    let bytes = tokio::select! {
        _ = cancel.cancelled() => return Err("cancelled".to_string()),
        res = response.bytes() => res.map_err(|e| format!("cannot read response: {}", e.without_url())),
    }?;
    validate_wav(&bytes, label)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_path(extension: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "live-trans-tts-{}-{}-{}.{}",
        std::process::id(),
        millis,
        n,
        extension
    ))
}

#[cfg(windows)]
async fn synth_system(text: &str, cancel: &CancellationToken) -> Result<Vec<u8>, String> {
    let text_path = unique_temp_path("txt");
    let wav_path = unique_temp_path("wav");
    let script_path = unique_temp_path("ps1");
    std::fs::write(&text_path, text.as_bytes()).map_err(|e| format!("cannot write temp text: {e}"))?;
    let ps_quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''"));
    let script = format!(
        "Add-Type -AssemblyName System.Speech\r\n$text = [System.IO.File]::ReadAllText({}, [System.Text.Encoding]::UTF8)\r\n$s = New-Object System.Speech.Synthesis.SpeechSynthesizer\r\n$s.SetOutputToWaveFile({})\r\n$s.Speak($text)\r\n$s.Dispose()\r\n",
        ps_quote(&text_path),
        ps_quote(&wav_path)
    );
    std::fs::write(&script_path, script).map_err(|e| format!("cannot write temp script: {e}"))?;

    let result = async {
        let output = tokio::select! {
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
            res = Command::new("powershell.exe")
                .arg("-NoProfile")
                .arg("-NonInteractive")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(&script_path)
                .output() => res.map_err(|e| format!("cannot start Windows speech synthesizer: {e}"))?,
        };
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Windows SAPI failed: {}",
                stderr.chars().take(300).collect::<String>()
            ));
        }
        let bytes = std::fs::read(&wav_path)
            .map_err(|e| format!("Windows SAPI did not produce audio: {e}"))?;
        validate_wav(&bytes, "Windows SAPI")
    }
    .await;

    let _ = std::fs::remove_file(&text_path);
    let _ = std::fs::remove_file(&script_path);
    let _ = std::fs::remove_file(&wav_path);
    result
}

#[cfg(not(windows))]
async fn synth_system(text: &str, cancel: &CancellationToken) -> Result<Vec<u8>, String> {
    if cfg!(target_os = "macos") {
        return Err("system TTS fallback is not implemented on macOS; configure VieNeu-TTS or an OpenAI-compatible TTS provider".to_string());
    }
    let wav_path = unique_temp_path("wav");
    let mut last_error = String::new();
    for binary in ["espeak-ng", "espeak"] {
        let output = tokio::select! {
            _ = cancel.cancelled() => return Err("cancelled".to_string()),
            res = Command::new(binary)
                .arg("-w")
                .arg(&wav_path)
                .arg(text)
                .output() => match res {
                    Ok(o) => o,
                    Err(e) => { last_error = format!("{binary}: {e}"); continue; }
                },
        };
        if output.status.success() && wav_path.is_file() {
            let bytes = std::fs::read(&wav_path)
                .map_err(|e| format!("cannot read {binary} output: {e}"))?;
            let _ = std::fs::remove_file(&wav_path);
            return validate_wav(&bytes, binary);
        }
        last_error = format!(
            "{binary} exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let _ = std::fs::remove_file(&wav_path);
    Err(format!(
        "no system speech synthesizer is available ({last_error}). Install espeak-ng or configure another TTS provider."
    ))
}

pub async fn check_vieneu(settings: &Settings, search_dirs: &[PathBuf]) -> (bool, String) {
    let base = client_base(&settings.tts.host, settings.tts.port);
    let client = default_client();
    if health_ok(&client, &base).await {
        return (true, format!("VieNeu-TTS is reachable at {base}"));
    }
    match resolve_vieneu_binary(&settings.tts.vieneu_path, search_dirs) {
        Ok(_) => {
            let bind_host = if settings.tts.host.trim().is_empty()
                || settings.tts.host.trim() == "0.0.0.0"
                || settings.tts.host.trim() == "::"
            {
                "127.0.0.1"
            } else {
                settings.tts.host.trim()
            };
            if let Err(err) = std::net::TcpListener::bind((bind_host, settings.tts.port)) {
                return (
                    false,
                    format!(
                        "VieNeu-TTS is installed but port {} on {bind_host} is unavailable ({err}). Choose another port in Settings > TTS.",
                        settings.tts.port
                    ),
                );
            }
            if settings.tts.auto_spawn {
                (
                    false,
                    format!(
                        "VieNeu-TTS is installed but not running at {base}. It will start automatically on first use."
                    ),
                )
            } else {
                (
                    false,
                    format!(
                        "VieNeu-TTS is installed but not running at {base}. Enable automatic startup in Settings > TTS or start the server manually."
                    ),
                )
            }
        }
        Err(err) => (
            false,
            format!("VieNeu-TTS is not running at {base}. {err}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_explicit_relative_vieneu_binary_through_search_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "vieneu.exe" } else { "vieneu" };
        let expected = dir.path().join("vieneu").join(name);
        std::fs::create_dir_all(expected.parent().unwrap()).unwrap();
        std::fs::write(&expected, b"binary").unwrap();
        let resolved = resolve_vieneu_binary(
            &format!("vieneu/{name}"),
            &[dir.path().to_path_buf()],
        )
        .unwrap();
        assert_eq!(resolved, expected);
    }

    #[test]
    fn explicit_missing_vieneu_binary_is_not_silently_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let err = resolve_vieneu_binary("missing/vieneu.exe", &[dir.path().to_path_buf()])
            .unwrap_err();
        assert!(err.contains("configured path"));
    }
}