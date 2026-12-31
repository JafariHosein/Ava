//! Microphone discovery, capture, resampling and the live spectrum used by the
//! overlay equalizer and microphone test panel.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rustfft::{num_complex::Complex32, FftPlanner};
use serde::Serialize;
use std::collections::HashSet;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;
pub const SPECTRUM_BARS: usize = 28;
/// Upper bound for one dictation or lab recording (samples beyond this are dropped).
pub const MAX_RECORD_SECONDS: u32 = 180;
pub const MIN_RECORD_SECONDS: f32 = 0.30;
const FFT_SIZE: usize = 2048;
const LEVEL_INTERVAL: Duration = Duration::from_millis(33);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_available: bool,
    pub channels: Option<u16>,
    pub sample_rate: Option<u32>,
    pub sample_format: Option<String>,
    pub device_type: Option<String>,
    pub connection: Option<String>,
    pub manufacturer: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveMicrophone {
    pub id: String,
    pub name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelFrame {
    pub levels: Vec<f32>,
    pub rms: f32,
    pub db: f32,
}

/// Enumerate the input devices known to the default host, with the default one first.
pub fn list_microphones() -> Vec<MicrophoneInfo> {
    let host = cpal::default_host();
    let default_id = host
        .default_input_device()
        .and_then(|device| device.id().ok())
        .map(|id| id.to_string());

    let mut result = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(devices) = host.input_devices() {
        for device in devices {
            let Ok(device_id) = device.id() else {
                continue;
            };
            let id = device_id.to_string();
            if !seen.insert(id.clone()) {
                continue;
            }

            let desc = device.description().ok();
            let name = desc
                .as_ref()
                .map(|d| d.name().to_string())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| device.to_string());
            let default_config = device.default_input_config().ok();
            let supported = device.supported_input_configs().ok().map(|configs| {
                let mut channels: Option<u16> = None;
                let mut min_rate: Option<u32> = None;
                let mut max_rate: Option<u32> = None;
                for config in configs {
                    channels = Some(channels.map_or(config.channels(), |c| c.max(config.channels())));
                    let rate = config.max_sample_rate();
                    max_rate = Some(max_rate.map_or(rate, |m: u32| m.max(rate)));
                    let low = config.min_sample_rate();
                    min_rate = Some(min_rate.map_or(low, |m: u32| m.min(low)));
                }
                (channels, min_rate, max_rate)
            });

            let channels = default_config
                .as_ref()
                .map(|c| c.channels())
                .or_else(|| supported.as_ref().and_then(|s| s.0));
            let sample_rate = default_config
                .as_ref()
                .map(|c| c.sample_rate())
                .or_else(|| supported.as_ref().and_then(|s| s.2));
            let sample_format = default_config
                .as_ref()
                .map(|c| c.sample_format().to_string());

            let kind = desc
                .as_ref()
                .map(|d| format!("{:?}", d.device_type()).to_lowercase());
            let connection = desc
                .as_ref()
                .map(|d| format!("{:?}", d.interface_type()).to_lowercase());
            let manufacturer = desc
                .as_ref()
                .and_then(|d| d.manufacturer().map(str::to_string))
                .filter(|m| !m.trim().is_empty());

            let is_available = default_config.is_some();
            result.push(MicrophoneInfo {
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
                name,
                is_available,
                channels,
                sample_rate,
                sample_format,
                device_type: kind,
                connection,
                manufacturer,
            });
        }
    }

    // Stable, useful ordering: default first, then available before unavailable, then by name.
    result.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| b.is_available.cmp(&a.is_available))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    result
}

fn find_input_device(host: &cpal::Host, preferred_id: Option<&str>) -> Result<cpal::Device, String> {
    if let Some(wanted) = preferred_id.map(str::trim).filter(|id| !id.is_empty()) {
        if let Ok(parsed) = wanted.parse::<cpal::DeviceId>() {
            if let Some(device) = host.device_by_id(&parsed) {
                if device.default_input_config().is_ok() {
                    return Ok(device);
                }
            }
        }
        if let Ok(devices) = host.input_devices() {
            for device in devices {
                if device.id().ok().map(|id| id.to_string()).as_deref() == Some(wanted) {
                    return Ok(device);
                }
            }
        }
    }

    host.default_input_device()
        .ok_or_else(|| "هیچ میکروفونی پیدا نشد؛ ببین درست وصل شده.".to_string())
}

pub struct CaptureShared {
    pub samples: Mutex<Vec<f32>>,
    pub error: Mutex<Option<String>>,
    pub frames: AtomicUsize,
    pub sample_rate: u32,
}

impl CaptureShared {
    fn new(sample_rate: u32) -> Self {
        Self {
            samples: Mutex::new(Vec::new()),
            error: Mutex::new(None),
            frames: AtomicUsize::new(0),
            sample_rate,
        }
    }

    pub fn last_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|slot| slot.clone())
    }
}

/// A live microphone input stream. Dropping it stops the capture.
pub struct Recorder {
    stream: Option<cpal::Stream>,
    shared: Arc<CaptureShared>,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub device_id: String,
    pub device_name: String,
}

impl Recorder {
    pub fn start(preferred_id: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = find_input_device(&host, preferred_id)?;
        let device_id = device
            .id()
            .map(|id| id.to_string())
            .unwrap_or_else(|_| "default".to_string());
        let desc = device.description().ok();
        let device_name = desc
            .as_ref()
            .map(|d| d.name().to_string())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| device.to_string());

        let supported = device
            .default_input_config()
            .map_err(|e| format!("تنظیمات میکروفون «{device_name}» خونده نشد: {e}"))?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.config();
        let sample_rate = config.sample_rate;
        let channels = config.channels.max(1);
        if sample_rate == 0 {
            return Err(format!("نرخ نمونه‌برداری میکروفون «{device_name}» درست نیست."));
        }

        let shared = Arc::new(CaptureShared::new(sample_rate));
        let max_samples = sample_rate as usize * MAX_RECORD_SECONDS as usize;
        let err_shared = shared.clone();
        let err_fn = move |err: cpal::Error| {
            if let Ok(mut slot) = err_shared.error.lock() {
                if slot.is_none() {
                    *slot = Some(format!("خطای جریان صدا: {err}"));
                }
            }
        };

        let stream = match sample_format {
            SampleFormat::I8 => build_stream::<i8>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::I16 => build_stream::<i16>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::I32 => build_stream::<i32>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::I64 => build_stream::<i64>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::U8 => build_stream::<u8>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::U16 => build_stream::<u16>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::U32 => build_stream::<u32>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::U64 => build_stream::<u64>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::F32 => build_stream::<f32>(&device, &config, shared.clone(), max_samples, err_fn),
            SampleFormat::F64 => build_stream::<f64>(&device, &config, shared.clone(), max_samples, err_fn),
            other => {
                return Err(format!(
                    "فرمت صدای میکروفون «{device_name}» ({other}) پشتیبانی نمی‌شه."
                ));
            }
        }?;

        stream
            .play()
            .map_err(|e| format!("ضبط از میکروفون «{device_name}» شروع نشد: {e}"))?;

        Ok(Self {
            stream: Some(stream),
            shared,
            sample_rate,
            channels,
            sample_format: sample_format.to_string(),
            device_id,
            device_name,
        })
    }

    pub fn info(&self) -> ActiveMicrophone {
        ActiveMicrophone {
            id: self.device_id.clone(),
            name: self.device_name.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
            sample_format: self.sample_format.clone(),
        }
    }

    pub fn shared(&self) -> Arc<CaptureShared> {
        self.shared.clone()
    }

    pub fn stream_error(&self) -> Option<String> {
        self.shared.last_error()
    }

    /// Stops the stream and returns the captured mono samples at the device sample rate.
    pub fn stop(mut self) -> (Vec<f32>, u32) {
        drop(self.stream.take());
        let raw = self
            .shared
            .samples
            .lock()
            .map(|mut buf| std::mem::take(&mut *buf))
            .unwrap_or_default();
        (raw, self.sample_rate)
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: Arc<CaptureShared>,
    max_samples: usize,
    err_fn: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Sample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let data_shared = shared.clone();
    let stream = device
        .build_input_stream::<T, _, _>(
            config.clone(),
            move |data: &[T], _info: &cpal::InputCallbackInfo| {
                let mut mono = Vec::with_capacity(data.len() / channels);
                for frame in data.chunks_exact(channels) {
                    let mut sum = 0.0f32;
                    for sample in frame {
                        sum += sample.to_sample::<f32>();
                    }
                    mono.push(sum / channels as f32);
                }
                // Audio callbacks must never block: drop this block if the lock is contended.
                if let Ok(mut buf) = data_shared.samples.try_lock() {
                    let remaining = max_samples.saturating_sub(buf.len());
                    if remaining > 0 {
                        buf.extend(mono.into_iter().take(remaining));
                    }
                    data_shared.frames.store(buf.len(), Ordering::Relaxed);
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("راه‌اندازی میکروفون نشد: {e}"))?;
    Ok(stream)
}

/// Convert a recording to the 16 kHz mono format TinyASR expects.
pub fn to_asr_samples(raw: &[f32], source_rate: u32) -> Vec<f32> {
    resample(raw, source_rate, TARGET_SAMPLE_RATE)
}

/// Band-limited resampler: a Hamming-windowed sinc low-pass when decimating, followed by
/// linear interpolation. Good enough for speech while staying tiny and dependency-free.
pub fn resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if input.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    if from_rate == to_rate {
        return input.to_vec();
    }
    let filtered;
    let source = if from_rate > to_rate {
        filtered = lowpass_for_decimation(input, from_rate, to_rate);
        &filtered[..]
    } else {
        input
    };
    linear_resample(source, from_rate, to_rate)
}

fn lowpass_for_decimation(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    const TAPS: usize = 31;
    let ratio = to_rate as f32 / from_rate as f32;
    // Leave a little headroom below the new Nyquist frequency.
    let cutoff = 0.5 * ratio * 0.92;
    let half = (TAPS / 2) as isize;
    let mut kernel = vec![0.0f32; TAPS];
    for (i, tap) in kernel.iter_mut().enumerate() {
        let n = i as isize - half;
        let sinc = if n == 0 {
            1.0
        } else {
            let a = 2.0 * PI * cutoff * n as f32;
            a.sin() / a
        };
        let window = 0.54 - 0.46 * (2.0 * PI * i as f32 / (TAPS as f32 - 1.0)).cos();
        *tap = 2.0 * cutoff * sinc * window;
    }
    let sum: f32 = kernel.iter().sum();
    if sum.abs() > f32::EPSILON {
        for tap in &mut kernel {
            *tap /= sum;
        }
    }

    let len = input.len();
    let last = len.saturating_sub(1) as isize;
    let mut output = vec![0.0f32; len];
    for (i, out) in output.iter_mut().enumerate() {
        let mut acc = 0.0f32;
        for (j, &coef) in kernel.iter().enumerate() {
            let index = (i as isize + j as isize - half).clamp(0, last) as usize;
            acc += input[index] * coef;
        }
        *out = acc;
    }
    output
}

fn linear_resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    let step = from_rate as f64 / to_rate as f64;
    let out_len = ((input.len() as f64) / step).round().max(1.0) as usize;
    if input.len() == 1 {
        return vec![input[0]; out_len];
    }
    let mut output = Vec::with_capacity(out_len);
    let last = input.len() - 1;
    for i in 0..out_len {
        let position = i as f64 * step;
        let index = position.floor() as usize;
        let frac = (position - index as f64) as f32;
        let a = input[index.min(last)];
        let b = input[(index + 1).min(last)];
        output.push(a + (b - a) * frac);
    }
    output
}

/// Log-spaced FFT bands for the overlay equalizer and microphone test.
pub struct SpectrumAnalyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    bands: Vec<(usize, usize)>,
    scratch: Vec<Complex32>,
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (FFT_SIZE as f32 - 1.0)).cos())
            .collect();

        let f_min = 85.0f32;
        let f_max = 7600.0f32;
        let bin_hz = TARGET_SAMPLE_RATE as f32 / FFT_SIZE as f32;
        let mut bands = Vec::with_capacity(SPECTRUM_BARS);
        for b in 0..SPECTRUM_BARS {
            let lo = f_min * (f_max / f_min).powf(b as f32 / SPECTRUM_BARS as f32);
            let hi = f_min * (f_max / f_min).powf((b + 1) as f32 / SPECTRUM_BARS as f32);
            let start = ((lo / bin_hz).floor() as usize).clamp(1, FFT_SIZE / 2 - 1);
            let end = ((hi / bin_hz).ceil() as usize).clamp(start + 1, FFT_SIZE / 2);
            bands.push((start, end));
        }

        Self {
            fft,
            window,
            bands,
            scratch: vec![Complex32::new(0.0, 0.0); FFT_SIZE],
        }
    }

    /// `windowed` must contain exactly 2048 samples at 16 kHz. Returns 28 bars in 0..=1.
    pub fn analyze(&mut self, samples: &[f32]) -> Vec<f32> {
        for (i, slot) in self.scratch.iter_mut().enumerate() {
            let sample = samples.get(i).copied().unwrap_or(0.0);
            *slot = Complex32::new(sample * self.window[i], 0.0);
        }
        self.fft.process(&mut self.scratch);

        let scale = 2.0 / (FFT_SIZE as f32 * 0.5);
        let mut levels = Vec::with_capacity(SPECTRUM_BARS);
        for &(start, end) in &self.bands {
            let mut sum = 0.0f32;
            for bin in start..end {
                sum += self.scratch[bin].norm_sqr();
            }
            let magnitude = (sum / (end - start).max(1) as f32).sqrt() * scale;
            let db = 20.0 * (magnitude + 1e-7).log10();
            // -58 dB maps to 0, -12 dB maps to 1; mild compression keeps quiet speech visible.
            let normalized = ((db + 58.0) / 46.0).clamp(0.0, 1.0).powf(0.82);
            levels.push(normalized);
        }
        levels
    }
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

fn frame_from_analyzer(analyzer: &mut SpectrumAnalyzer, samples_16k: &[f32]) -> LevelFrame {
    let mut rms_acc = 0.0f32;
    for &sample in samples_16k {
        rms_acc += sample * sample;
    }
    let rms = (rms_acc / samples_16k.len().max(1) as f32).sqrt();
    let db = (20.0 * (rms + 1e-9).log10()).clamp(-90.0, 0.0);
    LevelFrame {
        levels: analyzer.analyze(samples_16k),
        rms,
        db,
    }
}

/// Spawns a lightweight emitter thread that publishes a `LevelFrame` at ~30 fps.
pub fn spawn_level_emitter(
    app: AppHandle,
    shared: Arc<CaptureShared>,
    stop: Arc<AtomicBool>,
    event: &'static str,
) -> JoinHandle<()> {
    let sample_rate = shared.sample_rate;
    std::thread::Builder::new()
        .name("ava-levels".into())
        .spawn(move || {
            let mut analyzer = SpectrumAnalyzer::new();
            let raw_window =
                ((FFT_SIZE as f32 * sample_rate as f32 / TARGET_SAMPLE_RATE as f32).ceil() as usize + 96)
                    .max(FFT_SIZE);
            let mut window_16k = vec![0.0f32; FFT_SIZE];

            while !stop.load(Ordering::Relaxed) {
                let recent: Vec<f32> = match shared.samples.try_lock() {
                    Ok(guard) if !guard.is_empty() => {
                        let start = guard.len().saturating_sub(raw_window);
                        guard[start..].to_vec()
                    }
                    _ => Vec::new(),
                };

                window_16k.fill(0.0);
                if !recent.is_empty() {
                    let rate = sample_rate;
                    let resampled = resample(&recent, rate, TARGET_SAMPLE_RATE);
                    let take = resampled.len().min(FFT_SIZE);
                    window_16k[FFT_SIZE - take..].copy_from_slice(&resampled[resampled.len() - take..]);
                }

                let frame = frame_from_analyzer(&mut analyzer, &window_16k);
                // Overlay frames are only consumed by the overlay webview; microphone test and
                // lab frames by the settings window. Targeting avoids needless 30 fps wakeups.
                // The emit is scheduled on the main thread: calling `emit_to` from this worker
                // can block until the webview evaluates the script, which would deadlock when
                // the main thread stops the emitter (e.g. hotkey press or opening a file).
                let target = if event == "overlay-levels" { "overlay" } else { "main" };
                let emitter = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = emitter.emit_to(target, event, &frame);
                });
                std::thread::sleep(LEVEL_INTERVAL);
            }
        })
        .expect("failed to spawn level emitter thread")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_48k_to_16k_preserves_length_and_tone() {
        let from = 48_000u32;
        let to = 16_000u32;
        let seconds = 0.5f32;
        let total = (from as f32 * seconds) as usize;
        let freq = 440.0f32;
        let input: Vec<f32> = (0..total)
            .map(|i| (2.0 * PI * freq * i as f32 / from as f32).sin() * 0.8)
            .collect();
        let output = resample(&input, from, to);
        assert_eq!(output.len(), 8000);

        // The sine should be preserved with close to the original amplitude.
        let expected_rms = 0.8 / 2.0f32.sqrt();
        let rms = (output[1000..7000].iter().map(|v| v * v).sum::<f32>() / 6000.0).sqrt();
        assert!((rms - expected_rms).abs() < 0.04, "rms={rms}, expected={expected_rms}");
    }

    #[test]
    fn resample_identity_and_empty() {
        let input = vec![0.1, -0.2, 0.3];
        assert_eq!(resample(&input, 16_000, 16_000), input);
        assert!(resample(&[], 48_000, 16_000).is_empty());
    }

    #[test]
    fn analyzer_reports_28_bars_bounded() {
        let mut analyzer = SpectrumAnalyzer::new();
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|i| (2.0 * PI * 1000.0 * i as f32 / 16_000.0).sin() * 0.4)
            .collect();
        let levels = analyzer.analyze(&samples);
        assert_eq!(levels.len(), SPECTRUM_BARS);
        assert!(levels.iter().all(|v| (0.0..=1.0).contains(v)));
        let peak = levels.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.45, "1000 Hz tone should produce visible bars, peak={peak}");
    }

    #[test]
    fn silent_input_stays_quiet() {
        let mut analyzer = SpectrumAnalyzer::new();
        let frame = frame_from_analyzer(&mut analyzer, &[0.0; FFT_SIZE]);
        assert!(frame.db <= -89.0);
        assert!(frame.levels.iter().all(|v| *v < 0.05));
    }
}
