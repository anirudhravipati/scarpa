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
//! This is the fallback engine; the preferred engine is [`crate::TranscribeCppAsr`].

use std::path::{Path, PathBuf};

#[cfg(feature = "whisper")]
use crate::TARGET_SAMPLE_RATE;
use crate::{validate_asr_input, AsrLanguage, AsrProvider, SpeechError, Transcript};

pub const WHISPER_MODEL_ENV: &str = "SCARPA_WHISPER_MODEL";

/// whisper.cpp ASR provider (feature `whisper`).
pub struct WhisperAsr {
    model_path: PathBuf,
    language: AsrLanguage,
    #[cfg(feature = "whisper")]
    ctx: whisper_rs::WhisperContext,
}

impl std::fmt::Debug for WhisperAsr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WhisperAsr")
            .field("model_path", &self.model_path)
            .field("language", &self.language)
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
        Self::from_model_path(path, language)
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
                ctx,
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

    pub fn with_language(mut self, language: AsrLanguage) -> Self {
        self.language = language;
        self
    }

    #[cfg(feature = "whisper")]
    fn transcribe_whisper(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let samples = crate::dsp::pcm16_to_f32(pcm16_16k);
        let mut state = self
            .ctx
            .create_state()
            .map_err(|e| SpeechError::Recognition(format!("whisper.cpp create_state failed: {e}")))?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().min(8) as i32)
            .unwrap_or(4);
        params.set_n_threads(threads);
        params.set_translate(false);
        params.set_language(self.language.code());
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);
        params.set_no_context(true);
        state.full(params, &samples).map_err(|e| {
            SpeechError::Recognition(format!("whisper.cpp transcription failed: {e}"))
        })?;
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
            language: self.language.code().map(|c| c.to_string()),
            duration_ms: pcm16_16k.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64,
        })
    }
}

impl AsrProvider for WhisperAsr {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        validate_asr_input(pcm16_16k)?;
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
