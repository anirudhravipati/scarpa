//! Whisper ASR via `whisper-rs` (whisper.cpp bindings), behind the optional `whisper`
//! cargo feature.
//!
//! The default build does **not** compile whisper.cpp: without `--features whisper` the
//! [`WhisperAsr`] type still exists and validates its model path, then returns
//! [`SpeechError::Unsupported`] from `transcribe`/construction after the existence checks.
//! Build with:
//!
//! ```text
//! cargo build --features whisper
//! ```
//!
//! On Windows the `whisper-rs-sys` build needs CMake and MSVC Build Tools on `PATH` and a
//! working CMake generator; `CMAKE_GENERATOR="Visual Studio 17 2022"` was required on the
//! 2027-01-01 host (verified: whisper-rs 0.16.0 + whisper-rs-sys 0.15.0 compile there).
//!
//! Model path: `SCARPA_WHISPER_MODEL` or an explicit `--model PATH`. No model is bundled.
//! whisper.cpp expects GGML/GGUF models from <https://huggingface.co/ggerganov/whisper.cpp>
//! (e.g. `ggml-base.bin`, `ggml-small.bin`). The `handy-computer/whisper-*-gguf` catalog
//! files belong to transcribe.cpp, not whisper.cpp.
//!
//! Language: `auto` (whisper auto-detect; the detected language is not reported by
//! whisper-rs 0.16 here, so `Transcript.language` is `None`), `en`, or `zh`.
//!
//! Bounded wait: inference runs on a worker thread and the caller waits with a wall-clock
//! timeout ([`WhisperAsr::with_timeout_ms`] / `SCARPA_WHISPER_TIMEOUT_MS`, default
//! [`DEFAULT_WHISPER_TIMEOUT_MS`]) and cooperative cancellation
//! ([`WhisperAsr::with_cancel_token`]). On timeout/cancel the call returns typed
//! [`SpeechError::Timeout`] / [`SpeechError::Cancelled`] promptly. **Honest limit:**
//! whisper.cpp's FFI call cannot be interrupted mid-inference, so the detached worker
//! thread finishes its current C call in the background (holding the shared model context
//! until it returns); avoid starting overlapping calls on the same provider after a
//! timeout/cancel. Model loading in [`WhisperAsr::from_model_path`] is synchronous and has
//! no timeout (disk/model load).
//!
//! This is the fallback engine; the preferred engine is [`crate::TranscribeCppAsr`].

use std::path::{Path, PathBuf};

use crate::models::CancelToken;
#[cfg(feature = "whisper")]
use crate::TARGET_SAMPLE_RATE;
use crate::{validate_asr_input, AsrLanguage, AsrProvider, SpeechError, Transcript};

pub const WHISPER_MODEL_ENV: &str = "SCARPA_WHISPER_MODEL";
/// Optional wall-clock timeout in milliseconds for one whisper.cpp transcription.
pub const WHISPER_TIMEOUT_ENV: &str = "SCARPA_WHISPER_TIMEOUT_MS";
/// Default per-call wall-clock timeout for whisper.cpp transcription (2 minutes).
pub const DEFAULT_WHISPER_TIMEOUT_MS: u64 = 120_000;

/// whisper.cpp ASR provider (feature `whisper`).
pub struct WhisperAsr {
    model_path: PathBuf,
    language: AsrLanguage,
    timeout_ms: u64,
    cancel: CancelToken,
    #[cfg(feature = "whisper")]
    ctx: std::sync::Arc<whisper_rs::WhisperContext>,
}

impl std::fmt::Debug for WhisperAsr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WhisperAsr")
            .field("model_path", &self.model_path)
            .field("language", &self.language)
            .field("timeout_ms", &self.timeout_ms)
            .field("compiled", &Self::feature_compiled())
            .finish()
    }
}

#[cfg(not(feature = "whisper"))]
fn not_compiled() -> SpeechError {
    SpeechError::Unsupported(
        "WhisperAsr is not compiled into this build; rebuild scarpa-speech with `--features whisper` (whisper-rs 0.16 compiles whisper.cpp; on Windows set CMAKE_GENERATOR=\"Visual Studio 17 2022\" and put CMake on PATH). The preferred engine is transcribe.cpp (`--provider transcribe`)"
            .to_string(),
    )
}

impl WhisperAsr {
    /// True when the crate was compiled with `--features whisper`.
    pub const fn feature_compiled() -> bool {
        cfg!(feature = "whisper")
    }

    /// Model path from `SCARPA_WHISPER_MODEL` (must be set and non-empty).
    pub fn from_env(language: AsrLanguage) -> Result<Self, SpeechError> {
        let path = std::env::var(WHISPER_MODEL_ENV)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                SpeechError::Config(format!(
                    "{WHISPER_MODEL_ENV} is not set (path to a whisper.cpp GGML model such as ggml-base.bin; no model is bundled)"
                ))
            })?;
        let mut provider = Self::from_model_path(path, language)?;
        if let Some(ms) = std::env::var(WHISPER_TIMEOUT_ENV)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            let parsed = ms.parse::<u64>().map_err(|_| {
                SpeechError::Config(format!(
                    "{WHISPER_TIMEOUT_ENV} must be a positive integer number of milliseconds (got {ms:?})"
                ))
            })?;
            if parsed == 0 {
                return Err(SpeechError::Config(format!(
                    "{WHISPER_TIMEOUT_ENV} must be greater than zero"
                )));
            }
            provider.timeout_ms = parsed;
        }
        Ok(provider)
    }

    /// Load a whisper.cpp model from `path`. Validates that the file exists first (typed
    /// [`SpeechError::Model`] error when missing), then loads it when the `whisper` feature
    /// is compiled in; otherwise returns [`SpeechError::Unsupported`].
    pub fn from_model_path(
        path: impl Into<PathBuf>,
        language: AsrLanguage,
    ) -> Result<Self, SpeechError> {
        let model_path = path.into();
        if !model_path.is_file() {
            return Err(SpeechError::model(
                &model_path,
                "whisper.cpp GGML model file not found; download one from https://huggingface.co/ggerganov/whisper.cpp and set SCARPA_WHISPER_MODEL or pass --model (no model is bundled)",
            ));
        }
        #[cfg(feature = "whisper")]
        {
            let ctx = whisper_rs::WhisperContext::new_with_params(
                &model_path,
                whisper_rs::WhisperContextParameters::default(),
            )
            .map_err(|e| {
                SpeechError::model(
                    &model_path,
                    format!("whisper.cpp could not load the model: {e}"),
                )
            })?;
            Ok(WhisperAsr {
                model_path,
                language,
                timeout_ms: DEFAULT_WHISPER_TIMEOUT_MS,
                cancel: CancelToken::new(),
                ctx: std::sync::Arc::new(ctx),
            })
        }
        #[cfg(not(feature = "whisper"))]
        {
            let _ = language;
            Err(not_compiled())
        }
    }

    pub fn model_path(&self) -> &Path {
        &self.model_path
    }

    pub fn language(&self) -> AsrLanguage {
        self.language
    }

    /// Configured transcription timeout in milliseconds.
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    pub fn with_language(mut self, language: AsrLanguage) -> Self {
        self.language = language;
        self
    }

    /// Wall-clock wait for one transcription in milliseconds. `0` resets the default
    /// ([`DEFAULT_WHISPER_TIMEOUT_MS`]); the wait is never unbounded.
    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = if timeout_ms == 0 {
            DEFAULT_WHISPER_TIMEOUT_MS
        } else {
            timeout_ms
        };
        self
    }

    /// Wall-clock timeout as a [`std::time::Duration`] (zero resets the default).
    pub fn with_timeout(self, timeout: std::time::Duration) -> Self {
        let ms = timeout.as_millis().min(u64::MAX as u128) as u64;
        self.with_timeout_ms(ms)
    }

    /// Share a cancellation token; a pending transcription returns
    /// [`SpeechError::Cancelled`] promptly (the whisper.cpp worker finishes in the
    /// background, see the module docs).
    pub fn with_cancel_token(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }

    #[cfg(feature = "whisper")]
    fn transcribe_whisper(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        use std::sync::mpsc::{self, RecvTimeoutError};
        use std::time::{Duration, Instant};

        let samples = crate::dsp::pcm16_to_f32(pcm16_16k);
        let duration_ms = pcm16_16k.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64;
        let ctx = std::sync::Arc::clone(&self.ctx);
        let language = self.language;
        let (tx, rx) = mpsc::channel();
        // whisper.cpp's inference call cannot be interrupted; run it on a worker and wait
        // with a bounded timeout/cancel. On timeout/cancel the worker is detached and
        // finishes its current call in the background.
        std::thread::spawn(move || {
            let result = run_whisper_inference(&ctx, &samples, language, duration_ms);
            let _ = tx.send(result);
        });
        let started = Instant::now();
        let deadline = started + Duration::from_millis(self.timeout_ms);
        loop {
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(SpeechError::Recognition(
                        "whisper.cpp worker terminated without a result".to_string(),
                    ))
                }
            }
            if self.cancel.is_cancelled() {
                return Err(SpeechError::Cancelled(format!(
                    "whisper.cpp transcription cancelled after {} ms (whisper.cpp FFI cannot be interrupted; the worker finishes in the background)",
                    started.elapsed().as_millis()
                )));
            }
            if Instant::now() >= deadline {
                return Err(SpeechError::Timeout(format!(
                    "whisper.cpp transcription did not finish within {} ms (whisper.cpp FFI cannot be interrupted; the worker finishes in the background)",
                    self.timeout_ms
                )));
            }
        }
    }
}

#[cfg(feature = "whisper")]
fn run_whisper_inference(
    ctx: &whisper_rs::WhisperContext,
    samples: &[f32],
    language: AsrLanguage,
    duration_ms: u64,
) -> Result<Transcript, SpeechError> {
    use whisper_rs::{FullParams, SamplingStrategy};
    let mut state = ctx
        .create_state()
        .map_err(|e| SpeechError::Recognition(format!("whisper.cpp create_state failed: {e}")))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(8) as i32)
        .unwrap_or(4);
    params.set_n_threads(threads);
    params.set_translate(false);
    params.set_language(language.code());
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    params.set_no_context(true);
    state
        .full(params, samples)
        .map_err(|e| SpeechError::Recognition(format!("whisper.cpp transcription failed: {e}")))?;
    let segments = state.full_n_segments();
    let mut text = String::new();
    for i in 0..segments {
        let segment = state.get_segment(i).ok_or_else(|| {
            SpeechError::Recognition(format!("whisper.cpp segment {i} is missing"))
        })?;
        let piece = segment.to_str().map_err(|e| {
            SpeechError::Recognition(format!("whisper.cpp segment {i} is not UTF-8: {e}"))
        })?;
        text.push_str(piece);
    }
    Ok(Transcript {
        text: text.trim().to_string(),
        language: language.code().map(|c| c.to_string()),
        duration_ms,
    })
}

impl AsrProvider for WhisperAsr {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        validate_asr_input(pcm16_16k)?;
        if self.cancel.is_cancelled() {
            return Err(SpeechError::Cancelled(
                "whisper transcription cancelled before it started".to_string(),
            ));
        }
        #[cfg(feature = "whisper")]
        {
            self.transcribe_whisper(pcm16_16k)
        }
        #[cfg(not(feature = "whisper"))]
        {
            Err(not_compiled())
        }
    }
}
