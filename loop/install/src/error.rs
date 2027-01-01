//! Typed installer errors.
//!
//! The CLI renders every runtime failure as
//! `scarpa-install for <subject>: <reason>` (exit 1) and usage errors as
//! `scarpa-install for usage: <reason>` (exit 2). The companion uninstaller
//! uses `scarpa-uninstall for ...` with the same exit codes.

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    /// Command-line usage error (exit code 2).
    Usage(String),
    /// Unsupported target/platform/option.
    Unsupported(String),
    /// Missing or unusable environment/configuration.
    Config(String),
    /// Filesystem failure; `path` is the file/directory being worked on.
    Io { path: String, reason: String },
    /// Invalid setup footer, magic, format or bounds.
    Setup { subject: String, reason: String },
    /// SHA-256 mismatch for a setup payload or archive.
    Checksum {
        subject: String,
        expected: String,
        got: String,
    },
    /// Size mismatch for a setup payload, archive or file.
    SizeMismatch {
        subject: String,
        expected: u64,
        got: u64,
    },
    /// Payload archive format/entry/path safety failure.
    Archive { subject: String, reason: String },
    /// Extracted payload does not match the target install layout.
    Layout { subject: String, reason: String },
    /// Version parse or installed-version comparison problem.
    Version { subject: String, reason: String },
    /// An install already exists at the same or a newer (or unknown) version.
    AlreadyInstalled {
        root: String,
        installed: String,
        incoming: String,
    },
    /// Process guard refusal (processes from the install are running).
    Process { subject: String, reason: String },
    /// Shell integration failure (shortcut, registry, desktop/mime, symlink).
    Shell { subject: String, reason: String },
    /// `--launch` failed after a successful install.
    Launch { subject: String, reason: String },
    /// A bounded resource exceeded its cap.
    Limit { what: String, limit: u64, got: u64 },
    /// Operation cancelled at the confirmation prompt.
    Cancelled(String),
}

impl InstallError {
    pub fn usage(reason: impl Into<String>) -> Self {
        InstallError::Usage(reason.into())
    }

    pub fn io(path: impl AsRef<Path>, err: &std::io::Error) -> Self {
        InstallError::Io {
            path: path.as_ref().display().to_string(),
            reason: err.to_string(),
        }
    }

    pub fn io_reason(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        InstallError::Io {
            path: path.as_ref().display().to_string(),
            reason: reason.into(),
        }
    }

    pub fn setup(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Setup {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn archive(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Archive {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn layout(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Layout {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn version(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Version {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn shell(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Shell {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn process(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Process {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn launch(subject: impl Into<String>, reason: impl Into<String>) -> Self {
        InstallError::Launch {
            subject: subject.into(),
            reason: reason.into(),
        }
    }

    pub fn limit(what: impl Into<String>, limit: u64, got: u64) -> Self {
        InstallError::Limit {
            what: what.into(),
            limit,
            got,
        }
    }

    /// Stable machine-readable kind.
    pub fn kind(&self) -> &'static str {
        match self {
            InstallError::Usage(_) => "usage",
            InstallError::Unsupported(_) => "unsupported",
            InstallError::Config(_) => "config",
            InstallError::Io { .. } => "io",
            InstallError::Setup { .. } => "setup",
            InstallError::Checksum { .. } => "checksum",
            InstallError::SizeMismatch { .. } => "size_mismatch",
            InstallError::Archive { .. } => "archive",
            InstallError::Layout { .. } => "layout",
            InstallError::Version { .. } => "version",
            InstallError::AlreadyInstalled { .. } => "already_installed",
            InstallError::Process { .. } => "process",
            InstallError::Shell { .. } => "shell",
            InstallError::Launch { .. } => "launch",
            InstallError::Limit { .. } => "limit",
            InstallError::Cancelled(_) => "cancelled",
        }
    }

    /// Process exit code: 2 for usage errors, 1 for every typed runtime failure.
    pub fn exit_code(&self) -> i32 {
        match self {
            InstallError::Usage(_) => 2,
            _ => 1,
        }
    }

    /// The `<subject>` part of `scarpa-install for <subject>: <reason>`.
    pub fn subject(&self) -> String {
        match self {
            InstallError::Usage(_) => "usage".to_string(),
            InstallError::Unsupported(_) => "install".to_string(),
            InstallError::Config(_) => "config".to_string(),
            InstallError::Io { path, .. } => path.clone(),
            InstallError::Setup { subject, .. } => subject.clone(),
            InstallError::Checksum { subject, .. } => subject.clone(),
            InstallError::SizeMismatch { subject, .. } => subject.clone(),
            InstallError::Archive { subject, .. } => subject.clone(),
            InstallError::Layout { subject, .. } => subject.clone(),
            InstallError::Version { subject, .. } => subject.clone(),
            InstallError::AlreadyInstalled { root, .. } => root.clone(),
            InstallError::Process { subject, .. } => subject.clone(),
            InstallError::Shell { subject, .. } => subject.clone(),
            InstallError::Launch { subject, .. } => subject.clone(),
            InstallError::Limit { what, .. } => what.clone(),
            InstallError::Cancelled(_) => "install".to_string(),
        }
    }

    /// The `<reason>` part of `scarpa-install for <subject>: <reason>`.
    pub fn reason(&self) -> String {
        match self {
            InstallError::Usage(r) => r.clone(),
            InstallError::Unsupported(r) => r.clone(),
            InstallError::Config(r) => r.clone(),
            InstallError::Io { reason, .. } => reason.clone(),
            InstallError::Setup { reason, .. } => reason.clone(),
            InstallError::Checksum {
                expected, got, ..
            } => format!("sha256 mismatch: expected {expected}, got {got}"),
            InstallError::SizeMismatch {
                expected, got, ..
            } => format!("size mismatch: expected {expected}, got {got}"),
            InstallError::Archive { reason, .. } => reason.clone(),
            InstallError::Layout { reason, .. } => reason.clone(),
            InstallError::Version { reason, .. } => reason.clone(),
            InstallError::AlreadyInstalled {
                installed,
                incoming,
                ..
            } => {
                if installed == "unknown" {
                    format!(
                        "an existing Scarpa payload with an unreadable version is present; \
                         pass --force to replace it with {incoming} (or use `scarpa-update` for upgrades)"
                    )
                } else {
                    format!(
                        "Scarpa {installed} is already installed (setup is {incoming}); \
                         pass --force to replace it or use `scarpa-update` for upgrades"
                    )
                }
            }
            InstallError::Process { reason, .. } => reason.clone(),
            InstallError::Shell { reason, .. } => reason.clone(),
            InstallError::Launch { reason, .. } => reason.clone(),
            InstallError::Limit { what, limit, got } => {
                format!("{what} {got} exceeds the limit of {limit}")
            }
            InstallError::Cancelled(r) => r.clone(),
        }
    }

    /// `scarpa-install for <subject>: <reason>` (or `<prog> for ...`).
    pub fn render(&self, prog: &str) -> String {
        format!("{prog} for {}: {}", self.subject(), self.reason())
    }
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render("scarpa-install"))
    }
}

impl std::error::Error for InstallError {}

pub type InstallResult<T> = Result<T, InstallError>;
