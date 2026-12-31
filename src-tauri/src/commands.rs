use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::metrics::MetricsSnapshot;
use crate::mt::{ModelFetchResult, PingResult};
use crate::settings::{OverlayConfig, Settings};
use crate::state::{
    bootstrap_command, refresh_sources_command, AppState, Bootstrap, OverlayStatePayload,
};
use crate::transcript::TranscriptSnapshot;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsCheckResult {
    pub ok: bool,
    pub message: String,
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, Arc<AppState>>) -> Result<Bootstrap, String> {
    bootstrap_command(state.inner().clone()).await
}

#[tauri::command]
pub async fn refresh_audio_sources() -> Result<crate::audio::AudioSources, String> {
    refresh_sources_command().await
}

#[tauri::command]
pub async fn start_session(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.inner().clone().start_session().await
}

#[tauri::command]
pub async fn stop_session(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.inner().stop_session().await;
    Ok(())
}

#[tauri::command]
pub fn get_metrics(state: State<'_, Arc<AppState>>) -> MetricsSnapshot {
    state.inner().metrics_snapshot()
}

#[tauri::command]
pub fn get_transcript_snapshot(state: State<'_, Arc<AppState>>) -> TranscriptSnapshot {
    state.inner().snapshot()
}

#[tauri::command]
pub fn clear_transcript(state: State<'_, Arc<AppState>>) {
    state.inner().clear_transcript();
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, Arc<AppState>>,
    settings: Settings,
) -> Result<Settings, String> {
    state.inner().update_settings(settings)
}

#[tauri::command]
pub async fn fetch_models(
    state: State<'_, Arc<AppState>>,
    provider: String,
    force: bool,
) -> Result<ModelFetchResult, String> {
    state
        .inner()
        .fetch_models_for(provider, force)
        .await
}

#[tauri::command]
pub async fn ping_provider(
    state: State<'_, Arc<AppState>>,
    provider: String,
) -> Result<PingResult, String> {
    Ok(state.inner().ping_provider_for(provider).await)
}

#[tauri::command]
pub fn speak_text(
    state: State<'_, Arc<AppState>>,
    text: String,
    target_language: Option<String>,
    force: Option<bool>,
) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Nothing to speak.".to_string());
    }
    let settings = state.inner().settings_snapshot();
    let language = target_language.unwrap_or(settings.translation.target_language);
    state
        .inner()
        .tts
        .enqueue(text, language, force.unwrap_or(true));
    Ok(())
}

#[tauri::command]
pub fn stop_speaking(state: State<'_, Arc<AppState>>) {
    state.inner().tts.stop_all();
}

#[tauri::command]
pub async fn check_tts(state: State<'_, Arc<AppState>>) -> Result<TtsCheckResult, String> {
    let settings = state.inner().settings_snapshot();
    let (ok, message) = crate::tts::check_vieneu(&settings, &state.inner().search_dirs).await;
    Ok(TtsCheckResult { ok, message })
}

#[tauri::command]
pub async fn overlay_update_config(
    state: State<'_, Arc<AppState>>,
    config: OverlayConfig,
) -> Result<OverlayConfig, String> {
    state.inner().update_overlay_config(config)
}

#[tauri::command]
pub async fn overlay_toggle(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    state.inner().toggle_overlay()
}

#[tauri::command]
pub async fn overlay_show(state: State<'_, Arc<AppState>>, show: bool) -> Result<bool, String> {
    state.inner().set_overlay_visible(show)
}

#[tauri::command]
pub async fn overlay_state(
    state: State<'_, Arc<AppState>>,
) -> Result<OverlayStatePayload, String> {
    Ok(state.inner().overlay_state())
}

#[tauri::command]
pub async fn overlay_start_drag(window: WebviewWindow) -> Result<(), String> {
    window
        .start_dragging()
        .map_err(|e| format!("Cannot start overlay drag: {e}"))
}

#[tauri::command]
pub async fn pick_file(
    app: AppHandle,
    title: String,
    extensions: Vec<String>,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut builder = app.dialog().file().set_title(title);
    if !extensions.is_empty() {
        let refs: Vec<&str> = extensions.iter().map(String::as_str).collect();
        builder = builder.add_filter("Supported files", &refs);
    }
    builder.pick_file(move |path| {
        let _ = tx.send(path);
    });
    let picked = rx
        .await
        .map_err(|e| format!("File dialog did not return a result: {e}"))?;
    let Some(file) = picked else {
        return Ok(None);
    };
    let path = file
        .into_path()
        .map_err(|e| format!("Selected path is not a local file: {e}"))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn export_transcript(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    format: String,
) -> Result<Option<String>, String> {
    let (content, extension) = state.inner().export_data(&format)?;
    if content.trim().is_empty() {
        return Err("There is nothing to export yet.".to_string());
    }
    let file_name = format!("live-transcript.{extension}");
    let filter_name = extension.to_uppercase();
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export transcript")
        .set_file_name(file_name.clone())
        .add_filter(filter_name, &[extension.as_str()])
        .save_file(move |path| {
            let _ = tx.send(path);
        });
    let picked = rx
        .await
        .map_err(|e| format!("Export dialog did not return a result: {e}"))?;
    let Some(file) = picked else {
        return Ok(None);
    };
    let mut path = file
        .into_path()
        .map_err(|e| format!("Selected export path is not a local file: {e}"))?;
    if path.extension().is_none() {
        path.set_extension(&extension);
    }
    std::fs::write(&path, content)
        .map_err(|e| format!("Cannot write export file {}: {e}", path.display()))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) {
    if let Some(state) = app.try_state::<Arc<AppState>>() {
        state.tts.shutdown();
        if let Ok(mut guard) = state.mt_worker.lock() {
            if let Some(worker) = guard.take() {
                worker.abort();
            }
        }
    }
    app.exit(0);
}
