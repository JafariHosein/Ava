//! Shared application state and lifecycle helpers.

use crate::audio::{
    spawn_level_emitter, to_asr_samples, ActiveMicrophone, Recorder, MIN_RECORD_SECONDS,
};
use crate::config::{HotkeyMode, Paths, Settings};
use crate::engine::EngineHandle;
use crate::history::{HistoryEntry, HistoryStore};
use crate::overlay::OverlayController;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub registered: bool,
    pub accelerator: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: String,
    pub session: String,
    pub hotkey_supported: bool,
    pub typing_supported: bool,
    pub typing_method: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsView {
    pub config_dir: String,
    pub models_dir: String,
    pub settings_file: String,
    pub history_file: String,
}

impl From<&Paths> for PathsView {
    fn from(paths: &Paths) -> Self {
        Self {
            config_dir: paths.config_dir.display().to_string(),
            models_dir: paths.models_dir.display().to_string(),
            settings_file: paths.settings_file.display().to_string(),
            history_file: paths.history_file.display().to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabClipInfo {
    pub name: String,
    /// `record` for in-app microphone recordings, `file` for imported audio.
    pub origin: String,
    pub duration_ms: u32,
}

pub struct LabClip {
    pub info: LabClipInfo,
    pub samples: Vec<f32>,
}

pub struct LabRecording {
    pub recorder: Recorder,
    pub level_stop: Arc<AtomicBool>,
    pub level_thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct LabState {
    pub clip: Option<LabClip>,
    pub recording: Option<LabRecording>,
}

pub struct MicMonitor {
    pub recorder: Recorder,
    pub stop: Arc<AtomicBool>,
    pub thread: Option<JoinHandle<()>>,
}

pub struct RecordingSession {
    pub recorder: Recorder,
    pub level_stop: Arc<AtomicBool>,
    pub level_thread: Option<JoinHandle<()>>,
    /// Mode that started this recording, used for the finished/too-short overlay copy.
    pub hotkey_mode: HotkeyMode,
}

pub enum Phase {
    Idle,
    Recording(RecordingSession),
    Processing,
    Retyping,
}

pub struct Runtime {
    pub paths: Paths,
    pub settings: Mutex<Settings>,
    pub history: Mutex<HistoryStore>,
    pub engine: EngineHandle,
    pub overlay: Arc<OverlayController>,
    pub phase: Mutex<Phase>,
    pub hotkey_status: Mutex<HotkeyStatus>,
    /// Serializes hotkey unregister/register operations across startup and the settings UI.
    pub hotkey_op: Mutex<()>,
    /// While the settings UI is recording a new shortcut, the active hotkey is ignored so
    /// pressing the old combination cannot start a dictation. A timestamp bounds the window
    /// in case the UI is closed unexpectedly.
    pub hotkey_capture: Mutex<Option<Instant>>,
    pub mic_monitor: Mutex<Option<MicMonitor>>,
    pub lab: Mutex<LabState>,
    pub platform: PlatformInfo,
}

impl Runtime {
    pub fn new(
        paths: Paths,
        settings: Settings,
        history: HistoryStore,
        engine: EngineHandle,
        platform: PlatformInfo,
    ) -> Self {
        Self {
            paths,
            settings: Mutex::new(settings),
            history: Mutex::new(history),
            engine,
            overlay: Arc::new(OverlayController::new()),
            phase: Mutex::new(Phase::Idle),
            hotkey_status: Mutex::new(HotkeyStatus::default()),
            hotkey_op: Mutex::new(()),
            hotkey_capture: Mutex::new(None),
            mic_monitor: Mutex::new(None),
            lab: Mutex::new(LabState::default()),
            platform,
        }
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn replace_settings(&self, next: Settings) {
        if let Ok(mut slot) = self.settings.lock() {
            *slot = next;
        }
    }

    pub fn history_entries(&self) -> Vec<HistoryEntry> {
        self.history
            .lock()
            .map(|h| h.entries.clone())
            .unwrap_or_default()
    }

    /// Appends a finished transcription to history, persists it and tells the UI to refresh.
    pub fn add_history(
        &self,
        app: &AppHandle,
        text: &str,
        duration_ms: u32,
        elapsed_ms: u64,
        source: &str,
    ) -> Option<HistoryEntry> {
        let entry = {
            let mut history = self.history.lock().ok()?;
            let entry = history.add(text.to_string(), duration_ms, elapsed_ms, source);
            if let Err(e) = history.save(&self.paths.history_file) {
                eprintln!("[ava] failed to save history: {e}");
            }
            entry
        };
        let _ = app.emit_to("main", "history-changed", &entry);
        Some(entry)
    }

    pub fn is_idle(&self) -> bool {
        self.phase
            .lock()
            .map(|p| matches!(*p, Phase::Idle))
            .unwrap_or(false)
    }

    pub fn is_recording(&self) -> bool {
        self.phase
            .lock()
            .map(|p| matches!(*p, Phase::Recording(_)))
            .unwrap_or(false)
    }

    pub fn set_hotkey_capture(&self, active: bool) {
        if let Ok(mut slot) = self.hotkey_capture.lock() {
            *slot = active.then(Instant::now);
        }
    }

    /// True while the shortcut recorder is capturing. Stale captures (over 20 seconds) are
    /// cleared so a crashed or hidden UI can never permanently disable the hotkey.
    pub fn is_hotkey_capture_active(&self) -> bool {
        let Ok(mut slot) = self.hotkey_capture.lock() else {
            return false;
        };
        match *slot {
            Some(since) if since.elapsed().as_secs() < 20 => true,
            Some(_) => {
                *slot = None;
                false
            }
            None => false,
        }
    }

    // ------------------------------------------------------------------ microphone test

    pub fn stop_mic_monitor(&self) {
        let monitor = self.mic_monitor.lock().ok().and_then(|mut slot| slot.take());
        if let Some(mut monitor) = monitor {
            monitor.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = monitor.thread.take() {
                let _ = thread.join();
            }
            drop(monitor.recorder);
        }
    }

    pub fn start_mic_monitor(
        &self,
        app: &AppHandle,
        device_id: Option<&str>,
    ) -> Result<ActiveMicrophone, String> {
        if !self.is_idle() {
            return Err("وسط دیکته نمی‌شه میکروفون رو تست کرد؛ اول اون یکی تموم شه.".to_string());
        }
        self.cancel_lab_recording(app);
        self.stop_mic_monitor();

        let recorder = Recorder::start(device_id)?;
        let info = recorder.info();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn_level_emitter(
            app.clone(),
            recorder.shared(),
            stop.clone(),
            "mic-monitor-level",
        );
        let monitor = MicMonitor {
            recorder,
            stop,
            thread: Some(thread),
        };
        if let Ok(mut slot) = self.mic_monitor.lock() {
            *slot = Some(monitor);
        }
        Ok(info)
    }

    // ------------------------------------------------------------------ lab recording

    fn finish_lab_recording(recording: LabRecording) -> (Vec<f32>, ActiveMicrophone) {
        recording.level_stop.store(true, Ordering::SeqCst);
        if let Some(thread) = recording.level_thread {
            let _ = thread.join();
        }
        let info = recording.recorder.info();
        let (raw, rate) = recording.recorder.stop();
        (to_asr_samples(&raw, rate), info)
    }

    pub fn cancel_lab_recording(&self, app: &AppHandle) {
        let recording = self.lab.lock().ok().and_then(|mut lab| lab.recording.take());
        if let Some(recording) = recording {
            let _ = Self::finish_lab_recording(recording);
            let _ = app.emit_to("main", "lab-cancelled", ());
        }
    }

    pub fn lab_start_recording(
        &self,
        app: &AppHandle,
        device_id: Option<&str>,
    ) -> Result<ActiveMicrophone, String> {
        if !self.is_idle() {
            return Err("یه لحظه صبر کن؛ دیکتهٔ فعلی هنوز تموم نشده.".to_string());
        }
        self.stop_mic_monitor();
        self.cancel_lab_recording(app);

        let recorder = Recorder::start(device_id)?;
        let info = recorder.info();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn_level_emitter(app.clone(), recorder.shared(), stop.clone(), "lab-level");
        let recording = LabRecording {
            recorder,
            level_stop: stop,
            level_thread: Some(thread),
        };
        let mut lab = self
            .lab
            .lock()
            .map_err(|_| "وضعیت تست در دسترس نیست.".to_string())?;
        lab.clip = None;
        lab.recording = Some(recording);
        Ok(info)
    }

    pub fn lab_stop_recording(&self) -> Result<LabClipInfo, String> {
        let recording = self
            .lab
            .lock()
            .ok()
            .and_then(|mut lab| lab.recording.take())
            .ok_or_else(|| "الان ضبطی در جریان نیست.".to_string())?;
        let (samples, info) = Self::finish_lab_recording(recording);
        let duration_s = samples.len() as f32 / crate::audio::TARGET_SAMPLE_RATE as f32;
        if duration_s < MIN_RECORD_SECONDS {
            return Err("یه‌کم کوتاه بود؛ یه‌کم طولانی‌تر حرف بزن.".to_string());
        }
        let clip_info = LabClipInfo {
            name: format!("ضبط میکروفون — {}", info.name),
            origin: "record".to_string(),
            duration_ms: (duration_s * 1000.0).round() as u32,
        };
        let mut lab = self
            .lab
            .lock()
            .map_err(|_| "وضعیت تست در دسترس نیست.".to_string())?;
        lab.clip = Some(LabClip {
            info: clip_info.clone(),
            samples,
        });
        Ok(clip_info)
    }

    pub fn lab_set_clip(&self, info: LabClipInfo, samples: Vec<f32>) -> Result<(), String> {
        let mut lab = self
            .lab
            .lock()
            .map_err(|_| "وضعیت تست در دسترس نیست.".to_string())?;
        lab.clip = Some(LabClip { info, samples });
        Ok(())
    }

    pub fn lab_clip_for_transcription(&self) -> Result<LabClip, String> {
        let lab = self
            .lab
            .lock()
            .map_err(|_| "وضعیت تست در دسترس نیست.".to_string())?;
        match lab.clip.as_ref() {
            Some(clip) => Ok(LabClip {
                info: clip.info.clone(),
                samples: clip.samples.clone(),
            }),
            None => Err("اول یه نمونه صوتی ضبط کن یا یه فایل صوتی بیار.".to_string()),
        }
    }

    pub fn lab_clear_clip(&self) {
        if let Ok(mut lab) = self.lab.lock() {
            lab.clip = None;
        }
    }
}

/// Inspect the current OS session to surface platform limitations before they surprise the user.
pub fn detect_platform() -> PlatformInfo {
    #[cfg(target_os = "windows")]
    {
        PlatformInfo {
            os: "windows".into(),
            session: "desktop".into(),
            hotkey_supported: true,
            typing_supported: true,
            typing_method: "SendInput (Unicode)".into(),
            notes: Vec::new(),
        }
    }

    #[cfg(target_os = "linux")]
    {
        let env_session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default().to_lowercase();
        let has_display = std::env::var_os("DISPLAY").is_some();
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let session = if !env_session.is_empty() {
            env_session.clone()
        } else if has_wayland {
            "wayland".into()
        } else if has_display {
            "x11".into()
        } else {
            "unknown".into()
        };
        let is_wayland = session.contains("wayland");
        let mut notes = Vec::new();
        if is_wayland {
            notes.push(
                "اینجا نشست Waylandه. میانبر سراسری فقط رو X11 کار می‌کنه؛ برای تجربهٔ کامل‌تر برو روی X11 (Xorg). تو Wayland متن بازم تو تاریخچه و کلیپ‌بورد ذخیره می‌شه."
                    .to_string(),
            );
        }
        if !has_display {
            notes.push(
                "به سرور نمایشگر X11 وصل نیستیم؛ تایپ مستقیم خاموشه و متن بعد از دیکته می‌ره تو کلیپ‌بورد."
                    .to_string(),
            );
        }
        PlatformInfo {
            os: "linux".into(),
            session: session.clone(),
            hotkey_supported: session == "x11" || session == "xorg",
            typing_supported: has_display,
            typing_method: if has_display {
                "X11 XTest (نقشهٔ کلید موقت)".into()
            } else {
                "کلیپ‌بورد".into()
            },
            notes,
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        PlatformInfo {
            os: std::env::consts::OS.into(),
            session: "unknown".into(),
            hotkey_supported: false,
            typing_supported: false,
            typing_method: "پشتیبانی نمی‌شود".into(),
            notes: vec!["آوا برای ویندوز و لینوکس ساخته شده.".to_string()],
        }
    }
}
