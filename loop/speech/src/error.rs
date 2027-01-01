//! Typed speech errors shared by providers, helpers, the model manager and the CLI.
//!
//! Every failure is typed. The CLI renders them as
//! `scarpa-speech for <path>: <reason>` (exit 1) or `scarpa-speech for usage: <reason>`
//! (exit 2).

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpeechError {
    /// The capability is not available on this platform, build feature or configuration.
    Unsupported(String),
    /// Invalid configuration or invalid input text/options.
    Config(String),
    /// Filesystem failure; `path` is the file the operation was working on.
    Io { path: String, reason: String },
    /// Missing, corrupt or unloadable model/binary file; `path` is the model/binary path.
    Model { path: String, reason: String },
    /// Invalid or unsupported audio data.
    Audio(String),
    /// Speech recognition engine failure.
    Recognition(String),
    /// Speech synthesis engine failure.
    Synthesis(String),
    /// A bounded resource refused because it exceeds its cap.
    Limit {
        what: String,
        limit: usize,
        got: usize,
    },
    /// Operation cancelled by the user (CancelToken, cancel marker file or Ctrl+C).
    Cancelled(String),
    /// A bounded operation exceeded its wall-clock / idle timeout and was stopped.
    Timeout(String),
    /// Download/verification failure for a network resource.
    Http { url: String, reason: String },
    /// Command-line usage error (exit code 2).
    Usage(String),
}

impl SpeechError {
    pub fn usage(reason: impl Into<String>) -> Self {
        SpeechError::Usage(reason.into())
    }

    pub fn io(path: impl AsRef<Path>, err: &std::io::Error) -> Self {
        SpeechError::Io {
            path: path.as_ref().display().to_string(),
            reason: err.to_string(),
        }
    }

    pub fn io_reason(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        SpeechError::Io {
            path: path.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn model(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        SpeechError::Model {
            path: path.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn limit(what: impl Into<String>, limit: usize, got: usize) -> Self {
        SpeechError::Limit {
            what: what.into(),
            limit,
            got,
        }
    }

    pub fn http(url: &str, reason: impl Into<String>) -> Self {
        SpeechError::Http {
            url: url.to_string(),
            reason: reason.into(),
        }
    }

    /// Process exit code: 2 for usage errors, 1 for every typed runtime failure.
    pub fn exit_code(&self) -> i32 {
        match self {
            SpeechError::Usage(_) => 2,
            _ => 1,
        }
    }

    /// Context used in `scarpa-speech for <context>: <reason>`.
    ///
    /// Errors that name a file or URL use that path; usage errors use `usage`; everything
    /// else uses the caller's default context (e.g. `tts`, `asr`, `models` or an input path).
    pub fn context<'a>(&'a self, default: &'a str) -> &'a str {
        match self {
            SpeechError::Io { path, .. } => path.as_str(),
            SpeechError::Model { path, .. } => path.as_str(),
            SpeechError::Http { url, .. } => url.as_str(),
            SpeechError::Usage(_) => "usage",
            _ => default,
        }
    }

    /// The typed CLI error line.
    pub fn cli_line(&self, default_context: &str) -> String {
        let context = self.context(default_context);
        match self {
            SpeechError::Usage(reason) => format!("scarpa-speech for usage: {reason}"),
            _ => format!("scarpa-speech for {context}: {}", self.reason()),
        }
    }

    /// The human-readable reason, without the `<path>` prefix.
    pub fn reason(&self) -> String {
        match self {
            SpeechError::Unsupported(r) => format!("unsupported: {r}"),
            SpeechError::Config(r) => r.clone(),
            SpeechError::Io { path: _, reason } => reason.clone(),
            SpeechError::Model { path: _, reason } => reason.clone(),
            SpeechError::Audio(r) => format!("invalid audio: {r}"),
            SpeechError::Recognition(r) => format!("recognition failed: {r}"),
            SpeechError::Synthesis(r) => format!("synthesis failed: {r}"),
            SpeechError::Limit { what, limit, got } => {
                format!("{what} is {got}, above the limit of {limit}")
            }
            SpeechError::Cancelled(r) => format!("cancelled: {r}"),
            SpeechError::Timeout(r) => format!("timed out: {r}"),
            SpeechError::Http { url: _, reason } => reason.clone(),
            SpeechError::Usage(r) => r.clone(),
        }
    }
}

impl fmt::Display for SpeechError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpeechError::Io { path, reason } | SpeechError::Model { path, reason } => {
                write!(f, "{path}: {reason}")
            }
            SpeechError::Http { url, reason } => write!(f, "{url}: {reason}"),
            _ => write!(f, "{}", self.reason()),
        }
    }
}

impl std::error::Error for SpeechError {}
