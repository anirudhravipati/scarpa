//! Build script: embeds the repo-root VERSION (if present), the Rust target triple
//! and the build-time update public key (`SCARPA_UPDATE_PUBKEY`, hex or base64).
//!
//! The private signing key never enters the repository. When `SCARPA_UPDATE_PUBKEY`
//! is unset the placeholder public key below is embedded; release builds must set
//! `SCARPA_UPDATE_PUBKEY` to the public half of `SCARPA_UPDATE_SIGNING_KEY`.

use std::path::PathBuf;

/// Placeholder project update public key (32-byte Ed25519 public key, lowercase hex).
/// The matching private seed was generated for this crate and discarded; it is not
/// in the repository. Release CI replaces this with the real public key through
/// build-time `SCARPA_UPDATE_PUBKEY`.
const DEFAULT_PROJECT_PUBKEY: &str =
    "02c6274be8cae84eb6affc29b4d38265f1be031aca3281424916293966959195";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SCARPA_UPDATE_PUBKEY");
    println!("cargo:rerun-if-env-changed=SCARPA_VERSION");

    // VERSION at the repository root (loop/update -> ../..).
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let version_path = manifest_dir.join("..").join("..").join("VERSION");
    println!("cargo:rerun-if-changed={}", version_path.display());
    let version = std::fs::read_to_string(&version_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("SCARPA_VERSION")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=SCARPA_BUILD_VERSION={version}");

    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_string());
    println!("cargo:rustc-env=SCARPA_TARGET_TRIPLE={target}");

    let pubkey = std::env::var("SCARPA_UPDATE_PUBKEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_PROJECT_PUBKEY.to_string());
    println!("cargo:rustc-env=SCARPA_UPDATE_PUBKEY_DEFAULT={pubkey}");
}
