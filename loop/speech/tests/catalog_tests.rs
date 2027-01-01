//! Embedded model catalog tests: parses, unique ids, pinned verification fields, licence
//! metadata present, and unsafe catalog entries are refused typed.

use std::collections::HashSet;

use scarpa_speech::models::catalog::EMBEDDED_CATALOG;
use scarpa_speech::models::validate_filename;
use scarpa_speech::{ModelCatalog, SpeechError};

const REQUIRED_IDS: &[&str] = &[
    "parakeet-unified-en-0.6b",
    "parakeet-tdt-0.6b-v3",
    "parakeet-ultra",
    "qwen3-asr-0.6b",
    "cohere-transcribe-2.0",
    "cohere-transcribe-03-2026",
    "nemotron-3.5-asr-streaming-0.6b",
    "whisper-large-v3-turbo",
    "whisper-small",
    "moonshine-tiny",
];

#[test]
fn embedded_catalog_parses_and_covers_the_required_set() {
    let catalog = ModelCatalog::load().expect("embedded models.json must parse and validate");
    assert_eq!(catalog.generated, "2027-01-01");
    assert!(catalog.len() >= REQUIRED_IDS.len());
    for id in REQUIRED_IDS {
        assert!(catalog.get(id).is_some(), "catalog is missing required model {id}");
    }
    for entry in catalog.entries() {
        assert_eq!(entry.engine, "transcribe.cpp", "{} engine", entry.id);
        assert!(entry.filename.ends_with(".gguf"), "{} filename", entry.id);
        assert!(entry.url.starts_with("https://huggingface.co/handy-computer/"), "{} url", entry.id);
        assert!(entry.url.contains(&entry.revision), "{} url must pin the revision", entry.id);
        assert!(entry.url.ends_with(&entry.filename), "{} url must end with filename", entry.id);
        assert!(entry.url.contains(&entry.repo), "{} url must be in its repo", entry.id);
        assert!(entry.size_bytes > 1_000_000, "{} size", entry.id);
        assert!(!entry.languages.is_empty(), "{} languages", entry.id);
        assert!(!entry.language_note.is_empty(), "{} language_note", entry.id);
        assert!(!entry.speed_note.is_empty(), "{} speed_note", entry.id);
        assert!(!entry.licence.is_empty(), "{} licence", entry.id);
        assert!(entry.licence_url.starts_with("https://huggingface.co/handy-computer/"), "{} licence_url", entry.id);
        assert!(!entry.attribution.is_empty(), "{} attribution", entry.id);
        assert_eq!(entry.revision.len(), 40, "{} revision sha", entry.id);
        assert!(entry.verified, "{} must be verified", entry.id);
        assert_eq!(entry.verified_at, "2027-01-01");
        let sha = entry.sha256.as_deref().expect("verified entries pin a sha256");
        assert_eq!(sha.len(), 64);
        assert!(sha.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        // No duplicate filenames either.
    }
    let mut ids = HashSet::new();
    let mut files = HashSet::new();
    for e in catalog.entries() {
        assert!(ids.insert(e.id.clone()), "duplicate id {}", e.id);
        assert!(files.insert(e.filename.clone()), "duplicate filename {}", e.filename);
    }
}

#[test]
fn catalog_metadata_is_honest_about_key_models() {
    let c = ModelCatalog::load().unwrap();
    let en_stream = c.get("parakeet-unified-en-0.6b").unwrap();
    assert!(en_stream.streaming && en_stream.punctuation && en_stream.itn);
    assert_eq!(en_stream.languages, vec!["en"]);
    let v3 = c.get("parakeet-tdt-0.6b-v3").unwrap();
    assert!(!v3.streaming);
    assert_eq!(v3.languages.len(), 25);
    assert!(v3.licence.contains("CC-BY-4.0"));
    let qwen = c.get("qwen3-asr-0.6b").unwrap();
    assert!(qwen.languages.contains(&"zh".to_string()));
    assert_eq!(qwen.languages.len(), 30);
    assert!(qwen.licence.contains("Apache-2.0"));
    let nem = c.get("nemotron-3.5-asr-streaming-0.6b").unwrap();
    assert!(nem.streaming);
    // Verified against the model card: 32 transcription-ready locales (28 distinct languages).
    assert_eq!(nem.languages.len(), 28);
    assert!(nem.language_note.contains("32 transcription-ready"));
    assert!(nem.licence.contains("NVIDIA Open Model License"));
    let whisper = c.get("whisper-large-v3-turbo").unwrap();
    assert!(whisper.notes.contains("NOT loadable by whisper.cpp"));
    let moonshine = c.get("moonshine-tiny").unwrap();
    assert_eq!(moonshine.size_bytes, 35_466_912);
    assert_eq!(moonshine.licence, "MIT");
    // Recommended flags make sense for the doc's choices.
    assert!(c.get("parakeet-ultra").unwrap().recommended);
    assert!(!c.get("moonshine-tiny").unwrap().recommended);
}

#[test]
fn raw_catalog_json_is_a_single_schema_document() {
    let value: serde_json::Value = serde_json::from_str(EMBEDDED_CATALOG).unwrap();
    assert_eq!(value["schema"], "scarpa.models/1");
    assert_eq!(value["models"].as_array().unwrap().len(), ModelCatalog::load().unwrap().len());
    // Fields required by the principal decision are present on every entry.
    for model in value["models"].as_array().unwrap() {
        for field in [
            "id", "name", "engine", "filename", "url", "size_bytes", "languages", "streaming",
            "punctuation", "itn", "speed_note", "licence", "attribution", "recommended",
            "verified", "repo", "revision", "sha256", "licence_url",
        ] {
            assert!(!model[field].is_null(), "field {field} missing in {}", model["id"]);
        }
    }
}

fn fake_entry_json(id: &str, filename: &str, url: &str, sha: &str, etag: Option<&str>) -> String {
    let etag_field = match etag {
        Some(e) => format!(",\"etag\":\"{e}\""),
        None => String::new(),
    };
    format!(
        r#"{{
          "id":"{id}","name":"Test","engine":"transcribe.cpp","filename":"{filename}",
          "repo":"handy-computer/test-gguf","revision":"0123456789abcdef0123456789abcdef01234567",
          "url":"{url}","sha256":{sha}{etag_field},"size_bytes":10,"quant":"Q8_0",
          "languages":["en"],"language_note":"English","streaming":false,"punctuation":true,"itn":false,
          "speed_note":"fast","licence":"MIT","licence_url":"https://example.com/L","attribution":"test",
          "recommended":false,"recommended_for":"","notes":"","verified":false,"verified_at":""
        }}"#,
        sha = match sha {
            "" => "null".to_string(),
            s => format!("\"{s}\""),
        }
    )
}

fn catalog_with(entries: &[String]) -> String {
    format!(
        r#"{{"schema":"scarpa.models/1","generated":"2027-01-01","models":[{}]}}"#,
        entries.join(",")
    )
}

const GOOD_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const GOOD_URL: &str = "https://huggingface.co/handy-computer/test-gguf/resolve/0123456789abcdef0123456789abcdef01234567/test-q8.gguf";

#[test]
fn from_json_accepts_a_valid_fake_catalog_with_sha_or_etag() {
    let with_sha = fake_entry_json("a", "test-q8.gguf", GOOD_URL, GOOD_SHA, None);
    let with_etag = fake_entry_json("b", "test-q8.gguf", GOOD_URL, "", Some("etag-123"));
    let c = ModelCatalog::from_json(&catalog_with(&[with_sha, with_etag])).unwrap();
    assert_eq!(c.len(), 2);
    assert!(c.get("a").unwrap().sha256.is_some());
    assert!(c.get("b").unwrap().etag.as_deref() == Some("etag-123"));
    // Localhost HTTP URLs are accepted (used by download tests).
    let local = fake_entry_json("c", "test-q8.gguf", "http://127.0.0.1:9/test-q8.gguf", GOOD_SHA, None);
    assert!(ModelCatalog::from_json(&catalog_with(&[local])).is_ok());
}

#[test]
fn catalog_refuses_duplicate_ids_and_unsafe_or_unverifiable_entries() {
    // Duplicate ids.
    let a = fake_entry_json("dup", "a.gguf", GOOD_URL, GOOD_SHA, None);
    let b = fake_entry_json("dup", "b.gguf", GOOD_URL, GOOD_SHA, None);
    match ModelCatalog::from_json(&catalog_with(&[a, b])) {
        Err(SpeechError::Config(r)) => assert!(r.contains("duplicate model id")),
        other => panic!("expected duplicate error, got {other:?}"),
    }
    // Neither sha256 nor etag.
    let none = fake_entry_json("x", "a.gguf", GOOD_URL, "", None);
    match ModelCatalog::from_json(&catalog_with(&[none])) {
        Err(SpeechError::Config(r)) => assert!(r.contains("neither sha256 nor etag")),
        other => panic!("expected unverifiable error, got {other:?}"),
    }
    // Uppercase / short sha256.
    let upper = fake_entry_json("x", "a.gguf", GOOD_URL, &GOOD_SHA.to_uppercase(), None);
    assert!(matches!(ModelCatalog::from_json(&catalog_with(&[upper])), Err(SpeechError::Config(_))));
    let short = fake_entry_json("x", "a.gguf", GOOD_URL, "abcd", None);
    assert!(matches!(ModelCatalog::from_json(&catalog_with(&[short])), Err(SpeechError::Config(_))));
    // Path traversal filename.
    let trav = fake_entry_json("x", "../evil.gguf", GOOD_URL, GOOD_SHA, None);
    assert!(matches!(ModelCatalog::from_json(&catalog_with(&[trav])), Err(SpeechError::Config(_))));
    // Non-https remote URL.
    let http = fake_entry_json("x", "a.gguf", "http://example.com/a.gguf", GOOD_SHA, None);
    match ModelCatalog::from_json(&catalog_with(&[http])) {
        Err(SpeechError::Config(r)) => assert!(r.contains("loopback"), "{r}"),
        other => panic!("expected url error, got {other:?}"),
    }
    // Loopback-lookalike hosts are refused: exact loopback authority only.
    for bad_url in [
        "http://localhost.evil.com/a.gguf",
        "http://127.0.0.1.evil.com/a.gguf",
        "http://127.0.0.1@evil.com/a.gguf",
        "http://localhost:80@evil.com/a.gguf",
        "https://user:pass@huggingface.co/a.gguf",
        "https:///no-host.gguf",
        "ftp://127.0.0.1/a.gguf",
    ] {
        let bad = fake_entry_json("x", "a.gguf", bad_url, GOOD_SHA, None);
        assert!(
            ModelCatalog::from_json(&catalog_with(&[bad])).is_err(),
            "{bad_url:?} should be refused"
        );
    }
    // Zero size.
    let zero = fake_entry_json("x", "a.gguf", GOOD_URL, GOOD_SHA, None).replace("\"size_bytes\":10", "\"size_bytes\":0");
    assert!(matches!(ModelCatalog::from_json(&catalog_with(&[zero])), Err(SpeechError::Config(_))));
    // Bad id characters.
    let bad_id = fake_entry_json("bad id!", "a.gguf", GOOD_URL, GOOD_SHA, None);
    assert!(matches!(ModelCatalog::from_json(&catalog_with(&[bad_id])), Err(SpeechError::Config(_))));
    // Bad schema / malformed JSON.
    let bad_schema = catalog_with(&[]).replace("scarpa.models/1", "scarpa.models/9");
    assert!(matches!(ModelCatalog::from_json(&bad_schema), Err(SpeechError::Config(_))));
    assert!(matches!(ModelCatalog::from_json("{not json"), Err(SpeechError::Config(_))));
}

#[test]
fn filename_confinement_rules() {
    for ok in [
        "parakeet-ultra-Q8_0.gguf",
        "Qwen3-ASR-0.6B-Q8_0.gguf",
        "ggml-base.bin",
        "a.b+c-d_e.gguf",
        "1.gguf",
    ] {
        assert!(validate_filename(ok).is_ok(), "{ok} should be accepted");
    }
    for bad in [
        "",
        ".",
        "..",
        "../evil.gguf",
        "a/b.gguf",
        "a\\b.gguf",
        "C:evil.gguf",
        "CON",
        "con.gguf",
        "NUL.gguf",
        "COM1.gguf",
        "lpt9.gguf",
        ".hidden.gguf",
        "trailing.",
        "a..b.gguf",
        "has space.gguf",
        "nul\0byte.gguf",
        "semi;colon.gguf",
        "colon:name.gguf",
        "script.gguf.exe;",
        &"a".repeat(129),
    ] {
        assert!(validate_filename(bad).is_err(), "{bad:?} should be refused");
    }
    assert!(validate_filename(&format!("{}.gguf", "a".repeat(120))).is_ok());
}

#[test]
fn model_url_validation_accepts_https_and_exact_loopback_only() {
    use scarpa_speech::models::validate_model_url;
    for ok in [
        "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/abc/parakeet-ultra-Q8_0.gguf",
        "https://example.com/model.gguf",
        "https://huggingface.co:443/x",
        "http://127.0.0.1/fixture.bin",
        "http://127.0.0.1:8080/fixture.bin",
        "http://localhost/fixture.bin",
        "http://localhost:9/fixture.bin",
        "http://[::1]/fixture.bin",
        "http://[::1]:8080/fixture.bin",
    ] {
        assert!(validate_model_url(ok).is_ok(), "{ok} should be accepted");
    }
    for bad in [
        "",
        "http://localhost.evil.com/fixture.bin",
        "http://localhost:80.evil.com/fixture.bin",
        "http://127.0.0.1.evil.com/fixture.bin",
        "http://127.0.0.1.nip.io/fixture.bin",
        "http://127.0.0.1@evil.com/fixture.bin",
        "http://localhost@evil.com/fixture.bin",
        "http://localhost:80@evil.com/fixture.bin",
        "http://[::1].evil.com/fixture.bin",
        "http://[::1]@evil.com/fixture.bin",
        "http://localhost:abc/fixture.bin",
        "http://localhost:0/fixture.bin",
        "http://localhost:999999/fixture.bin",
        "http://localhost?x=1",
        "http://192.168.1.5/fixture.bin",
        "http://0.0.0.0/fixture.bin",
        "http://127.0.0.2/fixture.bin",
        "https://",
        "https:///path",
        "https://user@example.com/model.gguf",
        "https://user:pass@example.com/model.gguf",
        "https://example.com/model with space.gguf",
        "ftp://example.com/model.gguf",
        "file:///tmp/model.gguf",
    ] {
        assert!(validate_model_url(bad).is_err(), "{bad:?} should be refused");
    }
}
