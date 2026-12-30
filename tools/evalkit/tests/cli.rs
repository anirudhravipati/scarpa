//! End-to-end CLI tests: `evalkit <subcommand> <request.json> <response.json>`
//! and `evalkit --version`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn tmpdir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "evalkit-cli-{}-{}-{}",
        tag,
        std::process::id(),
        n
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_evalkit")
}

#[test]
fn version_flag() {
    let out = Command::new(exe()).arg("--version").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.trim(), format!("evalkit {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn svg_scan_roundtrip_through_files() {
    let dir = tmpdir("svg");
    let svg = dir.join("a.svg");
    fs::write(&svg, "<svg><rect fill=\"#1b222a\" stroke=\"#4B5560\"/></svg>").unwrap();
    let req_path = dir.join("req.json");
    let resp_path = dir.join("resp.json");
    fs::write(
        &req_path,
        serde_json::to_string(&json!({"files": [svg.to_string_lossy()]})).unwrap(),
    )
    .unwrap();
    let out = Command::new(exe())
        .arg("svg-colour-scan")
        .arg(&req_path)
        .arg(&resp_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let resp: Value = serde_json::from_str(&fs::read_to_string(&resp_path).unwrap()).unwrap();
    assert_eq!(resp["fill_colours"], json!(["#1B222A"]));
    assert_eq!(resp["stroke_counts"], json!({"#4B5560": 1}));
}

#[test]
fn error_exit_is_nonzero_and_writes_no_response() {
    let dir = tmpdir("err");
    let req_path = dir.join("req.json");
    let resp_path = dir.join("resp.json");
    fs::write(
        &req_path,
        serde_json::to_string(&json!({"a": "no-such-file.png", "b": "also-missing.png"})).unwrap(),
    )
    .unwrap();
    let out = Command::new(exe())
        .arg("png-diff")
        .arg(&req_path)
        .arg(&resp_path)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.status.code().unwrap_or(-1) != 0);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("evalkit png-diff:"), "stderr: {}", stderr);
    assert!(!resp_path.exists(), "no response file may be written on error");
}

#[test]
fn usage_error_is_nonzero() {
    let out = Command::new(exe()).args(["png-diff"]).output().unwrap();
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(exe()).args(["no-such", "a", "b"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}
