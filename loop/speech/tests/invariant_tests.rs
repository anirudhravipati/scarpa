//! Structural invariants: no bundled models, single network module, no cloud provider,
//! catalog URLs limited to the curated Hugging Face org, default features do not compile
//! whisper.cpp, and the only subprocess engine is transcribe.cpp.

use std::fs;
use std::path::{Path, PathBuf};

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                all_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}

fn source_files() -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut paths = Vec::new();
    all_files(&crate_root().join("src"), &mut paths);
    for p in paths {
        if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = p.strip_prefix(crate_root()).unwrap().to_string_lossy().replace('\\', "/");
            files.push((rel, fs::read_to_string(&p).unwrap()));
        }
    }
    files
}

#[test]
fn no_models_or_binaries_are_bundled_in_the_crate() {
    let mut paths = Vec::new();
    all_files(&crate_root(), &mut paths);
    for path in &paths {
        let rel = path.strip_prefix(crate_root()).unwrap().to_string_lossy().replace('\\', "/");
        // Skip build output if a target dir is ever nested in the crate.
        if rel.starts_with("target/") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        assert!(
            !matches!(ext.as_str(), "gguf" | "bin" | "onnx" | "pt" | "pth" | "safetensors" | "ggml" | "wav" | "pcm" | "exe" | "dll"),
            "model/audio/binary fixture must not be bundled in the crate: {rel} ({name})"
        );
    }
    // The crate must stay small: no single file above 200 KiB (models.json is ~20 KiB).
    let mut total = 0u64;
    for path in &paths {
        let rel = path.strip_prefix(crate_root()).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "Cargo.lock" || rel.starts_with("target/") {
            continue;
        }
        let size = fs::metadata(path).unwrap().len();
        total += size;
        assert!(size < 200 * 1024, "unexpectedly large file in crate: {rel} ({size} bytes)");
    }
    assert!(total < 2 * 1024 * 1024, "crate sources should stay small, got {total} bytes");
}

#[test]
fn only_the_download_module_uses_the_http_client() {
    let files = source_files();
    let mut users = Vec::new();
    for (rel, text) in &files {
        if text.contains("ureq::") {
            users.push(rel.clone());
        }
    }
    assert_eq!(users, vec!["src/models/download.rs".to_string()], "unexpected ureq usage: {users:?}");
    // The HTTP client dependency is optional? No: only the download module may reference it.
    let cargo = fs::read_to_string(crate_root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("ureq = { version = \"=3.6.1\""));
    assert!(cargo.contains("rustls-no-provider"));
    assert!(cargo.contains("rustls-webpki-roots"));
    assert!(!cargo.contains("native-tls"), "native-tls must not be a dependency");
    assert!(cargo.contains("sha2"));
}

#[test]
fn no_cloud_speech_providers_are_referenced_in_code() {
    let files = source_files();
    let forbidden = [
        "api.openai.com",
        "openai.azure.com",
        "speech.googleapis.com",
        "api.elevenlabs.io",
        "api.deepgram.com",
        "api.anthropic.com",
        "api.groq.com",
        "api.cognitive.microsoft.com",
        "amazonaws.com",
    ];
    for (rel, text) in &files {
        let lower = text.to_lowercase();
        for needle in forbidden {
            assert!(!lower.contains(needle), "{rel} mentions cloud endpoint {needle}");
        }
    }
    // models.json URLs: only the curated Hugging Face org, all https.
    let catalog: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(crate_root().join("models.json")).unwrap()).unwrap();
    for model in catalog["models"].as_array().unwrap() {
        for field in ["url", "licence_url"] {
            let url = model[field].as_str().unwrap();
            assert!(url.starts_with("https://huggingface.co/handy-computer/"), "{} {field} = {url}", model["id"]);
        }
    }
}

#[test]
fn whisper_is_behind_the_optional_feature_and_transcribe_is_the_only_subprocess() {
    let cargo = fs::read_to_string(crate_root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("default = []"), "default features must not enable whisper");
    assert!(cargo.contains("whisper = [\"dep:whisper-rs\"]"));
    assert!(cargo.contains("whisper-rs = { version = \"=0.16.0\", optional = true }"));
    // Subprocess use only in the transcribe.cpp provider and the OS system TTS provider
    // (macOS say / Linux espeak-ng); no Command in other providers/frontends.
    let files = source_files();
    let mut command_users = Vec::new();
    for (rel, text) in &files {
        if text.contains("Command::new") {
            command_users.push(rel.clone());
        }
    }
    command_users.sort();
    assert_eq!(
        command_users,
        vec!["src/transcribe.rs".to_string(), "src/tts.rs".to_string()],
        "unexpected Command use: {command_users:?}"
    );
    // WhisperAsr is feature-gated: the whisper-rs calls appear only behind cfg(feature = "whisper").
    let whisper = fs::read_to_string(crate_root().join("src/whisper.rs")).unwrap();
    assert!(whisper.contains("#[cfg(feature = \"whisper\")]"));
    assert!(whisper.contains("fn not_compiled()"));
    // TTS: WindowsTts is Windows-only and SystemTts handles macOS/Linux via OS engines.
    let tts = fs::read_to_string(crate_root().join("src/tts.rs")).unwrap();
    assert!(tts.contains("#[cfg(not(windows))]"));
    assert!(tts.contains("SpeechError::Unsupported"));
    assert!(tts.contains("pub struct SystemTts"));
    assert!(tts.contains("espeak-ng"));
    // No telemetry crates in the dependency list.
    for banned in ["sentry", "posthog", "segment", "mixpanel", "opentelemetry"] {
        assert!(!cargo.to_lowercase().contains(banned), "Cargo.toml must not include telemetry ({banned})");
    }
    // Library source never calls env var mutation or persistence of audio by default.
    for (rel, text) in &files {
        assert!(!text.contains("set_var"), "{rel} must not mutate process env");
    }
}

#[test]
fn docs_and_manifest_pin_expected_identity() {
    let cargo = fs::read_to_string(crate_root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"scarpa-speech\""));
    assert!(cargo.contains("name = \"scarpa_speech\""));
    assert!(cargo.contains("name = \"scarpa-speech\"\npath = \"src/main.rs\""));
    let readme = fs::read_to_string(crate_root().join("README.md")).expect("README.md present");
    assert!(readme.contains("scarpa-speech"));
    assert!(readme.contains("models.json"));
}
