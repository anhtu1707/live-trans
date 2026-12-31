pub mod audio;
pub mod commands;
pub mod export;
pub mod metrics;
pub mod mt;
pub mod overlay;
pub mod settings;
pub mod state;
pub mod stt;
pub mod transcript;
pub mod tts;

use std::sync::Arc;

use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::{AppState, ToastEvent};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("live-trans"));
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| data_dir.clone());
            let resource_dir = app.path().resource_dir().ok();
            std::fs::create_dir_all(&data_dir).map_err(|e| {
                format!(
                    "Cannot create application data directory {}: {e}",
                    data_dir.display()
                )
            })?;
            std::fs::create_dir_all(&config_dir).map_err(|e| {
                format!(
                    "Cannot create application config directory {}: {e}",
                    config_dir.display()
                )
            })?;

            let state = AppState::new(handle.clone(), data_dir, config_dir, resource_dir)
                .map_err(|e| format!("Cannot initialize Live Trans state: {e}"))?;
            app.manage(state.clone());

            let mods = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT;
            let overlay_shortcut = Shortcut::new(Some(mods), Code::KeyO);
            let click_shortcut = Shortcut::new(Some(mods), Code::KeyC);

            if let Err(err) = app.global_shortcut().on_shortcut(
                overlay_shortcut,
                |app, _, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if let Some(state) = app.try_state::<Arc<AppState>>() {
                        let state = state.inner().clone();
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = state.toggle_overlay() {
                                let _ = handle.emit(
                                    "app-toast",
                                    ToastEvent {
                                        level: "error".to_string(),
                                        message: format!("Overlay shortcut failed: {err}"),
                                    },
                                );
                            }
                        });
                    }
                },
            ) {
                let _ = handle.emit(
                    "app-toast",
                    ToastEvent {
                        level: "warning".to_string(),
                        message: format!(
                            "Global shortcut Ctrl+Alt+Shift+O could not be registered: {err}"
                        ),
                    },
                );
            }
            if let Err(err) = app.global_shortcut().on_shortcut(
                click_shortcut,
                |app, _, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if let Some(state) = app.try_state::<Arc<AppState>>() {
                        let state = state.inner().clone();
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = state.toggle_click_through() {
                                let _ = handle.emit(
                                    "app-toast",
                                    ToastEvent {
                                        level: "error".to_string(),
                                        message: format!("Click-through shortcut failed: {err}"),
                                    },
                                );
                            }
                        });
                    }
                },
            ) {
                let _ = handle.emit(
                    "app-toast",
                    ToastEvent {
                        level: "warning".to_string(),
                        message: format!(
                            "Global shortcut Ctrl+Alt+Shift+C could not be registered: {err}"
                        ),
                    },
                );
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { .. } = event {
                    if let Some(state) = window.app_handle().try_state::<Arc<AppState>>() {
                        state.tts.shutdown();
                        if let Ok(mut guard) = state.mt_worker.lock() {
                            if let Some(worker) = guard.take() {
                                worker.abort();
                            }
                        }
                    }
                }
            } else if window.label() == "overlay" {
                if let tauri::WindowEvent::Destroyed = event {
                    let _ = window.app_handle().emit("overlay-visibility", false);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::refresh_audio_sources,
            commands::start_session,
            commands::stop_session,
            commands::get_metrics,
            commands::get_transcript_snapshot,
            commands::clear_transcript,
            commands::update_settings,
            commands::fetch_models,
            commands::ping_provider,
            commands::speak_text,
            commands::stop_speaking,
            commands::check_tts,
            commands::overlay_update_config,
            commands::overlay_toggle,
            commands::overlay_show,
            commands::overlay_state,
            commands::overlay_start_drag,
            commands::pick_file,
            commands::export_transcript,
            commands::quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Live Trans");
}
