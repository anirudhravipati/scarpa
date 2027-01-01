//! CLI usage/exit codes, `--dry-run`, settings fallback and typed relay-down errors.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static N: AtomicU64 = AtomicU64::new(0);

struct Tmp {
    path: PathBuf,
}

impl Tmp {
    fn new(tag: &str) -> Self {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-bridge-cli-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Tmp { path }
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-bridge")
}

fn exe_name(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

/// Locate `scarpa-loop` using the installed-layout order (env override, beside the current
/// executable, repo `build/`, then cargo target dirs) with platform-aware names.
fn loop_exe() -> PathBuf {
    if let Ok(p) = std::env::var("SCARPA_LOOP_EXE") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return p;
        }
    }
    let name = exe_name("scarpa-loop");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(&name));
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join(&name));
            }
        }
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    candidates.push(repo.join("build").join(&name));
    if let Ok(td) = std::env::var("CARGO_TARGET_DIR") {
        candidates.push(PathBuf::from(&td).join("debug").join(&name));
        candidates.push(PathBuf::from(&td).join("release").join(&name));
    }
    candidates.push(repo.join("target").join("debug").join(&name));
    candidates.push(repo.join("target").join("release").join(&name));
    for cand in &candidates {
        if cand.is_file() {
            return cand.clone();
        }
    }
    panic!(
        "scarpa-loop authority missing (looked in {:?}); build it (Windows: scripts\\loop-build.ps1, or cargo xtask build)",
        candidates
    );
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .args(args)
        .env("SCARPA_LOOP_EXE", loop_exe())
        .env_remove("SCARPA_AGENTS_DIR")
        .env_remove("SCARPA_MODEL_DIR")
        .env_remove("SCARPA_SETTINGS_PATH")
        .env_remove("SCARPA_TRANSCRIBE_BIN")
        .env_remove("SCARPA_TRANSCRIBE_MODEL")
        .output()
        .expect("run scarpa-bridge")
}

fn copy_plan(tmp: &Tmp) -> PathBuf {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("plan-schema9.scarpa");
    let plan = tmp.path.join("plan.scarpa");
    std::fs::copy(fixture, &plan).unwrap();
    plan
}

fn closed_port_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}")
}

#[test]
fn help_version_and_usage_exit_codes() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("USAGE:"));
    assert!(text.contains("scarpa-bridge run"));
    assert!(text.contains("scarpa-bridge once"));

    let out = run(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("scarpa-bridge for usage: missing command"));

    let out = run(&["bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown command 'bogus'"));

    let expected_version = format!(
        "scarpa-bridge {} ({})",
        scarpa_bridge::VERSION,
        scarpa_bridge::TARGET
    );
    let out = run(&["version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout)
        .contains(&format!("scarpa-bridge {}", scarpa_bridge::VERSION)));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        expected_version.as_str()
    );
    let out = run(&["--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        expected_version.as_str()
    );
    assert!(scarpa_bridge::VERSION
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false));
    assert!(!scarpa_bridge::TARGET.is_empty());

    let out = run(&["once", "--plan", "p.scarpa", "--agent", "drafter"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--relay-url is required"));

    let out = run(&["run", "--plan", "p", "--agent", "a", "--relay-url", "http://127.0.0.1:1", "--tts", "loud"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--tts expects on, off or auto"));

    let out = run(&["run", "--plan", "p", "--agent", "a", "--relay-url", "http://127.0.0.1:1", "--poll-ms", "0"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--poll-ms must be 1..=60000"));

    let out = run(&["run", "--plan", "p", "--agent", "a", "--relay-url", "ftp://x"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("relay URL must start with http"));

    let out = run(&["run", "--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE:"));
}

#[test]
fn missing_plan_and_unknown_agent_are_typed_exit_1() {
    let tmp = Tmp::new("errors");
    let missing_plan = tmp.path.join("no-such.scarpa");
    let out = run(&[
        "once",
        "--plan",
        missing_plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&format!(
        "scarpa-bridge for {}: Io: plan file",
        missing_plan.display()
    )), "stderr: {err}");

    let plan = copy_plan(&tmp);
    let out = run(&[
        "once",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "no-such-agent",
        "--relay-url",
        "http://127.0.0.1:1",
        "--settings",
        tmp.path.join("missing-settings.json").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("scarpa-bridge for no-such-agent: UnknownAgent:"), "stderr: {err}");
}

#[test]
fn once_against_down_relay_is_typed_error_no_crash() {
    let tmp = Tmp::new("down");
    let plan = copy_plan(&tmp);
    let url = closed_port_url();
    let out = run(&[
        "once",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        &url,
        "--settings",
        tmp.path.join("missing-settings.json").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&format!("scarpa-bridge for {url}: RelayUnavailable:")), "stderr: {err}");
    assert!(err.contains("relay unreachable"), "stderr: {err}");
}

#[test]
fn dry_run_reports_initial_state_and_settings_fallback() {
    let tmp = Tmp::new("dry");
    let plan = copy_plan(&tmp);
    let settings = tmp.path.join("valid-settings.json");
    std::fs::write(
        &settings,
        r#"{"schema":"scarpa.settings/1","speech":{"model_id":"","language":"auto","cleanup_style":"polished","vocabulary_note":""},"voice":{"enabled":false,"engine":"","voice_id":""}}"#,
    )
    .unwrap();
    let out = run(&[
        "run",
        "--dry-run",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
        "--settings",
        settings.to_str().unwrap(),
        "--workspace",
        tmp.path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_slice(&out.stdout).expect("dry-run JSON");
    assert_eq!(v["schema"], "scarpa.bridge.dry-run/1");
    assert_eq!(v["settings_status"], "loaded");
    assert_eq!(v["provider"], "mock");
    assert_eq!(v["speech"], "mock");
    assert_eq!(v["state"]["schema"], "scarpa.phone/1");
    assert_eq!(v["state"]["seq"], 1);
    assert_eq!(v["state"]["plan"]["name"], "ui0-curves-demo");
    assert_eq!(v["state"]["agent"]["id"], "drafter");
    assert_eq!(v["state"]["errors"]["warn"], 0);
    assert_eq!(v["tts_enabled"], true, "auto + mock speech enables MockTts");
    assert!(!v["audit_path"].as_str().unwrap().is_empty());

    // Missing settings file -> defaults + typed warning row, still exit 0.
    let missing = tmp.path.join("no-settings.json");
    let out = run(&[
        "run",
        "--dry-run",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
        "--settings",
        missing.to_str().unwrap(),
        "--workspace",
        tmp.path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["settings_status"], "missing");
    assert_eq!(v["state"]["errors"]["warn"], 1);
    assert_eq!(v["error_rows"][0]["code"], "SettingsFallback");
    assert_eq!(v["state"]["plan"]["active_space"], "model");

    // Corrupt settings file -> defaults + typed warning row, still exit 0.
    let corrupt = tmp.path.join("corrupt.json");
    std::fs::write(&corrupt, "not json").unwrap();
    let out = run(&[
        "run",
        "--dry-run",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
        "--settings",
        corrupt.to_str().unwrap(),
        "--workspace",
        tmp.path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["settings_status"], "corrupt");
    assert_eq!(v["state"]["errors"]["warn"], 1);
    assert!(v["error_rows"][0]["message"].as_str().unwrap().contains("corrupt"));

    // dry-run does not write the audit file.
    assert!(!tmp.path.join(".scarpa-bridge").join("audit.jsonl").exists());
}

#[test]
fn mock_scenario_must_parse_and_match_provider() {
    let tmp = Tmp::new("scenario");
    let plan = copy_plan(&tmp);
    let bad = tmp.path.join("bad-scenario.json");
    std::fs::write(&bad, "{\"turns\": [{\"unknown\": 1}]}").unwrap();
    let out = run(&[
        "run",
        "--dry-run",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
        "--provider",
        "mock",
        "--mock-scenario",
        bad.to_str().unwrap(),
        "--settings",
        tmp.path.join("missing.json").to_str().unwrap(),
        "--workspace",
        tmp.path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("scarpa-bridge for") && err.contains("bad-scenario.json"), "stderr: {err}");

    let out = run(&[
        "run",
        "--plan",
        plan.to_str().unwrap(),
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
        "--provider",
        "openai",
        "--mock-scenario",
        bad.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--mock-scenario can only be used with the mock provider"));
}
