//! Hotkey dictation flow (hold or toggle), overlay state transitions and history re-typing.

use crate::audio::{
    spawn_level_emitter, to_asr_samples, Recorder, MIN_RECORD_SECONDS, TARGET_SAMPLE_RATE,
};
use crate::config::{HotkeyMode, Settings};
use crate::engine::BEAM_WIDTH;
use crate::overlay::{show_overlay, OverlayPayload};
use crate::runtime::{Phase, RecordingSession, Runtime};
use crate::typing::{copy_text, sanitize_for_typing, type_text};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const RETYPE_COUNTDOWN_SECS: u8 = 3;

static HOTKEY_TX: OnceLock<Sender<bool>> = OnceLock::new();

/// Starts the single worker that serializes hotkey press/release events. Keeping the flow
/// off the main thread means blocking joins on level-meter threads can never wait on the
/// event loop that is needed to evaluate their last JS event.
pub fn init_dispatcher(app: &AppHandle) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<bool>();
    HOTKEY_TX
        .set(tx)
        .map_err(|_| "hotkey dispatcher already initialised".to_string())?;
    let app = app.clone();
    std::thread::Builder::new()
        .name("ava-dictation-ctl".into())
        .spawn(move || {
            while let Ok(pressed) = rx.recv() {
                handle_hotkey(&app, pressed);
            }
        })
        .map_err(|e| format!("failed to start hotkey dispatcher: {e}"))?;
    Ok(())
}

/// Queues a hotkey press/release for the dictation worker. Safe to call from any thread.
pub fn dispatch_hotkey(pressed: bool) {
    if let Some(tx) = HOTKEY_TX.get() {
        let _ = tx.send(pressed);
    }
}

/// Handles one press/release edge on the dispatcher thread. In hold mode pressing starts
/// capture and releasing stops it; in toggle mode only key-down edges act, flipping between
/// recording and idle. Recording, transcription and typing run on worker threads.
fn handle_hotkey(app: &AppHandle, pressed: bool) {
    let runtime = app.state::<Runtime>();
    if runtime.is_hotkey_capture_active() {
        return;
    }
    if runtime.settings_snapshot().hotkey_mode() == HotkeyMode::Toggle {
        if !pressed {
            return;
        }
        if runtime.is_recording() {
            stop_dictation(app);
        } else {
            start_dictation(app);
        }
        return;
    }
    if pressed {
        start_dictation(app);
    } else {
        stop_dictation(app);
    }
}

fn start_dictation(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    // Release the microphone if the user was testing it or recording a lab sample.
    if runtime.is_idle() {
        let had_monitor = runtime
            .mic_monitor
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(false);
        runtime.stop_mic_monitor();
        if had_monitor {
            let _ = app.emit_to("main", "mic-test-stopped", ());
        }
        runtime.cancel_lab_recording(app);
    }
    let mut phase = match runtime.phase.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    if !matches!(*phase, Phase::Idle) {
        return;
    }

    let settings = runtime.settings_snapshot();
    let hotkey_mode = settings.hotkey_mode();
    let listening_hint = match hotkey_mode {
        HotkeyMode::Toggle => "برای تموم شدن دوباره بزن",
        HotkeyMode::Hold => "تموم شد ولش کن",
    };
    let recorder = match Recorder::start(settings.microphone_id.as_deref()) {
        Ok(recorder) => recorder,
        Err(message) => {
            drop(phase);
            show_overlay(
                app,
                &runtime.overlay,
                OverlayPayload::new("error", "میکروفون در دسترس نیست", Some(message)),
                Some(4500),
            );
            return;
        }
    };
    let level_stop = Arc::new(AtomicBool::new(false));
    let level_thread = Some(spawn_level_emitter(
        app.clone(),
        recorder.shared(),
        level_stop.clone(),
        "overlay-levels",
    ));

    *phase = Phase::Recording(RecordingSession {
        recorder,
        level_stop,
        level_thread,
        hotkey_mode,
    });
    drop(phase);

    show_overlay(
        app,
        &runtime.overlay,
        OverlayPayload::new(
            "listening",
            "گوش می‌دم...",
            Some(listening_hint.to_string()),
        ),
        None,
    );
}

fn stop_dictation(app: &AppHandle) {
    let runtime = app.state::<Runtime>();
    let session = {
        let mut phase = match runtime.phase.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if !matches!(*phase, Phase::Recording(_)) {
            return;
        }
        let previous = std::mem::replace(&mut *phase, Phase::Processing);
        match previous {
            Phase::Recording(session) => Some(session),
            _ => None,
        }
    };
    let Some(session) = session else {
        return;
    };

    show_overlay(
        app,
        &runtime.overlay,
        OverlayPayload::new("processing", "دارم می‌نویسم...", None),
        None,
    );

    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("ava-dictation".into())
        .spawn(move || finish_dictation(worker_app, session));
    if let Err(err) = spawned {
        finish_with_overlay(
            app,
            &runtime,
            OverlayPayload::new(
                "error",
                "پردازش شروع نشد",
                Some(format!("ساخت رشتهٔ پردازش نشد: {err}")),
            ),
            Some(5000),
        );
    }
}

fn finish_with_overlay(
    app: &AppHandle,
    runtime: &Runtime,
    payload: OverlayPayload,
    hide_after_ms: Option<u64>,
) {
    if let Ok(mut phase) = runtime.phase.lock() {
        *phase = Phase::Idle;
    }
    show_overlay(app, &runtime.overlay, payload, hide_after_ms);
}

fn finish_dictation(app: AppHandle, session: RecordingSession) {
    let hotkey_mode = session.hotkey_mode;
    session.level_stop.store(true, Ordering::SeqCst);
    if let Some(thread) = session.level_thread {
        let _ = thread.join();
    }
    let stream_error = session.recorder.stream_error();
    let (raw, rate) = session.recorder.stop();
    let samples = to_asr_samples(&raw, rate);
    let duration_s = samples.len() as f32 / TARGET_SAMPLE_RATE as f32;
    let runtime = app.state::<Runtime>();

    if let Some(message) = stream_error {
        finish_with_overlay(
            &app,
            &runtime,
            OverlayPayload::new("error", "ضبط صدا وسط کار قطع شد", Some(message)),
            Some(5500),
        );
        return;
    }
    if duration_s < MIN_RECORD_SECONDS || samples.is_empty() {
        let short_hint = match hotkey_mode {
            HotkeyMode::Toggle => "یه‌کم بیشتر حرف بزن و واضح‌تر بگو.",
            HotkeyMode::Hold => "کلید رو یه‌کم بیشتر نگه دار و واضح‌تر حرف بزن.",
        };
        finish_with_overlay(
            &app,
            &runtime,
            OverlayPayload::new("short", "یه‌کم کم بود!", Some(short_hint.to_string())),
            Some(2400),
        );
        return;
    }

    let result = runtime.engine.transcribe(samples, BEAM_WIDTH);
    let transcript = match result {
        Ok(transcript) => transcript,
        Err(message) => {
            finish_with_overlay(
                &app,
                &runtime,
                OverlayPayload::new("error", "تبدیل نشد", Some(message)),
                Some(6000),
            );
            return;
        }
    };

    let text = transcript.text.trim().to_string();
    if text.is_empty() {
        finish_with_overlay(
            &app,
            &runtime,
            OverlayPayload::new(
                "empty",
                "چیزی نشنیدم",
                Some("یه‌کم بلندتر و نزدیک‌تر به میکروفون حرف بزن.".to_string()),
            ),
            Some(2800),
        );
        return;
    }

    runtime.add_history(
        &app,
        &text,
        transcript.duration_ms,
        transcript.elapsed_ms,
        "dictation",
    );
    let settings = runtime.settings_snapshot();
    let (payload, hide_ms) = deliver_dictation_result(&text, &settings);
    finish_with_overlay(&app, &runtime, payload, Some(hide_ms));
}

fn clip_detail(text: &str, max_chars: usize) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= max_chars {
        compact
    } else {
        let mut clipped: String = compact.chars().take(max_chars.saturating_sub(1)).collect();
        clipped.push('…');
        clipped
    }
}

fn deliver_dictation_result(text: &str, settings: &Settings) -> (OverlayPayload, u64) {
    if settings.type_enabled {
        let to_type = sanitize_for_typing(text, settings.append_space);
        match type_text(&to_type) {
            Ok(()) => (
                OverlayPayload::new("done", "نوشتمش!", Some(text.to_string())),
                1700,
            ),
            Err(type_error) => match copy_text(text) {
                Ok(()) => (
                    OverlayPayload::new(
                        "copied",
                        "کپی شد تو کلیپ‌بورد",
                        Some(format!(
                            "تایپ مستقیم نشد؛ با Ctrl+V بچسبونش. {}",
                            clip_detail(&type_error, 96)
                        )),
                    ),
                    5600,
                ),
                Err(copy_error) => (
                    OverlayPayload::new(
                        "error",
                        "ذخیره شد، ولی تایپ و کپی نشد",
                        Some(format!(
                            "{} — {}",
                            clip_detail(&type_error, 80),
                            clip_detail(&copy_error, 80)
                        )),
                    ),
                    6500,
                ),
            },
        }
    } else {
        match copy_text(text) {
            Ok(()) => (
                OverlayPayload::new(
                    "copied",
                    "کپی شد تو کلیپ‌بورد",
                    Some("تایپ خودکار خاموشه؛ با Ctrl+V بچسبونش.".to_string()),
                ),
                3200,
            ),
            Err(copy_error) => (
                OverlayPayload::new(
                    "error",
                    "ذخیره شد، ولی کپی نشد",
                    Some(clip_detail(&copy_error, 150)),
                ),
                6000,
            ),
        }
    }
}

fn persian_number(value: u8) -> String {
    value
        .to_string()
        .chars()
        .map(|digit| match digit {
            '0' => '۰',
            '1' => '۱',
            '2' => '۲',
            '3' => '۳',
            '4' => '۴',
            '5' => '۵',
            '6' => '۶',
            '7' => '۷',
            '8' => '۸',
            '9' => '۹',
            other => other,
        })
        .collect()
}

/// Queue a history entry for re-typing into the previously focused window. The settings
/// window is hidden so the window manager restores focus, then a short countdown gives the
/// user time to click the real target window.
pub fn start_retype(app: &AppHandle, text: String) -> Result<(), String> {
    let runtime = app.state::<Runtime>();
    {
        let mut phase = runtime
            .phase
            .lock()
            .map_err(|_| "وضعیت برنامه در دسترس نیست.".to_string())?;
        if !matches!(*phase, Phase::Idle) {
            return Err("یه لحظه صبر کن؛ دیکته یا ارسال قبلی هنوز تموم نشده.".to_string());
        }
        *phase = Phase::Retyping;
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }

    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("ava-retype".into())
        .spawn(move || retype_worker(worker_app, text));
    if let Err(err) = spawned {
        if let Ok(mut phase) = runtime.phase.lock() {
            *phase = Phase::Idle;
        }
        return Err(format!("شروع ارسال دوباره نشد: {err}"));
    }
    Ok(())
}

fn retype_worker(app: AppHandle, text: String) {
    let runtime = app.state::<Runtime>();
    // Let the OS return focus to the window that was active before the settings window.
    std::thread::sleep(Duration::from_millis(380));

    for remaining in (1..=RETYPE_COUNTDOWN_SECS).rev() {
        show_overlay(
            &app,
            &runtime.overlay,
            OverlayPayload::new(
                "countdown",
                "دارم می‌فرستمش تو پنجرهٔ فعال",
                Some(format!(
                    "{} ثانیه — نشانگر رو بذار رو پنجرهٔ مقصد و کلیک نکن",
                    persian_number(remaining)
                )),
            ),
            None,
        );
        std::thread::sleep(Duration::from_secs(1));
    }

    show_overlay(
        &app,
        &runtime.overlay,
        OverlayPayload::new("processing", "دارم می‌فرستمش...", None),
        None,
    );

    let settings = runtime.settings_snapshot();
    let to_type = sanitize_for_typing(&text, settings.append_space);
    let (payload, hide_ms) = match type_text(&to_type) {
        Ok(()) => (
            OverlayPayload::new("done", "فرستادمش!", Some(text.clone())),
            1700,
        ),
        Err(type_error) => match copy_text(&text) {
            Ok(()) => (
                OverlayPayload::new(
                    "copied",
                    "کپی شد تو کلیپ‌بورد",
                    Some(format!(
                        "مستقیم نفرستادم؛ با Ctrl+V بچسبونش. {}",
                        clip_detail(&type_error, 96)
                    )),
                ),
                5600,
            ),
            Err(copy_error) => (
                OverlayPayload::new(
                    "error",
                    "نفرستادمش!",
                    Some(format!(
                        "{} — {}",
                        clip_detail(&type_error, 80),
                        clip_detail(&copy_error, 80)
                    )),
                ),
                6500,
            ),
        },
    };
    finish_with_overlay(&app, &runtime, payload, Some(hide_ms));
}
