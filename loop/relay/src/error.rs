//! Typed errors for the relay: protocol refusals, pairing/auth refusals, IO and config.
//!
//! Every error has a stable machine `code()` (used in WebSocket/HTTP JSON error bodies)
//! and a human `Display` message. CLI exit codes: usage = 2, everything else = 1.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayError {
    /// Bad command line or configuration value (exit code 2).
    Usage(String),
    /// File / socket / directory IO failure; `context` is the path or address shown in
    /// `scarpa-relay for <context>: <reason>`.
    Io { context: String, reason: String },
    /// TLS setup failure (certificate generation or rustls configuration).
    Tls(String),

    // ---- binary protocol ----
    Truncated { need: usize, got: usize },
    BadMagic { expected: &'static str, got: String },
    ReservedNonZero(u8),
    LengthMismatch { declared: usize, actual: usize },
    PayloadTooLarge { kind: &'static str, len: usize, cap: usize },
    UnsupportedFormat(u8),
    UnsupportedCodec(u8),
    ZeroDimension,
    DimensionTooLarge { width: u16, height: u16, cap: u16 },
    EmptyPayload(&'static str),
    RgbLengthMismatch { expected: usize, actual: usize },
    PcmLengthMismatch(usize),
    InvalidSampleRate(u32),

    // ---- phone interface bridge ----
    BadIntent(String),
    InvalidState(String),
    StateTooLarge { len: usize, cap: usize },
    StaleState { got: u64, last: u64 },
    InvalidTts(String),
    TtsTooLarge { len: usize, cap: usize },

    // ---- pairing / auth / devices ----
    MissingToken,
    InvalidToken,
    TokenExpired,
    TokenRevoked,
    InvalidCode,
    CodeUsed,
    TooManyAttempts { retry_after_secs: u64 },
    InvalidDeviceName(String),
    InvalidRole(String),
    MaxDevices { max: usize },
    UnknownDevice(String),
    RoleNotAllowed { role: String, kind: &'static str },
    Unauthorized(String),
    NoFrame(String),
    UnsafeOutPath { name: String, reason: &'static str },

    // ---- JSON control ----
    BadControl(String),
}

impl RelayError {
    pub fn usage(msg: impl Into<String>) -> Self {
        RelayError::Usage(msg.into())
    }

    pub fn io(context: impl Into<String>, err: &std::io::Error) -> Self {
        RelayError::Io {
            context: context.into(),
            reason: err.to_string(),
        }
    }

    pub fn is_usage(&self) -> bool {
        matches!(self, RelayError::Usage(_))
    }

    /// CLI exit code: 2 for usage errors, 1 for typed failures.
    pub fn exit_code(&self) -> i32 {
        if self.is_usage() {
            2
        } else {
            1
        }
    }

    /// Stable machine-readable error code (used in JSON error responses).
    pub fn code(&self) -> &'static str {
        match self {
            RelayError::Usage(_) => "usage",
            RelayError::Io { .. } => "io_error",
            RelayError::Tls(_) => "tls_error",
            RelayError::Truncated { .. } => "truncated",
            RelayError::BadMagic { .. } => "bad_magic",
            RelayError::ReservedNonZero(_) => "reserved_non_zero",
            RelayError::LengthMismatch { .. } => "length_mismatch",
            RelayError::PayloadTooLarge { .. } => "payload_too_large",
            RelayError::UnsupportedFormat(_) => "unsupported_format",
            RelayError::UnsupportedCodec(_) => "unsupported_codec",
            RelayError::ZeroDimension => "zero_dimension",
            RelayError::DimensionTooLarge { .. } => "dimension_too_large",
            RelayError::EmptyPayload(_) => "empty_payload",
            RelayError::RgbLengthMismatch { .. } => "rgb_length_mismatch",
            RelayError::PcmLengthMismatch(_) => "pcm_length_mismatch",
            RelayError::InvalidSampleRate(_) => "invalid_sample_rate",
            RelayError::BadIntent(_) => "bad_intent",
            RelayError::InvalidState(_) => "invalid_state",
            RelayError::StateTooLarge { .. } => "state_too_large",
            RelayError::StaleState { .. } => "stale_seq",
            RelayError::InvalidTts(_) => "invalid_tts",
            RelayError::TtsTooLarge { .. } => "tts_too_large",
            RelayError::MissingToken => "missing_token",
            RelayError::InvalidToken => "invalid_token",
            RelayError::TokenExpired => "token_expired",
            RelayError::TokenRevoked => "token_revoked",
            RelayError::InvalidCode => "invalid_code",
            RelayError::CodeUsed => "code_used",
            RelayError::TooManyAttempts { .. } => "too_many_attempts",
            RelayError::InvalidDeviceName(_) => "invalid_device_name",
            RelayError::InvalidRole(_) => "invalid_role",
            RelayError::MaxDevices { .. } => "max_devices",
            RelayError::UnknownDevice(_) => "unknown_device",
            RelayError::RoleNotAllowed { .. } => "role_not_allowed",
            RelayError::Unauthorized(_) => "unauthorized",
            RelayError::NoFrame(_) => "no_frame",
            RelayError::UnsafeOutPath { .. } => "unsafe_out_path",
            RelayError::BadControl(_) => "bad_control",
        }
    }

    /// HTTP status for handshake / control-API refusals.
    pub fn http_status(&self) -> u16 {
        match self {
            RelayError::MissingToken
            | RelayError::InvalidToken
            | RelayError::TokenExpired
            | RelayError::InvalidCode
            | RelayError::CodeUsed
            | RelayError::Unauthorized(_) => 401,
            RelayError::TokenRevoked => 403,
            RelayError::TooManyAttempts { .. } => 429,
            RelayError::MaxDevices { .. } => 503,
            RelayError::UnknownDevice(_) | RelayError::NoFrame(_) => 404,
            RelayError::StaleState { .. } => 409,
            RelayError::StateTooLarge { .. } | RelayError::TtsTooLarge { .. } => 413,
            _ => 400,
        }
    }

    /// CLI stderr line. Usage errors use the `for usage:` form; every other error carries
    /// the `<context>` (path, address, or `relay`).
    pub fn cli_line(&self, context: &str) -> String {
        match self {
            RelayError::Usage(msg) => format!("scarpa-relay for usage: {msg}"),
            RelayError::Io {
                context: io_context,
                reason,
            } => format!("scarpa-relay for {io_context}: {reason}"),
            other => format!("scarpa-relay for {context}: {other}"),
        }
    }
}

impl fmt::Display for RelayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RelayError::Usage(msg) => write!(f, "{msg}"),
            RelayError::Io { context, reason } => write!(f, "{context}: {reason}"),
            RelayError::Tls(msg) => write!(f, "TLS: {msg}"),
            RelayError::Truncated { need, got } => {
                write!(f, "truncated message: need {need} bytes, got {got}")
            }
            RelayError::BadMagic { expected, got } => {
                write!(f, "bad magic: expected {expected}, got {got:?}")
            }
            RelayError::ReservedNonZero(v) => {
                write!(f, "reserved header byte must be 0, got {v}")
            }
            RelayError::LengthMismatch { declared, actual } => write!(
                f,
                "payload length mismatch: header declares {declared} bytes, message carries {actual}"
            ),
            RelayError::PayloadTooLarge { kind, len, cap } => {
                write!(f, "{kind} payload of {len} bytes exceeds cap of {cap} bytes")
            }
            RelayError::UnsupportedFormat(v) => {
                write!(f, "unsupported frame format {v} (expected 0=JPEG, 1=PNG, 2=RGB)")
            }
            RelayError::UnsupportedCodec(v) => {
                write!(f, "unsupported audio codec {v} (expected 0=PCM16, 1=WebM)")
            }
            RelayError::ZeroDimension => write!(f, "frame width and height must be non-zero"),
            RelayError::DimensionTooLarge { width, height, cap } => write!(
                f,
                "frame dimensions {width}x{height} exceed the {cap} px side cap"
            ),
            RelayError::EmptyPayload(kind) => write!(f, "{kind} payload is empty"),
            RelayError::RgbLengthMismatch { expected, actual } => write!(
                f,
                "raw RGB payload must be width*height*3 = {expected} bytes, got {actual}"
            ),
            RelayError::PcmLengthMismatch(len) => {
                write!(f, "PCM16 payload must have an even byte length, got {len}")
            }
            RelayError::InvalidSampleRate(rate) => write!(
                f,
                "unsupported sample rate {rate} Hz (expected 8000..=48000)"
            ),
            RelayError::BadIntent(msg) => write!(f, "bad phone intent: {msg}"),
            RelayError::InvalidState(msg) => write!(f, "invalid scarpa.phone/1 state: {msg}"),
            RelayError::StateTooLarge { len, cap } => write!(
                f,
                "state body of {len} bytes exceeds the {cap} byte cap"
            ),
            RelayError::StaleState { got, last } => write!(
                f,
                "stale state seq {got} (last accepted seq is {last}; seq must increase)"
            ),
            RelayError::InvalidTts(msg) => write!(f, "invalid TTS request: {msg}"),
            RelayError::TtsTooLarge { len, cap } => write!(
                f,
                "TTS payload of {len} bytes exceeds the {cap} byte cap"
            ),
            RelayError::MissingToken => write!(
                f,
                "missing session token (pass ?token=... or ?code=..., or POST /api/pair)"
            ),
            RelayError::InvalidToken => write!(f, "invalid session token"),
            RelayError::TokenExpired => write!(f, "session token expired"),
            RelayError::TokenRevoked => write!(f, "session token revoked"),
            RelayError::InvalidCode => write!(f, "invalid pairing code"),
            RelayError::CodeUsed => write!(
                f,
                "pairing code has already been used; use the session token, rotate the token, or restart the relay"
            ),
            RelayError::TooManyAttempts { retry_after_secs } => write!(
                f,
                "too many wrong pairing-code attempts; locked for {retry_after_secs}s"
            ),
            RelayError::InvalidDeviceName(name) => write!(
                f,
                "invalid device name {name:?} (1-48 characters of ASCII letters, digits, space, '_', '-', '.')"
            ),
            RelayError::InvalidRole(role) => {
                write!(f, "invalid role {role:?} (expected camera, mic or view)")
            }
            RelayError::MaxDevices { max } => {
                write!(f, "maximum of {max} connected device(s) reached")
            }
            RelayError::UnknownDevice(id) => write!(f, "unknown device {id:?}"),
            RelayError::RoleNotAllowed { role, kind } => {
                write!(f, "role {role} is not allowed to send {kind}")
            }
            RelayError::Unauthorized(msg) => write!(f, "{msg}"),
            RelayError::NoFrame(msg) => write!(f, "{msg}"),
            RelayError::UnsafeOutPath { name, reason } => {
                write!(f, "refusing output name {name:?}: {reason}")
            }
            RelayError::BadControl(msg) => write!(f, "bad control message: {msg}"),
        }
    }
}

impl std::error::Error for RelayError {}
