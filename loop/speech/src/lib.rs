//! `scarpa-speech` — local speech-to-text and text-to-speech for the Scarpa phone interface.
//!
//! Local-first: no cloud call is made by any provider in this crate. The crate owns:
//!
//! - provider traits [`AsrProvider`] / [`TtsProvider`] and their data types ([`Transcript`],
//!   [`AudioPcm`]);
//! - test/dev providers [`MockAsr`] / [`MockTts`];
//! - ASR engines: [`TranscribeCppAsr`] (transcribe.cpp CLI subprocess, preferred) and
//!   [`WhisperAsr`] (whisper.cpp via whisper-rs, behind the `whisper` cargo feature);
//! - TTS: [`WindowsTts`] (Windows SAPI/OneCore via `Windows.Media.SpeechSynthesis`, PCM16
//!   16 kHz mono) and [`SystemTts`] (macOS `say`, Linux `espeak-ng`, PCM16 16 kHz mono);
//!   unsupported platforms return [`SpeechError::Unsupported`];
//! - deterministic transcript cleanup ([`cleanup`]), TTS text preparation ([`tts_prep`]);
//! - WAV read/write ([`wav`]), PCM helpers ([`dsp`]) and `SCV1` frame chunking ([`scv1`]);
//! - the curated model catalog and download manager ([`models`]).
//!
//! Normative contract: `docs/paper-loop/speech.md`. Build report and measurements:
//! `docs/research/speech.md`. User guide: `README.md`.
//!
//! Honest limits: no model is bundled; no cloud provider; ASR is turn-based (non-streaming)
//! in this crate; audio is never persisted by the library helpers or providers (the CLI
//! writes a file only where you ask it to, and the transcribe.cpp subprocess uses a
//! transient temp WAV removed when the call returns).

pub mod cleanup;
pub mod dsp;
pub mod error;
pub mod mock;
pub mod models;
pub mod score;
pub mod scv1;
pub mod transcribe;
pub mod tts;
pub mod tts_prep;
mod util;
pub mod wav;
pub mod whisper;

pub use cleanup::{
    cleanup, cleanup_default, CleanupOptions, CleanupResult, CleanupRule, CleanupStyle,
};
pub use dsp::{
    check_ptt_cap, check_reply_pcm, downmix_to_mono, prepare_pcm16_16k, pcm16_to_f32,
    resample_linear, to_16k_mono, trim_silence, DEFAULT_TRIM_THRESHOLD_RMS,
    MAX_AUDIO_SAMPLE_RATE, MAX_RESAMPLE_INPUT_SAMPLES, MAX_RESAMPLE_OUTPUT_SAMPLES,
    MIN_AUDIO_SAMPLE_RATE, TRIM_FRAME_SAMPLES,
};
pub use error::SpeechError;
pub use mock::{MockAsr, MockTts};
pub use models::{
    default_models_dir, resolve_active_model, resolve_model, CancelToken, DownloadPhase,
    DownloadProgress, InstalledModel, ModelCatalog, ModelEntry,
};
pub use score::{character_error_rate, word_error_rate, ErrorRate};
pub use scv1::{
    chunk_pcm16_16k, chunk_pcm16_16k_encoded, decode_scv1, encode_scv1, encode_scv1_pcm16,
    Scv1Frame, Scv1Header, DEFAULT_TTS_CHUNK_SAMPLES, MAX_SCV1_PAYLOAD_BYTES, MAX_TTS_CHUNK_BYTES,
    MIN_SCV1_SAMPLE_RATE, MAX_SCV1_SAMPLE_RATE, SCV1_CODEC_OPUS, SCV1_CODEC_PCM16,
    SCV1_HEADER_LEN, SCV1_MAGIC,
};
pub use transcribe::TranscribeCppAsr;
pub use tts::{
    espeak_synthesize_args, parse_espeak_voices_output, parse_say_voices_output,
    say_synthesize_args, select_voice, SystemTts, WindowsTts, VoiceInfo,
};
pub use tts::{DEFAULT_TTS_TIMEOUT_MS, MAX_TTS_TEXT_CHARS};

/// Crate version: repository-root `VERSION` when present at build time, else `0.1.0`.
pub const VERSION: &str = env!("SCARPA_VERSION");
/// Target triple this binary was built for, e.g. `x86_64-pc-windows-msvc`.
pub const TARGET_TRIPLE: &str = env!("SCARPA_TARGET");
pub use tts_prep::{
    prepare_tts_text, synthesize_reply, text_to_ssml, PreparedTts, SynthesizedReply, TtsChunk,
    TtsPrepOptions,
};
pub use whisper::WhisperAsr;

/// Target phone audio sample rate (Hz).
pub const TARGET_SAMPLE_RATE: u32 = 16_000;
/// Maximum push-to-talk utterance length (seconds).
pub const MAX_PTT_SECONDS: u32 = 60;
/// Maximum push-to-talk utterance samples at 16 kHz mono (60 s = 960 000 samples = 1.92 MB).
pub const MAX_PTT_SAMPLES: usize = MAX_PTT_SECONDS as usize * TARGET_SAMPLE_RATE as usize;
/// Maximum TTS reply audio in bytes (2 MiB = 1 048 576 mono PCM16 samples at 16 kHz ≈ 65.5 s).
pub const MAX_REPLY_AUDIO_BYTES: usize = 2 * 1024 * 1024;
/// Maximum TTS reply audio samples at 16 kHz mono.
pub const MAX_REPLY_SAMPLES_16K: usize = MAX_REPLY_AUDIO_BYTES / 2;
/// Maximum WAV file size accepted by the reader (64 MiB).
pub const MAX_WAV_BYTES: usize = 64 * 1024 * 1024;

/// Final transcript of one push-to-talk utterance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    pub text: String,
    /// Language code (`en`, `zh`, …) when known/configured; `None` when the engine did not
    /// report one (e.g. auto-detect without language output).
    pub language: Option<String>,
    pub duration_ms: u64,
}

/// PCM16 audio buffer in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPcm {
    pub sample_rate: u32,
    pub channels: u8,
    /// Interleaved signed 16-bit little-endian samples (host `i16`).
    pub pcm16: Vec<i16>,
}

impl AudioPcm {
    /// Duration in whole milliseconds (0 when the format is invalid or empty).
    pub fn duration_ms(&self) -> u64 {
        let rate = self.sample_rate as u64 * self.channels as u64;
        if rate == 0 {
            return 0;
        }
        self.pcm16.len() as u64 * 1000 / rate
    }

    /// Number of sample frames (samples per channel).
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.pcm16.len() / self.channels as usize
        }
    }

    /// Size of the PCM data in bytes (2 bytes per sample).
    pub fn data_bytes(&self) -> usize {
        self.pcm16.len() * 2
    }

    /// Convert to 16 kHz mono PCM16 (downmix + linear resample).
    pub fn to_16k_mono(&self) -> Result<AudioPcm, SpeechError> {
        to_16k_mono(self)
    }
}

/// ASR language selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AsrLanguage {
    #[default]
    Auto,
    English,
    Chinese,
}

impl AsrLanguage {
    /// Whisper / transcribe.cpp language code (`None` for auto-detect).
    pub fn code(self) -> Option<&'static str> {
        match self {
            AsrLanguage::Auto => None,
            AsrLanguage::English => Some("en"),
            AsrLanguage::Chinese => Some("zh"),
        }
    }

    /// Parse `auto`, `en`, `zh` (case-insensitive; also accepts `english`/`chinese`).
    pub fn parse(value: &str) -> Result<Self, SpeechError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(AsrLanguage::Auto),
            "en" | "english" => Ok(AsrLanguage::English),
            "zh" | "chinese" => Ok(AsrLanguage::Chinese),
            other => Err(SpeechError::Config(format!(
                "unsupported language {other:?} (expected auto, en or zh)"
            ))),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AsrLanguage::Auto => "auto",
            AsrLanguage::English => "en",
            AsrLanguage::Chinese => "zh",
        }
    }
}

/// Speech-to-text provider: 16 kHz mono PCM16 in, text out.
///
/// Providers validate the input bounds (non-empty, at most [`MAX_PTT_SAMPLES`]) and return
/// typed [`SpeechError`]s. They never persist the audio.
pub trait AsrProvider {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError>;
}

/// Text-to-speech provider: text in, PCM16 out (16 kHz mono for the phone pipeline).
///
/// Implementations return [`SpeechError::Config`] for empty text and [`SpeechError::Limit`]
/// when the reply would exceed [`MAX_REPLY_AUDIO_BYTES`].
pub trait TtsProvider {
    fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError>;
}

/// Shared ASR input validation: non-empty and within the 60 s push-to-talk cap.
pub(crate) fn validate_asr_input(pcm16_16k: &[i16]) -> Result<(), SpeechError> {
    if pcm16_16k.is_empty() {
        return Err(SpeechError::Audio("empty audio buffer".to_string()));
    }
    if pcm16_16k.len() > MAX_PTT_SAMPLES {
        return Err(SpeechError::limit(
            "utterance samples",
            MAX_PTT_SAMPLES,
            pcm16_16k.len(),
        ));
    }
    Ok(())
}
