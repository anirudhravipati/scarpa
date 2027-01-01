//! Relay protocol v0: binary frame (`SCF1`) and audio (`SCA1`) headers plus JSON control.
//!
//! All integers are little-endian. Decoding is strict and allocation-free: every length
//! is bounds-checked before use and no input can panic the decoder.
//!
//! Frame header (26 bytes): `magic "SCF1" (4) | seq u32 | timestamp_us u64 | width u16 |
//! height u16 | format u8 (0=JPEG,1=PNG,2=raw RGB) | reserved u8 (0) | payload_len u32`
//! followed by `payload_len` image bytes.
//!
//! Audio header (21 bytes): `magic "SCA1" (4) | seq u32 | timestamp_us u64 | codec u8
//! (0=PCM16 mono 16k, 1=WebM/Opus chunk) | payload_len u32` followed by `payload_len` bytes.

use serde::{Deserialize, Serialize};

use crate::error::RelayError;

pub const FRAME_MAGIC: &[u8; 4] = b"SCF1";
pub const AUDIO_MAGIC: &[u8; 4] = b"SCA1";
/// Desktop → phone TTS audio frame (scarpa.phone/1).
pub const SCV1_MAGIC: &[u8; 4] = b"SCV1";
pub const FRAME_HEADER_LEN: usize = 26;
pub const AUDIO_HEADER_LEN: usize = 21;
pub const SCV1_HEADER_LEN: usize = 25;

/// Caps for `SCV1` TTS chunks.
pub const MAX_TTS_BYTES: usize = 1024 * 1024;
pub const MIN_TTS_SAMPLE_RATE: u32 = 8000;
pub const MAX_TTS_SAMPLE_RATE: u32 = 48000;

/// Hard protocol caps (negotiation defaults are separate: `DEFAULT_FPS`, `DEFAULT_MAX_WIDTH`).
pub const MAX_FRAME_SIDE: u16 = 4096;
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_AUDIO_BYTES: usize = 1024 * 1024;
pub const MAX_FPS: u32 = 30;

pub const DEFAULT_PORT: u16 = 47653;
pub const DEFAULT_FPS: u32 = 12;
pub const DEFAULT_MAX_WIDTH: u32 = 1280;
pub const DEFAULT_MAX_DEVICES: usize = 8;
pub const MAX_DEVICES_LIMIT: usize = 64;
pub const DEFAULT_RING_FRAMES: usize = 8;
pub const DEFAULT_RING_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_DEVICE_NAME_LEN: usize = 48;
/// Maximum accepted JSON control text (bytes).
pub const MAX_CONTROL_TEXT_BYTES: usize = 16 * 1024;
/// WebSocket message ceiling: the largest legal frame plus 64 KiB of slack so an
/// oversized frame inside the slack is refused typed by our decoder instead of only by
/// the transport. Anything larger is closed by the WebSocket layer (bounded memory).
pub const MAX_WS_MESSAGE_BYTES: usize = MAX_FRAME_BYTES + 64 * 1024;

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFormat {
    Jpeg = 0,
    Png = 1,
    Rgb = 2,
}

impl FrameFormat {
    pub fn from_u8(v: u8) -> Result<Self, RelayError> {
        match v {
            0 => Ok(FrameFormat::Jpeg),
            1 => Ok(FrameFormat::Png),
            2 => Ok(FrameFormat::Rgb),
            other => Err(RelayError::UnsupportedFormat(other)),
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn extension(self) -> &'static str {
        match self {
            FrameFormat::Jpeg => "jpg",
            FrameFormat::Png => "png",
            FrameFormat::Rgb => "rgb",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            FrameFormat::Jpeg => "image/jpeg",
            FrameFormat::Png => "image/png",
            FrameFormat::Rgb => "application/octet-stream",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FrameFormat::Jpeg => "jpeg",
            FrameFormat::Png => "png",
            FrameFormat::Rgb => "rgb",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodec {
    Pcm16Mono16k = 0,
    WebmOpus = 1,
}

impl AudioCodec {
    pub fn from_u8(v: u8) -> Result<Self, RelayError> {
        match v {
            0 => Ok(AudioCodec::Pcm16Mono16k),
            1 => Ok(AudioCodec::WebmOpus),
            other => Err(RelayError::UnsupportedCodec(other)),
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            AudioCodec::Pcm16Mono16k => "pcm16",
            AudioCodec::WebmOpus => "webm",
        }
    }
}

/// Codec of an `SCV1` TTS frame: 0 = PCM16 mono, 1 = Opus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsCodec {
    Pcm16 = 0,
    Opus = 1,
}

impl TtsCodec {
    pub fn from_u8(v: u8) -> Result<Self, RelayError> {
        match v {
            0 => Ok(TtsCodec::Pcm16),
            1 => Ok(TtsCodec::Opus),
            other => Err(RelayError::UnsupportedCodec(other)),
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            TtsCodec::Pcm16 => "pcm16",
            TtsCodec::Opus => "opus",
        }
    }
}

/// `SCV1` header (25 bytes, little-endian): `magic "SCV1" (4) | seq u32 | timestamp_us
/// u64 | codec u8 (0=PCM16 mono, 1=Opus) | sample_rate u32 | payload_len u32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scv1Header {
    pub seq: u32,
    pub timestamp_us: u64,
    pub codec: TtsCodec,
    pub sample_rate: u32,
    pub payload_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedTts<'a> {
    pub header: Scv1Header,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub seq: u32,
    pub timestamp_us: u64,
    pub width: u16,
    pub height: u16,
    pub format: FrameFormat,
    pub payload_len: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioHeader {
    pub seq: u32,
    pub timestamp_us: u64,
    pub codec: AudioCodec,
    pub payload_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame<'a> {
    pub header: FrameHeader,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedAudio<'a> {
    pub header: AudioHeader,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingBinary<'a> {
    Frame(DecodedFrame<'a>),
    Audio(DecodedAudio<'a>),
}

fn show_magic(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if b.is_ascii_graphic() || b == b' ' {
            out.push(b as char);
        } else {
            out.push_str(&format!("\\x{b:02x}"));
        }
    }
    out
}

/// Validate header fields that do not depend on the payload bytes.
fn validate_frame_header(h: &FrameHeader) -> Result<(), RelayError> {
    if h.width == 0 || h.height == 0 {
        return Err(RelayError::ZeroDimension);
    }
    if h.width > MAX_FRAME_SIDE || h.height > MAX_FRAME_SIDE {
        return Err(RelayError::DimensionTooLarge {
            width: h.width,
            height: h.height,
            cap: MAX_FRAME_SIDE,
        });
    }
    let declared = h.payload_len as usize;
    if declared > MAX_FRAME_BYTES {
        return Err(RelayError::PayloadTooLarge {
            kind: "frame",
            len: declared,
            cap: MAX_FRAME_BYTES,
        });
    }
    if declared == 0 {
        return Err(RelayError::EmptyPayload("frame"));
    }
    if h.format == FrameFormat::Rgb {
        let expected = h.width as usize * h.height as usize * 3;
        if declared != expected {
            return Err(RelayError::RgbLengthMismatch {
                expected,
                actual: declared,
            });
        }
    }
    Ok(())
}

fn validate_audio_header(h: &AudioHeader) -> Result<(), RelayError> {
    let declared = h.payload_len as usize;
    if declared > MAX_AUDIO_BYTES {
        return Err(RelayError::PayloadTooLarge {
            kind: "audio",
            len: declared,
            cap: MAX_AUDIO_BYTES,
        });
    }
    if declared == 0 {
        return Err(RelayError::EmptyPayload("audio"));
    }
    if h.codec == AudioCodec::Pcm16Mono16k && declared % 2 != 0 {
        return Err(RelayError::PcmLengthMismatch(declared));
    }
    Ok(())
}

fn encode_frame_into(buf: &mut Vec<u8>, h: &FrameHeader) {
    buf.extend_from_slice(FRAME_MAGIC);
    buf.extend_from_slice(&h.seq.to_le_bytes());
    buf.extend_from_slice(&h.timestamp_us.to_le_bytes());
    buf.extend_from_slice(&h.width.to_le_bytes());
    buf.extend_from_slice(&h.height.to_le_bytes());
    buf.push(h.format.as_u8());
    buf.push(0); // reserved
    buf.extend_from_slice(&h.payload_len.to_le_bytes());
}

fn encode_audio_into(buf: &mut Vec<u8>, h: &AudioHeader) {
    buf.extend_from_slice(AUDIO_MAGIC);
    buf.extend_from_slice(&h.seq.to_le_bytes());
    buf.extend_from_slice(&h.timestamp_us.to_le_bytes());
    buf.push(h.codec.as_u8());
    buf.extend_from_slice(&h.payload_len.to_le_bytes());
}

/// Encode a frame: validates header + payload length, returns header(26) + payload.
pub fn encode_frame(header: FrameHeader, payload: &[u8]) -> Result<Vec<u8>, RelayError> {
    if header.payload_len as usize != payload.len() {
        return Err(RelayError::LengthMismatch {
            declared: header.payload_len as usize,
            actual: payload.len(),
        });
    }
    validate_frame_header(&header)?;
    let mut out = Vec::with_capacity(FRAME_HEADER_LEN + payload.len());
    encode_frame_into(&mut out, &header);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Encode an audio message: validates header + payload length, returns header(21) + payload.
pub fn encode_audio(header: AudioHeader, payload: &[u8]) -> Result<Vec<u8>, RelayError> {
    if header.payload_len as usize != payload.len() {
        return Err(RelayError::LengthMismatch {
            declared: header.payload_len as usize,
            actual: payload.len(),
        });
    }
    validate_audio_header(&header)?;
    let mut out = Vec::with_capacity(AUDIO_HEADER_LEN + payload.len());
    encode_audio_into(&mut out, &header);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Read and semantically validate a frame header from the first 26 bytes.
pub fn decode_frame_header(bytes: &[u8]) -> Result<FrameHeader, RelayError> {
    if bytes.len() < FRAME_HEADER_LEN {
        return Err(RelayError::Truncated {
            need: FRAME_HEADER_LEN,
            got: bytes.len(),
        });
    }
    if &bytes[0..4] != FRAME_MAGIC {
        return Err(RelayError::BadMagic {
            expected: "SCF1",
            got: show_magic(&bytes[0..4]),
        });
    }
    let format = FrameFormat::from_u8(bytes[20])?;
    let reserved = bytes[21];
    if reserved != 0 {
        return Err(RelayError::ReservedNonZero(reserved));
    }
    let header = FrameHeader {
        seq: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        timestamp_us: u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]),
        width: u16::from_le_bytes([bytes[16], bytes[17]]),
        height: u16::from_le_bytes([bytes[18], bytes[19]]),
        format,
        payload_len: u32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]),
    };
    validate_frame_header(&header)?;
    Ok(header)
}

/// Read and semantically validate an audio header from the first 21 bytes.
pub fn decode_audio_header(bytes: &[u8]) -> Result<AudioHeader, RelayError> {
    if bytes.len() < AUDIO_HEADER_LEN {
        return Err(RelayError::Truncated {
            need: AUDIO_HEADER_LEN,
            got: bytes.len(),
        });
    }
    if &bytes[0..4] != AUDIO_MAGIC {
        return Err(RelayError::BadMagic {
            expected: "SCA1",
            got: show_magic(&bytes[0..4]),
        });
    }
    let codec = AudioCodec::from_u8(bytes[16])?;
    let header = AudioHeader {
        seq: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        timestamp_us: u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]),
        codec,
        payload_len: u32::from_le_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]),
    };
    validate_audio_header(&header)?;
    Ok(header)
}

/// Strictly decode a complete `SCF1` frame message (header + exact payload).
pub fn decode_frame(bytes: &[u8]) -> Result<DecodedFrame<'_>, RelayError> {
    let header = decode_frame_header(bytes)?;
    let actual = bytes.len() - FRAME_HEADER_LEN;
    let declared = header.payload_len as usize;
    if declared != actual {
        return Err(RelayError::LengthMismatch { declared, actual });
    }
    Ok(DecodedFrame {
        header,
        payload: &bytes[FRAME_HEADER_LEN..],
    })
}

/// Strictly decode a complete `SCA1` audio message (header + exact payload).
pub fn decode_audio(bytes: &[u8]) -> Result<DecodedAudio<'_>, RelayError> {
    let header = decode_audio_header(bytes)?;
    let actual = bytes.len() - AUDIO_HEADER_LEN;
    let declared = header.payload_len as usize;
    if declared != actual {
        return Err(RelayError::LengthMismatch { declared, actual });
    }
    Ok(DecodedAudio {
        header,
        payload: &bytes[AUDIO_HEADER_LEN..],
    })
}

/// Dispatch a binary WebSocket message by its 4-byte magic.
pub fn decode_binary(bytes: &[u8]) -> Result<IncomingBinary<'_>, RelayError> {
    if bytes.len() < 4 {
        return Err(RelayError::Truncated {
            need: 4,
            got: bytes.len(),
        });
    }
    if &bytes[0..4] == FRAME_MAGIC {
        decode_frame(bytes).map(IncomingBinary::Frame)
    } else if &bytes[0..4] == AUDIO_MAGIC {
        decode_audio(bytes).map(IncomingBinary::Audio)
    } else {
        Err(RelayError::BadMagic {
            expected: "SCF1 or SCA1",
            got: show_magic(&bytes[0..4]),
        })
    }
}

// ---------------------------------------------------------------------------
// SCV1 TTS frames (desktop → phone, scarpa.phone/1)
// ---------------------------------------------------------------------------

fn validate_scv1_header(h: &Scv1Header) -> Result<(), RelayError> {
    let declared = h.payload_len as usize;
    if declared > MAX_TTS_BYTES {
        return Err(RelayError::PayloadTooLarge {
            kind: "tts",
            len: declared,
            cap: MAX_TTS_BYTES,
        });
    }
    if !(MIN_TTS_SAMPLE_RATE..=MAX_TTS_SAMPLE_RATE).contains(&h.sample_rate) {
        return Err(RelayError::InvalidSampleRate(h.sample_rate));
    }
    if declared == 0 {
        return Err(RelayError::EmptyPayload("tts"));
    }
    if h.codec == TtsCodec::Pcm16 && declared % 2 != 0 {
        return Err(RelayError::PcmLengthMismatch(declared));
    }
    Ok(())
}

/// Encode an `SCV1` TTS frame: validates header + payload length, returns 25-byte header
/// + payload.
pub fn encode_scv1(header: Scv1Header, payload: &[u8]) -> Result<Vec<u8>, RelayError> {
    if header.payload_len as usize != payload.len() {
        return Err(RelayError::LengthMismatch {
            declared: header.payload_len as usize,
            actual: payload.len(),
        });
    }
    validate_scv1_header(&header)?;
    let mut out = Vec::with_capacity(SCV1_HEADER_LEN + payload.len());
    out.extend_from_slice(SCV1_MAGIC);
    out.extend_from_slice(&header.seq.to_le_bytes());
    out.extend_from_slice(&header.timestamp_us.to_le_bytes());
    out.push(header.codec.as_u8());
    out.extend_from_slice(&header.sample_rate.to_le_bytes());
    out.extend_from_slice(&header.payload_len.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// Strictly decode a complete `SCV1` TTS message (header + exact payload).
pub fn decode_scv1(bytes: &[u8]) -> Result<DecodedTts<'_>, RelayError> {
    if bytes.len() < SCV1_HEADER_LEN {
        return Err(RelayError::Truncated {
            need: SCV1_HEADER_LEN,
            got: bytes.len(),
        });
    }
    if &bytes[0..4] != SCV1_MAGIC {
        return Err(RelayError::BadMagic {
            expected: "SCV1",
            got: show_magic(&bytes[0..4]),
        });
    }
    let codec = TtsCodec::from_u8(bytes[16])?;
    let header = Scv1Header {
        seq: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        timestamp_us: u64::from_le_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]),
        codec,
        sample_rate: u32::from_le_bytes([bytes[17], bytes[18], bytes[19], bytes[20]]),
        payload_len: u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]),
    };
    validate_scv1_header(&header)?;
    let actual = bytes.len() - SCV1_HEADER_LEN;
    let declared = header.payload_len as usize;
    if declared != actual {
        return Err(RelayError::LengthMismatch { declared, actual });
    }
    Ok(DecodedTts {
        header,
        payload: &bytes[SCV1_HEADER_LEN..],
    })
}

// ---------------------------------------------------------------------------
// JSON control messages (WebSocket text frames)
// ---------------------------------------------------------------------------

/// Control messages a device may send to the desktop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientControl {
    Hello {
        #[serde(default)]
        protocol: Option<u32>,
        #[serde(default)]
        device: Option<String>,
        #[serde(default)]
        role: Option<String>,
        #[serde(default)]
        width: Option<u16>,
        #[serde(default)]
        height: Option<u16>,
        #[serde(default)]
        fps: Option<u32>,
    },
    Status,
    Ack {
        #[serde(default)]
        seq: Option<u32>,
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        accepted: Option<bool>,
    },
    Error {
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        message: Option<String>,
    },
    Stop,
}

/// Control messages the desktop sends to a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerControl {
    Negotiate {
        protocol: u32,
        fps: u32,
        fps_cap: u32,
        max_width: u32,
        max_side: u16,
        max_frame_bytes: u64,
        max_audio_bytes: u64,
        max_devices: usize,
        ring_frames: usize,
    },
    Status {
        paired: bool,
        device_id: String,
        role: String,
        receiving: bool,
        streaming: bool,
        sensing: bool,
        fps: f64,
        frames_received: u64,
        frames_accepted: u64,
        dropped_frames: u64,
        frames_rejected: u64,
        bytes_received: u64,
        width: Option<u16>,
        height: Option<u16>,
        format: Option<String>,
        last_frame_ms: Option<u64>,
        audio_chunks: u64,
        audio_bytes: u64,
        ring_frames: usize,
    },
    Ack {
        kind: String,
        seq: u32,
        accepted: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ingest_seq: Option<u64>,
        /// Present for frame acks when `--out` is configured: `true` only after the
        /// snapshot was atomically persisted; `false` on a persisted-frame refusal.
        #[serde(skip_serializing_if = "Option::is_none")]
        saved: Option<bool>,
    },
    Error {
        code: String,
        message: String,
    },
}

impl ServerControl {
    pub fn error(err: &RelayError) -> Self {
        ServerControl::Error {
            code: err.code().to_string(),
            message: err.to_string(),
        }
    }

    pub fn error_msg(code: &str, message: impl Into<String>) -> Self {
        ServerControl::Error {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

/// Parse a client text control message. Oversized, malformed and unknown-typed messages
/// are typed `BadControl` refusals.
pub fn parse_client_control(text: &str) -> Result<ClientControl, RelayError> {
    if text.len() > MAX_CONTROL_TEXT_BYTES {
        return Err(RelayError::BadControl(format!(
            "control text of {} bytes exceeds {} bytes",
            text.len(),
            MAX_CONTROL_TEXT_BYTES
        )));
    }
    serde_json::from_str::<ClientControl>(text)
        .map_err(|e| RelayError::BadControl(e.to_string()))
}
