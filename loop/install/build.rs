//! Build script: embeds the repo-root VERSION, the Rust target triple and the
//! Scarpa target id (`windows-x64`, `macos-arm64`, `linux-x64`, `linux-arm64`).

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SCARPA_VERSION");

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
    let target_id = match target.as_str() {
        "x86_64-pc-windows-msvc" => "windows-x64",
        "aarch64-apple-darwin" => "macos-arm64",
        "x86_64-unknown-linux-gnu" => "linux-x64",
        "aarch64-unknown-linux-gnu" => "linux-arm64",
        _ => "unsupported",
    };
    println!("cargo:rustc-env=SCARPA_TARGET_TRIPLE={target}");
    println!("cargo:rustc-env=SCARPA_HOST_TARGET={target_id}");
}
