//! Build metadata: version from the repository-root `VERSION` file (fallback `0.1.0`)
//! and the target triple for `<bin-name> <version> (<target-triple>)` (`--version`).

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let version_file = manifest_dir.join("..").join("..").join("VERSION");
    println!("cargo:rerun-if-changed=../../VERSION");
    let version = std::fs::read_to_string(&version_file)
        .ok()
        .and_then(|text| text.lines().next().map(|line| line.trim().to_string()))
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| "0.1.0".to_string());
    println!("cargo:rustc-env=SCARPA_VERSION={version}");
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown-target".to_string());
    println!("cargo:rustc-env=SCARPA_TARGET={target}");
}
