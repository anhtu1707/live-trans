use tauri::{AppHandle, Emitter, LogicalSize, Manager, Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::settings::OverlayConfig;

pub const OVERLAY_LABEL: &str = "overlay";
pub const OVERLAY_CONFIG_EVENT: &str = "overlay-config";
pub const OVERLAY_VISIBILITY_EVENT: &str = "overlay-visibility";

pub fn overlay_height(config: &OverlayConfig) -> u32 {
    let lines = config.lines.max(1) as f32;
    let font = config.font_size as f32;
    let text_lines = match config.mode {
        crate::settings::OverlayMode::Bilingual => lines * 2.0,
        _ => lines,
    };
    let content = 62.0 + text_lines * font * 1.34;
    content.clamp(92.0, 900.0).round() as u32
}

pub fn ensure_overlay(app: &AppHandle, config: &OverlayConfig) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = apply_to_window(&window, config);
        return Ok(window);
    }
    let width = config.width as f64;
    let height = overlay_height(config) as f64;
    let window = WebviewWindowBuilder::new(
        app,
        OVERLAY_LABEL,
        WebviewUrl::App("index.html?view=overlay".into()),
    )
    .title("Live Trans Overlay")
    .inner_size(width, height)
    .position(120.0, 120.0)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| format!("Cannot create overlay window: {e}"))?;
    let _ = apply_to_window(&window, config);
    let _ = app.emit(OVERLAY_CONFIG_EVENT, config);
    Ok(window)
}

fn apply_to_window(window: &WebviewWindow, config: &OverlayConfig) -> Result<(), String> {
    let height = overlay_height(config);
    window
        .set_size(Size::Logical(LogicalSize::new(
            config.width as f64,
            height as f64,
        )))
        .map_err(|e| format!("Cannot resize overlay: {e}"))?;
    window
        .set_ignore_cursor_events(config.click_through)
        .map_err(|e| format!("Cannot update overlay click-through: {e}"))?;
    Ok(())
}

pub fn apply_config(app: &AppHandle, config: &OverlayConfig) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        apply_to_window(&window, config)?;
    }
    let _ = app.emit(OVERLAY_CONFIG_EVENT, config);
    Ok(())
}

pub fn show_overlay(app: &AppHandle, config: &OverlayConfig, show: bool) -> Result<bool, String> {
    if show {
        let window = ensure_overlay(app, config)?;
        apply_to_window(&window, config)?;
        window
            .show()
            .map_err(|e| format!("Cannot show overlay: {e}"))?;
        let _ = app.emit(OVERLAY_CONFIG_EVENT, config);
        let _ = app.emit(OVERLAY_VISIBILITY_EVENT, true);
        Ok(true)
    } else {
        if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
            window
                .hide()
                .map_err(|e| format!("Cannot hide overlay: {e}"))?;
        }
        let _ = app.emit(OVERLAY_VISIBILITY_EVENT, false);
        Ok(false)
    }
}

pub fn toggle_overlay(app: &AppHandle, config: &OverlayConfig) -> Result<bool, String> {
    let visible = app
        .get_webview_window(OVERLAY_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    show_overlay(app, config, !visible)
}

pub fn is_overlay_visible(app: &AppHandle) -> bool {
    app.get_webview_window(OVERLAY_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}
