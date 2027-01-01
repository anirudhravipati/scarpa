mod common;

use std::fs;

use common::{manifest_json, sha256_hex, TestKey};
use scarpa_update::error::UpdateError;
use scarpa_update::manifest::{parse_manifest, MAX_ARTIFACT_BYTES, MAX_MANIFEST_BYTES};
use scarpa_update::semver::{compare_versions, SemVer};
use scarpa_update::stage::{check_update, CheckOptions};
use scarpa_update::net::{CancelToken, NetworkOptions};
use std::cmp::Ordering;

fn opts(manifest: Option<String>, current: &str, target: &str, channel: &str, key: &TestKey) -> CheckOptions {
    CheckOptions {
        manifest,
        signature: None,
        current: Some(current.to_string()),
        target: Some(target.to_string()),
        channel: channel.to_string(),
        public_key: Some(key.pub_hex.clone()),
        network: NetworkOptions::default(),
        cancel: CancelToken::new(),
    }
}

fn write_signed(dir: &std::path::Path, name: &str, bytes: &[u8], key: &TestKey) -> String {
    let manifest = dir.join(name);
    fs::write(&manifest, bytes).unwrap();
    let sig = key.sign(bytes);
    fs::write(dir.join(format!("{name}.sig")), format!("{sig}\n")).unwrap();
    manifest.display().to_string()
}

#[test]
fn semver_ordering_and_prerelease() {
    assert_eq!(compare_versions("0.1.0", "0.2.0").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("0.2.0", "0.10.0").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0", "1.0.0").unwrap(), Ordering::Equal);
    assert_eq!(compare_versions("1.0.0-alpha", "1.0.0").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0-alpha", "1.0.0-alpha.1").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0-alpha.1", "1.0.0-alpha.beta").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0-beta.2", "1.0.0-beta.11").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0").unwrap(), Ordering::Less);
    assert_eq!(compare_versions("1.0.0+build.1", "1.0.0+build.2").unwrap(), Ordering::Equal);
    assert_eq!(compare_versions("2.0.0-rc.1", "1.9.9").unwrap(), Ordering::Greater);
    let v = SemVer::parse("1.2.3-beta.4+build.5").unwrap();
    assert_eq!(v.to_string(), "1.2.3-beta.4+build.5");
}

#[test]
fn semver_refuses_garbage() {
    for bad in [
        "",
        "v1.2.3",
        "1.2",
        "1.2.3.4",
        "01.2.3",
        "1.02.3",
        "1.2.03",
        "1.2.3-",
        "1.2.3-alpha..1",
        "1.2.3-01",
        "1.2.3+",
        "1.2.3+a..b",
        "1.2.3 beta",
        "1.2.x",
        "-1.2.3",
        "1.2.3-α",
        &format!("1.2.{}", "9".repeat(100)),
    ] {
        assert!(
            SemVer::parse(bad).is_err(),
            "expected {bad:?} to be refused"
        );
    }
}

#[test]
fn manifest_valid_and_validation_errors() {
    let key = TestKey::new();
    let artifact = b"artifact-bytes";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let m = parse_manifest(text.as_bytes(), "m").unwrap();
    assert_eq!(m.schema, "scarpa.update/1");
    assert_eq!(m.version, "0.2.0");
    assert_eq!(m.targets["windows-x64"].size, artifact.len() as u64);
    assert_eq!(m.targets["windows-x64"].sha256, sha256_hex(artifact));

    let base: serde_json::Value = serde_json::from_str(&text).unwrap();
    let cases: Vec<(&str, Box<dyn Fn(&mut serde_json::Value)>)> = vec![
        ("schema", Box::new(|v| v["schema"] = "scarpa.update/2".into())),
        ("version", Box::new(|v| v["version"] = "v0.2.0".into())),
        ("channel", Box::new(|v| v["channel"] = "".into())),
        ("published_at", Box::new(|v| v["published_at"] = "yesterday".into())),
        ("notes_url", Box::new(|v| v["notes_url"] = "ftp://x".into())),
        ("no targets", Box::new(|v| v["targets"] = serde_json::json!({}))),
        (
            "bad sha",
            Box::new(|v| v["targets"]["windows-x64"]["sha256"] = "abc".into()),
        ),
        (
            "zero size",
            Box::new(|v| v["targets"]["windows-x64"]["size"] = 0.into()),
        ),
        (
            "over cap",
            Box::new(|v| {
                v["targets"]["windows-x64"]["size"] = (MAX_ARTIFACT_BYTES + 1).into()
            }),
        ),
        (
            "bad url",
            Box::new(|v| v["targets"]["windows-x64"]["url"] = "file:///x".into()),
        ),
        (
            "bad target id",
            Box::new(|v| {
                v["targets"] = serde_json::json!({
                    "bad target": {"url":"https://x/a","sha256": sha256_hex(b"a"), "size": 1}
                })
            }),
        ),
    ];
    for (name, mutate) in cases {
        let mut v = base.clone();
        mutate(&mut v);
        let bytes = serde_json::to_vec(&v).unwrap();
        let err = parse_manifest(&bytes, "m").unwrap_err();
        assert!(
            matches!(
                err,
                UpdateError::Manifest { .. } | UpdateError::Limit { .. }
            ),
            "case {name} gave unexpected {err:?}"
        );
    }
    assert!(matches!(
        parse_manifest(b"not json", "m").unwrap_err(),
        UpdateError::Manifest { .. }
    ));
    let big = vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize];
    assert!(matches!(
        parse_manifest(&big, "m").unwrap_err(),
        UpdateError::Limit { .. }
    ));
    let _ = key;
}

#[test]
fn check_up_to_date_available_downgrade_and_refusals() {
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let artifact = b"artifact-bytes";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let path = write_signed(dir.path(), "scarpa-update.json", text.as_bytes(), &key);

    // available
    let report = check_update(&opts(Some(path.clone()), "0.1.0", "windows-x64", "stable", &key)).unwrap();
    assert_eq!(report.status, "available");
    assert_eq!(report.version, "0.2.0");
    assert_eq!(report.size, artifact.len() as u64);
    assert_eq!(report.sha256, sha256_hex(artifact));
    // up to date
    let report = check_update(&opts(Some(path.clone()), "0.2.0", "windows-x64", "stable", &key)).unwrap();
    assert_eq!(report.status, "up_to_date");
    // downgrade refused
    let err = check_update(&opts(Some(path.clone()), "0.3.0", "windows-x64", "stable", &key)).unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert!(err.reason().contains("downgrade"));
    assert_eq!(err.context("check"), path);
    // prerelease current is lower than release
    let report = check_update(&opts(Some(path.clone()), "0.2.0-rc.1", "windows-x64", "stable", &key)).unwrap();
    assert_eq!(report.status, "available");
    // channel mismatch
    let err = check_update(&opts(Some(path.clone()), "0.1.0", "windows-x64", "beta", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    // missing target
    let err = check_update(&opts(Some(path.clone()), "0.1.0", "linux-x64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    // bad current version
    let err = check_update(&opts(Some(path.clone()), "garbage", "windows-x64", "stable", &key)).unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert_eq!(err.context("check"), path);
    // unsupported explicit target
    let err = check_update(&opts(Some(path.clone()), "0.1.0", "windows-arm64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Unsupported(_)), "{err:?}");
}

#[test]
fn signature_is_verified_before_manifest_is_trusted() {
    let key = TestKey::new();
    let other = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let artifact = b"artifact-bytes";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    // Tampered manifest bytes after signing.
    let path = write_signed(dir.path(), "m.json", text.as_bytes(), &key);
    let mut tampered = text.clone().into_bytes();
    tampered.push(b'\n');
    fs::write(&path, &tampered).unwrap();
    let err = check_update(&opts(Some(path.clone()), "0.1.0", "windows-x64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Wrong key.
    let path = write_signed(dir.path(), "m2.json", text.as_bytes(), &key);
    let err = check_update(&opts(Some(path.clone()), "0.1.0", "windows-x64", "stable", &other)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Garbage manifest bytes with an invalid signature must fail Signature, not Manifest.
    let path = write_signed(dir.path(), "m3.json", b"not json at all", &key);
    fs::write(dir.path().join("m3.json.sig"), "00".repeat(64)).unwrap();
    let err = check_update(&opts(Some(path), "0.1.0", "windows-x64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Uppercase hex signature rejected.
    let path = write_signed(dir.path(), "m4.json", text.as_bytes(), &key);
    let sig = fs::read_to_string(dir.path().join("m4.json.sig")).unwrap();
    fs::write(dir.path().join("m4.json.sig"), sig.to_uppercase()).unwrap();
    let err = check_update(&opts(Some(path), "0.1.0", "windows-x64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    // Missing sig file is a typed Io error.
    let path = write_signed(dir.path(), "m5.json", text.as_bytes(), &key);
    fs::remove_file(dir.path().join("m5.json.sig")).unwrap();
    let err = check_update(&opts(Some(path), "0.1.0", "windows-x64", "stable", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Io { .. }), "{err:?}");
}

#[test]
fn manifest_cap_and_sig_cap_from_local_file() {
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let big = vec![b' '; (MAX_MANIFEST_BYTES + 10) as usize];
    let path = dir.path().join("big.json");
    fs::write(&path, &big).unwrap();
    let err = check_update(&opts(
        Some(path.display().to_string()),
        "0.1.0",
        "windows-x64",
        "stable",
        &key,
    ))
    .unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");
}

#[test]
fn base64_public_key_is_accepted_explicitly() {
    use base64::Engine as _;
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let artifact = b"x";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let path = write_signed(dir.path(), "m.json", text.as_bytes(), &key);
    let key_bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&key.pub_hex[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let b64 = base64::engine::general_purpose::STANDARD.encode(key_bytes);
    let mut o = opts(Some(path), "0.1.0", "windows-x64", "stable", &key);
    o.public_key = Some(b64);
    assert_eq!(check_update(&o).unwrap().status, "available");
}
