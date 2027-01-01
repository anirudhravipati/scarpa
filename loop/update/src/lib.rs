//! `scarpa-update` — Scarpa's on-demand updater library and release tooling.
//!
//! Implements the normative contract in `docs/paper-loop/install-update.md`
//! ("Update artifact and manifest", "`scarpa-update` crate"):
//!
//! - Ed25519 keygen/sign/verify over the exact manifest bytes (`sign`);
//! - `check` (fetch + verify signature before trusting content, SemVer compare,
//!   refuse downgrade/garbage/channel mismatch);
//! - `download` (bounded artifact download, size + SHA-256 + signature verify, safe
//!   archive extraction, atomic staging under `<data>/staged/<version>/`);
//! - `install` (mark pending, spawn detached `apply` worker, or `--wait` in-process);
//! - `apply` (worker: never while UI runs, atomic same-parent swap, state.json,
//!   optional relaunch + first-launch boot-ok health with automatic rollback);
//! - `rollback` (manual symmetric swap back to previous);
//! - `status` (honest staged/pending/pending_boot/current/previous/rollback report).
//!
//! Honest limits: no background auto-check or auto-download; network only on explicit
//! `check`/`download`; no Authenticode/notarization; no telemetry; staged payload
//! version is checked against the stored signed manifest, not against a runtime
//! `--version` probe of the binaries inside the archive.

pub mod apply;
pub mod archive;
pub mod error;
pub mod manifest;
pub mod net;
pub mod process;
pub mod semver;
pub mod sign;
pub mod stage;
pub mod state;
pub mod time;

pub use apply::{
    apply_update, install_update, rollback_update, status_update, ApplyOptions, ApplyReport,
    InstallOptions, InstallReport, RollbackOptions, RollbackReport, StatusOptions, StatusReport,
};
pub use error::{UpdateError, UpdateResult};
pub use manifest::{
    host_target, host_target_triple, parse_manifest, resolve_target, target_for_platform,
    CheckReport, Manifest, ManifestTarget, DEFAULT_MANIFEST_URL, MANIFEST_ENV, MANIFEST_SCHEMA,
    MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, SUPPORTED_TARGETS,
};
pub use net::{
    CancelToken, NetworkOptions, DEFAULT_CONNECT_TIMEOUT, DEFAULT_IDLE_TIMEOUT,
    DEFAULT_RESPONSE_TIMEOUT, DEFAULT_TOTAL_TIMEOUT, MAX_REDIRECTS,
};
pub use semver::{compare_versions, SemVer};
pub use sign::{
    generate_keypair, hex_encode, parse_public_key, read_key_file, resolve_verifying_key,
    sign_bytes, sign_file, verify_signature, write_key_file, EMBEDDED_PUBKEY,
    EMBEDDED_PUBKEY_IS_PROJECT_DEFAULT, KEY_SCHEMA, PROJECT_UPDATE_PUBKEY, PUBKEY_ENV,
};
pub use stage::{
    check_update, download_update, fetch_and_verify_manifest, list_staged, verify_staged,
    CheckOptions, DownloadOptions, DownloadReport, StagedInfo, StagedMeta, STAGED_SCHEMA,
};
pub use state::{
    boot_ok_path, clear_boot_ok, default_install_dir, default_updates_dir, load_state,
    read_boot_ok, resolve_data_dir, resolve_install_dir, save_state, state_path, write_boot_ok,
    BootOk, Layout, Pending, PendingBoot, RollbackRecord, State, BOOT_OK_SCHEMA, DATA_DIR_ENV,
    STATE_SCHEMA,
};

/// Application/core version baked at build time from the repo-root `VERSION` file
/// (or `SCARPA_VERSION` / crate version when absent).
pub const VERSION: &str = env!("SCARPA_BUILD_VERSION");
/// Rust target triple baked at build time.
pub const TARGET_TRIPLE: &str = env!("SCARPA_TARGET_TRIPLE");

/// `<bin-name> <version> (<target-triple>)`.
pub fn version_line() -> String {
    format!("scarpa-update {VERSION} ({TARGET_TRIPLE})")
}
