//! transcribe.cpp ASR engine (preferred): GGUF models via the `transcribe-cli` binary.
//!
//! `transcribe.cpp` (Anomaly, MIT, <https://github.com/anomalyco/transcribe.cpp>) is the
//! GGUF/ggml speech engine used by Hex and Voxtype. This provider runs the upstream CLI as
//! a subprocess: no C++ build is needed to compile `scarpa-speech` itself, the binary and
//! model are configured at runtime:
//!
//! - binary: `SCARPA_TRANSCRIBE_BIN` or [`TranscribeCppAsr::new`]
//!   (build: `cmake -B build && cmake --build build --target transcribe-cli --config Release`)
//! - model: `SCARPA_TRANSCRIBE_MODEL` or [`TranscribeCppAsr::new`] (any GGUF model from
//!   `handy-computer/*`, e.g. downloaded with `scarpa-speech models download <id>`)
//! - optional vocabulary: `SCARPA_TRANSCRIBE_VOCABULARY` (comma-separated) or
//!   [`TranscribeCppAsr::with_vocabulary`], passed as `--vocabulary` so the model hears
//!   architectural terms correctly (models with the vocabulary feature).
//!
//! Honest limits: the CLI reads a 16 kHz mono WAV file, so each call writes a transient WAV
//! to the OS temp directory and removes it as soon as the process exits (the audio is never
//! kept); output is the CLI's `text:` line, so language is reported only when it was
//! configured (`auto` reports `None`); this is turn-based, not streaming.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    validate_asr_input, wav, AsrProvider, AsrLanguage, AudioPcm, SpeechError, Transcript,
    TARGET_SAMPLE_RATE,
};

pub const TRANSCRIBE_BIN_ENV: &str = "SCARPA_TRANSCRIBE_BIN";
pub const TRANSCRIBE_MODEL_ENV: &str = "SCARPA_TRANSCRIBE_MODEL";
pub const TRANSCRIBE_VOCABULARY_ENV: &str = "SCARPA_TRANSCRIBE_VOCABULARY";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// transcribe.cpp CLI provider.
#[derive(Debug, Clone)]
pub struct TranscribeCppAsr {
    bin: PathBuf,
    model: PathBuf,
    language: AsrLanguage,
    vocabulary: Vec<String>,
    threads: Option<u32>,
}

impl TranscribeCppAsr {
    /// Create a provider from an explicit binary and model path; both must exist.
    pub fn new(
        bin: impl Into<PathBuf>,
        model: impl Into<PathBuf>,
        language: AsrLanguage,
    ) -> Result<Self, SpeechError> {
        let bin = bin.into();
        let model = model.into();
        if !bin.is_file() {
            return Err(SpeechError::model(
                &bin,
                "transcribe-cli binary not found; build transcribe.cpp (cmake -B build && cmake --build build --target transcribe-cli --config Release) and set SCARPA_TRANSCRIBE_BIN",
            ));
        }
        if !model.is_file() {
            return Err(SpeechError::model(
                &model,
                "transcribe.cpp GGUF model file not found; download one with `scarpa-speech models download <id>` or set SCARPA_TRANSCRIBE_MODEL",
            ));
        }
        Ok(TranscribeCppAsr {
            bin,
            model,
            language,
            vocabulary: Vec::new(),
            threads: None,
        })
    }

    /// Read configuration from the environment (`SCARPA_TRANSCRIBE_BIN`,
    /// `SCARPA_TRANSCRIBE_MODEL`, optional `SCARPA_TRANSCRIBE_VOCABULARY`).
    pub fn from_env(language: AsrLanguage) -> Result<Self, SpeechError> {
        let bin = non_empty_env(TRANSCRIBE_BIN_ENV).ok_or_else(|| {
            SpeechError::Config(format!(
                "{TRANSCRIBE_BIN_ENV} is not set (path to transcribe-cli built from transcribe.cpp)"
            ))
        })?;
        let model = non_empty_env(TRANSCRIBE_MODEL_ENV).ok_or_else(|| {
            SpeechError::Config(format!(
                "{TRANSCRIBE_MODEL_ENV} is not set (path to a .gguf model, e.g. parakeet-unified-en-0.6b)"
            ))
        })?;
        let mut provider = Self::new(bin, model, language)?;
        if let Some(vocab) = non_empty_env(TRANSCRIBE_VOCABULARY_ENV) {
            provider.vocabulary = vocab
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        Ok(provider)
    }

    /// True when both required environment variables are non-empty.
    pub fn env_configured() -> bool {
        non_empty_env(TRANSCRIBE_BIN_ENV).is_some() && non_empty_env(TRANSCRIBE_MODEL_ENV).is_some()
    }

    pub fn bin(&self) -> &Path {
        &self.bin
    }

    pub fn model(&self) -> &Path {
        &self.model
    }

    pub fn language(&self) -> AsrLanguage {
        self.language
    }

    pub fn with_language(mut self, language: AsrLanguage) -> Self {
        self.language = language;
        self
    }

    /// Custom vocabulary terms passed to the engine as `--vocabulary` (models with the
    /// vocabulary feature use them; other models ignore them).
    pub fn with_vocabulary<I, S>(mut self, terms: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.vocabulary = terms
            .into_iter()
            .map(Into::into)
            .map(|s: String| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self
    }

    /// Optional CPU thread count (`--threads N`).
    pub fn with_threads(mut self, threads: u32) -> Self {
        self.threads = if threads == 0 { None } else { Some(threads) };
        self
    }

    /// The command-line arguments passed to `transcribe-cli` for `wav_path`.
    pub fn args_for(&self, wav_path: &Path) -> Vec<OsString> {
        let mut args: Vec<OsString> = Vec::new();
        args.push(OsString::from("-q"));
        args.push(OsString::from("-m"));
        args.push(self.model.as_os_str().to_os_string());
        if let Some(code) = self.language.code() {
            args.push(OsString::from("-l"));
            args.push(OsString::from(code));
        }
        if !self.vocabulary.is_empty() {
            args.push(OsString::from("--vocabulary"));
            args.push(OsString::from(self.vocabulary.join(",")));
        }
        if let Some(threads) = self.threads {
            args.push(OsString::from("--threads"));
            args.push(OsString::from(threads.to_string()));
        }
        args.push(wav_path.as_os_str().to_os_string());
        args
    }

    fn transcribe_pcm(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        let temp = TempWav::new()?;
        let audio = AudioPcm {
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 1,
            pcm16: pcm16_16k.to_vec(),
        };
        let bytes = wav::encode_wav(&audio)?;
        fs::write(&temp.path, &bytes).map_err(|e| SpeechError::io(&temp.path, &e))?;

        let output = Command::new(&self.bin)
            .args(self.args_for(&temp.path))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| SpeechError::io(&self.bin, &e))?;
        // Remove the transient WAV before inspecting output.
        let temp_path = temp.path.clone();
        drop(temp);

        let stdout = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = tail(&format!("{stderr}\n{stdout}"), 400);
            return Err(SpeechError::Recognition(format!(
                "transcribe-cli failed ({}): {detail}",
                status_text(&output.status)
            )));
        }
        match parse_transcribe_stdout(&stdout) {
            Some(text) => Ok(Transcript {
                text,
                language: self.language.code().map(|c| c.to_string()),
                duration_ms: pcm16_16k.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64,
            }),
            None => {
                let _ = temp_path;
                let detail = tail(&stdout, 400);
                Err(SpeechError::Recognition(format!(
                    "transcribe-cli output had no `text:` line (output: {detail})"
                )))
            }
        }
    }
}

impl AsrProvider for TranscribeCppAsr {
    fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError> {
        validate_asr_input(pcm16_16k)?;
        self.transcribe_pcm(pcm16_16k)
    }
}

/// Parse `transcribe-cli` stdout: the first line starting with `text:` (the CLI prints
/// `text: (empty)` when the transcript is empty).
pub fn parse_transcribe_stdout(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("text:") {
            let text = rest.trim();
            return Some(if text == "(empty)" {
                String::new()
            } else {
                text.to_string()
            });
        }
    }
    None
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn tail(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    if chars.len() <= max_chars {
        return chars.into_iter().collect();
    }
    let skip = chars.len() - max_chars;
    format!("…{}", chars[skip..].iter().collect::<String>())
}

fn status_text(status: &std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("exit code {code}"),
        None => "terminated by signal".to_string(),
    }
}

struct TempWav {
    path: PathBuf,
}

impl TempWav {
    fn new() -> Result<Self, SpeechError> {
        let dir = std::env::temp_dir();
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("scarpa-speech-asr-{}-{n}.wav", std::process::id()));
        Ok(TempWav { path })
    }
}

impl Drop for TempWav {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
