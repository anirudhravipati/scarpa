use std::process::Command;

fn version(cmd: &str, arg: &str) -> String {
    Command::new(cmd)
        .arg(arg)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().lines().next().unwrap_or("").to_string())
        .unwrap_or_default()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=SCARPA_RUSTC_VERSION={}", version("rustc", "-V"));
    println!("cargo:rustc-env=SCARPA_CARGO_VERSION={}", version("cargo", "-V"));
}
