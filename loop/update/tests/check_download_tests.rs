mod common;

use std::fs;
use std::thread;
use std::time::Duration;

use common::{
    make_host_artifact, make_tar_gz, make_zip, manifest_json, publish_manifest, sha256_hex, HttpFixture,
    TarSpec, TestKey, ZipSpec,
};
use scarpa_update::error::UpdateError;
use scarpa_update::net::{
    fetch_url_bytes, CancelToken, NetworkOptions,
};
use scarpa_update::stage::{
    check_update, download_update, list_staged, verify_staged, CheckOptions, DownloadOptions,
};
use scarpa_update::state::staged_root;

fn fast_net() -> NetworkOptions {
    NetworkOptions {
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_millis(120),
        poll_interval: Duration::from_millis(20),
        total_timeout: Some(Duration::from_secs(3)),
    }
}

fn dl_opts(
    manifest_url: &str,
    data_dir: &std::path::Path,
    target: &str,
    key: &TestKey,
) -> DownloadOptions {
    DownloadOptions {
        manifest: Some(manifest_url.to_string()),
        signature: None,
        target: Some(target.to_string()),
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data_dir.to_path_buf()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    }
}

#[test]
fn check_over_http_and_signature_failure() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let artifact = b"zip-bytes";
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", "https://example.test/a.zip", artifact)],
    );
    let url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let opts = CheckOptions {
        manifest: Some(url.clone()),
        signature: None,
        current: Some("0.1.0".to_string()),
        target: Some("windows-x64".to_string()),
        channel: "stable".to_string(),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    let report = check_update(&opts).unwrap();
    assert_eq!(report.status, "available");
    assert_eq!(report.sha256, sha256_hex(artifact));

    // Tampered content on the server: signature verified before parse.
    fixture.route_bytes("/scarpa-update.json", b"tampered manifest".to_vec());
    let err = check_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");

    // Missing signature route (404).
    fixture.route_bytes("/scarpa-update.json", text.clone().into_bytes());
    fixture.route("/scarpa-update.json.sig", 404, &[], b"nope".to_vec());
    let err = check_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");

    // Valid signature over garbage manifest -> Manifest error.
    let garbage = b"not json".to_vec();
    publish_manifest(&fixture, "/scarpa-update.json", "not json", &key);
    let err = check_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Manifest { .. }), "{err:?}");
    assert_eq!(garbage, b"not json");
}

#[test]
fn check_manifest_cap_and_stall_timeout_and_cancel() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let big = vec![b' '; 300 * 1024];
    let manifest_url = fixture.url("/scarpa-update.json");
    fixture.route_bytes("/scarpa-update.json", big);
    fixture.route_bytes("/scarpa-update.json.sig", b"00".to_vec());
    let mut opts = CheckOptions {
        manifest: Some(manifest_url.clone()),
        signature: None,
        current: Some("0.1.0".to_string()),
        target: Some("windows-x64".to_string()),
        channel: "stable".to_string(),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    let err = check_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Limit { .. }), "{err:?}");

    // Stalled body hits the idle timeout.
    fixture.route_stall("/scarpa-update.json", b"late".to_vec(), 400);
    fixture.route_bytes("/scarpa-update.json.sig", b"00".to_vec());
    opts.network.idle_timeout = Duration::from_millis(80);
    opts.network.poll_interval = Duration::from_millis(15);
    let started = std::time::Instant::now();
    let err = check_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_millis(350));

    // Cooperative cancel fires while the body is stalled (long idle timeout).
    opts.network.idle_timeout = Duration::from_secs(5);
    opts.network.total_timeout = Some(Duration::from_secs(5));
    let token = CancelToken::new();
    let token_thread = token.clone();
    let url_clone = fixture.url("/scarpa-update.json");
    let handle = thread::spawn(move || {
        thread::sleep(Duration::from_millis(120));
        token_thread.cancel();
    });
    let started = std::time::Instant::now();
    let res = fetch_url_bytes(&url_clone, 4096, "manifest bytes", &opts.network, &token);
    assert!(matches!(res, Err(UpdateError::Cancelled(_))), "{res:?}");
    assert!(started.elapsed() < Duration::from_millis(1000));
    handle.join().unwrap();
}

#[test]
fn redirects_bounded_and_non_https_refused() {
    let fixture = HttpFixture::new();
    let body = b"final-body".to_vec();
    // 5 redirects then final 200 succeeds.
    for i in 0..5 {
        let loc = if i == 4 {
            fixture.url("/final")
        } else {
            fixture.url(&format!("/r{}", i + 1))
        };
        fixture.route_redirect(&format!("/r{i}"), &loc);
    }
    fixture.route_bytes("/final", body.clone());
    let opts = fast_net();
    let cancel = CancelToken::new();
    let got = fetch_url_bytes(&fixture.url("/r0"), 1024, "test body", &opts, &cancel).unwrap();
    assert_eq!(got, body);

    // 6 redirects refused.
    fixture.route_redirect("/s0", &fixture.url("/s1"));
    fixture.route_redirect("/s1", &fixture.url("/s2"));
    fixture.route_redirect("/s2", &fixture.url("/s3"));
    fixture.route_redirect("/s3", &fixture.url("/s4"));
    fixture.route_redirect("/s4", &fixture.url("/s5"));
    fixture.route_redirect("/s5", &fixture.url("/s6"));
    fixture.route_bytes("/s6", b"too far".to_vec());
    let err = fetch_url_bytes(&fixture.url("/s0"), 1024, "test body", &opts, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");
    assert!(err.reason().contains("too many redirects"), "{}", err.reason());

    // Redirect to non-loopback plain HTTP refused.
    fixture.route_redirect("/to-plain", "http://example.test/x");
    let err = fetch_url_bytes(&fixture.url("/to-plain"), 1024, "test body", &opts, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");

    // Non-loopback plain HTTP source refused without connecting.
    let err = fetch_url_bytes("http://example.test/x", 1024, "test body", &opts, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");
    let err = fetch_url_bytes("file:///etc/passwd", 1024, "test body", &opts, &cancel).unwrap_err();
    assert!(matches!(err, UpdateError::Network { .. }), "{err:?}");
}

#[test]
fn download_stages_zip_and_verifies_staged() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let artifact = make_host_artifact("windows-x64");
    let artifact_url = fixture.url("/scarpa-0.2.0-windows-x64.zip");
    fixture.route_bytes("/scarpa-0.2.0-windows-x64.zip", artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &artifact_url, &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("updates");
    let mut opts = dl_opts(&manifest_url, &data_dir, "windows-x64", &key);
    opts.install_dir = Some(dir.path().join("install"));
    let report = download_update(&opts).unwrap();
    assert_eq!(report.status, "staged");
    assert_eq!(report.version, "0.2.0");
    assert_eq!(report.target, "windows-x64");
    assert_eq!(report.sha256, sha256_hex(&artifact));
    assert_eq!(report.size, artifact.len() as u64);
    let staged = std::path::PathBuf::from(&report.staged_dir);
    assert_eq!(staged, staged_root(&data_dir).join("0.2.0"));
    assert_eq!(fs::read(staged.join("payload/scarpa-ui.exe")).unwrap(), b"new-ui-binary");
    assert_eq!(fs::read(staged.join("payload/scarpa-core.exe")).unwrap(), b"new-core-binary");
    assert_eq!(fs::read(staged.join("manifest.json")).unwrap(), text.as_bytes());
    assert!(staged.join("manifest.json.sig").exists());
    assert!(staged.join("staged.json").exists());
    let meta = serde_json::from_slice::<serde_json::Value>(&fs::read(staged.join("staged.json")).unwrap()).unwrap();
    assert_eq!(meta["schema"], "scarpa.update.staged/1");
    assert_eq!(meta["version"], "0.2.0");
    assert_eq!(meta["manifest_version"], "0.2.0");
    assert_eq!(meta["install_dir"], dir.path().join("install").display().to_string());
    // Re-verification against stored signed manifest + payload layout.
    let (m, manifest) = verify_staged(&staged, Some(&key.pub_hex)).unwrap();
    assert_eq!(m.version, "0.2.0");
    assert_eq!(manifest.version, "0.2.0");
    // Wrong key refuses staged verification.
    let other = TestKey::new();
    assert!(verify_staged(&staged, Some(&other.pub_hex)).is_err());
    // Status listing shows valid.
    let list = list_staged(&data_dir, Some(&key.pub_hex)).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].valid);
    // Install metadata target matches host target.
    assert!(list[0].target.as_deref() == Some("windows-x64"));
}

#[test]
fn download_stages_macos_app_tar_gz_for_explicit_target() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let artifact = make_tar_gz(&[
        TarSpec::dir("Scarpa.app/"),
        TarSpec::dir("Scarpa.app/Contents/"),
        TarSpec::dir("Scarpa.app/Contents/MacOS/"),
        TarSpec::file("Scarpa.app/Contents/MacOS/scarpa-ui", b"mac-ui"),
    ]);
    let url = fixture.url("/scarpa-0.2.0-macos-arm64.tar.gz");
    fixture.route_bytes("/scarpa-0.2.0-macos-arm64.tar.gz", artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("macos-arm64", &url, &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let dir = tempfile::tempdir().unwrap();
    let opts = dl_opts(&manifest_url, &dir.path().join("updates"), "macos-arm64", &key);
    let report = download_update(&opts).unwrap();
    let staged = std::path::PathBuf::from(&report.staged_dir);
    assert_eq!(
        fs::read(staged.join("payload/Scarpa.app/Contents/MacOS/scarpa-ui")).unwrap(),
        b"mac-ui"
    );
    let (_m, manifest) = verify_staged(&staged, Some(&key.pub_hex)).unwrap();
    assert!(manifest.targets.contains_key("macos-arm64"));
}

#[test]
fn download_stages_linux_arm64_tar_gz_for_explicit_target() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let artifact = make_host_artifact("linux-arm64");
    let url = fixture.url("/scarpa-0.2.0-linux-arm64.tar.gz");
    fixture.route_bytes("/scarpa-0.2.0-linux-arm64.tar.gz", artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("linux-arm64", &url, &artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let dir = tempfile::tempdir().unwrap();
    let opts = dl_opts(&manifest_url, &dir.path().join("updates"), "linux-arm64", &key);
    let report = download_update(&opts).unwrap();
    assert_eq!(report.target, "linux-arm64");
    let staged = std::path::PathBuf::from(&report.staged_dir);
    assert_eq!(
        fs::read(staged.join("payload/scarpa-ui")).unwrap(),
        b"new-ui-binary"
    );
    assert_eq!(
        fs::read(staged.join("payload/scarpa-core")).unwrap(),
        b"new-core-binary"
    );
    let (meta, manifest) = verify_staged(&staged, Some(&key.pub_hex)).unwrap();
    assert_eq!(meta.target, "linux-arm64");
    assert!(manifest.targets.contains_key("linux-arm64"));
    // Extract path is flat: no Scarpa.app wrapper required.
    assert!(!staged.join("payload/Scarpa.app").exists());
}

#[test]
fn download_checksum_and_size_mismatch_cleanup_and_preserve_previous() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("updates");
    let good_artifact = make_host_artifact("windows-x64");
    fixture.route_bytes("/good.zip", good_artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &fixture.url("/good.zip"), &good_artifact)],
    );
    let manifest_url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let opts = dl_opts(&manifest_url, &data_dir, "windows-x64", &key);
    download_update(&opts).unwrap();
    let good_staged = staged_root(&data_dir).join("0.2.0");
    let good_meta_before = fs::read(good_staged.join("staged.json")).unwrap();

    // SHA mismatch: served artifact has the pinned size but different bytes.
    let mut bad_bytes = good_artifact.clone();
    bad_bytes[0] ^= 0xff;
    fixture.route_bytes("/bad.zip", bad_bytes);
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["version"] = "0.3.0".into();
    v["targets"]["windows-x64"]["url"] = fixture.url("/bad.zip").into();
    let bad_text = serde_json::to_string(&v).unwrap();
    let bad_url = publish_manifest(&fixture, "/bad-manifest.json", &bad_text, &key);
    let err = download_update(&dl_opts(&bad_url, &data_dir, "windows-x64", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::Checksum { .. }), "{err:?}");
    assert_eq!(fs::read(good_staged.join("staged.json")).unwrap(), good_meta_before);
    assert!(!staged_root(&data_dir).join("0.3.0").exists());
    for e in fs::read_dir(staged_root(&data_dir)).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.starts_with(".tmp"), "leftover temp dir {name}");
    }

    // Size mismatch: served Content-Length differs from pinned size.
    let mut v2: serde_json::Value = serde_json::from_str(&text).unwrap();
    v2["version"] = "0.4.0".into();
    v2["targets"]["windows-x64"]["size"] = ((good_artifact.len() + 5) as u64).into();
    let size_text = serde_json::to_string(&v2).unwrap();
    let size_url = publish_manifest(&fixture, "/size-manifest.json", &size_text, &key);
    let err = download_update(&dl_opts(&size_url, &data_dir, "windows-x64", &key)).unwrap_err();
    assert!(matches!(err, UpdateError::SizeMismatch { .. }), "{err:?}");
    assert!(!staged_root(&data_dir).join("0.4.0").exists());
    assert_eq!(fs::read(good_staged.join("staged.json")).unwrap(), good_meta_before);
}

#[test]
fn download_refuses_malicious_archive_and_oversized_or_stalled_body() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("updates");

    // Malicious archive (zip with .. entry) served with matching sha/size.
    let evil_zip = make_zip(&[
        ZipSpec::file("ok.txt", b"ok"),
        ZipSpec::file("../evil.txt", b"evil"),
    ]);
    fixture.route_bytes("/evil.zip", evil_zip.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &fixture.url("/evil.zip"), &evil_zip)],
    );
    let url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    let err = download_update(&dl_opts(&url, &data_dir, "windows-x64", &key)).unwrap_err();
    assert_eq!(err.kind(), "archive", "{err:?}");
    assert!(!staged_root(&data_dir).join("0.2.0").exists());
    assert!(!dir.path().join("evil.txt").exists());

    // Stalled artifact body -> Timeout, no partial files.
    let good = make_host_artifact("windows-x64");
    fixture.route_stall("/stall.zip", good.clone(), 400);
    let text = manifest_json(
        "0.3.0",
        "stable",
        &[("windows-x64", &fixture.url("/stall.zip"), &good)],
    );
    let url = publish_manifest(&fixture, "/m-stall.json", &text, &key);
    let mut o = dl_opts(&url, &data_dir, "windows-x64", &key);
    o.network.idle_timeout = Duration::from_millis(80);
    o.network.poll_interval = Duration::from_millis(15);
    let err = download_update(&o).unwrap_err();
    assert!(matches!(err, UpdateError::Timeout(_)), "{err:?}");
    assert!(!staged_root(&data_dir).join("0.3.0").exists());
    for e in fs::read_dir(staged_root(&data_dir)).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(name.starts_with(".tmp") == false, "leftover temp dir {name}");
    }
}

#[test]
fn download_downgrade_channel_missing_target_and_cancel() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("updates");
    let artifact = make_host_artifact("windows-x64");
    fixture.route_bytes("/a.zip", artifact.clone());
    let text = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &fixture.url("/a.zip"), &artifact)],
    );
    let url = publish_manifest(&fixture, "/scarpa-update.json", &text, &key);
    // explicit current newer -> downgrade refusal
    let mut o = dl_opts(&url, &data_dir, "windows-x64", &key);
    o.current = Some("0.3.0".to_string());
    let err = download_update(&o).unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert_eq!(err.context("download"), url);
    assert!(!staged_root(&data_dir).exists() || fs::read_dir(staged_root(&data_dir)).unwrap().count() == 0);
    // channel mismatch
    let mut o = dl_opts(&url, &data_dir, "windows-x64", &key);
    o.channel = "beta".to_string();
    assert!(matches!(download_update(&o).unwrap_err(), UpdateError::Manifest { .. }));
    // missing target
    let mut o = dl_opts(&url, &data_dir, "windows-x64", &key);
    o.target = Some("linux-x64".to_string());
    assert!(matches!(download_update(&o).unwrap_err(), UpdateError::Manifest { .. }));
    // pre-cancelled token
    let o = dl_opts(&url, &data_dir, "windows-x64", &key);
    o.cancel.cancel();
    let err = download_update(&o).unwrap_err();
    assert!(matches!(err, UpdateError::Cancelled(_)), "{err:?}");

    // Re-downloading the same staged version replaces it atomically.
    let o = dl_opts(&url, &data_dir, "windows-x64", &key);
    let first = download_update(&o).unwrap();
    let artifact2 = make_zip(&[ZipSpec::file("scarpa-ui.exe", b"replacement")]);
    fixture.route_bytes("/a2.zip", artifact2.clone());
    let text2 = manifest_json(
        "0.2.0",
        "stable",
        &[("windows-x64", &fixture.url("/a2.zip"), &artifact2)],
    );
    let url2 = publish_manifest(&fixture, "/scarpa-update2.json", &text2, &key);
    let second = download_update(&dl_opts(&url2, &data_dir, "windows-x64", &key)).unwrap();
    assert_eq!(first.staged_dir, second.staged_dir);
    assert_eq!(second.sha256, sha256_hex(&artifact2));
    assert_eq!(
        fs::read(std::path::Path::new(&second.staged_dir).join("payload/scarpa-ui.exe")).unwrap(),
        b"replacement"
    );
    for e in fs::read_dir(staged_root(&data_dir)).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.starts_with('.'), "leftover temp/backup dir {name}");
    }
}
