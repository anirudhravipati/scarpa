//! WAV read/write for 16-bit PCM audio.
//!
//! Writing emits a canonical 44-byte RIFF/WAVE header. Reading accepts 16-bit PCM
//! (`format tag 1`) at 8–192 kHz with 1–8 channels, walks RIFF chunks (skipping unknown
//! chunks with word alignment), and refuses everything else with a typed
//! [`SpeechError::Audio`] or [`SpeechError::Limit`]. No file larger than
//! [`crate::MAX_WAV_BYTES`] is read, implausible sample rates (e.g. 1 Hz) are refused
//! from the header before any PCM buffer is allocated, and the data chunk must be a whole
//! number of frames (`channels × 2` bytes) so decoded PCM always round-trips through
//! [`encode_wav`] and converts through [`crate::dsp::to_16k_mono`].

use std::fs;
use std::path::Path;

use crate::dsp::{MAX_AUDIO_SAMPLE_RATE, MIN_AUDIO_SAMPLE_RATE};
use crate::{AudioPcm, SpeechError, MAX_WAV_BYTES, TARGET_SAMPLE_RATE};

const MAX_CHANNELS: u16 = 8;

fn check_format(sample_rate: u32, channels: u8) -> Result<(), SpeechError> {
    if !(1..=MAX_CHANNELS as u8).contains(&channels) {
        return Err(SpeechError::Audio(format!(
            "unsupported channel count {channels} (1..={MAX_CHANNELS} supported)"
        )));
    }
    if !(MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&sample_rate) {
        return Err(SpeechError::Audio(format!(
            "unsupported sample rate {sample_rate} ({MIN_AUDIO_SAMPLE_RATE}..={MAX_AUDIO_SAMPLE_RATE} supported)"
        )));
    }
    Ok(())
}

/// Encode an [`AudioPcm`] as a 16-bit PCM WAV file (RIFF/WAVE, format tag 1).
pub fn encode_wav(audio: &AudioPcm) -> Result<Vec<u8>, SpeechError> {
    check_format(audio.sample_rate, audio.channels)?;
    let channels = audio.channels as usize;
    if audio.pcm16.len() % channels != 0 {
        return Err(SpeechError::Audio(format!(
            "PCM length {} is not a multiple of channels {}",
            audio.pcm16.len(),
            channels
        )));
    }
    let data_bytes = audio.pcm16.len() * 2;
    if data_bytes > u32::MAX as usize - 64 {
        return Err(SpeechError::limit(
            "WAV data bytes",
            u32::MAX as usize - 64,
            data_bytes,
        ));
    }
    let block_align = (channels * 2) as u16;
    let byte_rate = audio.sample_rate * block_align as u32;
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // format tag: PCM
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&audio.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for s in &audio.pcm16 {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

struct FmtChunk {
    format_tag: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
}

fn parse_fmt(data: &[u8]) -> Result<FmtChunk, SpeechError> {
    if data.len() < 16 {
        return Err(SpeechError::Audio(format!(
            "WAV fmt chunk is {} bytes, need at least 16",
            data.len()
        )));
    }
    let format_tag = u16::from_le_bytes([data[0], data[1]]);
    let channels = u16::from_le_bytes([data[2], data[3]]);
    let sample_rate = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let bits_per_sample = u16::from_le_bytes([data[14], data[15]]);
    Ok(FmtChunk {
        format_tag,
        channels,
        sample_rate,
        bits_per_sample,
    })
}

/// Decode a WAV byte buffer into [`AudioPcm`]. Only 16-bit PCM is accepted.
pub fn decode_wav(bytes: &[u8]) -> Result<AudioPcm, SpeechError> {
    if bytes.len() > MAX_WAV_BYTES {
        return Err(SpeechError::limit(
            "WAV file bytes",
            MAX_WAV_BYTES,
            bytes.len(),
        ));
    }
    if bytes.len() < 12 {
        return Err(SpeechError::Audio(format!(
            "not a WAV file: {} bytes is shorter than a RIFF header",
            bytes.len()
        )));
    }
    if &bytes[0..4] != b"RIFF" {
        return Err(SpeechError::Audio(
            "not a RIFF/WAVE file (missing RIFF magic)".to_string(),
        ));
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(SpeechError::Audio(
            "not a RIFF/WAVE file (missing WAVE signature)".to_string(),
        ));
    }
    let mut fmt: Option<FmtChunk> = None;
    let mut data: Option<&[u8]> = None;
    let mut offset = 12usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let declared = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        let body_start = offset + 8;
        let body_end = body_start.checked_add(declared).ok_or_else(|| {
            SpeechError::Audio("WAV chunk size overflows the address space".to_string())
        })?;
        if body_end > bytes.len() {
            return Err(SpeechError::Audio(format!(
                "truncated WAV chunk {:?}: declares {} bytes, only {} remain",
                String::from_utf8_lossy(id),
                declared,
                bytes.len() - body_start
            )));
        }
        let body = &bytes[body_start..body_end];
        match id {
            b"fmt " if fmt.is_none() => fmt = Some(parse_fmt(body)?),
            b"data" if data.is_none() => data = Some(body),
            _ => {}
        }
        // Chunks are word-aligned: odd-sized chunks are followed by one pad byte.
        offset = body_end + (declared & 1);
    }
    let fmt = fmt.ok_or_else(|| SpeechError::Audio("WAV file has no fmt chunk".to_string()))?;
    let data = data.ok_or_else(|| SpeechError::Audio("WAV file has no data chunk".to_string()))?;
    if fmt.format_tag != 1 {
        return Err(SpeechError::Audio(format!(
            "unsupported WAV format tag {} (only 16-bit PCM, tag 1, is supported)",
            fmt.format_tag
        )));
    }
    if fmt.bits_per_sample != 16 {
        return Err(SpeechError::Audio(format!(
            "unsupported WAV bit depth {} (only 16-bit PCM is supported)",
            fmt.bits_per_sample
        )));
    }
    if fmt.channels == 0 || fmt.channels > MAX_CHANNELS {
        return Err(SpeechError::Audio(format!(
            "unsupported channel count {} (1..={MAX_CHANNELS} supported)",
            fmt.channels
        )));
    }
    // Refuse implausible rates (e.g. 1 Hz) before allocating the PCM buffer: a tiny header
    // claiming 1 Hz must never be turned into gigabytes of resampled audio later.
    if !(MIN_AUDIO_SAMPLE_RATE..=MAX_AUDIO_SAMPLE_RATE).contains(&fmt.sample_rate) {
        return Err(SpeechError::Audio(format!(
            "unsupported sample rate {} ({MIN_AUDIO_SAMPLE_RATE}..={MAX_AUDIO_SAMPLE_RATE} supported)",
            fmt.sample_rate
        )));
    }
    if data.len() % 2 != 0 {
        return Err(SpeechError::Audio(format!(
            "WAV data chunk length {} is odd (PCM16 needs whole samples)",
            data.len()
        )));
    }
    // Interleaved PCM must contain whole frames: `channels * 2` bytes per frame. A header
    // with channels=2 and a 2-byte data chunk is well-formed RIFF but not frame-aligned;
    // accepting it would yield PCM that `encode_wav` and `to_16k_mono` reject later, so it
    // is refused typed here instead.
    let frame_bytes = fmt.channels as usize * 2;
    if data.len() % frame_bytes != 0 {
        return Err(SpeechError::Audio(format!(
            "WAV data chunk length {} is not frame-aligned for {} channels ({} bytes per frame)",
            data.len(),
            fmt.channels,
            frame_bytes
        )));
    }
    let pcm16: Vec<i16> = data
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    Ok(AudioPcm {
        sample_rate: fmt.sample_rate,
        channels: fmt.channels as u8,
        pcm16,
    })
}

/// Write 16-bit PCM WAV to `path`.
pub fn write_wav(path: &Path, audio: &AudioPcm) -> Result<(), SpeechError> {
    let bytes = encode_wav(audio)?;
    fs::write(path, bytes).map_err(|e| SpeechError::io(path, &e))
}

/// Read a 16-bit PCM WAV file from `path`.
pub fn read_wav(path: &Path) -> Result<AudioPcm, SpeechError> {
    let meta = fs::metadata(path).map_err(|e| SpeechError::io(path, &e))?;
    if meta.len() > MAX_WAV_BYTES as u64 {
        return Err(SpeechError::limit(
            "WAV file bytes",
            MAX_WAV_BYTES,
            meta.len() as usize,
        ));
    }
    let bytes = fs::read(path).map_err(|e| SpeechError::io(path, &e))?;
    decode_wav(&bytes)
}

/// Read a WAV file and convert it to 16 kHz mono PCM16 (downmix + linear resample).
pub fn read_wav_16k_mono(path: &Path) -> Result<Vec<i16>, SpeechError> {
    let audio = read_wav(path)?;
    let converted = crate::dsp::to_16k_mono(&audio)?;
    debug_assert_eq!(converted.sample_rate, TARGET_SAMPLE_RATE);
    debug_assert_eq!(converted.channels, 1);
    Ok(converted.pcm16)
}
