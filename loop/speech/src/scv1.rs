//! `SCV1` TTS audio frames (desktop → phone, `scarpa.phone/1`) and PCM16 chunking.
//!
//! Byte-for-byte the format implemented by `loop/relay/src/protocol.rs` (read-only shared
//! contract; cross-checked in `tests/scv1_tests.rs` through the relay crate's own encoder
//! and decoder):
//!
//! ```text
//! SCV1 header (25 bytes, all integers little-endian):
//!   magic "SCV1" (4) | seq u32 | timestamp_us u64 | codec u8 (0=PCM16 mono, 1=Opus) |
//!   sample_rate u32 | payload_len u32
//! followed by payload_len bytes.
//! ```
//!
//! Relay caps mirrored here: payload 1 byte ..= 1 MiB, sample rate 8000..=48000, PCM16
//! payloads must be even-length. Our chunker additionally caps a single TTS frame at
//! [`MAX_TTS_CHUNK_BYTES`] (256 KiB) and defaults to 200 ms chunks at 16 kHz.

use crate::SpeechError;

pub const SCV1_MAGIC: &[u8; 4] = b"SCV1";
pub const SCV1_HEADER_LEN: usize = 25;
/// Codec 0: PCM16 mono PCM (little-endian i16).
pub const SCV1_CODEC_PCM16: u8 = 0;
/// Codec 1: Opus (defined by the relay protocol; not produced by this crate).
pub const SCV1_CODEC_OPUS: u8 = 1;
/// Relay `MAX_TTS_BYTES`: maximum payload bytes in one `SCV1` frame.
pub const MAX_SCV1_PAYLOAD_BYTES: usize = 1024 * 1024;
/// Relay minimum `SCV1` sample rate (Hz).
pub const MIN_SCV1_SAMPLE_RATE: u32 = 8000;
/// Relay maximum `SCV1` sample rate (Hz).
pub const MAX_SCV1_SAMPLE_RATE: u32 = 48_000;
/// Maximum bytes in one chunk produced by our TTS chunker (256 KiB).
pub const MAX_TTS_CHUNK_BYTES: usize = 256 * 1024;
/// Default TTS chunk size: 200 ms at 16 kHz = 3200 samples = 6400 bytes.
pub const DEFAULT_TTS_CHUNK_SAMPLES: usize = 3_200;

/// `SCV1` header (25 bytes on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scv1Header {
    pub seq: u32,
    pub timestamp_us: u64,
    pub codec: u8,
    pub sample_rate: u32,
    pub payload_len: u32,
}

/// Owned `SCV1` frame: header + payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scv1Frame {
    pub header: Scv1Header,
    pub payload: Vec<u8>,
}

impl Scv1Frame {
    /// Encode this frame as header + payload bytes.
    pub fn encode(&self) -> Result<Vec<u8>, SpeechError> {
        encode_scv1(&self.header, &self.payload)
    }

    /// Decode the payload as little-endian PCM16 samples (codec 0 only).
    pub fn pcm16_samples(&self) -> Result<Vec<i16>, SpeechError> {
        if self.header.codec != SCV1_CODEC_PCM16 {
            return Err(SpeechError::Unsupported(format!(
                "SCV1 codec {} is not PCM16",
                self.header.codec
            )));
        }
        Ok(self
            .payload
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect())
    }
}

/// Validate a header the same way the relay does.
pub fn validate_scv1_header(header: &Scv1Header) -> Result<(), SpeechError> {
    if header.codec != SCV1_CODEC_PCM16 && header.codec != SCV1_CODEC_OPUS {
        return Err(SpeechError::Unsupported(format!(
            "SCV1 codec {} (expected 0=PCM16 or 1=Opus)",
            header.codec
        )));
    }
    if !(MIN_SCV1_SAMPLE_RATE..=MAX_SCV1_SAMPLE_RATE).contains(&header.sample_rate) {
        return Err(SpeechError::Config(format!(
            "SCV1 sample rate {} is outside {}..={}",
            header.sample_rate, MIN_SCV1_SAMPLE_RATE, MAX_SCV1_SAMPLE_RATE
        )));
    }
    let declared = header.payload_len as usize;
    if declared > MAX_SCV1_PAYLOAD_BYTES {
        return Err(SpeechError::limit(
            "SCV1 payload bytes",
            MAX_SCV1_PAYLOAD_BYTES,
            declared,
        ));
    }
    if declared == 0 {
        return Err(SpeechError::Audio("SCV1 payload is empty".to_string()));
    }
    if header.codec == SCV1_CODEC_PCM16 && declared % 2 != 0 {
        return Err(SpeechError::Audio(format!(
            "SCV1 PCM16 payload length {declared} is odd"
        )));
    }
    Ok(())
}

/// Encode a complete `SCV1` frame: validates header + payload and returns 25-byte header +
/// payload.
pub fn encode_scv1(header: &Scv1Header, payload: &[u8]) -> Result<Vec<u8>, SpeechError> {
    if header.payload_len as usize != payload.len() {
        return Err(SpeechError::Audio(format!(
            "SCV1 payload length mismatch: header declares {}, got {} bytes",
            header.payload_len,
            payload.len()
        )));
    }
    validate_scv1_header(header)?;
    let mut out = Vec::with_capacity(SCV1_HEADER_LEN + payload.len());
    out.extend_from_slice(SCV1_MAGIC);
    out.extend_from_slice(&header.seq.to_le_bytes());
    out.extend_from_slice(&header.timestamp_us.to_le_bytes());
    out.push(header.codec);
    out.extend_from_slice(&header.sample_rate.to_le_bytes());
    out.extend_from_slice(&header.payload_len.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Strictly decode one complete `SCV1` message (header + exact payload).
pub fn decode_scv1(bytes: &[u8]) -> Result<Scv1Frame, SpeechError> {
    if bytes.len() < SCV1_HEADER_LEN {
        return Err(SpeechError::Audio(format!(
            "truncated SCV1 header: need {SCV1_HEADER_LEN} bytes, got {}",
            bytes.len()
        )));
    }
    if &bytes[0..4] != SCV1_MAGIC {
        return Err(SpeechError::Audio(format!(
            "bad SCV1 magic: expected \"SCV1\", got {:?}",
            String::from_utf8_lossy(&bytes[0..4])
        )));
    }
    let header = Scv1Header {
        seq: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        timestamp_us: u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]),
        codec: bytes[16],
        sample_rate: u32::from_le_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]),
        payload_len: u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]),
    };
    validate_scv1_header(&header)?;
    let actual = bytes.len() - SCV1_HEADER_LEN;
    let declared = header.payload_len as usize;
    if declared != actual {
        return Err(SpeechError::Audio(format!(
            "SCV1 payload length mismatch: header declares {declared}, got {actual} bytes"
        )));
    }
    Ok(Scv1Frame {
        header,
        payload: bytes[SCV1_HEADER_LEN..].to_vec(),
    })
}

/// Encode PCM16 samples as one `SCV1` frame (`codec = 0`), little-endian payload.
pub fn encode_scv1_pcm16(
    seq: u32,
    timestamp_us: u64,
    sample_rate: u32,
    samples: &[i16],
) -> Result<Vec<u8>, SpeechError> {
    let payload_len = samples.len() * 2;
    if payload_len > u32::MAX as usize {
        return Err(SpeechError::limit(
            "SCV1 payload bytes",
            MAX_SCV1_PAYLOAD_BYTES,
            payload_len,
        ));
    }
    let mut payload = Vec::with_capacity(payload_len);
    for s in samples {
        payload.extend_from_slice(&s.to_le_bytes());
    }
    let header = Scv1Header {
        seq,
        timestamp_us,
        codec: SCV1_CODEC_PCM16,
        sample_rate,
        payload_len: payload_len as u32,
    };
    encode_scv1(&header, &payload)
}

/// Chunk 16 kHz mono PCM16 into `SCV1` PCM16 frames of at most `chunk_samples` samples.
///
/// - `seq` starts at `start_seq` and increments by 1 per chunk (relay assigns its own seq
///   starting at 1 when forwarding; callers may pass 1 or 0).
/// - `timestamp_us` of chunk *k* is `start_timestamp_us + elapsed_samples * 1_000_000 /
///   16_000` (integer microseconds; exact for even sample offsets, floored by 0.5 µs for odd
///   offsets).
/// - The last chunk may be shorter; no empty chunks are produced.
///
/// Errors: empty samples, `chunk_samples == 0`, chunk larger than [`MAX_TTS_CHUNK_BYTES`],
/// or sequence/timestamp overflow.
pub fn chunk_pcm16_16k(
    samples: &[i16],
    chunk_samples: usize,
    start_seq: u32,
    start_timestamp_us: u64,
) -> Result<Vec<Scv1Frame>, SpeechError> {
    if samples.is_empty() {
        return Err(SpeechError::Audio(
            "no audio samples to chunk".to_string(),
        ));
    }
    if chunk_samples == 0 {
        return Err(SpeechError::Config(
            "chunk_samples must be at least 1".to_string(),
        ));
    }
    let chunk_bytes = chunk_samples
        .checked_mul(2)
        .ok_or_else(|| SpeechError::limit("TTS chunk bytes", MAX_TTS_CHUNK_BYTES, usize::MAX))?;
    if chunk_bytes > MAX_TTS_CHUNK_BYTES {
        return Err(SpeechError::limit(
            "TTS chunk bytes",
            MAX_TTS_CHUNK_BYTES,
            chunk_bytes,
        ));
    }
    let chunks = samples.len().div_ceil(chunk_samples);
    let last_seq = start_seq
        .checked_add((chunks - 1) as u32)
        .ok_or_else(|| SpeechError::limit("SCV1 seq", u32::MAX as usize, chunks))?;
    let _ = last_seq;
    let mut frames = Vec::with_capacity(chunks);
    let mut offset = 0usize;
    let mut seq = start_seq;
    while offset < samples.len() {
        let end = (offset + chunk_samples).min(samples.len());
        let chunk = &samples[offset..end];
        // elapsed_us = offset * 1_000_000 / 16_000 = offset * 125 / 2 (floored).
        let elapsed_us = (offset as u64 * 125) / 2;
        let timestamp_us = start_timestamp_us
            .checked_add(elapsed_us)
            .ok_or_else(|| SpeechError::limit("SCV1 timestamp_us", u64::MAX as usize, chunks))?;
        let mut payload = Vec::with_capacity(chunk.len() * 2);
        for s in chunk {
            payload.extend_from_slice(&s.to_le_bytes());
        }
        frames.push(Scv1Frame {
            header: Scv1Header {
                seq,
                timestamp_us,
                codec: SCV1_CODEC_PCM16,
                sample_rate: crate::TARGET_SAMPLE_RATE,
                payload_len: payload.len() as u32,
            },
            payload,
        });
        offset = end;
        if offset < samples.len() {
            seq = seq
                .checked_add(1)
                .ok_or_else(|| SpeechError::limit("SCV1 seq", u32::MAX as usize, chunks))?;
        }
    }
    Ok(frames)
}

/// Same as [`chunk_pcm16_16k`] but returns each frame already encoded to wire bytes.
pub fn chunk_pcm16_16k_encoded(
    samples: &[i16],
    chunk_samples: usize,
    start_seq: u32,
    start_timestamp_us: u64,
) -> Result<Vec<Vec<u8>>, SpeechError> {
    chunk_pcm16_16k(samples, chunk_samples, start_seq, start_timestamp_us)?
        .iter()
        .map(Scv1Frame::encode)
        .collect()
}
