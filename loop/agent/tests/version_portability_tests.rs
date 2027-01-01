//! `--version` output contract and cross-platform dependency guard (no OpenSSL/native-tls).

use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-agent")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("loop")
        .parent()
        .expect("repo")
        .to_path_buf()
}

fn expected_version() -> String {
    std::fs::read_to_string(repo_root().join("VERSION"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "0.1.0".to_string())
}

#[test]
fn version_flag_prints_name_version_target_triple_and_exits_0() {
    let version = expected_version();
    assert_eq!(scarpa_agent::VERSION, version, "VERSION baked from repository-root VERSION (fallback 0.1.0)");
    let target = scarpa_agent::TARGET;
    assert!(!target.is_empty(), "target triple is baked at build time");
    let expected = format!("scarpa-agent {version} ({target})");
    for flag in ["--version", "-V", "version"] {
        let out = Command::new(bin())
            .arg(flag)
            .output()
            .expect("run scarpa-agent version");
        assert_eq!(out.status.code(), Some(0), "{flag}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stdout.trim(), expected, "{flag} stdout");
        assert!(stderr.is_empty(), "{flag} stderr: {stderr}");
    }
}

#[test]
fn lockfile_has_no_native_tls_or_openssl_and_uses_rustls_ring_webpki() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lock = std::fs::read_to_string(manifest_dir.join("Cargo.lock")).expect("read Cargo.lock");
    let names: Vec<String> = lock
        .lines()
        .filter_map(|line| line.strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
        .collect();
    assert!(!names.is_empty(), "Cargo.lock has packages");
    let forbidden = [
        "native-tls",
        "openssl",
        "openssl-sys",
        "openssl-probe",
        "schannel",
        "security-framework",
        "security-framework-sys",
        "boring",
        "boring-sys",
        "rustls-native-certs",
        "aws-lc-rs",
        "aws-lc-sys",
    ];
    for dep in forbidden {
        assert!(
            !names.iter().any(|name| name == dep),
            "Cargo.lock unexpectedly contains {dep}"
        );
    }
    for required in ["ureq", "rustls", "ring", "webpki-roots", "rustls-pki-types"] {
        assert!(
            names.iter().any(|name| name == required),
            "Cargo.lock is missing {required}"
        );
    }

    let toml = std::fs::read_to_string(manifest_dir.join("Cargo.toml")).expect("read Cargo.toml");
    let active: String = toml
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(active.contains("rustls-no-provider"), "ureq uses rustls without a bundled provider");
    assert!(active.contains("rustls-webpki-roots"), "ureq uses webpki roots");
    assert!(active.contains("rustls ="), "rustls ring provider dependency is declared");
    assert!(!active.contains("native-tls"), "Cargo.toml must not enable native-tls");
}
