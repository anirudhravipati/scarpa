//! Independent test pod — `scarpa-speech` CLI contract tests used by the UI Preferences
//! surface (docs/paper-loop/speech.md "Model choice + download from Preferences").
//!
//! The UI Preferences internals (`loop/ui/src/prefs.rs`, `shell.rs`) live in a bin-only
//! crate with no library target, so they cannot be imported by an independent test crate.
//! These tests exercise the real compiled `scarpa-speech` binary in a temp models dir and
//! assert the exact JSON shapes/semantics the UI parses (`models list --json`,
//! `models status --json`, `info`/`info --json`, `set-active`, `remove`, `cancel`,
//! manifest errors, SCARPA_MODEL_DIR handling), with bounded runtimes and no downloads.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use scarpa_speech::models::{sha256_file, ModelCatalog, INSTALLED_FILE};
use serde_json::{json, Value};
use tempfile::tempdir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-speech")
}

const CLEARED_ENV: [&str; 9] = [
    "SCARPA_TRANSCRIBE_BIN",
    "SCARPA_TRANSCRIBE_MODEL",
    "SCARPA_TRANSCRIBE_VOCABULARY",
    "SCARPA_TRANSCRIBE_TIMEOUT_MS",
    "SCARPA_WHISPER_MODEL",
    "SCARPA_WHISPER_TIMEOUT_MS",
    "SCARPA_MODEL_DIR",
    "SCARPA_TEST_AUDIO_WAV",
    "SCARPA_SPEECH_EXE",
];

fn run_env(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(bin());
    for key in CLEARED_ENV {
        cmd.env_remove(key);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.args(args).output().expect("run scarpa-speech")
}

fn run(args: &[&str]) -> Output {
    run_env(args, &[])
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn exit_code(o: &Output) -> i32 {
    o.status.code().expect("exit code")
}

fn json_of(o: &Output) -> Value {
    let out = stdout(o);
    serde_json::from_str(&out)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {out:?} stderr={:?}", stderr(o)))
}

fn catalog_filename(id: &str) -> String {
    ModelCatalog::load()
        .unwrap()
        .get(id)
        .unwrap_or_else(|| panic!("catalog missing {id}"))
        .filename
        .clone()
}

fn write_manifest_raw(dir: &Path, text: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(INSTALLED_FILE), text).unwrap();
}

fn seed_manifest(dir: &Path, active: Option<&str>, models: &[(&str, &str, u64, &str)]) {
    let mut map = serde_json::Map::new();
    for (id, file, size, sha) in models {
        map.insert(
            (*id).to_string(),
            json!({
                "id": id,
                "file": file,
                "sha256": sha,
                "size_bytes": size,
                "installed_at": "2027-01-01T00:00:00Z",
                "engine": "transcribe.cpp",
                "name": format!("Fixture {id}"),
                "source_url": "https://huggingface.co/handy-computer/fixture"
            }),
        );
    }
    let doc = json!({
        "schema": "scarpa.models/1",
        "active": active,
        "models": Value::Object(map)
    });
    write_manifest_raw(dir, &serde_json::to_string_pretty(&doc).unwrap());
}

fn sha_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------
// models list --json contract
// ---------------------------------------------------------------------------

#[test]
fn models_list_json_matches_catalog_and_ui_contract() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let catalog = ModelCatalog::load().unwrap();

    let o = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert!(stderr(&o).is_empty(), "stderr must be empty: {:?}", stderr(&o));
    let j = json_of(&o);
    assert!(j.is_object(), "models list JSON must be an object: {j}");
    assert_eq!(j["schema"], "scarpa.models/1");
    assert_eq!(j["models_dir"], dir_str);
    assert_eq!(j["active"], Value::Null);
    assert_eq!(j["disk_used_bytes"], 0);
    assert!(j["catalog_generated"].as_str().is_some_and(|s| !s.is_empty()));
    let models = j["models"].as_array().expect("models array");
    assert_eq!(models.len(), catalog.len(), "catalog entry count");
    assert!(!models.is_empty());

    // Same result through SCARPA_MODEL_DIR (the env var the UI sets), inline --models-dir=,
    // and reversed flag order.
    let env_o = run_env(&["models", "list", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&env_o), 0, "stderr={}", stderr(&env_o));
    assert_eq!(json_of(&env_o), j, "SCARPA_MODEL_DIR must match --models-dir");
    let inline = format!("--models-dir={dir_str}");
    let inline_o = run(&["models", "list", "--json", &inline]);
    assert_eq!(exit_code(&inline_o), 0, "stderr={}", stderr(&inline_o));
    assert_eq!(json_of(&inline_o), j, "inline --models-dir= must work");
    let order_o = run(&["models", "list", "--models-dir", &dir_str, "--json"]);
    assert_eq!(exit_code(&order_o), 0, "stderr={}", stderr(&order_o));
    assert_eq!(json_of(&order_o), j, "flag order must not matter");

    // Every catalog entry is present with all catalog fields + CLI state fields.
    let mut seen = HashSet::new();
    for (idx, entry) in catalog.entries().iter().enumerate() {
        let m = &models[idx];
        assert_eq!(m["id"], entry.id, "order/id mismatch at index {idx}");
        let id = m["id"].as_str().unwrap();
        assert!(seen.insert(id.to_string()), "duplicate model id {id}");
        assert!(!id.is_empty());
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')));

        // Catalog data serialized verbatim.
        assert_eq!(m["name"], entry.name);
        assert_eq!(m["engine"], entry.engine);
        assert_eq!(m["filename"], entry.filename);
        assert_eq!(m["repo"], entry.repo);
        assert_eq!(m["revision"], entry.revision);
        assert_eq!(m["url"], entry.url);
        assert_eq!(m["sha256"], json!(entry.sha256));
        assert_eq!(m["size_bytes"], entry.size_bytes);
        assert_eq!(m["quant"], entry.quant);
        assert_eq!(m["languages"], json!(entry.languages));
        assert_eq!(m["language_note"], entry.language_note);
        assert_eq!(m["streaming"], entry.streaming);
        assert_eq!(m["punctuation"], entry.punctuation);
        assert_eq!(m["itn"], entry.itn);
        assert_eq!(m["speed_note"], entry.speed_note);
        assert_eq!(m["licence"], entry.licence);
        assert_eq!(m["licence_url"], entry.licence_url);
        assert_eq!(m["attribution"], entry.attribution);
        assert_eq!(m["recommended"], entry.recommended);
        assert_eq!(m["recommended_for"], entry.recommended_for);
        assert_eq!(m["notes"], entry.notes);
        assert_eq!(m["verified"], entry.verified);
        assert_eq!(m["verified_at"], entry.verified_at);

        // CLI-added state fields on an empty models dir.
        assert_eq!(m["installed"], false, "{id}");
        assert_eq!(m["file_present"], false, "{id}");
        assert_eq!(m["active"], false, "{id}");
        assert!(m["installed_path"].is_null(), "{id}");
        assert!(m["installed_sha256"].is_null(), "{id}");
        assert!(m["installed_at"].is_null(), "{id}");

        // UI-facing field shapes / validity without trusting the embedded catalog.
        let url = m["url"].as_str().unwrap();
        assert!(url.starts_with("https://huggingface.co/handy-computer/"), "{id}: {url}");
        assert!(!url.contains(char::is_whitespace));
        let sha = m["sha256"].as_str().unwrap();
        assert_eq!(sha.len(), 64, "{id}");
        assert!(sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{id}");
        assert!(m["size_bytes"].as_u64().unwrap() > 0, "{id}");
        assert!(!m["licence"].as_str().unwrap().trim().is_empty(), "{id}");
        assert!(m["attribution"].as_str().unwrap().trim().len() > 0, "{id}");
        assert!(m["licence_url"].as_str().unwrap().starts_with("https://"), "{id}");
        let langs = m["languages"].as_array().unwrap();
        assert!(!langs.is_empty(), "{id}");
        assert!(langs.iter().all(|l| l.as_str().is_some_and(|s| !s.is_empty())), "{id}");
        assert!(m["punctuation"].is_boolean() && m["itn"].is_boolean() && m["streaming"].is_boolean());
        assert!(m["recommended"].is_boolean() && m["verified"].is_boolean());
        // UI parses `punctuation` or falls back to `itn`; both are present booleans.
    }
    assert_eq!(seen.len(), catalog.len());

    // Human list output stays truthful on an empty directory.
    let human = run(&["models", "list", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&human), 0, "stderr={}", stderr(&human));
    let text = stdout(&human);
    assert!(text.contains(&format!("{} models in {}", catalog.len(), dir_str)), "{text}");
    assert!(text.contains("active: none"), "{text}");
    assert!(text.contains("not installed"), "{text}");
    assert!(text.contains("licence:"), "{text}");
    assert!(text.contains("source:"), "{text}");
    assert!(text.contains("verified"), "{text}");
    for entry in catalog.entries() {
        assert!(text.contains(&entry.id), "human list missing {}", entry.id);
    }

    // Nonexistent models dir: read-only commands succeed without creating it.
    let missing = dir.path().join("not-yet-created");
    let missing_str = missing.to_str().unwrap();
    let o = run(&["models", "list", "--json", "--models-dir", missing_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let mj = json_of(&o);
    assert_eq!(mj["models_dir"], missing_str);
    assert_eq!(mj["models"].as_array().unwrap().len(), catalog.len());
    assert!(mj["models"].as_array().unwrap().iter().all(|m| m["installed"] == false));
    assert!(!missing.exists(), "listing must not create the models directory");
}

// ---------------------------------------------------------------------------
// models status --json contract
// ---------------------------------------------------------------------------

#[test]
fn models_status_json_contract_empty_partial_orphans_and_cancel() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let catalog = ModelCatalog::load().unwrap();

    // Empty directory.
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert!(stderr(&o).is_empty());
    let j = json_of(&o);
    assert_eq!(j["schema"], "scarpa.models.status/1");
    assert_eq!(j["models_dir"], dir_str);
    assert_eq!(j["catalog_models"], catalog.len());
    assert_eq!(j["active"], Value::Null);
    assert!(j["active_path"].is_null());
    assert_eq!(j["disk_used_bytes"], 0);
    assert_eq!(j["installed"], json!([]));
    assert_eq!(j["in_progress"], json!([]));
    assert_eq!(j["orphan_files"], json!([]));

    // Same through SCARPA_MODEL_DIR.
    let env_o = run_env(&["models", "status", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&env_o), 0, "stderr={}", stderr(&env_o));
    assert_eq!(json_of(&env_o), j);

    // Nonexistent directory: status is empty and does not create it.
    let missing = dir.path().join("absent");
    let missing_str = missing.to_str().unwrap();
    let o = run(&["models", "status", "--json", "--models-dir", missing_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let mj = json_of(&o);
    assert_eq!(mj["models_dir"], missing_str);
    assert_eq!(mj["active"], Value::Null);
    assert_eq!(mj["disk_used_bytes"], 0);
    assert_eq!(mj["installed"], json!([]));
    assert!(!missing.exists(), "status must not create the models directory");

    // Human empty output.
    let human = run(&["models", "status", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&human), 0, "stderr={}", stderr(&human));
    let text = stdout(&human);
    for needle in [
        &format!("models dir: {dir_str}"),
        "catalog: 10 models; active: none",
        "disk used: 0 bytes",
        "installed: none",
        "in progress: none",
    ] {
        assert!(text.contains(needle), "status output missing {needle:?}: {text}");
    }

    // Partial download + orphan + cancel marker classification.
    let filename = catalog_filename("moonshine-tiny");
    fs::write(dir.path().join(format!("{filename}.part")), b"partial").unwrap();
    fs::write(dir.path().join("stray.gguf"), b"12345").unwrap();
    fs::write(dir.path().join("transient.cancel"), b"x").unwrap();
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let j = json_of(&o);
    assert_eq!(j["in_progress"], json!([{"file": filename, "part_bytes": 7}]));
    assert_eq!(j["orphan_files"], json!([{"file": "stray.gguf", "size_bytes": 5}]));
    assert_eq!(j["disk_used_bytes"], 7 + 5 + 1, "disk usage sums regular files in models dir");
    assert_eq!(j["installed"], json!([]));

    // Cancel requires a .part for a catalog id; it writes the marker and leaves status shape.
    let o = run(&["models", "cancel", "moonshine-tiny", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert!(stdout(&o).contains("cancel requested for moonshine-tiny"));
    assert!(dir.path().join(format!("{filename}.cancel")).is_file());
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    let j = json_of(&o);
    assert_eq!(j["in_progress"], json!([{"file": filename, "part_bytes": 7}]));
    assert_eq!(j["orphan_files"], json!([{"file": "stray.gguf", "size_bytes": 5}]));
    // Human status names the in-progress and orphan files honestly.
    let human = run(&["models", "status", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&human), 0);
    let text = stdout(&human);
    assert!(text.contains(&format!("in progress: {filename}.part (7 bytes)")), "{text}");
    assert!(text.contains("orphan file (not in installed.json): stray.gguf (5 bytes)"), "{text}");

    // Cancel with no .part / unknown id -> typed exit 1, no marker written.
    for (args, needle) in [
        (vec!["models", "cancel", "whisper-small", "--models-dir", &dir_str], "no download is in progress"),
        (vec!["models", "cancel", "no-such-model", "--models-dir", &dir_str], "unknown model id"),
    ] {
        let o = run(&args);
        assert_eq!(exit_code(&o), 1, "args {args:?}");
        let e = stderr(&o);
        assert!(e.starts_with("scarpa-speech for models: "), "stderr={e:?}");
        assert!(e.contains(needle), "stderr={e:?} missing {needle:?}");
        assert!(stdout(&o).is_empty());
    }
}

// ---------------------------------------------------------------------------
// set-active / remove and installed-state shapes
// ---------------------------------------------------------------------------

#[test]
fn models_set_active_remove_and_installed_state_contract() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let id = "moonshine-tiny";
    let filename = catalog_filename(id);
    let content = b"GGUF123";
    fs::write(dir.path().join(&filename), content).unwrap();
    let sha = sha_hex(content);
    let (file_sha, file_len) = sha256_file(&dir.path().join(&filename)).unwrap();
    assert_eq!(file_sha, sha);
    assert_eq!(file_len, content.len() as u64);
    seed_manifest(dir.path(), None, &[(id, &filename, content.len() as u64, &sha)]);
    let installed_path = dir.path().join(&filename).display().to_string();

    // list --json reflects installed + file_present + installed_path/hash/date.
    let o = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let lj = json_of(&o);
    assert_eq!(lj["active"], Value::Null);
    let entry = lj["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .expect("moonshine entry");
    assert_eq!(entry["installed"], true);
    assert_eq!(entry["file_present"], true);
    assert_eq!(entry["active"], false);
    assert_eq!(entry["installed_path"], installed_path);
    assert_eq!(entry["installed_sha256"], sha);
    assert_eq!(entry["installed_at"], "2027-01-01T00:00:00Z");
    for other in lj["models"].as_array().unwrap().iter().filter(|m| m["id"] != id) {
        assert_eq!(other["installed"], false);
        assert_eq!(other["file_present"], false);
        assert_eq!(other["active"], false);
        assert!(other["installed_path"].is_null());
    }

    // status --json installed[] shape with exact field set/types.
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let sj = json_of(&o);
    assert_eq!(sj["active"], Value::Null);
    assert!(sj["active_path"].is_null());
    let installed = sj["installed"].as_array().unwrap();
    assert_eq!(installed.len(), 1);
    let only = &installed[0];
    assert_eq!(only["id"], id);
    assert_eq!(only["file"], filename);
    assert_eq!(only["path"], installed_path);
    assert_eq!(only["sha256"], sha);
    assert_eq!(only["size_bytes"], content.len() as u64);
    assert_eq!(only["installed_at"], "2027-01-01T00:00:00Z");
    assert_eq!(only["engine"], "transcribe.cpp");
    assert_eq!(only["name"], format!("Fixture {id}"));
    assert_eq!(only["source_url"], "https://huggingface.co/handy-computer/fixture");
    assert_eq!(only["active"], false);
    assert_eq!(only["in_catalog"], true);
    assert_eq!(only["file_present"], true);
    assert!(sj["disk_used_bytes"].as_u64().unwrap() >= content.len() as u64);
    assert_eq!(sj["in_progress"], json!([]));
    assert_eq!(sj["orphan_files"], json!([]));

    // set-active selects the installed model and updates both list and status.
    let o = run(&["models", "set-active", id, "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert!(stderr(&o).is_empty());
    let out = stdout(&o);
    assert!(out.contains(&format!("active model: {id} ->")), "stdout={out}");
    assert!(out.contains(&filename));
    let manifest: Value = serde_json::from_str(&fs::read_to_string(dir.path().join(INSTALLED_FILE)).unwrap()).unwrap();
    assert_eq!(manifest["schema"], "scarpa.models/1");
    assert_eq!(manifest["active"], id);
    assert!(manifest["models"][id].is_object());

    let o = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    let lj = json_of(&o);
    assert_eq!(lj["active"], id);
    let entry = lj["models"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(entry["active"], true);
    assert_eq!(entry["installed"], true);
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    let sj = json_of(&o);
    assert_eq!(sj["active"], id);
    assert_eq!(sj["active_path"], installed_path);
    assert_eq!(sj["installed"][0]["active"], true);
    assert_eq!(sj["installed"][0]["in_catalog"], true);

    // Human outputs flag the active row clearly.
    let human_list = run(&["models", "list", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&human_list), 0);
    let text = stdout(&human_list);
    assert!(text.contains(&format!("* {id}")), "{text}");
    assert!(text.contains("ACTIVE"), "{text}");
    let human_status = run(&["models", "status", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&human_status), 0);
    let text = stdout(&human_status);
    assert!(text.contains(&format!("active: {id} ({installed_path})")), "{text}");
    assert!(text.contains("file present"), "{text}");

    // remove clears file, manifest entry, active selection, and any .part/.cancel siblings.
    fs::write(dir.path().join(format!("{filename}.part")), b"x").unwrap();
    fs::write(dir.path().join(format!("{filename}.cancel")), b"x").unwrap();
    let o = run(&["models", "remove", id, "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains(&format!("removed {id} ({filename}, {} bytes)", content.len())), "{out}");
    assert!(out.contains("active model cleared"), "{out}");
    assert!(!dir.path().join(&filename).exists());
    assert!(!dir.path().join(format!("{filename}.part")).exists());
    assert!(!dir.path().join(format!("{filename}.cancel")).exists());
    let manifest: Value = serde_json::from_str(&fs::read_to_string(dir.path().join(INSTALLED_FILE)).unwrap()).unwrap();
    assert_eq!(manifest["active"], Value::Null);
    assert_eq!(manifest["models"], json!({}));
    let lj = json_of(&run(&["models", "list", "--json", "--models-dir", &dir_str]));
    assert_eq!(lj["active"], Value::Null);
    assert!(lj["models"].as_array().unwrap().iter().all(|m| m["installed"] == false && m["active"] == false));
    let sj = json_of(&run(&["models", "status", "--json", "--models-dir", &dir_str]));
    assert_eq!(sj["active"], Value::Null);
    assert_eq!(sj["installed"], json!([]));

    // Typed errors for unknown / not-installed ids.
    for (args, needle) in [
        (vec!["models", "set-active", id, "--models-dir", &dir_str], "not installed"),
        (vec!["models", "remove", id, "--models-dir", &dir_str], "not installed"),
        (vec!["models", "set-active", "no-such-model", "--models-dir", &dir_str], "not installed"),
        (vec!["models", "remove", "no-such-model", "--models-dir", &dir_str], "not installed"),
        (vec!["models", "download", "no-such-model", "--models-dir", &dir_str], "unknown model id"),
    ] {
        let o = run(&args);
        assert_eq!(exit_code(&o), 1, "args {args:?} stdout={}", stdout(&o));
        let e = stderr(&o);
        assert!(e.starts_with("scarpa-speech for models: "), "args {args:?} stderr={e:?}");
        assert!(e.contains(needle), "args {args:?} stderr={e:?} missing {needle:?}");
        assert!(stdout(&o).is_empty());
    }
}

#[test]
fn manifest_missing_file_and_size_mismatch_contracts() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let id = "moonshine-tiny";
    let filename = catalog_filename(id);
    let sha = "a".repeat(64);
    let ghost_path = dir.path().join(&filename).display().to_string();

    // Manifest entry with no file on disk: list reports file_present:false, file ignored.
    seed_manifest(dir.path(), Some(id), &[(id, &filename, 7, &sha)]);
    let o = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let lj = json_of(&o);
    assert_eq!(lj["active"], id);
    let entry = lj["models"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(entry["file_present"], false, "missing file must be flagged");
    assert_eq!(entry["active"], true, "manifest active selection is reported");
    assert_eq!(entry["installed_path"], ghost_path);

    // set-active refuses a missing file typed and leaves the manifest unchanged.
    write_manifest_raw(
        dir.path(),
        &serde_json::to_string(&json!({
            "schema":"scarpa.models/1",
            "active": Value::Null,
            "models": {
                id: {
                    "id": id, "file": filename, "sha256": sha, "size_bytes": 7,
                    "installed_at": "2027-01-01T00:00:00Z", "engine": "transcribe.cpp",
                    "name": "Fixture", "source_url": "https://huggingface.co/handy-computer/fixture"
                }
            }
        }))
        .unwrap(),
    );
    let o = run(&["models", "set-active", id, "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 1);
    let e = stderr(&o);
    assert!(e.starts_with(&format!("scarpa-speech for {ghost_path}: ")), "stderr={e:?}");
    assert!(e.contains("missing"), "stderr={e:?}");
    assert!(stdout(&o).is_empty());
    let manifest: Value = serde_json::from_str(&fs::read_to_string(dir.path().join(INSTALLED_FILE)).unwrap()).unwrap();
    assert_eq!(manifest["active"], Value::Null, "failed set-active must not change active");

    // Size mismatch: list flags file_present:false; set-active refuses typed.
    fs::write(dir.path().join(&filename), b"xy").unwrap(); // 2 bytes, manifest says 7
    let o = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let entry = json_of(&o)["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(entry["file_present"], false, "size mismatch must not count as present");
    let o = run(&["models", "set-active", id, "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 1);
    let e = stderr(&o);
    assert!(e.starts_with(&format!("scarpa-speech for {ghost_path}: ")), "stderr={e:?}");
    assert!(e.contains("7 bytes") || e.contains("not the recorded"), "stderr={e:?}");
    let manifest: Value = serde_json::from_str(&fs::read_to_string(dir.path().join(INSTALLED_FILE)).unwrap()).unwrap();
    assert_eq!(manifest["active"], Value::Null);
}

/// Contract-honesty test: `models status --json` is the machine-readable status command the
/// UI uses (`prefs::models_status`); a valid manifest whose active model file is missing
/// (deleted/out-of-band removal) must still report status (active id + file_present:false)
/// rather than failing the whole command. Currently the CLI resolves `active_path` with
/// `?` and exits 1; see the independent test pod report.
#[test]
fn models_status_json_reports_missing_active_file_without_failing() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let id = "moonshine-tiny";
    let filename = catalog_filename(id);
    let sha = "b".repeat(64);
    seed_manifest(dir.path(), Some(id), &[(id, &filename, 7, &sha)]);
    // Deliberately do not create the model file.

    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(
        exit_code(&o),
        0,
        "models status --json must stay machine-readable with a missing active file; stderr={:?}",
        stderr(&o)
    );
    let j = json_of(&o);
    assert_eq!(j["active"], id, "manifest active id must be reported");
    let installed = j["installed"].as_array().expect("installed array");
    let entry = installed.iter().find(|m| m["id"] == id).expect("installed entry");
    assert_eq!(entry["file_present"], false, "missing file must be reported honestly");
    assert_eq!(entry["active"], true);
    // active_path may be null or the missing path, but must not make status fatal.
    assert!(j["active_path"].is_null() || j["active_path"] == ghost_path_json(dir.path(), &filename));

    let human = run(&["models", "status", "--models-dir", &dir_str]);
    assert_eq!(
        exit_code(&human),
        0,
        "human models status should report the missing file, not abort; stderr={:?}",
        stderr(&human)
    );
    let text = stdout(&human);
    assert!(text.contains("MISSING/size mismatch") || text.contains("missing"), "stdout={text}");
}

fn ghost_path_json(dir: &Path, filename: &str) -> Value {
    json!(dir.join(filename).display().to_string())
}

// ---------------------------------------------------------------------------
// info / info --json contract (voice + TTS availability)
// ---------------------------------------------------------------------------

#[test]
fn info_human_and_json_contract_for_ui_voice_and_tts_availability() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();
    let catalog = ModelCatalog::load().unwrap();

    // Human info: the UI parses the `tts providers:` block and voice lines.
    let o = run_env(&["info"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert!(stderr(&o).is_empty());
    let text = stdout(&o);
    assert!(
        text.contains(&format!("scarpa-speech {}", scarpa_speech::VERSION)),
        "{text}"
    );
    assert!(text.contains("asr providers:"), "{text}");
    assert!(text.contains("transcribe.cpp: not configured"), "{text}");
    assert!(text.contains("whisper:"), "{text}");
    assert!(text.contains("tts providers:"), "{text}");
    assert!(text.contains("  mock: available"), "{text}");
    assert!(text.contains("models:"), "{text}");
    assert!(text.contains(&format!("  dir: {dir_str}")), "{text}");
    assert!(text.contains(&format!("catalog: {} models", catalog.len())), "{text}");
    assert!(text.contains("installed: 0, active: none"), "{text}");
    // UI parser contract: TTS block lines are indented and voice entries start "* " or "- ".
    let mut in_tts = false;
    let mut tts_lines = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("tts providers:") {
            in_tts = true;
            tts_lines.push(l.to_string());
            continue;
        }
        if in_tts {
            if l.is_empty() || (!line.starts_with(' ') && !line.starts_with('\t')) {
                break;
            }
            tts_lines.push(l.to_string());
        }
    }
    assert!(tts_lines.iter().any(|l| l.starts_with("windows:")), "tts block: {tts_lines:?}");
    if cfg!(windows) {
        let win = tts_lines.iter().find(|l| l.starts_with("windows:")).unwrap();
        assert!(win.contains("available") && win.contains("SAPI/OneCore"), "{win}");
        assert!(tts_lines.iter().any(|l| l.starts_with("windows voices (")), "{tts_lines:?}");
        let voice_lines: Vec<&String> = tts_lines.iter().filter(|l| l.starts_with("* ") || l.starts_with("- ")).collect();
        assert!(!voice_lines.is_empty(), "expected Windows voices: {tts_lines:?}");
        assert!(voice_lines.iter().any(|l| l.contains("[default]")), "{voice_lines:?}");
    } else {
        let win = tts_lines.iter().find(|l| l.starts_with("windows:")).unwrap();
        assert!(win.contains("unavailable"), "{win}");
    }

    // info --json shape (schema, providers, voices, models, caps, timeouts).
    let o = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let j = json_of(&o);
    assert_eq!(j["schema"], "scarpa.speech.info/1");
    assert_eq!(j["version"], scarpa_speech::VERSION);
    assert_eq!(j["platform"]["os"], std::env::consts::OS);
    assert!(j["platform"]["arch"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(j["asr"]["transcribe_cpp"]["configured"], false);
    assert_eq!(j["asr"]["transcribe_cpp"]["bin_env"], "SCARPA_TRANSCRIBE_BIN");
    assert_eq!(j["asr"]["transcribe_cpp"]["model_env"], "SCARPA_TRANSCRIBE_MODEL");
    assert!(j["asr"]["transcribe_cpp"]["bin"].is_null());
    assert!(j["asr"]["transcribe_cpp"]["bin_found"].is_null());
    assert_eq!(j["asr"]["whisper"]["compiled"], cfg!(feature = "whisper"));
    assert_eq!(j["asr"]["whisper"]["model_env"], "SCARPA_WHISPER_MODEL");
    assert_eq!(j["asr"]["mock"]["available"], true);
    assert_eq!(j["tts"]["mock"]["available"], true);

    let win = j["tts"]["windows"].as_object().expect("tts.windows object");
    assert_eq!(win["platform_supported"], cfg!(windows));
    assert!(win["available"].is_boolean());
    let voices = win["voices"].as_array().expect("voices array");
    if cfg!(windows) {
        assert_eq!(win["platform_supported"], true);
        assert_eq!(win["available"], true, "Windows TTS should report available: {win:?}");
        assert!(win["error"].is_null(), "error should be null when available: {win:?}");
        assert!(!voices.is_empty(), "Windows voice list must not be empty");
        assert!(voices.iter().any(|v| v["is_default"] == true), "expected a default voice: {voices:?}");
        let default = &win["default_voice"];
        assert!(default.is_object(), "default_voice must be an object: {default}");
        assert!(default["display_name"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(default["is_default"], true);
        for v in voices {
            assert!(v["id"].as_str().is_some_and(|s| !s.is_empty()), "{v}");
            assert!(v["display_name"].as_str().is_some_and(|s| !s.is_empty()), "{v}");
            assert!(v["language"].is_string(), "{v}");
            assert!(v["gender"].is_string(), "{v}");
            assert!(v["is_default"].is_boolean(), "{v}");
        }
    } else {
        assert_eq!(win["available"], false);
        assert!(win["error"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(win["default_voice"].is_null());
    }

    assert_eq!(j["models"]["dir"], dir_str, "SCARPA_MODEL_DIR must be honoured by info");
    assert_eq!(j["models"]["catalog_count"], catalog.len());
    assert!(j["models"]["catalog_generated"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(j["models"]["catalog_error"].is_null());
    assert_eq!(j["models"]["installed_count"], 0);
    assert!(j["models"]["active"].is_null());
    assert_eq!(j["models"]["disk_used_bytes"], 0);
    assert!(j["models"]["manifest_error"].is_null());
    assert_eq!(j["caps"]["target_sample_rate"], 16_000);
    assert_eq!(j["caps"]["max_ptt_seconds"], 60);
    assert_eq!(j["caps"]["max_reply_audio_bytes"], 2_097_152);
    assert_eq!(j["caps"]["max_scv1_payload_bytes"], 1_048_576);
    assert_eq!(j["caps"]["max_tts_chunk_bytes"], 262_144);
    assert_eq!(j["caps"]["default_tts_chunk_samples"], 3200);
    assert_eq!(j["timeouts"]["transcribe_ms"], 120_000);
    assert_eq!(j["timeouts"]["whisper_ms"], 120_000);
    assert_eq!(j["timeouts"]["tts_ms"], 30_000);
    assert_eq!(j["timeouts"]["download_response_ms"], 30_000);
    assert_eq!(j["timeouts"]["download_idle_ms"], 30_000);
    assert_eq!(j["timeouts"]["download_poll_ms"], 200);

    // Installed + active model is reflected in info --json and human output.
    let id = "moonshine-tiny";
    let filename = catalog_filename(id);
    let content = b"GGUF123";
    fs::write(dir.path().join(&filename), content).unwrap();
    let sha = sha_hex(content);
    seed_manifest(dir.path(), Some(id), &[(id, &filename, content.len() as u64, &sha)]);
    let o = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let j2 = json_of(&o);
    assert_eq!(j2["models"]["installed_count"], 1);
    assert_eq!(j2["models"]["active"], id);
    assert!(j2["models"]["disk_used_bytes"].as_u64().unwrap() >= content.len() as u64);
    assert!(j2["models"]["manifest_error"].is_null());
    let human = run_env(&["info"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&human), 0);
    let text = stdout(&human);
    assert!(
        text.contains(&format!("installed: 1, active: {id}, disk used:")),
        "human info missing installed/active line: {text}"
    );

    // Configured transcribe.cpp env with an existing bin and missing model is reported honestly.
    let fake_bin = dir.path().join("transcribe-cli.exe");
    fs::write(&fake_bin, b"x").unwrap();
    let fake_model = dir.path().join("missing.gguf");
    let bin_str = fake_bin.to_str().unwrap();
    let model_str = fake_model.to_str().unwrap();
    let o = run_env(
        &["info", "--json"],
        &[
            ("SCARPA_TRANSCRIBE_BIN", bin_str),
            ("SCARPA_TRANSCRIBE_MODEL", model_str),
            ("SCARPA_MODEL_DIR", &dir_str),
        ],
    );
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    let j3 = json_of(&o);
    assert_eq!(j3["asr"]["transcribe_cpp"]["configured"], true);
    assert_eq!(j3["asr"]["transcribe_cpp"]["bin"], bin_str);
    assert_eq!(j3["asr"]["transcribe_cpp"]["bin_found"], true);
    assert_eq!(j3["asr"]["transcribe_cpp"]["model"], model_str);
    assert_eq!(j3["asr"]["transcribe_cpp"]["model_found"], false);
}

// ---------------------------------------------------------------------------
// Manifest corruption / schema errors and determinism
// ---------------------------------------------------------------------------

#[test]
fn manifest_errors_are_typed_for_list_status_info_and_determinism() {
    let dir = tempdir().unwrap();
    let dir_str = dir.path().to_str().unwrap().to_string();

    // Determinism and read-only behavior: repeated JSON outputs are byte-identical and no
    // files are created in an empty models directory.
    let o1 = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    let o2 = run(&["models", "list", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o1), 0);
    assert_eq!(stdout(&o1), stdout(&o2), "models list --json must be deterministic");
    let s1 = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    let s2 = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(stdout(&s1), stdout(&s2), "models status --json must be deterministic");
    let i1 = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    let i2 = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&i1), 0);
    assert_eq!(stdout(&i1), stdout(&i2), "info --json must be deterministic");
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        0,
        "read-only commands must not write into the models directory"
    );

    // Corrupt manifest -> typed error naming installed.json for list, status and info.
    write_manifest_raw(dir.path(), "{broken");
    for args in [
        vec!["models", "list", "--json", "--models-dir", &dir_str],
        vec!["models", "status", "--json", "--models-dir", &dir_str],
        vec!["models", "status", "--models-dir", &dir_str],
    ] {
        let o = run(&args);
        assert_eq!(exit_code(&o), 1, "args {args:?}");
        let e = stderr(&o);
        assert!(e.starts_with(&format!("scarpa-speech for {}", dir.path().join(INSTALLED_FILE).display())), "args {args:?} stderr={e:?}");
        assert!(e.contains("installed manifest is corrupt"), "args {args:?} stderr={e:?}");
        assert!(stdout(&o).is_empty(), "errors must not write stdout");
    }
    // info --json reports manifest_error instead of failing.
    let o = run_env(&["info", "--json"], &[("SCARPA_MODEL_DIR", &dir_str)]);
    assert_eq!(exit_code(&o), 0, "info should stay available with a corrupt manifest");
    let j = json_of(&o);
    assert!(j["models"]["manifest_error"].as_str().is_some_and(|s| s.contains("corrupt")));
    assert_eq!(j["models"]["installed_count"], 0);
    assert!(j["models"]["active"].is_null());

    // Wrong manifest schema -> typed unsupported schema error.
    write_manifest_raw(dir.path(), &json!({"schema": "scarpa.models/99", "active": null, "models": {}}).to_string());
    for args in [
        vec!["models", "list", "--json", "--models-dir", &dir_str],
        vec!["models", "status", "--json", "--models-dir", &dir_str],
    ] {
        let o = run(&args);
        assert_eq!(exit_code(&o), 1, "args {args:?}");
        let e = stderr(&o);
        assert!(e.contains("installed.json"), "args {args:?} stderr={e:?}");
        assert!(e.contains("unsupported manifest schema"), "args {args:?} stderr={e:?}");
    }

    // Removing the bad manifest restores success.
    fs::remove_file(dir.path().join(INSTALLED_FILE)).unwrap();
    let o = run(&["models", "status", "--json", "--models-dir", &dir_str]);
    assert_eq!(exit_code(&o), 0, "stderr={}", stderr(&o));
    assert_eq!(json_of(&o)["installed"], json!([]));
}
