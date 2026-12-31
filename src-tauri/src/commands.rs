//! Tauri commands exposed to the settings window and overlay.

use crate::audio::{list_microphones as enumerate_microphones, ActiveMicrophone, MicrophoneInfo};
use crate::config::{save_settings, HotkeyMode, PreferencesPatch, Settings};
use crate::decode::decode_audio_file;
use crate::engine::{EngineStatus, Transcript, BEAM_WIDTH};
use crate::history::HistoryEntry;
use crate::overlay::{self, OverlayPayload, OverlayPosition, OverlaySize};
use crate::runtime::{
    LabClipInfo, PathsView, PlatformInfo, Runtime,
};
use crate::runtime::HotkeyStatus;
use crate::{dictation, hotkey};
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub hotkey_status: HotkeyStatus,
    pub engine_status: EngineStatus,
    pub platform: PlatformInfo,
    pub paths: PathsView,
    pub lab_clip: Option<LabClipInfo>,
    pub version: String,
}

fn normalized_device_id(device_id: Option<String>) -> Option<String> {
    device_id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

fn emit_history_changed(app: &AppHandle) {
    let _ = app.emit_to("main", "history-changed", ());
}

// ---------------------------------------------------------------------------- window / settings

/// Hides the settings window; Ava keeps running in the system tray with its hotkey active.
#[tauri::command]
pub fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "پنجرهٔ تنظیمات پیدا نشد.".to_string())?;
    window
        .hide()
        .map_err(|e| format!("رفتن به Tray نشد: {e}"))
}

#[tauri::command]
pub fn bootstrap(app: AppHandle) -> Bootstrap {
    let runtime = app.state::<Runtime>();
    let lab_clip = runtime
        .lab
        .lock()
        .ok()
        .and_then(|lab| lab.clip.as_ref().map(|clip| clip.info.clone()));
    let hotkey_status = runtime
        .hotkey_status
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    Bootstrap {
        settings: runtime.settings_snapshot(),
        hotkey_status,
        engine_status: runtime.engine.status(),
        platform: runtime.platform.clone(),
        paths: PathsView::from(&runtime.paths),
        lab_clip,
        version: app.package_info().version.to_string(),
    }
}

#[tauri::command]
pub async fn set_hotkey(app: AppHandle, accelerator: String) -> Result<Settings, String> {
    hotkey::change_hotkey(&app, &accelerator)
}

/// Tells the hotkey handler to ignore the currently registered shortcut while the settings
/// window is recording a new combination.
#[tauri::command]
pub fn set_hotkey_capture(app: AppHandle, active: bool) {
    let runtime = app.state::<Runtime>();
    runtime.set_hotkey_capture(active);
}

#[tauri::command]
pub async fn set_preferences(
    app: AppHandle,
    patch: PreferencesPatch,
) -> Result<Settings, String> {
    let runtime = app.state::<Runtime>();
    let mut next = runtime.settings_snapshot();

    let mic_id = normalized_device_id(patch.microphone_id);
    let mic_name = if mic_id.is_some() {
        patch
            .microphone_name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
    } else {
        None
    };
    let mic_changed = mic_id != next.microphone_id;

    let autolaunch = app.autolaunch();
    let currently_enabled = autolaunch.is_enabled().unwrap_or(false);
    if patch.launch_at_startup != currently_enabled {
        let result = if patch.launch_at_startup {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        };
        result.map_err(|e| {
            if patch.launch_at_startup {
                format!("روشن کردن اجرای خودکار نشد: {e}")
            } else {
                format!("خاموش کردن اجرای خودکار نشد: {e}")
            }
        })?;
    }

    if let Some(raw) = patch.hotkey_mode.as_deref() {
        if let Some(mode) = HotkeyMode::parse_strict(raw) {
            next.hotkey_mode = mode.canonical().to_string();
        }
    }

    let previous_overlay_size = next.overlay_size.clone();
    let previous_overlay_position = next.overlay_position.clone();
    if let Some(raw) = patch.overlay_size.as_deref() {
        if let Some(size) = OverlaySize::parse_strict(raw) {
            next.overlay_size = size.canonical().to_string();
        }
    }
    if let Some(raw) = patch.overlay_position.as_deref() {
        if let Some(position) = OverlayPosition::parse_strict(raw) {
            next.overlay_position = position.canonical().to_string();
        }
    }

    next.microphone_id = mic_id;
    next.microphone_name = mic_name;
    next.type_enabled = patch.type_enabled;
    next.append_space = patch.append_space;
    next.launch_at_startup = patch.launch_at_startup;

    save_settings(&runtime.paths.settings_file, &next)?;
    runtime.replace_settings(next.clone());
    if mic_changed {
        runtime.stop_mic_monitor();
    }
    if next.overlay_size != previous_overlay_size
        || next.overlay_position != previous_overlay_position
    {
        overlay::apply_layout(&app, &next);
    }
    let _ = app.emit_to("main", "settings-changed", &next);
    Ok(next)
}

// ---------------------------------------------------------------------------- history

#[tauri::command]
pub fn list_history(runtime: State<'_, Runtime>) -> Vec<HistoryEntry> {
    runtime.history_entries()
}

#[tauri::command]
pub fn delete_history(app: AppHandle, id: String) -> Result<(), String> {
    let runtime = app.state::<Runtime>();
    {
        let mut history = runtime
            .history
            .lock()
            .map_err(|_| "تاریخچه در دسترس نیست.".to_string())?;
        history.remove(&id);
        history.save(&runtime.paths.history_file)?;
    }
    emit_history_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn clear_history(app: AppHandle) -> Result<(), String> {
    let runtime = app.state::<Runtime>();
    {
        let mut history = runtime
            .history
            .lock()
            .map_err(|_| "تاریخچه در دسترس نیست.".to_string())?;
        history.clear();
        history.save(&runtime.paths.history_file)?;
    }
    emit_history_changed(&app);
    Ok(())
}

fn history_text(runtime: &Runtime, id: &str) -> Result<String, String> {
    let history = runtime
        .history
        .lock()
        .map_err(|_| "تاریخچه در دسترس نیست.".to_string())?;
    history
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.text.clone())
        .ok_or_else(|| "این مورد در تاریخچه پیدا نشد.".to_string())
}

#[tauri::command]
pub fn copy_history(id: String, runtime: State<'_, Runtime>) -> Result<(), String> {
    let text = history_text(&runtime, &id)?;
    crate::typing::copy_text(&text)
}

#[tauri::command]
pub fn retype_history(app: AppHandle, id: String) -> Result<(), String> {
    let text = {
        let runtime = app.state::<Runtime>();
        history_text(&runtime, &id)?
    };
    dictation::start_retype(&app, text)
}

// ---------------------------------------------------------------------------- microphones

#[tauri::command]
pub async fn list_microphones() -> Result<Vec<MicrophoneInfo>, String> {
    tauri::async_runtime::spawn_blocking(enumerate_microphones)
        .await
        .map_err(|e| format!("خوندن فهرست میکروفون‌ها نشد: {e}"))
}

#[tauri::command]
pub async fn start_mic_test(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<ActiveMicrophone, String> {
    let runtime = app.state::<Runtime>();
    let id = normalized_device_id(device_id);
    runtime.start_mic_monitor(&app, id.as_deref())
}

#[tauri::command]
pub async fn stop_mic_test(app: AppHandle) -> Result<(), String> {
    let runtime = app.state::<Runtime>();
    runtime.stop_mic_monitor();
    Ok(())
}

// ---------------------------------------------------------------------------- test lab

#[tauri::command]
pub async fn lab_record_start(
    app: AppHandle,
    device_id: Option<String>,
) -> Result<ActiveMicrophone, String> {
    let runtime = app.state::<Runtime>();
    let id = normalized_device_id(device_id);
    runtime.lab_start_recording(&app, id.as_deref())
}

#[tauri::command]
pub async fn lab_record_stop(app: AppHandle) -> Result<LabClipInfo, String> {
    let runtime = app.state::<Runtime>();
    let info = runtime.lab_stop_recording()?;
    let _ = app.emit_to("main", "lab-clip-changed", &info);
    Ok(info)
}

#[tauri::command]
pub fn lab_cancel_recording(app: AppHandle) {
    let runtime = app.state::<Runtime>();
    runtime.cancel_lab_recording(&app);
}

#[tauri::command]
pub async fn lab_import_file(app: AppHandle, path: String) -> Result<LabClipInfo, String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err("مسیر فایل صوتی معلوم نیست.".to_string());
    }
    let file_path = Path::new(&trimmed).to_path_buf();
    let samples = tauri::async_runtime::spawn_blocking(move || decode_audio_file(&file_path))
        .await
        .map_err(|e| format!("خوندن فایل صوتی نشد: {e}"))??;

    let runtime = app.state::<Runtime>();
    runtime.stop_mic_monitor();
    let name = Path::new(&trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("فایل صوتی")
        .to_string();
    let duration_ms = ((samples.len() as f64 / crate::audio::TARGET_SAMPLE_RATE as f64) * 1000.0)
        .round() as u32;
    let info = LabClipInfo {
        name,
        origin: "file".to_string(),
        duration_ms,
    };
    runtime.lab_set_clip(info.clone(), samples)?;
    let _ = app.emit_to("main", "lab-clip-changed", &info);
    Ok(info)
}

#[tauri::command]
pub fn lab_get_clip(runtime: State<'_, Runtime>) -> Option<LabClipInfo> {
    runtime
        .lab
        .lock()
        .ok()
        .and_then(|lab| lab.clip.as_ref().map(|clip| clip.info.clone()))
}

#[tauri::command]
pub fn lab_clear_clip(runtime: State<'_, Runtime>) {
    runtime.lab_clear_clip();
}

#[tauri::command]
pub async fn lab_transcribe(app: AppHandle) -> Result<Transcript, String> {
    let runtime = app.state::<Runtime>();
    let clip = runtime.lab_clip_for_transcription()?;
    let engine = runtime.engine.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        engine.transcribe(clip.samples, BEAM_WIDTH)
    })
    .await
    .map_err(|e| format!("تبدیل گفتار اجرا نشد: {e}"))?;
    let transcript = result?;
    let text = transcript.text.trim().to_string();
    if !text.is_empty() {
        let runtime = app.state::<Runtime>();
        runtime.add_history(
            &app,
            &text,
            transcript.duration_ms,
            transcript.elapsed_ms,
            "test",
        );
    }
    Ok(transcript)
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    crate::typing::copy_text(&text)
}

// ---------------------------------------------------------------------------- overlay

/// Lets the overlay catch up if it loads (or reloads) after an `overlay-state` event fired.
#[tauri::command]
pub fn overlay_snapshot(runtime: State<'_, Runtime>) -> OverlayPayload {
    runtime.overlay.snapshot()
}

// ---------------------------------------------------------------------------- misc

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("فقط لینک‌های وب باز می‌شن.".to_string());
    }
    app.opener()
        .open_url(trimmed.to_string(), None::<&str>)
        .map_err(|e| format!("باز کردن لینک نشد: {e}"))
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle) -> Result<(), String> {
    let runtime = app.state::<Runtime>();
    let path = runtime.paths.config_dir.to_string_lossy().to_string();
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("باز کردن پوشهٔ تنظیمات نشد: {e}"))
}
