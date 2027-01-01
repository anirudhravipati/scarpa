//! Independent contract tests for `scarpa-bridge`.
//!
//! Self-contained helpers (no shared test module, no added dev-dependencies):
//! pure settings-path/precedence rules, `scarpa.settings/1` parsing/fallback,
//! `scarpa.phone/1` JSON shape/bounds/enums against the relay contract, builder
//! bounds, audit JSONL, CLI usage/help/version/dry-run, and intent handling
//! (approver/audit/duplicate-terminal idempotency) against a lightweight local
//! mock relay control API (no real relay binary or network).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use scarpa_agent::proposals::{
    Proposal, ProposalState as StoreProposalState, ProposedCommand,
};
use scarpa_bridge::audit::{BridgeAudit, AUDIT_SCHEMA};
use scarpa_bridge::settings::{
    load_settings, parse_settings, resolve_models_dir_with, resolve_settings_path_for, Platform,
    Settings, SettingsStatus, MAX_SETTING_FIELD_CHARS, MAX_SETTINGS_FILE_BYTES,
    MAX_VOCABULARY_NOTE_CHARS,
};
use scarpa_bridge::state::{
    build_proposal_cards, build_register, parse_report, truncate_chars, AgentState, AgentStatus,
    Calibration, CameraState, ErrorCounts, PhoneState, PlanSnapshot, PlanState, ProposalCard,
    ProposalStatus, RegisterState, ReportRegister, TranscriptEntry, TranscriptRole, TtsState,
    MAX_AFFECTED_ID_CHARS, MAX_AFFECTED_IDS, MAX_AGENT_FIELD_CHARS, MAX_ERROR_COUNT,
    MAX_INTENT_ID_CHARS, MAX_PLAN_NAME_CHARS, MAX_PLAN_SHEETS, MAX_PROPOSALS,
    MAX_PROPOSAL_SUMMARY_CHARS, MAX_REGISTER_DELTA_CHARS, MAX_REGISTER_ITEM_CHARS,
    MAX_REGISTER_ITEMS, MAX_TRANSCRIPT_CHARS, MAX_TRANSCRIPT_ENTRIES, PHONE_SCHEMA,
};
use scarpa_bridge::{TARGET, VERSION};
use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-bridge-independent-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TestDir { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn exe_name(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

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
        "scarpa-loop authority missing (looked in {:?}); build it first (e.g. cargo xtask build or scripts\\loop-build.ps1)",
        candidates
    );
}

fn bridge_exe() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-bridge")
}

fn base_command(args: &[&str], envs: &[(&str, &str)]) -> Command {
    let mut cmd = Command::new(bridge_exe());
    cmd.args(args);
    cmd.env_remove("SCARPA_LOOP_EXE");
    cmd.env_remove("SCARPA_AGENTS_DIR");
    cmd.env_remove("SCARPA_MODEL_DIR");
    cmd.env_remove("SCARPA_SETTINGS_PATH");
    cmd.env_remove("SCARPA_TRANSCRIBE_BIN");
    cmd.env_remove("SCARPA_TRANSCRIBE_MODEL");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd
}

fn run_bridge(args: &[&str], envs: &[(&str, &str)]) -> Output {
    base_command(args, envs)
        .stdin(Stdio::null())
        .output()
        .expect("run scarpa-bridge")
}

fn run_bridge_timeout(args: &[&str], envs: &[(&str, &str)], timeout: Duration) -> Output {
    let mut cmd = base_command(args, envs);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn scarpa-bridge");
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out_thread = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out_pipe.read_to_end(&mut v);
        v
    });
    let err_thread = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err_pipe.read_to_end(&mut v);
        v
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().expect("try_wait bridge") {
            Some(s) => break s,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("scarpa-bridge did not finish within {timeout:?}");
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Output {
        status,
        stdout,
        stderr,
    }
}

fn env_fn(pairs: Vec<(&'static str, &'static str)>) -> impl Fn(&str) -> Option<String> + Clone {
    move |k| {
        pairs
            .iter()
            .find(|(name, _)| *name == k)
            .map(|(_, v)| v.to_string())
    }
}

// ---------------------------------------------------------------------------
// Settings: platform path rules, parsing, fallback
// ---------------------------------------------------------------------------

#[test]
fn settings_path_precedence_pure_rules() {
    // Windows: APPDATA wins; whitespace is treated as unset; USERPROFILE fallback.
    let win = env_fn(vec![
        ("APPDATA", "C:/Roaming"),
        ("USERPROFILE", "C:/Users/a"),
        ("XDG_CONFIG_HOME", "/xdg"),
    ]);
    assert_eq!(
        Platform::Windows.settings_path(win),
        PathBuf::from("C:/Roaming").join("Scarpa").join("settings.json")
    );
    let win_profile = env_fn(vec![("APPDATA", "   "), ("USERPROFILE", "C:/Users/a")]);
    assert_eq!(
        Platform::Windows.settings_path(win_profile),
        PathBuf::from("C:/Users/a")
            .join("AppData")
            .join("Roaming")
            .join("Scarpa")
            .join("settings.json")
    );
    let win_trim = env_fn(vec![("APPDATA", "  C:/Roaming  ")]);
    assert_eq!(
        Platform::Windows.settings_path(win_trim),
        PathBuf::from("C:/Roaming").join("Scarpa").join("settings.json")
    );
    assert_eq!(
        Platform::Windows.settings_path(env_fn(vec![])),
        PathBuf::from(".scarpa-settings.json")
    );
    assert_eq!(
        Platform::Windows.settings_path(env_fn(vec![
            ("APPDATA", ""),
            ("USERPROFILE", "   "),
            ("HOME", "/home/x"),
        ])),
        PathBuf::from(".scarpa-settings.json")
    );

    // macOS: Application Support under HOME; ignores APPDATA/XDG.
    let mac = env_fn(vec![
        ("HOME", "/Users/ana"),
        ("APPDATA", "C:/Roaming"),
        ("XDG_CONFIG_HOME", "/xdg"),
    ]);
    assert_eq!(
        Platform::MacOs.settings_path(mac),
        PathBuf::from("/Users/ana")
            .join("Library")
            .join("Application Support")
            .join("Scarpa")
            .join("settings.json")
    );
    assert_eq!(
        Platform::MacOs.settings_path(env_fn(vec![
            ("APPDATA", "C:/Roaming"),
            ("XDG_CONFIG_HOME", "/xdg"),
        ])),
        PathBuf::from(".scarpa-settings.json")
    );

    // Linux: XDG_CONFIG_HOME then HOME/.config; ignores APPDATA.
    let linux_xdg = env_fn(vec![
        ("HOME", "/home/a"),
        ("XDG_CONFIG_HOME", "/xdg-config"),
        ("APPDATA", "C:/Roaming"),
    ]);
    assert_eq!(
        Platform::Linux.settings_path(linux_xdg),
        PathBuf::from("/xdg-config")
            .join("scarpa")
            .join("settings.json")
    );
    let linux_home = env_fn(vec![("HOME", "/home/a"), ("XDG_CONFIG_HOME", "  ")]);
    assert_eq!(
        Platform::Linux.settings_path(linux_home),
        PathBuf::from("/home/a")
            .join(".config")
            .join("scarpa")
            .join("settings.json")
    );
    assert_eq!(
        Platform::Linux.settings_path(env_fn(vec![("APPDATA", "C:/Roaming")])),
        PathBuf::from(".scarpa-settings.json")
    );

    // SCARPA_SETTINGS_PATH is authoritative on every platform (trimmed), and an
    // explicit --settings path beats both it and the platform directories.
    for platform in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        let with_override = env_fn(vec![
            ("SCARPA_SETTINGS_PATH", "  /custom/settings.json  "),
            ("APPDATA", "C:/Roaming"),
            ("HOME", "/home/a"),
            ("XDG_CONFIG_HOME", "/xdg"),
        ]);
        assert_eq!(
            platform.settings_path(with_override.clone()),
            PathBuf::from("/custom/settings.json")
        );
        assert_eq!(
            resolve_settings_path_for(platform, None, with_override.clone()),
            PathBuf::from("/custom/settings.json")
        );
        assert_eq!(
            resolve_settings_path_for(
                platform,
                Some(Path::new("/flag/s.json")),
                with_override
            ),
            PathBuf::from("/flag/s.json")
        );
        // Blank SCARPA_SETTINGS_PATH is ignored and falls through to platform rules.
        let blank_override = env_fn(vec![
            ("SCARPA_SETTINGS_PATH", "   "),
            ("HOME", "/home/a"),
        ]);
        assert_eq!(
            platform.settings_path(blank_override),
            platform.settings_path(env_fn(vec![("HOME", "/home/a")]))
        );
    }
}

#[test]
fn settings_parse_accepts_valid_forms_and_boundaries() {
    let full = r#"{
        "schema": "scarpa.settings/1",
        "theme": "dark",
        "future_field": {"nested": [1, 2]},
        "speech": {
            "model_id": "  parakeet-tdt-0.6b-v3  ",
            "language": "English",
            "cleanup_style": "NOTES",
            "vocabulary_note": "soffit, mullion",
            "unknown_speech_key": 5
        },
        "voice": {"enabled": true, "engine": "sapi", "voice_id": "Zira"},
        "models_dir": "  D:/models  "
    }"#;
    let s = parse_settings(full).unwrap();
    assert_eq!(s.speech.model_id, "parakeet-tdt-0.6b-v3");
    assert_eq!(s.speech.language, "en");
    assert_eq!(s.speech.cleanup_style, "notes");
    assert_eq!(s.speech.vocabulary_note, "soffit, mullion");
    assert!(s.voice.enabled);
    assert_eq!(s.voice.engine, "sapi");
    assert_eq!(s.voice.voice_id, "Zira");
    assert_eq!(s.models_dir.as_deref(), Some("D:/models"));

    // Minimal schema-only document uses documented defaults.
    let minimal = parse_settings(r#"{"schema":"scarpa.settings/1"}"#).unwrap();
    assert_eq!(minimal, Settings::default());
    assert_eq!(minimal.speech.language, "auto");
    assert_eq!(minimal.speech.cleanup_style, "polished");
    assert!(!minimal.voice.enabled);
    assert!(minimal.models_dir.is_none());

    // UTF-8 BOM is stripped.
    let bom = format!("\u{feff}{}", r#"{"schema":"scarpa.settings/1"}"#);
    assert_eq!(parse_settings(&bom).unwrap(), Settings::default());

    // Language aliases (case-insensitive/trimmed).
    for (raw, want) in [
        ("auto", "auto"),
        ("AUTO", "auto"),
        ("en", "en"),
        ("English", "en"),
        (" ZH ", "zh"),
        ("Chinese", "zh"),
    ] {
        let s = parse_settings(&format!(
            r#"{{"schema":"scarpa.settings/1","speech":{{"language":"{raw}"}}}}"#
        ))
        .unwrap();
        assert_eq!(s.speech.language, want, "{raw}");
    }

    // Cleanup aliases (case-insensitive, stored lowercase).
    for (raw, want) in [
        ("Polished", "polished"),
        ("CASUAL", "casual"),
        (" notes ", "notes"),
        ("Verbatim", "verbatim"),
    ] {
        let s = parse_settings(&format!(
            r#"{{"schema":"scarpa.settings/1","speech":{{"cleanup_style":"{raw}"}}}}"#
        ))
        .unwrap();
        assert_eq!(s.speech.cleanup_style, want, "{raw}");
    }

    // Vocabulary alias: string or array of terms (trimmed/joined, empties dropped).
    let s = parse_settings(
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary":[" girih ", "", "archivolt", "  "]}}"#,
    )
    .unwrap();
    assert_eq!(s.speech.vocabulary_note, "girih, archivolt");
    let s = parse_settings(
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary":"one, two"}}"#,
    )
    .unwrap();
    assert_eq!(s.speech.vocabulary_note, "one, two");
    // vocabulary_note wins over the alias when both are present.
    let s = parse_settings(
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary_note":"primary","vocabulary":["alias"]}}"#,
    )
    .unwrap();
    assert_eq!(s.speech.vocabulary_note, "primary");

    // models_dir: null and blank mean None; trimmed string kept.
    for raw in [
        r#"{"schema":"scarpa.settings/1","models_dir":null}"#,
        r#"{"schema":"scarpa.settings/1","models_dir":""}"#,
        r#"{"schema":"scarpa.settings/1","models_dir":"   "}"#,
    ] {
        assert!(parse_settings(raw).unwrap().models_dir.is_none(), "{raw}");
    }

    // Boundary lengths are accepted at the cap.
    let at_field_cap = "a".repeat(MAX_SETTING_FIELD_CHARS);
    let doc = json!({
        "schema": "scarpa.settings/1",
        "speech": {
            "model_id": at_field_cap,
            "vocabulary_note": "v".repeat(MAX_VOCABULARY_NOTE_CHARS),
        },
        "voice": {"engine": at_field_cap, "voice_id": at_field_cap},
        "models_dir": at_field_cap,
    });
    let s = parse_settings(&doc.to_string()).unwrap();
    assert_eq!(s.speech.model_id.chars().count(), MAX_SETTING_FIELD_CHARS);
    assert_eq!(
        s.speech.vocabulary_note.chars().count(),
        MAX_VOCABULARY_NOTE_CHARS
    );
    assert_eq!(s.voice.engine.chars().count(), MAX_SETTING_FIELD_CHARS);
    assert_eq!(s.voice.voice_id.chars().count(), MAX_SETTING_FIELD_CHARS);
    assert_eq!(
        s.models_dir.as_deref().unwrap().chars().count(),
        MAX_SETTING_FIELD_CHARS
    );
}

#[test]
fn settings_parse_rejects_malformed_or_oversized_documents_without_panicking() {
    let mut bad: Vec<String> = vec![
        "not json".into(),
        "[]".into(),
        "null".into(),
        r#""str""#.into(),
        "{}".into(),
        r#"{"schema":1}"#.into(),
        r#"{"schema":"scarpa.settings/2"}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":[]}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":"x"}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"model_id":5}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"language":["en"]}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"language":"fr"}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"language":""}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"cleanup_style":5}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"cleanup_style":"loud"}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary_note":1}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary":[1]}}"#.into(),
        r#"{"schema":"scarpa.settings/1","speech":{"vocabulary":{"a":1}}}"#.into(),
        r#"{"schema":"scarpa.settings/1","voice":[]}"#.into(),
        r#"{"schema":"scarpa.settings/1","voice":{"enabled":"yes"}}"#.into(),
        r#"{"schema":"scarpa.settings/1","voice":{"engine":1}}"#.into(),
        r#"{"schema":"scarpa.settings/1","voice":{"voice_id":false}}"#.into(),
        r#"{"schema":"scarpa.settings/1","models_dir":5}"#.into(),
        r#"{"schema":"scarpa.settings/1","models_dir":["x"]}"#.into(),
    ];
    // Over-cap field values.
    bad.push(
        json!({"schema":"scarpa.settings/1","speech":{"model_id":"a".repeat(MAX_SETTING_FIELD_CHARS + 1)}})
            .to_string(),
    );
    bad.push(
        json!({"schema":"scarpa.settings/1","speech":{"vocabulary_note":"v".repeat(MAX_VOCABULARY_NOTE_CHARS + 1)}})
            .to_string(),
    );
    bad.push(
        json!({"schema":"scarpa.settings/1","voice":{"engine":"e".repeat(MAX_SETTING_FIELD_CHARS + 1)}})
            .to_string(),
    );
    bad.push(
        json!({"schema":"scarpa.settings/1","voice":{"voice_id":"v".repeat(MAX_SETTING_FIELD_CHARS + 1)}})
            .to_string(),
    );
    bad.push(
        json!({"schema":"scarpa.settings/1","models_dir":"m".repeat(MAX_SETTING_FIELD_CHARS + 1)})
            .to_string(),
    );
    bad.push(
        json!({"schema":"scarpa.settings/1","speech":{"vocabulary":["v".repeat(MAX_VOCABULARY_NOTE_CHARS + 1)]}})
            .to_string(),
    );
    // Oversized document (even with an unknown padding field) is refused by size.
    for padding in [
        "x".repeat(MAX_SETTINGS_FILE_BYTES + 1),
        "é".repeat(MAX_SETTINGS_FILE_BYTES / 2 + 1),
    ] {
        bad.push(
            json!({"schema":"scarpa.settings/1","padding":padding}).to_string(),
        );
    }
    // Resolve whether the budget is bytes: the ASCII padding case is over 64 KiB;
    // the multi-byte case may be under 64 KiB in encoded length and then parse is
    // allowed (it is only an unknown field), so only require the huge ASCII one fails.
    let huge_ascii = json!({
        "schema": "scarpa.settings/1",
        "padding": "x".repeat(MAX_SETTINGS_FILE_BYTES + 1),
    })
    .to_string();
    assert!(parse_settings(&huge_ascii).is_err());
    for (i, text) in bad.into_iter().enumerate() {
        if text.len() > MAX_SETTINGS_FILE_BYTES {
            assert!(parse_settings(&text).is_err(), "case {i}");
        } else {
            assert!(parse_settings(&text).is_err(), "case {i}: {text}");
        }
    }
    // Non-UTF-8 is handled at the file layer (load_settings), not parse_settings.
}

#[test]
fn settings_load_fallback_for_missing_corrupt_oversized_and_directory() {
    let dir = TestDir::new("settings-load");
    let valid = dir.path.join("valid.json");
    let valid_text = r#"{
        "schema": "scarpa.settings/1",
        "speech": {"model_id": "m1", "language": "zh", "cleanup_style": "casual", "vocabulary_note": "a, b"},
        "voice": {"enabled": true, "engine": "sapi", "voice_id": "v1"},
        "models_dir": "D:/m"
    }"#;
    fs::write(&valid, valid_text).unwrap();
    let loaded = load_settings(&valid);
    assert_eq!(loaded.status, SettingsStatus::Loaded);
    assert!(loaded.status.warning().is_none());
    assert_eq!(loaded.path, valid);
    assert_eq!(loaded.settings, parse_settings(valid_text).unwrap());
    assert_eq!(loaded.settings.speech.model_id, "m1");
    assert_eq!(loaded.settings.speech.language, "zh");
    assert_eq!(loaded.settings.speech.cleanup_style, "casual");
    assert!(loaded.settings.voice.enabled);
    assert_eq!(loaded.settings.models_dir.as_deref(), Some("D:/m"));

    // BOM-prefixed file is accepted.
    let bom_path = dir.path.join("bom.json");
    fs::write(
        &bom_path,
        format!("\u{feff}{}", r#"{"schema":"scarpa.settings/1"}"#),
    )
    .unwrap();
    let loaded = load_settings(&bom_path);
    assert_eq!(loaded.status, SettingsStatus::Loaded);
    assert_eq!(loaded.settings, Settings::default());

    // Missing file -> Missing + defaults + typed warning.
    let missing = load_settings(&dir.path.join("nope.json"));
    assert_eq!(missing.status, SettingsStatus::Missing);
    assert_eq!(missing.settings, Settings::default());
    let warn = missing.status.warning().expect("missing warning");
    assert!(warn.contains("not found"), "{warn}");

    // Corrupt JSON / wrong schema / invalid UTF-8 / directory / oversized file.
    let corrupt = dir.path.join("corrupt.json");
    fs::write(&corrupt, "{not json").unwrap();
    let l = load_settings(&corrupt);
    assert!(matches!(l.status, SettingsStatus::Corrupt(_)), "{:?}", l.status);
    assert_eq!(l.settings, Settings::default());
    assert!(l.status.warning().unwrap().contains("corrupt"));

    let wrong = dir.path.join("wrong.json");
    fs::write(&wrong, r#"{"schema":"scarpa.settings/9"}"#).unwrap();
    let l = load_settings(&wrong);
    assert!(matches!(l.status, SettingsStatus::Corrupt(_)));
    assert_eq!(l.settings, Settings::default());

    let binary = dir.path.join("binary.json");
    fs::write(&binary, [0xffu8, 0xfe, 0x00, 0x80]).unwrap();
    let l = load_settings(&binary);
    assert!(matches!(l.status, SettingsStatus::Corrupt(_)), "{:?}", l.status);
    assert_eq!(l.settings, Settings::default());
    assert!(l.status.warning().unwrap().contains("corrupt"));

    let dir_as_file = dir.path.join("a-directory");
    fs::create_dir_all(&dir_as_file).unwrap();
    let l = load_settings(&dir_as_file);
    assert!(matches!(l.status, SettingsStatus::Corrupt(_)), "{:?}", l.status);
    assert_eq!(l.settings, Settings::default());

    let oversized = dir.path.join("oversized.json");
    // Bigger than the file cap, even though it is not valid JSON.
    fs::write(&oversized, "x".repeat(MAX_SETTINGS_FILE_BYTES + 10)).unwrap();
    let l = load_settings(&oversized);
    assert!(matches!(l.status, SettingsStatus::Corrupt(_)));
    assert_eq!(l.settings, Settings::default());
    let warn = l.status.warning().unwrap();
    assert!(warn.contains("corrupt") && warn.contains("too large"), "{warn}");
}

#[test]
fn models_dir_precedence_is_flag_then_settings_then_env_then_speech_default() {
    let mut settings = Settings::default();
    let env = |k: &str| (k == "SCARPA_MODEL_DIR").then(|| "  /env-models  ".to_string());
    let called = Cell::new(false);
    let default = || {
        called.set(true);
        PathBuf::from("/speech/default-models")
    };
    // Explicit flag wins; default closure not called.
    assert_eq!(
        resolve_models_dir_with(Some(Path::new("/flag-models")), &settings, env, default),
        PathBuf::from("/flag-models")
    );
    assert!(!called.get());

    // Settings models_dir wins over env, trimmed.
    settings.models_dir = Some("  /settings-models  ".into());
    assert_eq!(
        resolve_models_dir_with(None, &settings, env, default),
        PathBuf::from("/settings-models")
    );
    assert!(!called.get());

    // Blank settings field falls through to env.
    settings.models_dir = Some("   ".into());
    assert_eq!(
        resolve_models_dir_with(None, &settings, env, default),
        PathBuf::from("/env-models")
    );
    assert!(!called.get());

    // No env -> speech platform default is consulted.
    let no_env = |_: &str| None;
    assert_eq!(
        resolve_models_dir_with(None, &settings, no_env, default),
        PathBuf::from("/speech/default-models")
    );
    assert!(called.get());

    // Blank env also falls through.
    settings.models_dir = None;
    let blank_env = |k: &str| (k == "SCARPA_MODEL_DIR").then(|| "   ".to_string());
    let called2 = Cell::new(false);
    let default2 = || {
        called2.set(true);
        PathBuf::from("/fallback")
    };
    assert_eq!(
        resolve_models_dir_with(None, &settings, blank_env, default2),
        PathBuf::from("/fallback")
    );
    assert!(called2.get());
}

// ---------------------------------------------------------------------------
// State: JSON shape, enums, validation bounds
// ---------------------------------------------------------------------------

fn base_state() -> PhoneState {
    PhoneState {
        schema: PHONE_SCHEMA.to_string(),
        seq: 1,
        plan: PlanState {
            name: "plan".into(),
            sheets: vec!["A101".into()],
            active_space: "model".into(),
        },
        agent: AgentState {
            id: "drafter".into(),
            name: "Drafter".into(),
            status: AgentStatus::Idle,
        },
        transcript: vec![],
        proposals: vec![],
        register: RegisterState::default(),
        errors: ErrorCounts::default(),
        camera: CameraState::default(),
        tts: TtsState::default(),
    }
}

fn entry(i: usize) -> TranscriptEntry {
    TranscriptEntry {
        id: format!("t-{i}"),
        role: TranscriptRole::User,
        text: "hello".into(),
        at_seq: i as u64,
    }
}

fn card(i: usize) -> ProposalCard {
    ProposalCard {
        id: format!("p-{i}"),
        agent: "drafter".into(),
        summary: "Propose drawing.line.create".into(),
        affected_ids: vec!["e1".into()],
        register_delta: "DERIVED +1".into(),
        state: ProposalStatus::Pending,
        created_seq: i as u64,
    }
}

#[test]
fn phone_state_json_shape_and_enum_values() {
    let mut s = base_state();
    s.seq = 42;
    s.plan.name = "ui0-curves-demo".into();
    s.plan.sheets = vec!["A101 General arrangement".into(), "A102".into()];
    s.plan.active_space = "model".into();
    s.agent = AgentState {
        id: "drafter".into(),
        name: "Drafter".into(),
        status: AgentStatus::Proposing,
    };
    s.transcript = vec![
        TranscriptEntry {
            id: "t-1".into(),
            role: TranscriptRole::User,
            text: "Draw a line".into(),
            at_seq: 3,
        },
        TranscriptEntry {
            id: "t-2".into(),
            role: TranscriptRole::Agent,
            text: "Proposing one line.".into(),
            at_seq: 4,
        },
        TranscriptEntry {
            id: "t-3".into(),
            role: TranscriptRole::System,
            text: "notice".into(),
            at_seq: 5,
        },
    ];
    let mut p2 = card(2);
    p2.state = ProposalStatus::Accepted;
    let mut p3 = card(3);
    p3.state = ProposalStatus::Rejected;
    s.proposals = vec![card(1), p2, p3];
    s.register = RegisterState {
        facts: vec!["FACTS 1".into()],
        derived: vec!["DERIVED 2".into()],
        estimates: vec!["ESTIMATES 3".into()],
        proposed: vec!["PROPOSED 4".into()],
        not_claimed: vec!["semantic labels".into()],
    };
    s.errors = ErrorCounts {
        error: 1,
        warn: 2,
        info: 3,
    };
    s.camera = CameraState {
        sensing: true,
        calibration: Calibration::Known,
        device: "cam-0".into(),
        last_frame_ms: Some(1234),
    };
    s.tts = TtsState {
        speaking: true,
        seq: 9,
    };

    let v = serde_json::to_value(&s).unwrap();
    assert_state_contract(&v);
    assert_eq!(v["seq"], 42);
    assert_eq!(v["plan"]["name"], "ui0-curves-demo");
    assert_eq!(v["plan"]["sheets"].as_array().unwrap().len(), 2);
    assert_eq!(v["agent"]["status"], "proposing");
    assert_eq!(v["transcript"][0]["role"], "user");
    assert_eq!(v["transcript"][1]["role"], "agent");
    assert_eq!(v["transcript"][2]["role"], "system");
    assert_eq!(v["proposals"][0]["state"], "pending");
    assert_eq!(v["proposals"][1]["state"], "accepted");
    assert_eq!(v["proposals"][2]["state"], "rejected");
    assert_eq!(v["errors"], json!({"error": 1, "warn": 2, "info": 3}));
    assert_eq!(v["camera"]["calibration"], "known");
    assert_eq!(v["camera"]["last_frame_ms"], 1234);
    assert_eq!(v["tts"], json!({"speaking": true, "seq": 9}));

    // Defaults serialize explicit fields (camera null last_frame_ms, unclaimed calibration).
    let defaults = serde_json::to_value(base_state()).unwrap();
    assert_state_contract(&defaults);
    assert_eq!(defaults["camera"]["calibration"], "unclaimed");
    assert!(defaults["camera"]["last_frame_ms"].is_null());
    assert_eq!(defaults["tts"], json!({"speaking": false, "seq": 0}));

    // Deserialize roundtrip survives unchanged.
    let back: PhoneState = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back, s);

    // Enum wire strings (relay contract).
    for (variant, text) in [
        (AgentStatus::Idle, "idle"),
        (AgentStatus::Listening, "listening"),
        (AgentStatus::Thinking, "thinking"),
        (AgentStatus::Proposing, "proposing"),
        (AgentStatus::Speaking, "speaking"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(text));
        assert_eq!(variant.as_str(), text);
    }
    for (variant, text) in [
        (TranscriptRole::User, "user"),
        (TranscriptRole::Agent, "agent"),
        (TranscriptRole::System, "system"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(text));
    }
    for (variant, text) in [
        (ProposalStatus::Pending, "pending"),
        (ProposalStatus::Accepted, "accepted"),
        (ProposalStatus::Rejected, "rejected"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(text));
        assert_eq!(variant.as_str(), text);
    }
    for (variant, text) in [
        (Calibration::Known, "known"),
        (Calibration::Unclaimed, "unclaimed"),
    ] {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(text));
    }
}

#[test]
fn phone_state_validation_boundaries() {
    let s = base_state();
    s.validate().unwrap();

    // schema
    let mut x = s.clone();
    x.schema = "scarpa.phone/2".into();
    assert!(x.validate().is_err());

    // plan.name / plan.active_space / plan.sheets
    let mut x = s.clone();
    x.plan.name = "é".repeat(MAX_PLAN_NAME_CHARS);
    x.plan.active_space = "é".repeat(MAX_PLAN_NAME_CHARS);
    x.plan.sheets = vec!["s".repeat(MAX_PLAN_NAME_CHARS); MAX_PLAN_SHEETS];
    x.validate().unwrap();
    let mut x = s.clone();
    x.plan.name = "a".repeat(MAX_PLAN_NAME_CHARS + 1);
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.plan.active_space = "a".repeat(MAX_PLAN_NAME_CHARS + 1);
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.plan.sheets = vec!["s".into(); MAX_PLAN_SHEETS + 1];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.plan.sheets = vec!["s".repeat(MAX_PLAN_NAME_CHARS + 1)];
    assert!(x.validate().is_err());

    // agent id/name
    let mut x = s.clone();
    x.agent.id = "a".repeat(MAX_AGENT_FIELD_CHARS);
    x.agent.name = "a".repeat(MAX_AGENT_FIELD_CHARS);
    x.validate().unwrap();
    let mut x = s.clone();
    x.agent.id = "a".repeat(MAX_AGENT_FIELD_CHARS + 1);
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.agent.name = "a".repeat(MAX_AGENT_FIELD_CHARS + 1);
    assert!(x.validate().is_err());

    // transcript entries / id / text
    let mut x = s.clone();
    x.transcript = (0..MAX_TRANSCRIPT_ENTRIES).map(entry).collect();
    x.transcript[0].id = "i".repeat(96);
    x.transcript[0].text = "é".repeat(MAX_TRANSCRIPT_CHARS);
    x.validate().unwrap();
    let mut x = s.clone();
    x.transcript = (0..MAX_TRANSCRIPT_ENTRIES + 1).map(entry).collect();
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.transcript = vec![TranscriptEntry {
        id: String::new(),
        role: TranscriptRole::User,
        text: "x".into(),
        at_seq: 0,
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.transcript = vec![TranscriptEntry {
        id: "i".repeat(97),
        role: TranscriptRole::User,
        text: "x".into(),
        at_seq: 0,
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.transcript = vec![TranscriptEntry {
        id: "t".into(),
        role: TranscriptRole::Agent,
        text: "t".repeat(MAX_TRANSCRIPT_CHARS + 1),
        at_seq: 0,
    }];
    assert!(x.validate().is_err());

    // proposals count / id / fields
    let mut x = s.clone();
    x.proposals = (0..MAX_PROPOSALS).map(card).collect();
    x.proposals[0].id = "p".repeat(MAX_INTENT_ID_CHARS);
    x.proposals[0].agent = "a".repeat(MAX_AGENT_FIELD_CHARS);
    x.proposals[0].summary = "s".repeat(MAX_PROPOSAL_SUMMARY_CHARS);
    x.proposals[0].register_delta = "d".repeat(MAX_REGISTER_DELTA_CHARS);
    x.proposals[0].affected_ids =
        vec!["e".repeat(MAX_AFFECTED_ID_CHARS); MAX_AFFECTED_IDS];
    x.validate().unwrap();
    let mut x = s.clone();
    x.proposals = (0..MAX_PROPOSALS + 1).map(card).collect();
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        id: String::new(),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        id: "p".repeat(MAX_INTENT_ID_CHARS + 1),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        id: "bad\nid".into(),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        id: "bad\u{7}id".into(),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![card(1), card(1)];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        agent: "a".repeat(MAX_AGENT_FIELD_CHARS + 1),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        summary: "s".repeat(MAX_PROPOSAL_SUMMARY_CHARS + 1),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        register_delta: "d".repeat(MAX_REGISTER_DELTA_CHARS + 1),
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        affected_ids: vec!["e".into(); MAX_AFFECTED_IDS + 1],
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        affected_ids: vec![String::new()],
        ..card(1)
    }];
    assert!(x.validate().is_err());
    let mut x = s.clone();
    x.proposals = vec![ProposalCard {
        affected_ids: vec!["e".repeat(MAX_AFFECTED_ID_CHARS + 1)],
        ..card(1)
    }];
    assert!(x.validate().is_err());

    // register sections: item count, item chars
    for section in ["facts", "derived", "estimates", "proposed", "not_claimed"] {
        let mut x = s.clone();
        let items = vec!["é".repeat(MAX_REGISTER_ITEM_CHARS); MAX_REGISTER_ITEMS];
        match section {
            "facts" => x.register.facts = items,
            "derived" => x.register.derived = items,
            "estimates" => x.register.estimates = items,
            "proposed" => x.register.proposed = items,
            _ => x.register.not_claimed = items,
        }
        x.validate().unwrap();
        let mut x = s.clone();
        let too_many = vec!["x".into(); MAX_REGISTER_ITEMS + 1];
        let too_long = vec!["x".repeat(MAX_REGISTER_ITEM_CHARS + 1)];
        for items in [too_many, too_long] {
            match section {
                "facts" => x.register.facts = items,
                "derived" => x.register.derived = items,
                "estimates" => x.register.estimates = items,
                "proposed" => x.register.proposed = items,
                _ => x.register.not_claimed = items,
            }
            assert!(x.validate().is_err(), "section {section}");
        }
    }

    // error counts max
    let mut x = s.clone();
    x.errors = ErrorCounts {
        error: MAX_ERROR_COUNT,
        warn: MAX_ERROR_COUNT,
        info: MAX_ERROR_COUNT,
    };
    x.validate().unwrap();
    for which in 0..3 {
        let mut x = s.clone();
        x.errors = ErrorCounts {
            error: if which == 0 { MAX_ERROR_COUNT + 1 } else { 0 },
            warn: if which == 1 { MAX_ERROR_COUNT + 1 } else { 0 },
            info: if which == 2 { MAX_ERROR_COUNT + 1 } else { 0 },
        };
        assert!(x.validate().is_err(), "error count {which}");
    }

    // camera.device
    let mut x = s.clone();
    x.camera.device = "d".repeat(MAX_AGENT_FIELD_CHARS);
    x.validate().unwrap();
    let mut x = s.clone();
    x.camera.device = "d".repeat(MAX_AGENT_FIELD_CHARS + 1);
    assert!(x.validate().is_err());
}

/// Independent mirror of the relay `InterfaceState::validate` contract plus exact
/// JSON key checks (no unknown/missing fields, enum strings, bounds).
fn assert_state_contract(v: &Value) {
    fn exact_keys(v: &Value, expected: &[&str], what: &str) {
        let obj = v.as_object().unwrap_or_else(|| panic!("{what} is not an object"));
        let mut got: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
        got.sort_unstable();
        let mut want = expected.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "{what} keys differ");
    }
    fn chars_ok(v: &Value, max: usize, what: &str) {
        let s = v
            .as_str()
            .unwrap_or_else(|| panic!("{what} must be a string, got {v}"));
        assert!(
            s.chars().count() <= max,
            "{what} has {} chars (> {max})",
            s.chars().count()
        );
    }
    exact_keys(
        v,
        &[
            "schema", "seq", "plan", "agent", "transcript", "proposals", "register", "errors",
            "camera", "tts",
        ],
        "state",
    );
    assert_eq!(v["schema"], "scarpa.phone/1");
    let seq = v["seq"].as_u64().expect("seq u64");
    assert!(seq >= 1, "state seq must be positive, got {seq}");

    exact_keys(&v["plan"], &["name", "sheets", "active_space"], "plan");
    chars_ok(&v["plan"]["name"], MAX_PLAN_NAME_CHARS, "plan.name");
    chars_ok(
        &v["plan"]["active_space"],
        MAX_PLAN_NAME_CHARS,
        "plan.active_space",
    );
    let sheets = v["plan"]["sheets"].as_array().expect("sheets array");
    assert!(sheets.len() <= MAX_PLAN_SHEETS);
    for s in sheets {
        chars_ok(s, MAX_PLAN_NAME_CHARS, "plan.sheets item");
    }

    exact_keys(&v["agent"], &["id", "name", "status"], "agent");
    chars_ok(&v["agent"]["id"], MAX_AGENT_FIELD_CHARS, "agent.id");
    chars_ok(&v["agent"]["name"], MAX_AGENT_FIELD_CHARS, "agent.name");
    assert!(
        ["idle", "listening", "thinking", "proposing", "speaking"]
            .contains(&v["agent"]["status"].as_str().expect("status string")),
        "agent.status = {}",
        v["agent"]["status"]
    );

    let transcript = v["transcript"].as_array().expect("transcript array");
    assert!(transcript.len() <= MAX_TRANSCRIPT_ENTRIES);
    for t in transcript {
        exact_keys(t, &["id", "role", "text", "at_seq"], "transcript entry");
        let id = t["id"].as_str().expect("entry id");
        assert!(!id.is_empty() && id.chars().count() <= 96);
        assert!(["user", "agent", "system"].contains(&t["role"].as_str().expect("role")));
        chars_ok(&t["text"], MAX_TRANSCRIPT_CHARS, "transcript text");
        assert!(t["at_seq"].is_u64());
    }

    let proposals = v["proposals"].as_array().expect("proposals array");
    assert!(proposals.len() <= MAX_PROPOSALS);
    let mut seen = HashSet::new();
    for p in proposals {
        exact_keys(
            p,
            &[
                "id",
                "agent",
                "summary",
                "affected_ids",
                "register_delta",
                "state",
                "created_seq",
            ],
            "proposal",
        );
        let id = p["id"].as_str().expect("proposal id");
        assert!(!id.is_empty() && id.chars().count() <= MAX_INTENT_ID_CHARS);
        assert!(!id.chars().any(|c| c.is_control()), "control char in id");
        assert!(seen.insert(id.to_string()), "duplicate proposal id {id}");
        chars_ok(&p["agent"], MAX_AGENT_FIELD_CHARS, "proposal.agent");
        chars_ok(&p["summary"], MAX_PROPOSAL_SUMMARY_CHARS, "proposal.summary");
        chars_ok(
            &p["register_delta"],
            MAX_REGISTER_DELTA_CHARS,
            "proposal.register_delta",
        );
        let affected = p["affected_ids"].as_array().expect("affected_ids");
        assert!(affected.len() <= MAX_AFFECTED_IDS);
        for a in affected {
            let s = a.as_str().expect("affected id string");
            assert!(!s.is_empty() && s.chars().count() <= MAX_AFFECTED_ID_CHARS);
        }
        assert!(["pending", "accepted", "rejected"]
            .contains(&p["state"].as_str().expect("proposal state")));
        assert!(p["created_seq"].is_u64());
    }

    exact_keys(
        &v["register"],
        &["facts", "derived", "estimates", "proposed", "not_claimed"],
        "register",
    );
    for section in ["facts", "derived", "estimates", "proposed", "not_claimed"] {
        let arr = v["register"][section].as_array().expect("register array");
        assert!(arr.len() <= MAX_REGISTER_ITEMS, "register.{section} too long");
        for item in arr {
            chars_ok(item, MAX_REGISTER_ITEM_CHARS, "register item");
        }
    }

    exact_keys(&v["errors"], &["error", "warn", "info"], "errors");
    for k in ["error", "warn", "info"] {
        let n = v["errors"][k].as_u64().expect("error count u64");
        assert!(n <= MAX_ERROR_COUNT as u64, "errors.{k} = {n}");
    }

    exact_keys(
        &v["camera"],
        &["sensing", "calibration", "device", "last_frame_ms"],
        "camera",
    );
    assert!(v["camera"]["sensing"].is_boolean());
    assert!(["known", "unclaimed"].contains(&v["camera"]["calibration"].as_str().expect("calibration")));
    chars_ok(&v["camera"]["device"], MAX_AGENT_FIELD_CHARS, "camera.device");
    assert!(v["camera"]["last_frame_ms"].is_null() || v["camera"]["last_frame_ms"].is_u64());

    exact_keys(&v["tts"], &["speaking", "seq"], "tts");
    assert!(v["tts"]["speaking"].is_boolean());
    assert!(v["tts"]["seq"].is_u64());
}

// ---------------------------------------------------------------------------
// Builders: truncation, proposal cards, register, report parsing
// ---------------------------------------------------------------------------

#[test]
fn truncate_chars_and_builders_respect_bounds_and_ordering() {
    // truncation counts chars, not bytes.
    let samples = ["", "abc", "héllo", "😀😀😀", "aé😀b"];
    for s in samples {
        let chars: Vec<char> = s.chars().collect();
        for max in 0..=chars.len() + 2 {
            let got = truncate_chars(s, max);
            assert!(got.chars().count() <= max);
            assert_eq!(got, chars.iter().take(max).collect::<String>());
            if chars.len() <= max {
                assert_eq!(got, s);
            }
        }
    }

    // parse_report: register counts, derived items and not_claimed.
    let report = "\
plan demo
sheet layout1 entities=0
length_um e1 299885.347
area_um2 e1 5615137450.129
volume_um3 e1 100.0
perimeter_um e1 42.0
intersections 2
intersection e1 e2
intersection e1 e3
intersection e1 e4
register FACTS 2 / DERIVED 6 / ESTIMATES 1 / PROPOSED 0 / not claimed: semantic labels, material properties , code compliance
";
    let reg = parse_report(report);
    assert_eq!(reg.facts_count, 2);
    assert_eq!(reg.derived_count, 6);
    assert_eq!(reg.estimates_count, 1);
    assert_eq!(reg.proposed_count, 0);
    assert_eq!(reg.derived_items.len(), 6);
    assert!(reg.derived_items[0].starts_with("length_um "));
    assert!(reg.derived_items[4].starts_with("intersections 2"));
    assert!(reg.derived_items[5].starts_with("intersection e1 e2"));
    assert_eq!(
        reg.not_claimed,
        vec![
            "semantic labels".to_string(),
            "material properties".to_string(),
            "code compliance".to_string()
        ]
    );
    // Malformed register line falls back to default counts (no panic).
    let empty = parse_report("register garbage\nlength_um e1 1\n");
    assert_eq!(empty.facts_count, 0);
    assert_eq!(empty.derived_count, 0);
    assert_eq!(empty.derived_items.len(), 1);

    // build_proposal_cards: pending first in store order, then decided newest first,
    // capped at MAX_PROPOSALS, every field bounded/truncated.
    let make_proposal = |id: &str,
                         seq: u64,
                         state: StoreProposalState,
                         agent_id: &str,
                         preview: Value,
                         command_name: &str,
                         n_cmds: usize| Proposal {
        id: id.to_string(),
        agent_id: agent_id.to_string(),
        session: "s".to_string(),
        seq,
        created_at: "2027-01-01T00:00:00Z".to_string(),
        actor: format!("agent:{agent_id}"),
        actor_kind: "agent".to_string(),
        plan: "plan.scarpa".to_string(),
        source: "tool".to_string(),
        script: None,
        commands: (0..n_cmds)
            .map(|i| ProposedCommand {
                name: command_name.to_string(),
                version: 1,
                args: json!({"i": i}),
            })
            .collect(),
        preview,
        base_sha256: "sha".to_string(),
        state,
        accepted: None,
        rejected: None,
    };
    let mut proposals = Vec::new();
    let mut seq = 1u64;
    for i in 0..22 {
        proposals.push(make_proposal(
            &format!("p-{i}"),
            seq,
            StoreProposalState::Pending,
            "drafter",
            json!({"affected_ids": ["e1"], "register": "FACTS 0 / DERIVED 11 / ESTIMATES 0 / PROPOSED 1"}),
            "drawing.line.create",
            1,
        ));
        seq += 1;
    }
    for i in 0..11 {
        proposals.push(make_proposal(
            &format!("a-{i}"),
            seq,
            StoreProposalState::Accepted,
            "drafter",
            json!({}),
            "drawing.line.create",
            1,
        ));
        seq += 1;
    }
    for i in 0..12 {
        proposals.push(make_proposal(
            &format!("r-{i}"),
            seq,
            StoreProposalState::Rejected,
            "drafter",
            json!({}),
            "drawing.line.create",
            1,
        ));
        seq += 1;
    }
    assert_eq!(proposals.len(), 45);
    let cards = build_proposal_cards(&proposals, &reg);
    assert_eq!(cards.len(), MAX_PROPOSALS);
    // Pending come first in store order.
    for i in 0..22 {
        assert_eq!(cards[i].id, format!("p-{i}"));
        assert_eq!(cards[i].state, ProposalStatus::Pending);
    }
    // Decided fill the remainder, newest first (store order was a-0..a-10, r-0..r-11).
    let decided: Vec<&ProposalCard> = cards[22..].iter().collect();
    assert_eq!(decided.len(), MAX_PROPOSALS - 22);
    assert_eq!(decided[0].id, "r-11");
    for w in decided.windows(2) {
        assert!(
            w[0].created_seq > w[1].created_seq,
            "decided cards not newest-first: {} ({}) then {} ({})",
            w[0].id,
            w[0].created_seq,
            w[1].id,
            w[1].created_seq
        );
    }
    assert!(decided.iter().all(|c| c.state != ProposalStatus::Pending));

    // Field truncation and preview extraction.
    let long_cmd = "x".repeat(1000);
    let huge = make_proposal(
        &"p".repeat(300),
        999,
        StoreProposalState::Pending,
        &"a".repeat(300),
        json!({
            "affected_ids": (0..50).map(|i| format!("{}-{}", "e".repeat(90), i)).collect::<Vec<_>>(),
            "register": format!("FACTS 0 / DERIVED {} / ESTIMATES 0 / PROPOSED 0", "9".repeat(400)),
        }),
        &long_cmd,
        3,
    );
    let cards = build_proposal_cards(&[huge], &reg);
    assert_eq!(cards.len(), 1);
    let c = &cards[0];
    assert_eq!(c.id.chars().count(), MAX_INTENT_ID_CHARS);
    assert_eq!(c.agent.chars().count(), MAX_AGENT_FIELD_CHARS);
    assert!(c.summary.chars().count() <= MAX_PROPOSAL_SUMMARY_CHARS);
    assert!(c.register_delta.chars().count() <= MAX_REGISTER_DELTA_CHARS);
    assert_eq!(c.affected_ids.len(), MAX_AFFECTED_IDS);
    assert!(c
        .affected_ids
        .iter()
        .all(|s| !s.is_empty() && s.chars().count() <= MAX_AFFECTED_ID_CHARS));
    assert_eq!(c.created_seq, 999);

    // build_register: caps counts at 32 / 200 chars and lists pending proposals.
    let snapshot = PlanSnapshot {
        name: "p".into(),
        sheets: vec![],
        active_space: "model".into(),
        report_register: ReportRegister {
            facts_count: 100,
            derived_count: 12,
            estimates_count: 40,
            proposed_count: 40,
            derived_items: (0..3)
                .map(|i| format!("derived-{i}-{}", "d".repeat(260)))
                .collect(),
            not_claimed: (0..40)
                .map(|i| format!("nc-{i}-{}", "n".repeat(260)))
                .collect(),
        },
    };
    let pending: Vec<ProposalCard> = vec![
        card(1),
        ProposalCard {
            id: "p-2".into(),
            summary: "s".repeat(600),
            ..card(2)
        },
    ];
    let out = build_register(&snapshot, &pending);
    for (name, items) in [
        ("facts", &out.facts),
        ("derived", &out.derived),
        ("estimates", &out.estimates),
        ("proposed", &out.proposed),
        ("not_claimed", &out.not_claimed),
    ] {
        assert!(items.len() <= MAX_REGISTER_ITEMS, "{name} len {}", items.len());
        assert!(
            items.iter().all(|s| s.chars().count() <= MAX_REGISTER_ITEM_CHARS),
            "{name} item too long"
        );
    }
    assert_eq!(out.facts.len(), MAX_REGISTER_ITEMS);
    assert_eq!(out.estimates.len(), MAX_REGISTER_ITEMS);
    assert_eq!(out.not_claimed.len(), MAX_REGISTER_ITEMS);
    assert_eq!(out.derived.len(), 12, "derived padded to reported count");
    assert!(out.derived[0].starts_with("derived-0-"));
    assert_eq!(out.proposed.len(), MAX_REGISTER_ITEMS);
    assert!(out.proposed[0].contains("p-1"));
    assert!(out.proposed[1].starts_with("p-2: "));
    assert!(out.proposed[2..]
        .iter()
        .all(|s| s.contains("proposed entity in plan")));
}

// ---------------------------------------------------------------------------
// Audit JSONL
// ---------------------------------------------------------------------------

fn audit_lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).unwrap_or_else(|e| panic!("bad audit line {l:?}: {e}")))
        .collect()
}

#[test]
fn audit_jsonl_schema_sequence_and_error_handling() {
    let dir = TestDir::new("audit");
    let path = dir.path.join(".scarpa-bridge").join("audit.jsonl");
    let mut a = BridgeAudit::open(&path, true).unwrap();
    assert!(a.include_transcripts());
    assert_eq!(a.path(), path.as_path());
    assert!(!path.exists(), "audit file should be created lazily on first write");
    let mut fields = serde_json::Map::new();
    fields.insert("schema".into(), json!("fake-schema"));
    fields.insert("ts".into(), json!("not-a-time"));
    fields.insert("seq".into(), json!(99));
    fields.insert("event".into(), json!("fake-event"));
    fields.insert("proposal_id".into(), json!("p-1"));
    a.log("intent", fields).unwrap();
    assert!(path.exists());
    let lines = audit_lines(&path);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["schema"], AUDIT_SCHEMA);
    assert_eq!(lines[0]["event"], "intent");
    assert_eq!(lines[0]["seq"], 1);
    assert_eq!(lines[0]["proposal_id"], "p-1");
    let ts = lines[0]["ts"].as_str().unwrap();
    assert_eq!(ts.len(), 20, "timestamp {ts:?}");
    assert!(ts.ends_with('Z') && ts.as_bytes()[10] == b'T');

    // log_json with a non-object body still records schema/ts/seq/event.
    a.log_json("empty", json!([1, 2, 3])).unwrap();
    a.log_json("second", json!({"ok": true})).unwrap();
    let lines = audit_lines(&path);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1]["event"], "empty");
    assert_eq!(lines[1]["seq"], 2);
    assert_eq!(lines[2]["seq"], 3);
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.ends_with('\n'));

    // Reopen continues after the highest existing seq, tolerant of malformed lines.
    drop(a);
    let mut with_junk = raw.clone();
    with_junk.push_str("this is not json\n{\"seq\": 10, \"event\": \"legacy\"}\n");
    fs::write(&path, &with_junk).unwrap();
    let mut b = BridgeAudit::open(&path, false).unwrap();
    assert!(!b.include_transcripts());
    b.log_json("after-reopen", json!({"k": "v"})).unwrap();
    let raw2 = fs::read_to_string(&path).unwrap();
    let last = raw2.lines().last().unwrap();
    let last_v: Value = serde_json::from_str(last).unwrap();
    assert_eq!(last_v["seq"], 11, "seq must continue after max existing seq");
    assert_eq!(last_v["event"], "after-reopen");
    assert_eq!(last_v["schema"], AUDIT_SCHEMA);
    // Existing records (including the malformed legacy line) are preserved intact.
    assert!(raw2.starts_with(&with_junk));

    // Audit path that is a directory is a typed Io error.
    let dir_path = dir.path.join("audit-is-dir");
    fs::create_dir_all(&dir_path).unwrap();
    let err = BridgeAudit::open(&dir_path, false).err().expect("directory audit path must fail");
    assert_eq!(err.code, scarpa_bridge::codes::IO);
    assert!(err.message.contains("directory"), "{}", err.message);
}

// ---------------------------------------------------------------------------
// CLI: help/version/usage, dry-run, corrupt settings fallback
// ---------------------------------------------------------------------------

#[test]
fn cli_help_version_and_usage_errors() {
    // Help variants.
    for args in [
        vec!["--help"],
        vec!["-h"],
        vec!["help"],
        vec!["run", "--help"],
        vec!["once", "--help"],
        vec!["run", "-h"],
    ] {
        let out = run_bridge(&args, &[]);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("USAGE:"), "{args:?}");
        assert!(text.contains("scarpa-bridge run"), "{args:?}");
        assert!(text.contains("scarpa-bridge once"), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    // Version variants: exact `<name> <version> (<target>)` and single-source VERSION.
    let expected = format!("scarpa-bridge {VERSION} ({TARGET})");
    for args in [vec!["--version"], vec!["-V"], vec!["version"]] {
        let out = run_bridge(&args, &[]);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), expected.as_str());
        assert!(out.stderr.is_empty());
    }
    let root_version = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("VERSION");
    if let Ok(v) = fs::read_to_string(&root_version) {
        assert_eq!(VERSION, v.trim(), "bridge version != repo VERSION");
    }
    assert!(!TARGET.is_empty());

    // Usage errors: exit 2, typed stderr, empty stdout.
    let base = [
        "run",
        "--plan",
        "p.scarpa",
        "--agent",
        "drafter",
        "--relay-url",
        "http://127.0.0.1:1",
    ];
    let with = |extra: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = base.iter().map(|s| s.to_string()).collect();
        v.extend(extra.iter().map(|s| s.to_string()));
        v
    };
    let mut cases: Vec<Vec<String>> = vec![
        vec![],
        vec!["bogus".to_string()],
        vec!["run".to_string(), "--plan".to_string()],
        vec!["run".to_string(), "--plan=".to_string()],
        vec![
            "run".to_string(),
            "--plan".to_string(),
            "p".to_string(),
            "--agent".to_string(),
            "a".to_string(),
        ],
        vec![
            "run".to_string(),
            "--plan".to_string(),
            "p".to_string(),
            "--relay-url".to_string(),
            "http://127.0.0.1:1".to_string(),
        ],
        vec!["once".to_string(), "--plan".to_string(), "p".to_string(), "--agent".to_string(), "a".to_string()],
        with(&["--provider", "bogus"]),
        with(&["--speech", "bogus"]),
        with(&["--tts", "bogus"]),
        with(&["--poll-ms", "0"]),
        with(&["--poll-ms", "60001"]),
        with(&["--poll-ms", "abc"]),
        with(&["--max-intents", "-1"]),
        with(&["--max-intents", "x"]),
        with(&["--json-events=1"]),
        with(&["--audit-transcripts=true"]),
        with(&["--dry-run=yes"]),
        with(&["--unknown-flag"]),
        with(&["positional"]),
        with(&["--relay-url", "ftp://example.test"]),
        with(&["--provider", "openai", "--mock-scenario", "s.json"]),
        with(&["--agent"]),
        with(&["--mock-scenario"]),
    ];
    // Relay URL without host.
    let mut bad_url: Vec<String> = base.iter().map(|s| s.to_string()).collect();
    let last = bad_url.len() - 1;
    bad_url[last] = "http://".to_string();
    cases.push(bad_url);
    for args in &cases {
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let out = run_bridge(&refs, &[]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "args {args:?}; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.starts_with("scarpa-bridge for usage:"),
            "args {args:?}: {err}"
        );
        assert!(out.stdout.is_empty(), "args {args:?} wrote stdout");
    }

    // Typed error (exit 1): non-existent plan (checked before loop authority lookup).
    let dir = TestDir::new("cli-missing-plan");
    let missing_plan = dir.path.join("missing.scarpa");
    let out = run_bridge(
        &[
            "once",
            "--plan",
            missing_plan.to_str().unwrap(),
            "--agent",
            "drafter",
            "--relay-url",
            "http://127.0.0.1:1",
        ],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!("scarpa-bridge for {}: Io:", missing_plan.display())),
        "{err}"
    );

    // Typed error (exit 1): unknown agent (needs the loop authority).
    let env = Env::new("cli-unknown-agent");
    let args = [
        "run",
        "--dry-run",
        "--plan",
        env.plan.to_str().unwrap(),
        "--agent",
        "no-such-agent",
        "--relay-url",
        "http://127.0.0.1:1",
        "--settings",
        env.settings.to_str().unwrap(),
        "--workspace",
        env.ws.to_str().unwrap(),
    ];
    let out = run_bridge(&args, &[("SCARPA_LOOP_EXE", loop_exe().to_str().unwrap())]);
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with("scarpa-bridge for no-such-agent: UnknownAgent:"),
        "{err}"
    );
}

#[test]
fn cli_dry_run_settings_fallback_state_shape_and_no_relay_contact() {
    let env = Env::new("cli-dry");
    let loop_str = loop_exe().display().to_string();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", addr);

    let run_dry = |settings: &Path, extra: &[&str]| -> Output {
        let mut args: Vec<String> = vec![
            "run".into(),
            "--dry-run".into(),
            "--plan".into(),
            env.plan.display().to_string(),
            "--agent".into(),
            "drafter".into(),
            "--relay-url".into(),
            url.clone(),
            "--provider".into(),
            "mock".into(),
            "--speech".into(),
            "mock".into(),
            "--tts".into(),
            "off".into(),
            "--settings".into(),
            settings.display().to_string(),
            "--workspace".into(),
            env.ws.display().to_string(),
        ];
        args.extend(extra.iter().map(|s| s.to_string()));
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_bridge(&refs, &[("SCARPA_LOOP_EXE", loop_str.as_str())])
    };

    // Valid settings: loaded, no warnings, JSON summary + valid state shape.
    let out = run_dry(&env.settings, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(&text).expect("dry-run JSON");
    assert_eq!(v["schema"], "scarpa.bridge.dry-run/1");
    assert_eq!(v["settings_status"], "loaded");
    assert_eq!(v["provider"], "mock");
    assert_eq!(v["speech"], "mock");
    assert_eq!(v["tts_enabled"], false);
    assert_eq!(v["approver"], "human:phone");
    assert_eq!(v["agent"]["id"], "drafter");
    assert_eq!(v["error_rows"].as_array().unwrap().len(), 0);
    assert_eq!(v["state"]["schema"], "scarpa.phone/1");
    assert_eq!(v["state"]["seq"], 1);
    assert_eq!(v["state"]["agent"]["id"], "drafter");
    assert_eq!(v["state"]["errors"], json!({"error": 0, "warn": 0, "info": 0}));
    assert_eq!(v["state"]["tts"], json!({"speaking": false, "seq": 0}));
    assert_state_contract(&v["state"]);
    let parsed: PhoneState = serde_json::from_value(v["state"].clone()).expect("state deserializes");
    parsed.validate().unwrap();
    assert!(!env.audit.exists(), "dry-run must not create the audit log");

    // Missing settings -> defaults + typed SettingsFallback warning row, exit 0.
    let missing = env.dir.path.join("missing-settings.json");
    let out = run_dry(&missing, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(v["settings_status"], "missing");
    assert_eq!(v["state"]["errors"]["warn"], 1);
    assert_eq!(v["state"]["errors"]["error"], 0);
    assert_eq!(v["error_rows"][0]["severity"], "warn");
    assert_eq!(v["error_rows"][0]["code"], "SettingsFallback");
    assert!(v["error_rows"][0]["message"]
        .as_str()
        .unwrap()
        .contains("not found"));
    assert_state_contract(&v["state"]);
    let parsed: PhoneState = serde_json::from_value(v["state"].clone()).unwrap();
    parsed.validate().unwrap();

    // Corrupt settings -> defaults + warning row, exit 0.
    let corrupt = env.dir.path.join("corrupt-settings.json");
    fs::write(&corrupt, "{ this is not valid json").unwrap();
    let out = run_dry(&corrupt, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(v["settings_status"], "corrupt");
    assert_eq!(v["state"]["errors"]["warn"], 1);
    assert_eq!(v["error_rows"][0]["code"], "SettingsFallback");
    assert!(v["error_rows"][0]["message"].as_str().unwrap().contains("corrupt"));
    assert_state_contract(&v["state"]);

    // Oversized settings -> corrupt fallback, exit 0.
    let oversized = env.dir.path.join("oversized-settings.json");
    fs::write(&oversized, "x".repeat(MAX_SETTINGS_FILE_BYTES + 32)).unwrap();
    let out = run_dry(&oversized, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(v["settings_status"], "corrupt");
    assert_eq!(v["state"]["errors"]["warn"], 1);

    // Dry-run must never contact the relay URL.
    match listener.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        other => panic!("dry-run contacted the relay listener: {other:?}"),
    }
    assert!(!env.audit.exists());
    let _ = addr;
}

// ---------------------------------------------------------------------------
// Lightweight mock relay + intent handling / approver / audit semantics
// ---------------------------------------------------------------------------

const TEST_TOKEN: &str = "indep-token-0123456789";

struct MockRelay {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<Value>>>,
    states: Arc<Mutex<Vec<Value>>>,
    requests: Arc<Mutex<Vec<CapturedRequest>>>,
    join: Option<thread::JoinHandle<()>>,
}

#[derive(Clone)]
struct CapturedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl MockRelay {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock relay");
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let states: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let requests: Arc<Mutex<Vec<CapturedRequest>>> = Arc::new(Mutex::new(Vec::new()));
        let stop_t = Arc::clone(&stop);
        let events_t = Arc::clone(&events);
        let states_t = Arc::clone(&states);
        let requests_t = Arc::clone(&requests);
        let join = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let events = Arc::clone(&events_t);
                        let states = Arc::clone(&states_t);
                        let requests = Arc::clone(&requests_t);
                        thread::spawn(move || {
                            let _ = mock_handle(stream, events, states, requests);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        MockRelay {
            addr,
            stop,
            events,
            states,
            requests,
            join: Some(join),
        }
    }

    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn set_events(&self, evs: Vec<Value>) {
        let mut q = self.events.lock().unwrap();
        assert!(q.is_empty(), "mock relay event queue not empty before test step");
        *q = evs;
    }

    fn state_count(&self) -> usize {
        self.states.lock().unwrap().len()
    }

    fn states_since(&self, start: usize) -> Vec<Value> {
        self.states.lock().unwrap()[start..].to_vec()
    }

    fn requests(&self) -> Vec<CapturedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for MockRelay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn http_reply(mut stream: TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Status",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn mock_handle(
    mut stream: TcpStream,
    events: Arc<Mutex<Vec<Value>>>,
    states: Arc<Mutex<Vec<Value>>>,
    requests: Arc<Mutex<Vec<CapturedRequest>>>,
) -> std::io::Result<()> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 64 * 1024 {
            break;
        }
    }
    let head_end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(buf.len());
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut headers = HashMap::new();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }
    while buf.len() < head_end + content_len {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[head_end.min(buf.len())..].to_vec();
    requests.lock().unwrap().push(CapturedRequest {
        method: method.clone(),
        path: path.clone(),
        headers,
        body: body.clone(),
    });

    if method == "GET" && path == "/api/status" {
        http_reply(stream, 200, r#"{"sensing":false,"devices":[],"frames":{}}"#);
        return Ok(());
    }
    if method == "GET" && path.starts_with("/api/interface/status") {
        http_reply(stream, 200, r#"{"last_intent_seq":0,"last_state_seq":0}"#);
        return Ok(());
    }
    if method == "POST" && path == "/api/interface/state" {
        match serde_json::from_slice::<Value>(&body) {
            Ok(v) => {
                let seq = v["seq"].as_u64().unwrap_or(1);
                states.lock().unwrap().push(v);
                http_reply(
                    stream,
                    200,
                    &format!(
                        r#"{{"ok":true,"seq":{seq},"duplicate":false,"broadcast":0,"proposal_updates":0}}"#
                    ),
                );
            }
            Err(_) => http_reply(stream, 400, r#"{"ok":false,"message":"bad state json"}"#),
        }
        return Ok(());
    }
    if method == "GET" && path.starts_with("/api/interface/events") {
        let evs = std::mem::take(&mut *events.lock().unwrap());
        http_reply(stream, 200, &serde_json::to_string(&evs).unwrap());
        return Ok(());
    }
    if method == "GET" && path.starts_with("/api/interface/audio") {
        http_reply(
            stream,
            200,
            r#"{"schema":"scarpa.phone.audio/1","utterances":[],"dropped":0,"next_after":0}"#,
        );
        return Ok(());
    }
    if method == "POST" && path == "/api/interface/say" {
        http_reply(
            stream,
            200,
            r#"{"ok":true,"chunks":1,"seqs":[1],"epoch":1,"phones":0,"queued":1,"dropped":0,"speaking":true}"#,
        );
        return Ok(());
    }
    if method == "DELETE" && path == "/api/interface/say" {
        http_reply(stream, 200, r#"{"ok":true}"#);
        return Ok(());
    }
    http_reply(stream, 404, r#"{"ok":false,"message":"not found"}"#);
    Ok(())
}

struct Env {
    dir: TestDir,
    ws: PathBuf,
    plan: PathBuf,
    settings: PathBuf,
    scenario: PathBuf,
    audit: PathBuf,
    agent_audit: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Self {
        let dir = TestDir::new(tag);
        let ws = dir.path.join("workspace");
        fs::create_dir_all(&ws).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("plan-schema9.scarpa");
        let plan = ws.join("plan.scarpa");
        fs::copy(&fixture, &plan).unwrap();
        let settings = dir.path.join("settings.json");
        fs::write(
            &settings,
            r#"{
  "schema": "scarpa.settings/1",
  "theme": "dark",
  "speech": {"model_id": "", "language": "auto", "cleanup_style": "polished", "vocabulary_note": ""},
  "voice": {"enabled": false, "engine": "", "voice_id": ""}
}"#,
        )
        .unwrap();
        let scenario = dir.path.join("scenario.json");
        let scenario_value = json!({
            "schema": "scarpa.agent.mock/1",
            "description": "independent bridge intent test: one line commit proposal",
            "turns": [
                {
                    "text": "Proposing one line.",
                    "tool_calls": [
                        {
                            "name": "drawing_line_create",
                            "args": {
                                "layer": "curves",
                                "a_um": [0, 0],
                                "b_um": [60000, 0],
                                "mode": "commit"
                            }
                        }
                    ]
                },
                {"text": "Queued a pending line proposal.", "tool_calls": []}
            ],
            "final_text": "Done."
        });
        fs::write(&scenario, serde_json::to_vec_pretty(&scenario_value).unwrap()).unwrap();
        let audit = ws.join(".scarpa-bridge").join("audit.jsonl");
        let agent_audit = ws.join(".scarpa-agent").join("audit.jsonl");
        Env {
            dir,
            ws,
            plan,
            settings,
            scenario,
            audit,
            agent_audit,
        }
    }

    fn run_once(
        &self,
        relay: &MockRelay,
        events: Vec<Value>,
        approver: &str,
        extra: &[&str],
    ) -> Output {
        relay.set_events(events);
        let loop_str = loop_exe().display().to_string();
        let mut args: Vec<String> = vec![
            "once".into(),
            "--plan".into(),
            self.plan.display().to_string(),
            "--agent".into(),
            "drafter".into(),
            "--relay-url".into(),
            relay.url(),
            "--relay-token".into(),
            TEST_TOKEN.into(),
            "--provider".into(),
            "mock".into(),
            "--mock-scenario".into(),
            self.scenario.display().to_string(),
            "--speech".into(),
            "mock".into(),
            "--tts".into(),
            "off".into(),
            "--settings".into(),
            self.settings.display().to_string(),
            "--workspace".into(),
            self.ws.display().to_string(),
            "--approver".into(),
            approver.into(),
            "--poll-ms".into(),
            "20".into(),
        ];
        args.extend(extra.iter().map(|s| s.to_string()));
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let out = run_bridge_timeout(
            &refs,
            &[("SCARPA_LOOP_EXE", loop_str.as_str())],
            Duration::from_secs(40),
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "bridge once failed; stdout: {} stderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("panicked"),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }
}

fn find_events<'a>(lines: &'a [Value], event: &str) -> Vec<&'a Value> {
    lines
        .iter()
        .filter(|v| v.get("event").and_then(|e| e.as_str()) == Some(event))
        .collect()
}

fn max_audit_seq(path: &Path) -> u64 {
    audit_lines(path)
        .iter()
        .filter_map(|v| v.get("seq").and_then(|s| s.as_u64()))
        .max()
        .unwrap_or(0)
}

fn verified_final_state(relay: &MockRelay, start: usize) -> Value {
    let states = relay.states_since(start);
    assert!(!states.is_empty(), "bridge published no state");
    let mut prev_seq = 0u64;
    for s in &states {
        assert_state_contract(s);
        let seq = s["seq"].as_u64().unwrap();
        assert!(seq > prev_seq, "published state seq did not increase: {prev_seq} -> {seq}");
        prev_seq = seq;
        let parsed: PhoneState = serde_json::from_value(s.clone()).expect("PhoneState decode");
        parsed.validate().expect("PhoneState::validate");
    }
    let last = states.last().unwrap().clone();
    assert_ne!(last, Value::Null);
    last
}

fn assert_token_header(relay: &MockRelay) {
    let reqs = relay.requests();
    assert!(!reqs.is_empty());
    for r in &reqs {
        assert_eq!(
            r.headers.get("x-scarpa-token").map(String::as_str),
            Some(TEST_TOKEN),
            "request {} {} missing/wrong relay token",
            r.method,
            r.path
        );
    }
    let state_req = reqs
        .iter()
        .find(|r| r.method == "POST" && r.path == "/api/interface/state")
        .expect("state publish request");
    assert_eq!(
        state_req.headers.get("content-type").map(String::as_str),
        Some("application/json")
    );
    assert!(!state_req.body.is_empty(), "state publish body present");
}

#[test]
fn intents_prompt_accept_duplicate_terminal_and_approver_audit() {
    let env = Env::new("intent-accept");
    let relay = MockRelay::new();
    let plan_original = fs::read(&env.plan).unwrap();
    let approver = "human:phone:alice";

    // 1. Prompt: transcript + pending proposal + intent audit (no transcript text by default).
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 1,
            "at_ms": 1000,
            "device_id": "dev-a",
            "device": "phone-a",
            "type": "prompt",
            "text": "Draw a line"
        })],
        approver,
        &[],
    );
    let state = verified_final_state(&relay, start);
    assert_eq!(state["plan"]["name"], "ui0-curves-demo");
    let transcript = state["transcript"].as_array().unwrap();
    assert!(transcript
        .iter()
        .any(|t| t["role"] == "user" && t["text"] == "Draw a line"));
    assert!(transcript.iter().any(|t| t["role"] == "agent"));
    let proposals = state["proposals"].as_array().unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0]["state"], "pending");
    let proposal_id = proposals[0]["id"].as_str().unwrap().to_string();
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(state["errors"]["warn"], 0);
    assert_eq!(state["agent"]["status"], "proposing");
    assert_eq!(fs::read(&env.plan).unwrap(), plan_original, "prompt must not change the plan");
    assert_token_header(&relay);

    let bridge_audit = audit_lines(&env.audit);
    let intents = find_events(&bridge_audit, "intent");
    assert_eq!(intents.len(), 1);
    assert_eq!(intents[0]["kind"], "prompt");
    assert_eq!(intents[0]["intent_seq"], 1);
    assert_eq!(intents[0]["device"], "phone-a");
    assert_eq!(intents[0]["device_id"], "dev-a");
    assert_eq!(intents[0]["text_chars"], "Draw a line".chars().count() as u64);
    assert!(intents[0].get("text").is_none(), "transcript text must be private by default");
    let turns = find_events(&bridge_audit, "agent_turn");
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0]["ok"], true);
    assert!(turns[0]["reply_chars"].as_u64().unwrap() > 0);
    assert!(turns[0].get("reply").is_none());
    assert!(turns[0]["proposal_ids"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == &json!(proposal_id)));
    assert!(find_events(&bridge_audit, "proposal_accept").is_empty());

    // 2. Accept: plan written once, proposal accepted, approver + device audited.
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 2,
            "at_ms": 2000,
            "device_id": "dev-b",
            "device": "phone-b",
            "type": "proposal_accept",
            "id": proposal_id
        })],
        approver,
        &[],
    );
    let state = verified_final_state(&relay, start);
    assert_eq!(state["proposals"][0]["state"], "accepted");
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(state["register"]["proposed"].as_array().unwrap().len(), 0);
    assert_eq!(state["register"]["derived"].as_array().unwrap().len(), 12);
    assert_eq!(state["agent"]["status"], "idle");
    let plan_after_accept = fs::read(&env.plan).unwrap();
    assert_ne!(plan_after_accept, plan_original, "accept must write the plan");
    assert_token_header(&relay);

    let bridge_audit = audit_lines(&env.audit);
    let accepts = find_events(&bridge_audit, "proposal_accept");
    assert_eq!(accepts.len(), 1);
    assert_eq!(accepts[0]["ok"], true);
    assert_eq!(accepts[0]["proposal_id"], proposal_id.as_str());
    assert_eq!(accepts[0]["approver"], approver);
    assert_eq!(accepts[0]["device"], "phone-b");
    let before = accepts[0]["before_sha256"].as_str().unwrap();
    let after = accepts[0]["after_sha256"].as_str().unwrap();
    assert_eq!(before.len(), 64);
    assert_eq!(after.len(), 64);
    assert_ne!(before, after);
    // Agent audit keeps its own record with approver provenance.
    let agent_audit = audit_lines(&env.agent_audit);
    let agent_accepts = find_events(&agent_audit, "proposal_accepted");
    assert_eq!(agent_accepts.len(), 1);
    assert_eq!(agent_accepts[0]["approver"], approver);
    assert_eq!(agent_accepts[0]["proposal_id"], proposal_id.as_str());

    // 3. Duplicate / terminal intents (accept + reject + edit on an accepted proposal)
    // are ignored honestly: plan unchanged, audit records the ignore, no new errors.
    let start = relay.state_count();
    let transcript_before = state["transcript"].as_array().unwrap().len();
    env.run_once(
        &relay,
        vec![
            json!({"seq": 3, "at_ms": 3000, "device_id": "dev-c", "device": "phone-c",
                   "type": "proposal_accept", "id": proposal_id}),
            json!({"seq": 4, "at_ms": 3001, "device_id": "dev-c", "device": "phone-c",
                   "type": "proposal_reject", "id": proposal_id}),
            json!({"seq": 5, "at_ms": 3002, "device_id": "dev-c", "device": "phone-c",
                   "type": "proposal_edit", "id": proposal_id, "text": "change it"}),
        ],
        approver,
        &[],
    );
    let state = verified_final_state(&relay, start);
    assert_eq!(state["proposals"][0]["state"], "accepted");
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(state["errors"]["warn"], 0);
    assert!(
        state["transcript"].as_array().unwrap().is_empty(),
        "ignored duplicates must not add transcript turns (fresh once process had none)"
    );
    let _ = transcript_before;
    assert_eq!(fs::read(&env.plan).unwrap(), plan_after_accept, "plan must change once");
    assert_token_header(&relay);

    let bridge_audit = audit_lines(&env.audit);
    assert_eq!(find_events(&bridge_audit, "proposal_accept").len(), 1);
    assert!(find_events(&bridge_audit, "proposal_reject").is_empty());
    assert!(find_events(&bridge_audit, "proposal_edit").is_empty());
    let ignored = find_events(&bridge_audit, "proposal_duplicate_ignored");
    assert_eq!(ignored.len(), 3);
    let actions: HashSet<&str> = ignored
        .iter()
        .map(|v| v["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, HashSet::from(["accept", "reject", "edit"]));
    for g in &ignored {
        assert_eq!(g["proposal_id"], proposal_id.as_str());
        assert_eq!(g["state"], "accepted");
        assert_eq!(g["device"], "phone-c");
    }
    for g in ignored.iter().filter(|g| g["action"] != "edit") {
        assert_eq!(g["approver"], approver);
    }
    assert_eq!(find_events(&bridge_audit, "proposal_accept").len(), 1);
    // Bridge audit sequence is strictly increasing across process restarts.
    let seqs: Vec<u64> = bridge_audit
        .iter()
        .filter_map(|v| v.get("seq").and_then(|s| s.as_u64()))
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "audit seq not monotonic: {seqs:?}");
    assert_eq!(max_audit_seq(&env.audit), *seqs.last().unwrap());
}

#[test]
fn intents_reject_duplicate_unknown_empty_and_informational_audit() {
    let env = Env::new("intent-reject");
    let relay = MockRelay::new();
    let plan_original = fs::read(&env.plan).unwrap();
    let approver = "human:phone:bob";
    // With --audit-transcripts, transcript text is included deliberately.
    let extra = ["--audit-transcripts"];

    // 1. Prompt creates a pending proposal; audit includes transcript text when opted in.
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 1, "at_ms": 1000, "device_id": "dev-a", "device": "phone-a",
            "type": "prompt", "text": "Draw a line"
        })],
        approver,
        &extra,
    );
    let state = verified_final_state(&relay, start);
    let proposal_id = state["proposals"][0]["id"].as_str().unwrap().to_string();
    let bridge_audit = audit_lines(&env.audit);
    let prompt_intent = find_events(&bridge_audit, "intent")
        .into_iter()
        .find(|v| v["kind"] == "prompt")
        .unwrap();
    assert_eq!(prompt_intent["text"], "Draw a line");
    let turn = find_events(&bridge_audit, "agent_turn")[0];
    assert!(turn["reply"].as_str().unwrap().len() > 0);
    assert!(turn.get("reply_chars").is_none());

    // 2. Reject: plan untouched, proposal rejected, approver + device audited in both logs.
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 2, "at_ms": 2000, "device_id": "dev-r", "device": "phone-r",
            "type": "proposal_reject", "id": proposal_id
        })],
        approver,
        &extra,
    );
    let state = verified_final_state(&relay, start);
    assert_eq!(state["proposals"][0]["state"], "rejected");
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(state["register"]["proposed"].as_array().unwrap().len(), 0);
    assert_eq!(fs::read(&env.plan).unwrap(), plan_original, "reject must not touch the plan");
    let bridge_audit = audit_lines(&env.audit);
    let rejects = find_events(&bridge_audit, "proposal_reject");
    assert_eq!(rejects.len(), 1);
    assert_eq!(rejects[0]["ok"], true);
    assert_eq!(rejects[0]["proposal_id"], proposal_id.as_str());
    assert_eq!(rejects[0]["approver"], approver);
    assert_eq!(rejects[0]["device"], "phone-r");
    assert_eq!(rejects[0]["state"], "rejected");
    let agent_audit = audit_lines(&env.agent_audit);
    let agent_rejects = find_events(&agent_audit, "proposal_rejected");
    assert_eq!(agent_rejects.len(), 1);
    assert_eq!(agent_rejects[0]["approver"], approver);
    assert_eq!(agent_rejects[0]["proposal_id"], proposal_id.as_str());
    assert_eq!(fs::read(&env.plan).unwrap(), plan_original);

    // 3. Terminal duplicates, unknown/empty ids, and informational/unknown intents in one cycle.
    let start = relay.state_count();
    let transcript_before = state["transcript"].as_array().unwrap().len();
    let events = vec![
        json!({"seq": 3, "at_ms": 3000, "device": "phone-x", "type": "proposal_accept", "id": proposal_id}),
        json!({"seq": 4, "at_ms": 3001, "device": "phone-x", "type": "proposal_reject", "id": proposal_id}),
        json!({"seq": 5, "at_ms": 3002, "device": "phone-x", "type": "proposal_edit", "id": proposal_id, "text": "x"}),
        json!({"seq": 6, "at_ms": 3003, "device": "phone-x", "type": "proposal_accept", "id": "p-missing"}),
        json!({"seq": 7, "at_ms": 3004, "device": "phone-x", "type": "proposal_reject", "id": "p-missing2"}),
        json!({"seq": 8, "at_ms": 3005, "device": "phone-x", "type": "proposal_accept", "id": ""}),
        json!({"seq": 9, "at_ms": 3006, "device": "phone-x", "type": "proposal_reject", "id": ""}),
        json!({"seq": 10, "at_ms": 3007, "device": "phone-x", "type": "proposal_edit", "id": ""}),
        json!({"seq": 11, "at_ms": 3008, "device": "phone-x", "type": "voice_start"}),
        json!({"seq": 12, "at_ms": 3009, "device": "phone-x", "type": "voice_stop"}),
        json!({"seq": 13, "at_ms": 3010, "device": "phone-x", "type": "tab", "name": "talk"}),
        json!({"seq": 14, "at_ms": 3011, "device": "phone-x", "type": "camera_start"}),
        json!({"seq": 15, "at_ms": 3012, "device": "phone-x", "type": "camera_stop"}),
        json!({"seq": 16, "at_ms": 3013, "device": "phone-x", "type": "ping"}),
        json!({"seq": 17, "at_ms": 3014, "device": "phone-x", "type": "mystery_kind", "name": "opt"}),
    ];
    env.run_once(&relay, events, approver, &extra);
    let state = verified_final_state(&relay, start);
    assert_eq!(state["proposals"][0]["state"], "rejected");
    assert_eq!(fs::read(&env.plan).unwrap(), plan_original, "duplicates/unknown must not touch plan");
    // 5 errors: accept missing, reject missing, accept empty, reject empty, edit empty.
    assert_eq!(state["errors"]["error"], 5);
    assert_eq!(state["errors"]["warn"], 0);
    assert_eq!(state["agent"]["status"], "idle");
    let transcript = state["transcript"].as_array().unwrap();
    assert!(transcript.len() >= transcript_before + 2);
    assert!(transcript
        .iter()
        .any(|t| t["role"] == "system"
            && t["text"].as_str().unwrap().contains("p-missing could not be accepted")));
    assert!(transcript
        .iter()
        .any(|t| t["role"] == "system"
            && t["text"].as_str().unwrap().contains("p-missing2 could not be rejected")));

    let bridge_audit = audit_lines(&env.audit);
    let ignored = find_events(&bridge_audit, "proposal_duplicate_ignored");
    assert_eq!(ignored.len(), 3);
    for g in &ignored {
        assert_eq!(g["proposal_id"], proposal_id.as_str());
        assert_eq!(g["state"], "rejected");
    }
    let accept_failed = find_events(&bridge_audit, "proposal_accept_failed");
    assert_eq!(accept_failed.len(), 1);
    assert_eq!(accept_failed[0]["proposal_id"], "p-missing");
    assert_eq!(accept_failed[0]["ok"], false);
    assert_eq!(accept_failed[0]["approver"], approver);
    assert_eq!(accept_failed[0]["error"]["code"], "ProposalNotFound");
    let reject_failed = find_events(&bridge_audit, "proposal_reject_failed");
    assert_eq!(reject_failed.len(), 1);
    assert_eq!(reject_failed[0]["proposal_id"], "p-missing2");
    assert_eq!(reject_failed[0]["error"]["code"], "ProposalNotFound");
    // Every one of the 17 events was audited as an intent exactly once.
    let intents = find_events(&bridge_audit, "intent");
    let seqs: Vec<u64> = intents
        .iter()
        .map(|v| v["intent_seq"].as_u64().unwrap())
        .collect();
    assert_eq!(seqs.len(), 17, "intent audit count: {seqs:?}");
    let expected: HashSet<u64> = (1..=17).collect();
    assert_eq!(seqs.iter().copied().collect::<HashSet<u64>>(), expected);
    for (kind, name) in [
        ("voice_start", None),
        ("voice_stop", None),
        ("tab", Some("talk")),
        ("camera_start", None),
        ("camera_stop", None),
        ("ping", None),
        ("mystery_kind", None),
    ] {
        let ev = intents
            .iter()
            .find(|v| v["kind"] == kind)
            .unwrap_or_else(|| panic!("missing audit intent for {kind}"));
        assert_eq!(ev["device"], "phone-x");
        if let Some(n) = name {
            assert_eq!(ev["name"], n, "intent {kind} name");
        }
    }
    // No success decisions were recorded for the rejected proposal duplicates.
    assert!(find_events(&bridge_audit, "proposal_accept").is_empty());
    assert_eq!(find_events(&bridge_audit, "proposal_reject").len(), 1);
    assert!(find_events(&bridge_audit, "proposal_edit").is_empty());
    // Rejected accept/reject failures never leaked transcript text into the audit.
    let failed_intent = intents
        .iter()
        .find(|v| v["kind"] == "proposal_accept" && v["intent_seq"] == 6)
        .unwrap();
    assert!(failed_intent.get("text").is_none());
}

#[test]
fn proposal_edit_records_audit_and_starts_agent_turn() {
    let env = Env::new("intent-edit");
    let relay = MockRelay::new();
    let plan_original = fs::read(&env.plan).unwrap();
    let approver = "human:phone:carol";

    // Prompt creates pending proposal.
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 1, "at_ms": 1000, "device_id": "dev-a", "device": "phone-a",
            "type": "prompt", "text": "Draw a line"
        })],
        approver,
        &[],
    );
    let state = verified_final_state(&relay, start);
    let proposal_id = state["proposals"][0]["id"].as_str().unwrap().to_string();
    let transcript_before = state["transcript"].as_array().unwrap().len();

    // Edit pending proposal with text: records audit, adds user edit turn, runs agent.
    let start = relay.state_count();
    env.run_once(
        &relay,
        vec![json!({
            "seq": 2, "at_ms": 2000, "device_id": "dev-e", "device": "phone-e",
            "type": "proposal_edit", "id": proposal_id, "text": "make it longer"
        })],
        approver,
        &[],
    );
    let state = verified_final_state(&relay, start);
    let transcript = state["transcript"].as_array().unwrap();
    assert!(
        transcript.len() >= 2,
        "edit turn and agent reply expected, got {transcript:?}"
    );
    let _ = transcript_before;
    let edit_turn = transcript
        .iter()
        .find(|t| t["role"] == "user"
            && t["text"].as_str().unwrap_or("").contains("Edit proposal")
            && t["text"].as_str().unwrap().contains("make it longer"))
        .expect("edit user turn");
    assert!(edit_turn["text"].as_str().unwrap().contains(&proposal_id));
    assert!(transcript.iter().any(|t| t["role"] == "agent"
        && t["text"].as_str().unwrap_or("").contains("Queued a pending line proposal")));
    assert!(state["proposals"].as_array().unwrap().len() >= 2);
    assert_eq!(state["errors"]["error"], 0);
    assert_eq!(fs::read(&env.plan).unwrap(), plan_original, "edit must not commit the plan");

    let bridge_audit = audit_lines(&env.audit);
    let edits = find_events(&bridge_audit, "proposal_edit");
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0]["ok"], true);
    assert_eq!(edits[0]["proposal_id"], proposal_id.as_str());
    assert_eq!(edits[0]["device"], "phone-e");
    assert_eq!(edits[0]["approver"], approver);
    assert_eq!(edits[0]["has_text"], true);
    assert_eq!(edits[0]["text_chars"], "make it longer".chars().count() as u64);
    assert!(edits[0].get("text").is_none(), "edit text private by default");
    let edit_intent = find_events(&bridge_audit, "intent")
        .into_iter()
        .find(|v| v["kind"] == "proposal_edit" && v["intent_seq"] == 2)
        .expect("edit intent audit");
    assert_eq!(edit_intent["proposal_id"], proposal_id.as_str());
    assert_eq!(edit_intent["has_text"], true);
    assert_eq!(edit_intent["text_chars"], "make it longer".chars().count() as u64);
    assert!(edit_intent.get("text").is_none());
}

// ---------------------------------------------------------------------------
// Seeded property loops for path rules and state bounds
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

#[test]
fn property_settings_paths_and_state_bounds_hold_for_seeded_inputs() {
    let mut rng = Rng::new(0x5eed_b001);

    // 1. Random environment subsets across all three platforms.
    let keys = [
        "SCARPA_SETTINGS_PATH",
        "APPDATA",
        "USERPROFILE",
        "HOME",
        "XDG_CONFIG_HOME",
    ];
    let values = [
        None,
        Some(""),
        Some("   "),
        Some("/x"),
        Some("C:/Users/a"),
        Some("relative"),
        Some(" /padded/path "),
    ];
    for _ in 0..80 {
        let platform = match rng.below(3) {
            0 => Platform::Windows,
            1 => Platform::MacOs,
            _ => Platform::Linux,
        };
        let mut map: HashMap<&'static str, String> = HashMap::new();
        for k in keys {
            if let Some(v) = rng.pick(&values) {
                map.insert(k, v.to_string());
            }
        }
        let env = |k: &str| map.get(k).cloned();
        // Independent expected rule.
        let expected = if let Some(p) = map
            .get("SCARPA_SETTINGS_PATH")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            PathBuf::from(p)
        } else {
            let non_empty = |name: &str| {
                map.get(name)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            match platform {
                Platform::Windows => {
                    if let Some(a) = non_empty("APPDATA") {
                        PathBuf::from(a).join("Scarpa").join("settings.json")
                    } else if let Some(p) = non_empty("USERPROFILE") {
                        PathBuf::from(p)
                            .join("AppData")
                            .join("Roaming")
                            .join("Scarpa")
                            .join("settings.json")
                    } else {
                        PathBuf::from(".scarpa-settings.json")
                    }
                }
                Platform::MacOs => {
                    if let Some(h) = non_empty("HOME") {
                        PathBuf::from(h)
                            .join("Library")
                            .join("Application Support")
                            .join("Scarpa")
                            .join("settings.json")
                    } else {
                        PathBuf::from(".scarpa-settings.json")
                    }
                }
                Platform::Linux => {
                    if let Some(x) = non_empty("XDG_CONFIG_HOME") {
                        PathBuf::from(x).join("scarpa").join("settings.json")
                    } else if let Some(h) = non_empty("HOME") {
                        PathBuf::from(h)
                            .join(".config")
                            .join("scarpa")
                            .join("settings.json")
                    } else {
                        PathBuf::from(".scarpa-settings.json")
                    }
                }
            }
        };
        assert_eq!(platform.settings_path(env), expected, "map {map:?} platform {platform:?}");
    }

    // 2. Seeded state bound mutations: validate accepts exactly the in-bound states.
    let alphabet = ["a", "é", "😀", "x y", "0", "Z"];
    for _ in 0..120 {
        let mut s = base_state();
        let at_limit = rng.below(2) == 0;
        let piece = |rng: &mut Rng, len: usize| -> String {
            let mut out = String::new();
            while out.chars().count() < len {
                out.push_str(rng.pick(&alphabet));
            }
            out.chars().take(len).collect()
        };
        let which = rng.below(14);
        let expect_ok = match which {
            0 => {
                s.plan.name = piece(&mut rng, if at_limit { MAX_PLAN_NAME_CHARS } else { MAX_PLAN_NAME_CHARS + 1 });
                at_limit
            }
            1 => {
                s.plan.active_space = piece(&mut rng, if at_limit { MAX_PLAN_NAME_CHARS } else { MAX_PLAN_NAME_CHARS + 1 });
                at_limit
            }
            2 => {
                s.agent.id = piece(&mut rng, if at_limit { MAX_AGENT_FIELD_CHARS } else { MAX_AGENT_FIELD_CHARS + 1 });
                at_limit
            }
            3 => {
                s.agent.name = piece(&mut rng, if at_limit { MAX_AGENT_FIELD_CHARS } else { MAX_AGENT_FIELD_CHARS + 1 });
                at_limit
            }
            4 => {
                s.transcript = vec![TranscriptEntry {
                    id: piece(&mut rng, if at_limit { 96 } else { 97 }),
                    role: TranscriptRole::Agent,
                    text: "ok".into(),
                    at_seq: 1,
                }];
                at_limit
            }
            5 => {
                s.transcript = vec![TranscriptEntry {
                    id: "t-1".into(),
                    role: TranscriptRole::System,
                    text: piece(&mut rng, if at_limit { MAX_TRANSCRIPT_CHARS } else { MAX_TRANSCRIPT_CHARS + 1 }),
                    at_seq: 1,
                }];
                at_limit
            }
            6 => {
                let n = if at_limit { MAX_PROPOSALS } else { MAX_PROPOSALS + 1 };
                s.proposals = (0..n).map(card).collect();
                at_limit
            }
            7 => {
                s.proposals = vec![ProposalCard {
                    id: piece(&mut rng, if at_limit { MAX_INTENT_ID_CHARS } else { MAX_INTENT_ID_CHARS + 1 }),
                    ..card(1)
                }];
                at_limit
            }
            8 => {
                s.proposals = vec![ProposalCard {
                    summary: piece(&mut rng, if at_limit { MAX_PROPOSAL_SUMMARY_CHARS } else { MAX_PROPOSAL_SUMMARY_CHARS + 1 }),
                    ..card(1)
                }];
                at_limit
            }
            9 => {
                s.proposals = vec![ProposalCard {
                    register_delta: piece(&mut rng, if at_limit { MAX_REGISTER_DELTA_CHARS } else { MAX_REGISTER_DELTA_CHARS + 1 }),
                    ..card(1)
                }];
                at_limit
            }
            10 => {
                let n = if at_limit { MAX_AFFECTED_IDS } else { MAX_AFFECTED_IDS + 1 };
                s.proposals = vec![ProposalCard {
                    affected_ids: vec!["e1".into(); n],
                    ..card(1)
                }];
                at_limit
            }
            11 => {
                let n = if at_limit { MAX_REGISTER_ITEMS } else { MAX_REGISTER_ITEMS + 1 };
                s.register.facts = vec!["f".into(); n];
                at_limit
            }
            12 => {
                s.register.not_claimed = vec![piece(
                    &mut rng,
                    if at_limit { MAX_REGISTER_ITEM_CHARS } else { MAX_REGISTER_ITEM_CHARS + 1 },
                )];
                at_limit
            }
            _ => {
                s.camera.device = piece(&mut rng, if at_limit { MAX_AGENT_FIELD_CHARS } else { MAX_AGENT_FIELD_CHARS + 1 });
                at_limit
            }
        };
        let result = s.validate();
        assert_eq!(
            result.is_ok(),
            expect_ok,
            "which={which} at_limit={at_limit} result={result:?}"
        );
        // Any in-bound state must serialize to a relay-contract-valid shape and roundtrip.
        if expect_ok {
            let v = serde_json::to_value(&s).unwrap();
            assert_state_contract(&v);
            let back: PhoneState = serde_json::from_value(v).unwrap();
            assert_eq!(back, s);
        }
    }
}
