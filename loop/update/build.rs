//! Build script: embeds the repo-root VERSION (if present), the Rust target triple
//! and the update public key.
//!
//! The committed default below is the real Scarpa project update public key; its
//! private half is the GitHub Actions secret `SCARPA_UPDATE_SIGNING_KEY` and never
//! enters the repository. Release builds therefore verify real manifests without
//! any extra build-time env. `SCARPA_UPDATE_PUBKEY` (hex or base64) still overrides
//! the embedded key for tests/dev builds.

use std::path::PathBuf;

/// Scarpa project update public key (32-byte Ed25519 public key, lowercase hex).
/// The matching private signing key is held only in the CI secret
/// `SCARPA_UPDATE_SIGNING_KEY` (release tooling: `scarpa-update sign`).
const DEFAULT_PROJECT_PUBKEY: &str =
    "2ce8823d9b7788f191c3054ea9d5298befe05ac955ee545ffa7be06b5735fa92";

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

    let (pubkey, is_default) = match std::env::var("SCARPA_UPDATE_PUBKEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        Some(over) => (over, false),
        None => (DEFAULT_PROJECT_PUBKEY.to_string(), true),
    };
    println!("cargo:rustc-env=SCARPA_UPDATE_PUBKEY_DEFAULT={pubkey}");
    println!("cargo:rustc-env=SCARPA_UPDATE_PROJECT_PUBKEY={DEFAULT_PROJECT_PUBKEY}");
    println!(
        "cargo:rustc-env=SCARPA_UPDATE_PUBKEY_IS_DEFAULT={}",
        if is_default { "1" } else { "0" }
    );
}
