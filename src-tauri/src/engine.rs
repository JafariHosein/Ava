//! Lazy TinyASR worker. One background thread owns the loaded Models and processes
//! transcription jobs one at a time, keeping the app light and never blocking the UI.

use flate2::read::GzDecoder;
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tinyasr::{Files, Models, Transcription, Word};

pub const LANGUAGE: &str = "fa";
pub const MODEL_LABEL: &str = "TinyASR FA (fa.tzf)";
pub const BEAM_WIDTH: usize = tinyasr::DEFAULT_BEAM;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// `loading`, `ready` or `error`.
    pub state: String,
    pub message: Option<String>,
    pub load_ms: Option<u64>,
    pub threads: usize,
    pub model: String,
    pub language: String,
}

impl EngineStatus {
    fn loading() -> Self {
        Self {
            state: "loading".into(),
            message: None,
            load_ms: None,
            threads: 0,
            model: MODEL_LABEL.into(),
            language: LANGUAGE.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub text: String,
    pub elapsed_ms: u64,
    pub duration_ms: u32,
    pub beam: usize,
}

struct Job {
    samples: Vec<f32>,
    beam: usize,
    reply: SyncSender<Result<Transcript, String>>,
}

#[derive(Clone)]
pub struct EngineHandle {
    tx: SyncSender<Job>,
    status: Arc<RwLock<EngineStatus>>,
}

impl EngineHandle {
    /// Starts the worker thread. Model loading begins immediately in the background.
    pub fn spawn(app: AppHandle, models_dir: PathBuf) -> Self {
        let queue_size = 4;
        let (tx, rx) = mpsc::sync_channel::<Job>(queue_size);
        let status = Arc::new(RwLock::new(EngineStatus::loading()));
        let worker_status = status.clone();

        std::thread::Builder::new()
            .name("ava-engine".into())
            .spawn(move || {
                let threads = std::thread::available_parallelism()
                    .map(|n| n.get().clamp(1, 4))
                    .unwrap_or(2);
                let started = Instant::now();
                let loaded = load_models(&models_dir, threads);
                let models = match loaded {
                    Ok(models) => {
                        let next = EngineStatus {
                            state: "ready".into(),
                            message: None,
                            load_ms: Some(started.elapsed().as_millis() as u64),
                            threads,
                            model: MODEL_LABEL.into(),
                            language: LANGUAGE.into(),
                        };
                        if let Ok(mut slot) = worker_status.write() {
                            *slot = next.clone();
                        }
                        let _ = app.emit("engine-status", &next);
                        Some(models)
                    }
                    Err(message) => {
                        let next = EngineStatus {
                            state: "error".into(),
                            message: Some(message.clone()),
                            load_ms: Some(started.elapsed().as_millis() as u64),
                            threads: 0,
                            model: MODEL_LABEL.into(),
                            language: LANGUAGE.into(),
                        };
                        eprintln!("[ava] engine failed to load: {message}");
                        if let Ok(mut slot) = worker_status.write() {
                            *slot = next.clone();
                        }
                        let _ = app.emit("engine-status", &next);
                        None
                    }
                };

                while let Ok(job) = rx.recv() {
                    let result = match models.as_ref() {
                        Some(models) => run_transcription(models, &job.samples, job.beam),
                        None => {
                            let message = worker_status
                                .read()
                                .ok()
                                .and_then(|s| s.message.clone())
                                .unwrap_or_else(|| "موتور تبدیل گفتار در دسترس نیست.".to_string());
                            Err(message)
                        }
                    };
                    let _ = job.reply.send(result);
                }
            })
            .expect("failed to spawn TinyASR worker thread");

        Self { tx, status }
    }

    pub fn status(&self) -> EngineStatus {
        self.status
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| EngineStatus::loading())
    }

    /// Queues audio (16 kHz mono f32) and waits for the worker. Blocks the calling thread.
    pub fn transcribe(&self, samples: Vec<f32>, beam: usize) -> Result<Transcript, String> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(Job {
                samples,
                beam,
                reply: reply_tx,
            })
            .map_err(|_| "موتور تبدیل گفتار از کار افتاد. آوا رو یه بار دیگه باز کن.".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "جواب موتور تبدیل گفتار نیومد.".to_string())?
    }
}

fn read_gzip(path: &Path, label: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| {
        format!(
            "فایل مدل {label} پیدا نشد یا خونده نمی‌شه ({}): {e}",
            path.display()
        )
    })?;
    let mut decoder = GzDecoder::new(std::io::BufReader::new(file));
    let mut output = Vec::new();
    decoder
        .read_to_end(&mut output)
        .map_err(|e| format!("باز کردن فایل فشردهٔ مدل {label} نشد: {e}"))?;
    Ok(output)
}

/// Decompress the bundled models, load them into TinyASR and release the raw buffers.
pub fn load_models(models_dir: &Path, threads: usize) -> Result<Models, String> {
    let asr = read_gzip(&models_dir.join("fa.tzf.gz"), "fa.tzf.gz")?;
    let vad = read_gzip(&models_dir.join("silero_vad.onnx.gz"), "silero_vad.onnx.gz")?;
    let para = read_gzip(&models_dir.join("tinypar.tpar.gz"), "tinypar.tpar.gz").ok();

    let mut models = Models::load(Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(|e| format!("بارگذاری مدل TinyASR نشد: {e}"))?;

    // tinypar improves paragraphing for long recordings; it is optional.
    if let Some(para) = para.as_deref() {
        let _ = models.set_para(Some(para));
    }
    models.set_threads(threads.max(1));
    Ok(models)
}

fn push_word(output: &mut String, word: &Word) {
    if word.text.is_empty() {
        return;
    }
    if !output.is_empty() && !word.join {
        output.push(' ');
    }
    output.push_str(&word.text);
}

/// Run full-context transcription on 16 kHz mono samples.
pub fn run_transcription(models: &Models, samples: &[f32], beam: usize) -> Result<Transcript, String> {
    if samples.is_empty() {
        return Err("صدایی برای تبدیل نیست.".to_string());
    }
    let started = Instant::now();
    let mut transcription = Transcription::new(models, LANGUAGE, beam.max(1))
        .map_err(|e| format!("شروع تبدیل گفتار نشد: {e}"))?;
    transcription.push(samples);
    transcription.finish();

    let mut text = String::new();
    for piece in transcription {
        for word in &piece {
            push_word(&mut text, word);
        }
    }
    let text = text.trim().to_string();
    let duration_ms = ((samples.len() as f64 / crate::audio::TARGET_SAMPLE_RATE as f64) * 1000.0).round() as u32;

    Ok(Transcript {
        text,
        elapsed_ms: started.elapsed().as_millis() as u64,
        duration_ms,
        beam: beam.max(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_joined_using_the_join_flag() {
        let word = |text: &str, join: bool| Word {
            text: text.into(),
            start: 0.0,
            end: 0.1,
            join,
        };
        let mut output = String::new();
        push_word(&mut output, &word("سلام", false));
        push_word(&mut output, &word("دنیا", false));
        push_word(&mut output, &word("!", true));
        assert_eq!(output, "سلام دنیا!");
    }

    #[test]
    #[ignore = "loads the bundled 34 MB model and needs AVA_TEST_AUDIO=/path/to/16k.wav"]
    fn bundled_model_transcribes_fixture_audio() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/models");
        let models = load_models(&dir, 4).expect("models should load");
        assert!(models.langs().iter().any(|code| code.eq_ignore_ascii_case("fa")));

        let audio = std::env::var("AVA_TEST_AUDIO").expect("set AVA_TEST_AUDIO to a wav/mp3 file");
        let samples = crate::decode::decode_audio_file(Path::new(&audio)).expect("audio should decode");
        let transcript = run_transcription(&models, &samples, BEAM_WIDTH).expect("transcription should succeed");
        println!("TRANSCRIPT ({} ms): {}", transcript.elapsed_ms, transcript.text);
        assert!(!transcript.text.trim().is_empty(), "transcript should not be empty");
    }
}
