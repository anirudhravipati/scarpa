//! Typed update errors.
//!
//! The CLI renders every runtime failure as
//! `scarpa-update for <path/url>: <reason>` (exit 1) and usage errors as
//! `scarpa-update for usage: <reason>` (exit 2).

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// The capability is not available on this platform or build.
    Unsupported(String),
    /// Invalid configuration, flag value or state.
    Config(String),
    /// Filesystem failure; `path` is the file/directory being worked on.
    Io { path: String, reason: String },
    /// Network failure for a URL.
    Network { url: String, reason: String },
    /// Missing, malformed or cryptographically invalid signature / key.
    Signature { subject: String, reason: String },
    /// Malformed or unacceptably invalid manifest.
    Manifest { subject: String, reason: String },
    /// SemVer parse, downgrade or version mismatch refusal.
    Version(String),
    /// SemVer/downgrade refusal anchored to a manifest path/URL.
    VersionAt { subject: String, reason: String },
    /// A bounded resource exceeded its cap.
    Limit { what: String, limit: u64, got: u64 },
    /// SHA-256 mismatch between the verified manifest and the artifact.
    Checksum {
        subject: String,
        expected: String,
        got: String,
    },
    /// Artifact byte count differs from the manifest's pinned size.
    SizeMismatch {
        subject: String,
        expected: u64,
        got: u64,
    },
    /// Archive format/entry/path safety failure.
    Archive { subject: String, reason: String },
    /// Persistent updater state is corrupt or an operation is invalid in this state.
    State { path: String, reason: String },
    /// No usable staged update / staged payload refusal.
    Staged(String),
    /// Process guard refusal (UI running, worker spawn failure, relaunch failure).
    Process(String),
    /// First-launch health failure (the worker rolls back before returning this).
    Health(String),
    /// A bounded operation exceeded its timeout.
    Timeout(String),
    /// Operation cancelled by the cooperative cancel token / Ctrl+C.
    Cancelled(String),
    /// Command-line usage error (exit code 2).
    Usage(String),
}

impl UpdateError {
    pub fn usage(reason: impl Into<String>) -> Self {
        UpdateError::Usage(reason.into())
    }

    pub fn io(path: impl AsRef<Path>, err: &std::io::Error) -> Self {
        UpdateError::Io {
            path: path.as_ref().display().to_string(),
            reason: err.to_string(),
        }
    }

    pub fn io_reason(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        UpdateError::Io {
            path: path.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn staged(reason: impl Into<String>) -> Self {
        UpdateError::Staged(reason.into())
    }

    pub fn version_at(subject: &str, reason: impl Into<String>) -> Self {
        UpdateError::VersionAt {
            subject: subject.to_string(),
            reason: reason.into(),
        }
    }

    pub fn network(url: &str, reason: impl Into<String>) -> Self {
        UpdateError::Network {
            url: url.to_string(),
            reason: reason.into(),
        }
    }

    pub fn manifest(subject: &str, reason: impl Into<String>) -> Self {
        UpdateError::Manifest {
            subject: subject.to_string(),
            reason: reason.into(),
        }
    }

    pub fn signature(subject: &str, reason: impl Into<String>) -> Self {
        UpdateError::Signature {
            subject: subject.to_string(),
            reason: reason.into(),
        }
    }

    pub fn archive(subject: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        UpdateError::Archive {
            subject: subject.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn state(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        UpdateError::State {
            path: path.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn limit(what: impl Into<String>, limit: u64, got: u64) -> Self {
        UpdateError::Limit {
            what: what.into(),
            limit,
            got,
        }
    }

    /// Stable machine-readable kind for JSON error/status surfaces.
    pub fn kind(&self) -> &'static str {
        match self {
            UpdateError::Unsupported(_) => "unsupported",
            UpdateError::Config(_) => "config",
            UpdateError::Io { .. } => "io",
            UpdateError::Network { .. } => "network",
            UpdateError::Signature { .. } => "signature",
            UpdateError::Manifest { .. } => "manifest",
            UpdateError::Version(_) | UpdateError::VersionAt { .. } => "version",
            UpdateError::Limit { .. } => "limit",
            UpdateError::Checksum { .. } => "checksum",
            UpdateError::SizeMismatch { .. } => "size_mismatch",
            UpdateError::Archive { .. } => "archive",
            UpdateError::State { .. } => "state",
            UpdateError::Staged(_) => "staged",
            UpdateError::Process(_) => "process",
            UpdateError::Health(_) => "health",
            UpdateError::Timeout(_) => "timeout",
            UpdateError::Cancelled(_) => "cancelled",
            UpdateError::Usage(_) => "usage",
        }
    }

    /// Process exit code: 2 for usage errors, 1 for every typed runtime failure.
    pub fn exit_code(&self) -> i32 {
        match self {
            UpdateError::Usage(_) => 2,
            _ => 1,
        }
    }

    /// Context used in `scarpa-update for <context>: <reason>`.
    pub fn context<'a>(&'a self, default: &'a str) -> &'a str {
        match self {
            UpdateError::Io { path, .. } => path.as_str(),
            UpdateError::Network { url, .. } => url.as_str(),
            UpdateError::Signature { subject, .. } => subject.as_str(),
            UpdateError::Manifest { subject, .. } => subject.as_str(),
            UpdateError::Checksum { subject, .. } => subject.as_str(),
            UpdateError::SizeMismatch { subject, .. } => subject.as_str(),
            UpdateError::Archive { subject, .. } => subject.as_str(),
            UpdateError::State { path, .. } => path.as_str(),
            UpdateError::VersionAt { subject, .. } => subject.as_str(),
            UpdateError::Usage(_) => "usage",
            _ => default,
        }
    }

    /// The typed CLI error line.
    pub fn cli_line(&self, default_context: &str) -> String {
        match self {
            UpdateError::Usage(reason) => format!("scarpa-update for usage: {reason}"),
            _ => format!(
                "scarpa-update for {}: {}",
                self.context(default_context),
                self.reason()
            ),
        }
    }

    /// The human-readable reason, without the `<path>` prefix.
    pub fn reason(&self) -> String {
        match self {
            UpdateError::Unsupported(r) => format!("unsupported: {r}"),
            UpdateError::Config(r) => r.clone(),
            UpdateError::Io { path: _, reason } => reason.clone(),
            UpdateError::Network { url: _, reason } => reason.clone(),
            UpdateError::Signature { subject: _, reason } => format!("signature: {reason}"),
            UpdateError::Manifest { subject: _, reason } => format!("manifest: {reason}"),
            UpdateError::Version(r) => format!("version: {r}"),
            UpdateError::VersionAt { subject: _, reason } => format!("version: {reason}"),
            UpdateError::Limit { what, limit, got } => {
                format!("{what} is {got}, above the limit of {limit}")
            }
            UpdateError::Checksum {
                subject: _,
                expected,
                got,
            } => format!("sha256 mismatch: expected {expected}, got {got}"),
            UpdateError::SizeMismatch {
                subject: _,
                expected,
                got,
            } => format!("size mismatch: expected {expected} bytes, got {got}"),
            UpdateError::Archive { subject: _, reason } => format!("archive: {reason}"),
            UpdateError::State { path: _, reason } => reason.clone(),
            UpdateError::Staged(r) => r.clone(),
            UpdateError::Process(r) => r.clone(),
            UpdateError::Health(r) => r.clone(),
            UpdateError::Timeout(r) => format!("timed out: {r}"),
            UpdateError::Cancelled(r) => format!("cancelled: {r}"),
            UpdateError::Usage(r) => r.clone(),
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Io { path, reason }
            | UpdateError::State { path, reason } => write!(f, "{path}: {reason}"),
            UpdateError::Network { url, reason } => write!(f, "{url}: {reason}"),
            UpdateError::Signature { subject, reason } => {
                write!(f, "{subject}: signature: {reason}")
            }
            UpdateError::Manifest { subject, reason } => {
                write!(f, "{subject}: manifest: {reason}")
            }
            UpdateError::Checksum {
                subject,
                expected,
                got,
            } => write!(
                f,
                "{subject}: sha256 mismatch: expected {expected}, got {got}"
            ),
            UpdateError::SizeMismatch {
                subject,
                expected,
                got,
            } => write!(
                f,
                "{subject}: size mismatch: expected {expected} bytes, got {got}"
            ),
            UpdateError::Archive { subject, reason } => write!(f, "{subject}: archive: {reason}"),
            _ => write!(f, "{}", self.reason()),
        }
    }
}

impl std::error::Error for UpdateError {}

pub type UpdateResult<T> = Result<T, UpdateError>;
