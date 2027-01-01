fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../VERSION");
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown-target".to_string());
    let manifest_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let version = std::fs::read_to_string("../../VERSION")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(manifest_version);
    println!("cargo:rustc-env=SCARPA_VERSION={version}");
    println!("cargo:rustc-env=SCARPA_TARGET={target}");
}
