//! `--version` output contract and cross-platform dependency guard (no OpenSSL/native-tls).

use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-relay")
}

fn expected_version() -> String {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let version_path = manifest.join("..").join("..").join("VERSION");
    std::fs::read_to_string(version_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.1.0".to_string())
}

#[test]
fn version_flag_prints_name_version_target_triple_and_exits_0() {
    let expected = format!(
        "scarpa-relay {} ({})",
        expected_version(),
        env!("SCARPA_TARGET")
    );
    for flag in ["--version", "-V"] {
        let out = Command::new(bin())
            .arg(flag)
            .output()
            .expect("run scarpa-relay --version");
        assert_eq!(out.status.code(), Some(0), "{flag}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stdout.trim(), expected, "{flag} stdout");
        assert!(stderr.is_empty(), "{flag} stderr: {stderr}");
    }
    // Help still works and documents the version flag.
    let help = Command::new(bin()).arg("--help").output().expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("scarpa-relay --version"), "help mentions --version");
    assert!(help_text.contains("scarpa-relay serve"), "help keeps serve");
    assert!(help_text.contains("scarpa-relay status"), "help keeps status");
}

#[test]
fn lockfile_has_no_openssl_or_native_tls_dependency() {
    let lock = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock"),
    )
    .expect("read Cargo.lock");
    let forbidden = [
        "openssl",
        "openssl-sys",
        "openssl-probe",
        "native-tls",
        "schannel",
        "security-framework",
        "security-framework-sys",
        "boring",
        "boring-sys",
        "rustls-native-certs",
    ];
    let names: Vec<String> = lock
        .lines()
        .filter_map(|line| line.strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
        .collect();
    assert!(!names.is_empty(), "Cargo.lock has packages");
    for dep in forbidden {
        assert!(
            !names.iter().any(|name| name == dep),
            "Cargo.lock unexpectedly contains {dep}"
        );
    }
    assert!(names.iter().any(|n| n == "rustls"), "rustls present");
    assert!(names.iter().any(|n| n == "ring"), "ring crypto provider present");
}
