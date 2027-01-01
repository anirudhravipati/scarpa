//! Curated speech-model catalog and download manager (no bundled models, no silent
//! downloads, no telemetry).
//!
//! - Catalog: [`ModelCatalog::load`] reads the embedded `models.json` (schema
//!   `scarpa.models/1`). Entries are data; every entry pins a Hugging Face repo revision,
//!   filename, byte size and SHA-256 (or size + ETag) and carries its licence/attribution.
//! - Storage: [`default_models_dir`] / `SCARPA_MODEL_DIR` (default
//!   `%LOCALAPPDATA%\Scarpa\models` on Windows, `$XDG_DATA_HOME/scarpa/models` or
//!   `~/.local/share/scarpa/models` elsewhere). Installed files live directly in that
//!   directory with `installed.json` (schema `scarpa.models/1`) holding id, file, sha256,
//!   size, installed date and the active model id.
//! - Downloads: [`download`] streams to `<file>.part` with progress callbacks, supports
//!   cancel ([`CancelToken`] or a `<file>.cancel` marker written by `models cancel`),
//!   optional HTTP Range resume, verifies SHA-256 (or pinned ETag for catalog entries
//!   without a hash), renames atomically, and removes `.part`/marker on failure or cancel.
//! - Path confinement: catalog/installed filenames are single safe components
//!   ([`validate_filename`]); nothing is ever written outside the models directory.

pub mod catalog;
pub mod download;
pub mod store;

pub use catalog::{
    validate_model_url, ModelCatalog, ModelEntry, CATALOG_SCHEMA, EMBEDDED_CATALOG,
};
pub use download::{
    cancel_download, download, download_entry, download_entry_with_options, download_marker_path,
    download_with_options, part_path_for, CancelToken, DownloadOptions, DownloadPhase,
    DownloadProgress, DEFAULT_CONNECT_TIMEOUT, DEFAULT_IDLE_TIMEOUT, DEFAULT_MAX_TOTAL_DURATION,
    DEFAULT_POLL_INTERVAL, DEFAULT_RESPONSE_TIMEOUT,
};
pub use store::{
    default_models_dir, disk_usage, list_installed, models_dir_from_env, remove_installed,
    resolve_active_model, resolve_model, set_active, sha256_file, verify_installed,
    InstalledManifest, InstalledModel, INSTALLED_FILE, MANIFEST_SCHEMA,
};

use crate::SpeechError;

/// Maximum length of a model filename in bytes.
pub const MAX_FILENAME_LEN: usize = 128;

/// Validate a model filename as a single confined path component: ASCII letters, digits,
/// `.`, `_`, `-`, `+` only; must start with an alphanumeric character; no leading/trailing
/// dots, no path separators, no `..`, no Windows reserved device names.
pub fn validate_filename(filename: &str) -> Result<(), SpeechError> {
    let bad = |reason: &str| {
        Err(SpeechError::Config(format!(
            "unsafe model filename {filename:?}: {reason}"
        )))
    };
    if filename.is_empty() {
        return bad("empty filename");
    }
    if filename.len() > MAX_FILENAME_LEN {
        return bad("longer than 128 bytes");
    }
    if !filename
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    {
        return bad("only ASCII letters, digits and . _ - + are allowed");
    }
    let first = filename.chars().next().unwrap();
    if !first.is_ascii_alphanumeric() {
        return bad("must start with a letter or digit");
    }
    if filename.ends_with('.') || filename.ends_with(' ') {
        return bad("must not end with a dot");
    }
    if filename.contains("..") {
        return bad("must not contain ..");
    }
    let stem = filename.split('.').next().unwrap_or(filename).to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        return bad("Windows-reserved device name");
    }
    Ok(())
}

/// Join a validated single-component filename inside `dir` (no filesystem access).
pub fn confine_join(dir: &std::path::Path, filename: &str) -> Result<std::path::PathBuf, SpeechError> {
    validate_filename(filename)?;
    Ok(dir.join(filename))
}
