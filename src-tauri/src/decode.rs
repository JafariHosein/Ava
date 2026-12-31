//! Decoding imported audio files (WAV, MP3, OGG/Vorbis, FLAC, M4A/AAC) for the lab.

use crate::audio::{resample, TARGET_SAMPLE_RATE};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const MAX_IMPORT_SECONDS: u32 = 300;

/// Decode an audio file into 16 kHz mono f32 samples, capped at five minutes.
pub fn decode_audio_file(path: &Path) -> Result<Vec<f32>, String> {
    let file = File::open(path).map_err(|e| format!("باز کردن فایل صوتی نشد: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_ascii_lowercase());
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("این فایل به‌عنوان فایل صوتی شناخته نشد: {e}"))?;
    let mut format = probed.format;

    let (track_id, codec_params) = {
        let track = format
            .default_track()
            .ok_or_else(|| "هیچ صدایی تو این فایل پیدا نشد.".to_string())?;
        (track.id, track.codec_params.clone())
    };

    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| format!("این قالب صوتی پشتیبانی نمی‌شه: {e}"))?;

    let mut mono = Vec::<f32>::new();
    let mut source_rate: Option<u32> = None;
    let mut max_raw_samples: Option<usize> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(SymphoniaError::IoError(err)) => {
                return Err(format!("خوندن فایل صوتی وسط کار قطع شد: {err}"));
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let channels = spec.channels.count().max(1);
                let rate = spec.rate.max(1);
                if source_rate.is_none() {
                    source_rate = Some(rate);
                    max_raw_samples = Some(rate as usize * MAX_IMPORT_SECONDS as usize);
                }
                let mut sample_buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                sample_buf.copy_interleaved_ref(decoded);
                let samples = sample_buf.samples();
                for frame in samples.chunks_exact(channels) {
                    let sum: f32 = frame.iter().sum();
                    mono.push(sum / channels as f32);
                }
                if max_raw_samples.is_some_and(|limit| mono.len() > limit) {
                    return Err(format!(
                        "فایل صوتی بیشتر از {} دقیقه‌ست؛ یه بخش کوتاه‌تر انتخاب کن.",
                        MAX_IMPORT_SECONDS / 60
                    ));
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(e) => return Err(format!("خطا تو باز کردن فایل صوتی: {e}")),
        }
    }

    let rate = source_rate.ok_or_else(|| "فایل صوتی هیچ داده‌ای نداره.".to_string())?;
    if mono.is_empty() {
        return Err("فایل صوتی خالیه.".to_string());
    }

    let samples = if rate == TARGET_SAMPLE_RATE {
        mono
    } else {
        resample(&mono, rate, TARGET_SAMPLE_RATE)
    };
    if samples.len() < (TARGET_SAMPLE_RATE as f32 * 0.3) as usize {
        return Err("فایل صوتی خیلی کوتاهه (کمتر از ۰٫۳ ثانیه).".to_string());
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn write_pcm16_wav(path: &Path, rate: u32, duration_s: f32) {
        let frames = (rate as f32 * duration_s) as usize;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let value = (2.0 * PI * 440.0 * i as f32 / rate as f32).sin() * 0.6;
            data.extend_from_slice(&((value * i16::MAX as f32) as i16).to_le_bytes());
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&data);
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn decodes_and_resamples_wav_files() {
        let dir = std::env::temp_dir().join(format!("ava-decode-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_pcm16_wav(&wav, 8_000, 0.5);

        let samples = decode_audio_file(&wav).expect("8 kHz wav should decode");
        assert!(
            (7_990..=8_010).contains(&samples.len()),
            "expected ~8000 samples at 16 kHz, got {}",
            samples.len()
        );
        let rms = (samples[1000..7000].iter().map(|v| v * v).sum::<f32>() / 6000.0).sqrt();
        assert!((rms - 0.6 / 2.0f32.sqrt()).abs() < 0.05, "rms={rms}");

        let bogus = dir.join("not-audio.wav");
        std::fs::write(&bogus, b"this is definitely not an audio stream").unwrap();
        assert!(decode_audio_file(&bogus).is_err());

        let missing = dir.join("missing.wav");
        assert!(decode_audio_file(&missing).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
