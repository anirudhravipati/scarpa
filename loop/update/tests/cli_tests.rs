mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{
    fake_ui_boot_ok, fake_ui_exit, make_host_artifact, manifest_json, publish_manifest, seed_install,
    HttpFixture, TestKey,
};
use scarpa_update::manifest::host_target;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-update")
}

fn run(args: &[&str], env_key: Option<&str>) -> Output {
    let mut cmd = Command::new(bin());
    cmd.args(args);
    if let Some(k) = env_key {
        cmd.env("SCARPA_UPDATE_PUBKEY", k);
    } else {
        cmd.env_remove("SCARPA_UPDATE_PUBKEY");
    }
    cmd.env_remove("SCARPA_UPDATE_MANIFEST");
    cmd.output().expect("run scarpa-update")
}

fn stdout_json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout not JSON ({e}): {:?} / stderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn host() -> String {
    host_target().expect("supported host").to_string()
}

#[test]
fn version_help_and_usage_exit_codes() {
    let out = run(&["--version"], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        scarpa_update::version_line()
    );
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("scarpa-update "));
    assert!(String::from_utf8_lossy(&out.stdout).contains(scarpa_update::TARGET_TRIPLE));

    let out = run(&["--help"], None);
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8_lossy(&out.stdout);
    for word in ["check", "download", "install", "rollback", "status", "keygen", "sign"] {
        assert!(help.contains(word), "help missing {word}");
    }
    for target in ["windows-x64", "macos-arm64", "linux-x64", "linux-arm64"] {
        assert!(help.contains(target), "help missing target {target}");
    }
    // apply is hidden from the main help, documented for tests through `apply --help`.
    assert!(!help.lines().any(|l| l.trim_start().starts_with("scarpa-update apply")));
    let out = run(&["apply", "--help"], None);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("internal apply worker"));

    for args in [
        vec![],
        vec!["bogus"],
        vec!["check", "--unknown"],
        vec!["sign"],
        vec!["keygen"],
        vec!["status", "--data-dir"],
        vec!["download", "--idle-timeout-ms", "nope"],
    ] {
        let out = run(&args, None);
        assert_eq!(out.status.code(), Some(2), "args {args:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.starts_with("scarpa-update for usage: "),
            "args {args:?} stderr {err}"
        );
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn keygen_sign_and_check_cli_with_env_pubkey() {
    let dir = tempfile::tempdir().unwrap();
    let key_path = dir.path().join("update.key");
    let out = run(
        &["keygen", "--out-key", key_path.to_str().unwrap(), "--json"],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    let pub_hex = v["public_key"].as_str().unwrap().to_string();
    assert_eq!(pub_hex.len(), 64);
    assert_eq!(v["algorithm"], "ed25519");
    assert!(key_path.exists());
    // Refuses overwrite without --force (typed error, exit 1).
    let out = run(&["keygen", "--out-key", key_path.to_str().unwrap()], None);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("scarpa-update for "), "{err}");
    assert!(err.contains("already exists"), "{err}");

    // Sign a manifest.
    let manifest_path = dir.path().join("scarpa-update.json");
    let artifact = b"artifact";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    fs::write(&manifest_path, &text).unwrap();
    let out = run(
        &[
            "sign",
            manifest_path.to_str().unwrap(),
            "--key",
            key_path.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["public_key"], pub_hex.as_str());
    let sig_path = dir.path().join("scarpa-update.json.sig");
    assert!(sig_path.exists());
    let sig = fs::read_to_string(&sig_path).unwrap();
    assert_eq!(sig.trim().len(), 128);
    assert!(sig.ends_with('\n'));

    // Check with the matching runtime public key via env.
    let out = run(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.1.0",
            "--target",
            "windows-x64",
            "--json",
        ],
        Some(&pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "available");
    assert_eq!(v["version"], "0.2.0");
    assert_eq!(v["size"], artifact.len());
    // Up to date.
    let out = run(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.2.0",
            "--target",
            "windows-x64",
            "--json",
        ],
        Some(&pub_hex),
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out)["status"], "up_to_date");
    // Downgrade refused, typed error.
    let out = run(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.3.0",
            "--target",
            "windows-x64",
        ],
        Some(&pub_hex),
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with(&format!("scarpa-update for {}: ", manifest_path.display())), "{err}");
    assert!(err.contains("downgrade"), "{err}");
    // Without the right public key (embedded project key does not match the test key) -> Signature.
    let out = run(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.1.0",
            "--target",
            "windows-x64",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with(&format!("scarpa-update for {}: ", manifest_path.display())), "{err}");
    assert!(err.contains("signature"), "{err}");
    // Human output for available.
    let out = run(
        &[
            "check",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--current",
            "0.1.0",
            "--target",
            "windows-x64",
        ],
        Some(&pub_hex),
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("update available: 0.2.0"));
}

#[test]
fn check_download_and_status_cli_over_http_json() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let target = host();
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let artifact_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&artifact_path, artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&artifact_path), &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);

    let out = run(
        &[
            "check",
            "--manifest",
            &manifest_url,
            "--current",
            "0.1.0",
            "--target",
            &target,
            "--json",
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "available");
    assert_eq!(v["version"], "0.2.0");
    assert_eq!(v["target"], target);
    assert_eq!(v["sha256"], common::sha256_hex(&artifact));

    let out = run(
        &[
            "download",
            "--manifest",
            &manifest_url,
            "--target",
            &target,
            "--data-dir",
            data.to_str().unwrap(),
            "--json",
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "staged");
    assert_eq!(v["version"], "0.2.0");
    let staged_dir = Path::new(v["staged_dir"].as_str().unwrap()).to_path_buf();
    assert!(staged_dir.join("payload").is_dir());
    assert!(staged_dir.join("staged.json").is_file());

    let out = run(
        &["status", "--data-dir", data.to_str().unwrap(), "--json"],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["staged"].as_array().unwrap().len(), 1);
    assert_eq!(v["staged"][0]["valid"], true);
    assert_eq!(v["staged"][0]["version"], "0.2.0");
    assert_eq!(v["current"], serde_json::Value::Null);
    assert_eq!(v["pending"], serde_json::Value::Null);
    // Human status output.
    let out = run(
        &["status", "--data-dir", data.to_str().unwrap()],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0));
    let human = String::from_utf8_lossy(&out.stdout);
    assert!(human.contains("current: unknown"), "{human}");
    assert!(human.contains("staged: 0.2.0"), "{human}");
}

#[test]
fn install_wait_relaunch_status_and_rollback_cli() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let artifact_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&artifact_path, artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&artifact_path), &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let out = run(
        &[
            "download",
            "--manifest",
            &manifest_url,
            "--target",
            &target,
            "--data-dir",
            data.to_str().unwrap(),
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");

    let out = run(
        &[
            "install",
            "--data-dir",
            data.to_str().unwrap(),
            "--install-dir",
            install.to_str().unwrap(),
            "--relaunch",
            "--wait",
            "--ui-bin",
            ui.to_str().unwrap(),
            "--health-timeout-ms",
            "3000",
            "--json",
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "applied");
    assert_eq!(v["applied"], true);
    assert_eq!(v["boot_confirmed"], true);
    assert_eq!(v["current"], "0.2.0");
    assert_eq!(v["previous"], "0.1.0");

    let out = run(
        &["status", "--data-dir", data.to_str().unwrap(), "--json"],
        None,
    );
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_eq!(v["current"], "0.2.0");
    assert_eq!(v["previous"], "0.1.0");
    assert_eq!(v["pending_boot"], serde_json::Value::Null);
    assert_eq!(v["boot_ok"]["version"], "0.2.0");
    assert_eq!(v["current_payload_present"], true);
    assert_eq!(v["previous_payload_present"], true);

    let out = run(
        &[
            "rollback",
            "--data-dir",
            data.to_str().unwrap(),
            "--install-dir",
            install.to_str().unwrap(),
            "--ui-pid",
            "4294967295",
            "--json",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["status"], "rolled_back");
    assert_eq!(v["current"], "0.1.0");
    assert_eq!(v["previous"], "0.2.0");
    assert_eq!(v["last_rollback"]["reason"], "manual rollback");
}

#[test]
fn cli_data_dir_env_override_and_flag_precedence() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let env_dir = dir.path().join("env-updates");
    let flag_dir = dir.path().join("flag-updates");
    let target = host();
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let artifact_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&artifact_path, artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&artifact_path), &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);

    // download with only SCARPA_UPDATE_DATA_DIR set stages under that dir.
    let out = Command::new(bin())
        .args([
            "download",
            "--manifest",
            &manifest_url,
            "--target",
            &target,
            "--json",
        ])
        .env("SCARPA_UPDATE_DATA_DIR", &env_dir)
        .env("SCARPA_UPDATE_PUBKEY", &key.pub_hex)
        .env_remove("SCARPA_UPDATE_MANIFEST")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    let staged_dir = Path::new(v["staged_dir"].as_str().unwrap());
    assert!(staged_dir.starts_with(&env_dir), "{}", staged_dir.display());
    assert!(env_dir.join("staged").join("0.2.0").join("staged.json").is_file());
    assert!(!flag_dir.exists());

    // status with env only reports env_dir and the staged entry.
    let out = Command::new(bin())
        .args(["status", "--json"])
        .env("SCARPA_UPDATE_DATA_DIR", &env_dir)
        .env("SCARPA_UPDATE_PUBKEY", &key.pub_hex)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["data_dir"], env_dir.display().to_string());
    assert_eq!(v["staged"].as_array().unwrap().len(), 1);
    assert_eq!(v["staged"][0]["valid"], true);

    // Explicit --data-dir wins over the env var (status reports flag_dir, no staged).
    let out = Command::new(bin())
        .args(["status", "--data-dir", flag_dir.to_str().unwrap(), "--json"])
        .env("SCARPA_UPDATE_DATA_DIR", &env_dir)
        .env("SCARPA_UPDATE_PUBKEY", &key.pub_hex)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    assert_eq!(v["data_dir"], flag_dir.display().to_string());
    assert_eq!(v["staged"].as_array().unwrap().len(), 0);

    // An empty env var falls back to the platform default.
    let out = Command::new(bin())
        .args(["status", "--json"])
        .env("SCARPA_UPDATE_DATA_DIR", "")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v = stdout_json(&out);
    let default_dir = scarpa_update::default_updates_dir().unwrap();
    assert_eq!(v["data_dir"], default_dir.display().to_string());
}

#[test]
fn cli_env_manifest_override_and_error_shape() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let artifact = make_host_artifact("windows-x64");
    fixture.route_bytes("/a.zip", artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &fixture.url("/a.zip"), &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let out = Command::new(bin())
        .args([
            "check",
            "--current",
            "0.1.0",
            "--target",
            "windows-x64",
            "--json",
        ])
        .env("SCARPA_UPDATE_MANIFEST", &manifest_url)
        .env("SCARPA_UPDATE_PUBKEY", &key.pub_hex)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stdout_json(&out)["status"], "available");

    // Runtime error with --json: typed stderr line, exit 1, empty stdout.
    fixture.route_bytes("/scarpa-update.json", b"tampered".to_vec());
    let out = run(
        &[
            "check",
            "--manifest",
            &manifest_url,
            "--current",
            "0.1.0",
            "--target",
            "windows-x64",
            "--json",
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!("scarpa-update for {manifest_url}: signature: ")),
        "{err}"
    );
}

#[test]
fn cli_install_health_failure_reports_typed_error_and_rollback_state() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let artifact_path = format!("/scarpa-0.2.0-{target}.{ext}");
    fixture.route_bytes(&artifact_path, artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[(&target, &fixture.url(&artifact_path), &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let out = run(
        &[
            "download",
            "--manifest",
            &manifest_url,
            "--target",
            &target,
            "--data-dir",
            data.to_str().unwrap(),
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let ui = fake_ui_exit(&scripts);
    let out = run(
        &[
            "install",
            "--data-dir",
            data.to_str().unwrap(),
            "--install-dir",
            install.to_str().unwrap(),
            "--relaunch",
            "--wait",
            "--ui-bin",
            ui.to_str().unwrap(),
            "--health-timeout-ms",
            "1500",
        ],
        Some(&key.pub_hex),
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("scarpa-update for install: "), "{err}");
    assert!(err.contains("rolled back to 0.1.0"), "{err}");
    let out = run(
        &["status", "--data-dir", data.to_str().unwrap(), "--json"],
        None,
    );
    let v = stdout_json(&out);
    assert_eq!(v["current"], "0.1.0");
    assert_eq!(v["previous"], serde_json::Value::Null);
    assert!(v["rollback_reason"].as_str().unwrap().contains("exited before boot-ok"));
    assert_eq!(v["last_rollback"]["from_version"], "0.2.0");
    assert_eq!(v["last_rollback"]["to_version"], "0.1.0");
    assert_eq!(v["staged"].as_array().unwrap().len(), 0);
}
