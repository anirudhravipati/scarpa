//! PCM helpers: f32 conversion, stereo/multi-channel downmix, linear resampling to
//! 16 kHz mono, energy-based silence trimming and duration/size caps.
//!
//! The resampler is plain linear interpolation (no anti-alias filter), as specified for v0.
//! It is deterministic and exact for identity/typical integer ratios, and never panics on
//! empty or huge inputs.

use crate::{
    AudioPcm, SpeechError, MAX_PTT_SAMPLES, MAX_REPLY_AUDIO_BYTES, MAX_REPLY_SAMPLES_16K,
    TARGET_SAMPLE_RATE,
};

/// Lowest audio sample rate accepted by WAV decoding, resampling and 16 kHz conversion
/// (8 kHz telephony). Lower rates (e.g. a 1 Hz WAV) are refused typed before any
/// allocation so tiny headers cannot expand into huge resampled buffers.
pub const MIN_AUDIO_SAMPLE_RATE: u32 = 8_000;
/// Highest audio sample rate accepted by WAV decoding, resampling and 16 kHz conversion.
pub const MAX_AUDIO_SAMPLE_RATE: u32 = 192_000;
/// Hard cap on mono samples accepted by [`resample_linear`] (64 MiB of PCM16).
pub const MAX_RESAMPLE_INPUT_SAMPLES: usize = 32_000_000;
/// Hard cap on samples produced by [`resample_linear`] before any allocation
/// (4 × the 60 s PTT cap = 3,840,000 samples ≈ 7.7 MiB).
pub const MAX_RESAMPLE_OUTPUT_SAMPLES: usize = 4 * MAX_PTT_SAMPLES;

/// Frame size for energy-based trimming: 10 ms at 16 kHz.
pub const TRIM_FRAME_SAMPLES: usize = 160;
/// Default RMS threshold for [`trim_silence`] in i16 units (about -44 dBFS).
pub const DEFAULT_TRIM_THRESHOLD_RMS: f32 = 200.0;

/// Convert PCM16 samples to f32 in [-1.0, 1.0) (for Whisper / transcribe.cpp inputs).
pub fn pcm16_to_f32(samples: &[i16]) -> Vec<f32> {
    samples.iter().map(|&s| s as f32 / 32768.0).collect()
}

/// Downmix interleaved PCM16 to mono by averaging each frame.
pub fn downmix_to_mono(pcm: &[i16], channels: u8) -> Result<Vec<i16>, SpeechError> {
    if channels == 0 {
        return Err(SpeechError::Audio(
            "channel count must be at least 1".to_string(),
        ));
    }
    if channels == 1 {
        return Ok(pcm.to_vec());
    }
    let ch = channels as usize;
    if pcm.len() % ch != 0 {
        return Err(SpeechError::Audio(format!(
            "PCM length {} is not a multiple of channels {}",
            pcm.len(),
            channels
        )));
    }
    Ok(pcm
        .chunks_exact(ch)
        .map(|frame| {
            let sum: i64 = frame.iter().map(|&s| s as i64).sum();
            // Round half away from zero, then clamp to the i16 range.
            let avg = if sum >= 0 {
                (sum + (ch as i64) / 2) / ch as i64
            } else {
                (sum - (ch as i64) / 2) / ch as i64
            };
            avg.clamp(i16::MIN as i64, i16::MAX as i64) as i16
        })
        .collect())
}

fn check_audio_rate(rate: u32, role: &str) -> Result<(), SpeechError> {
    if !(MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&rate) {
        return Err(SpeechError::Audio(format!(
            "unsupported {role} sample rate {rate} ({MIN_AUDIO_SAMPLE_RATE}..={MAX_AUDIO_SAMPLE_RATE} supported)"
        )));
    }
    Ok(())
}

/// Linear-interpolation resampler for mono PCM16.
///
/// Output length is `round(input.len() * to_rate / from_rate)` (at least 1 for non-empty
/// input). `from_rate == to_rate` returns a copy; empty input returns an empty vector.
///
/// Bounded before any allocation: both rates must be in
/// [`MIN_AUDIO_SAMPLE_RATE`]..=[`MAX_AUDIO_SAMPLE_RATE`], the input may hold at most
/// [`MAX_RESAMPLE_INPUT_SAMPLES`] samples and the computed output may hold at most
/// [`MAX_RESAMPLE_OUTPUT_SAMPLES`] samples; beyond that a typed [`SpeechError::Limit`] is
/// returned without allocating.
pub fn resample_linear(input: &[i16], from_rate: u32, to_rate: u32) -> Result<Vec<i16>, SpeechError> {
    check_audio_rate(from_rate, "source")?;
    check_audio_rate(to_rate, "target")?;
    if input.len() > MAX_RESAMPLE_INPUT_SAMPLES {
        return Err(SpeechError::limit(
            "resample input samples",
            MAX_RESAMPLE_INPUT_SAMPLES,
            input.len(),
        ));
    }
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let len = input.len() as u128;
    let out_len_u128 = (len * to_rate as u128 + (from_rate as u128) / 2) / from_rate as u128;
    let out_len_u128 = out_len_u128.max(1);
    if out_len_u128 > MAX_RESAMPLE_OUTPUT_SAMPLES as u128 {
        return Err(SpeechError::limit(
            "resampled samples",
            MAX_RESAMPLE_OUTPUT_SAMPLES,
            usize::try_from(out_len_u128).unwrap_or(usize::MAX),
        ));
    }
    let out_len = out_len_u128 as usize;
    if from_rate == to_rate {
        return Ok(input.to_vec());
    }
    let last = input.len() - 1;
    let from = from_rate as f64;
    let to = to_rate as f64;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * from / to;
        let i0 = (pos.floor() as usize).min(last);
        let i1 = (i0 + 1).min(last);
        let frac = pos - i0 as f64;
        let a = input[i0] as f64;
        let b = input[i1] as f64;
        let v = (a + (b - a) * frac).round();
        out.push(v.clamp(i16::MIN as f64, i16::MAX as f64) as i16);
    }
    Ok(out)
}

/// Convert any [`AudioPcm`] to 16 kHz mono PCM16 (downmix then linear resample).
///
/// Bounded before any allocation: the sample rate must be in
/// [`MIN_AUDIO_SAMPLE_RATE`]..=[`MAX_AUDIO_SAMPLE_RATE`], the PCM length must be a whole
/// number of frames, and the duration (frames / sample_rate) must not exceed the 60 s PTT
/// cap (`round(frames * 16000 / sample_rate) <= MAX_PTT_SAMPLES`). A low-rate or over-long
/// input is refused typed before downmix/resample memory is allocated.
pub fn to_16k_mono(audio: &AudioPcm) -> Result<AudioPcm, SpeechError> {
    if audio.channels == 0 {
        return Err(SpeechError::Audio(
            "channel count must be at least 1".to_string(),
        ));
    }
    check_audio_rate(audio.sample_rate, "input")?;
    let channels = audio.channels as usize;
    if audio.pcm16.len() % channels != 0 {
        return Err(SpeechError::Audio(format!(
            "PCM length {} is not a multiple of channels {}",
            audio.pcm16.len(),
            channels
        )));
    }
    let frames = audio.pcm16.len() / channels;
    let out_frames_u128 =
        (frames as u128 * TARGET_SAMPLE_RATE as u128 + (audio.sample_rate as u128) / 2)
            / audio.sample_rate as u128;
    if out_frames_u128 > MAX_PTT_SAMPLES as u128 {
        return Err(SpeechError::limit(
            "utterance samples at 16 kHz",
            MAX_PTT_SAMPLES,
            usize::try_from(out_frames_u128).unwrap_or(usize::MAX),
        ));
    }
    let mono = downmix_to_mono(&audio.pcm16, audio.channels)?;
    let resampled = resample_linear(&mono, audio.sample_rate, TARGET_SAMPLE_RATE)?;
    if resampled.len() > MAX_PTT_SAMPLES {
        return Err(SpeechError::limit(
            "utterance samples at 16 kHz",
            MAX_PTT_SAMPLES,
            resampled.len(),
        ));
    }
    Ok(AudioPcm {
        sample_rate: TARGET_SAMPLE_RATE,
        channels: 1,
        pcm16: resampled,
    })
}

/// Energy-based silence trim for 16 kHz PCM16.
///
/// Frames of 10 ms ([`TRIM_FRAME_SAMPLES`] samples; a trailing partial frame is its own
/// frame) are active when their RMS is `>= threshold_rms`. Returns the subslice from the
/// first active frame's start to the last active frame's end; returns an empty slice when no
/// frame is active. A threshold `<= 0.0` keeps everything (for non-empty input).
pub fn trim_silence(samples: &[i16], threshold_rms: f32) -> &[i16] {
    if samples.is_empty() {
        return samples;
    }
    if threshold_rms <= 0.0 {
        return samples;
    }
    let mut first: Option<usize> = None;
    let mut last_end: usize = 0;
    let threshold = threshold_rms as f64;
    let mut start = 0usize;
    while start < samples.len() {
        let end = (start + TRIM_FRAME_SAMPLES).min(samples.len());
        let frame = &samples[start..end];
        let mean_sq =
            frame.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / frame.len() as f64;
        let rms = mean_sq.sqrt();
        if rms >= threshold {
            if first.is_none() {
                first = Some(start);
            }
            last_end = end;
        }
        start = end;
    }
    match first {
        Some(f) => &samples[f..last_end],
        None => &samples[0..0],
    }
}

/// Check a 16 kHz mono utterance against the 60 s push-to-talk cap.
pub fn check_ptt_cap(samples: &[i16]) -> Result<(), SpeechError> {
    if samples.len() > MAX_PTT_SAMPLES {
        return Err(SpeechError::limit(
            "utterance samples",
            MAX_PTT_SAMPLES,
            samples.len(),
        ));
    }
    Ok(())
}

/// Prepare phone push-to-talk audio for ASR: convert to 16 kHz mono, enforce the 60 s cap,
/// then optionally trim silence by energy.
///
/// Errors: `Audio` for empty input or when trimming removes everything, `Limit` above 60 s.
pub fn prepare_pcm16_16k(
    audio: &AudioPcm,
    trim_threshold_rms: Option<f32>,
) -> Result<Vec<i16>, SpeechError> {
    let converted = to_16k_mono(audio)?;
    let pcm = converted.pcm16;
    if pcm.is_empty() {
        return Err(SpeechError::Audio("empty audio".to_string()));
    }
    check_ptt_cap(&pcm)?;
    match trim_threshold_rms {
        Some(threshold) => {
            let trimmed = trim_silence(&pcm, threshold);
            if trimmed.is_empty() {
                return Err(SpeechError::Audio(
                    "no speech energy above the trim threshold".to_string(),
                ));
            }
            Ok(trimmed.to_vec())
        }
        None => Ok(pcm),
    }
}

/// Check a TTS reply buffer for the phone pipeline: 16 kHz mono mono PCM16, non-empty, and
/// at most [`MAX_REPLY_AUDIO_BYTES`] (2 MiB ≈ 65.5 s).
pub fn check_reply_pcm(audio: &AudioPcm) -> Result<(), SpeechError> {
    if audio.sample_rate != TARGET_SAMPLE_RATE || audio.channels != 1 {
        return Err(SpeechError::Audio(format!(
            "reply audio must be 16 kHz mono, got {} Hz {} channel(s)",
            audio.sample_rate, audio.channels
        )));
    }
    if audio.pcm16.is_empty() {
        return Err(SpeechError::Audio("empty reply audio".to_string()));
    }
    if audio.pcm16.len() > MAX_REPLY_SAMPLES_16K {
        return Err(SpeechError::limit(
            "reply audio bytes",
            MAX_REPLY_AUDIO_BYTES,
            audio.pcm16.len() * 2,
        ));
    }
    Ok(())
}
