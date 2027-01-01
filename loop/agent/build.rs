//! Build script: bake the single-source version and compile target.
//!
//! Version source: repository-root `VERSION` when present and non-empty, else `0.1.0`.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=../../VERSION");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let version_path = manifest_dir.join("..").join("..").join("VERSION");
    let version = std::fs::read_to_string(&version_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.1.0".to_string());
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_string());
    println!("cargo:rustc-env=SCARPA_VERSION={version}");
    println!("cargo:rustc-env=SCARPA_TARGET={target}");
}
