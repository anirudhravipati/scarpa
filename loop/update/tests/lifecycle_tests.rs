mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

use common::{
    fake_ui_boot_ok, fake_ui_exit, fake_ui_sleep, make_host_artifact, manifest_json, publish_manifest,
    seed_install, spawn_script, HttpFixture, TestKey,
};
use scarpa_update::apply::{
    apply_update, install_update, rollback_update, status_update, ApplyOptions, InstallOptions,
    RollbackOptions, StatusOptions,
};
use scarpa_update::error::UpdateError;
use scarpa_update::manifest::host_target;
use scarpa_update::net::{CancelToken, NetworkOptions};
use scarpa_update::stage::{download_update, DownloadOptions};
use scarpa_update::state::{
    layout_for_target, load_state, remove_dir_if_exists, staged_root, Layout,
};

fn fast_net() -> NetworkOptions {
    NetworkOptions {
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_secs(2),
        poll_interval: Duration::from_millis(20),
        total_timeout: Some(Duration::from_secs(5)),
    }
}

fn host() -> String {
    host_target().expect("test host must be a supported target").to_string()
}

/// Stage a host-target update via the real download path and a local HTTP fixture.
fn stage_host_update(
    fixture: &HttpFixture,
    key: &TestKey,
    data_dir: &Path,
    version: &str,
) -> String {
    let target = host();
    let artifact = make_host_artifact(&target);
    let ext = if target == "windows-x64" { "zip" } else { "tar.gz" };
    let path = format!("/scarpa-{version}-{target}.{ext}");
    fixture.route_bytes(&path, artifact.clone());
    let text = manifest_json(
        version,
        "stable",
        &[(&target, &fixture.url(&path), &artifact)],
    );
    let manifest_url = publish_manifest(
        fixture,
        &format!("/manifest-{version}.json"),
        &text,
        key,
    );
    let opts = DownloadOptions {
        manifest: Some(manifest_url),
        signature: None,
        target: Some(target),
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data_dir.to_path_buf()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    download_update(&opts).expect("download staging").staged_dir
}

fn kill_child(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Marker path inside an installed payload for either layout (FlatBin `<dir>/<name>`,
/// MacApp `<dir>/Contents/MacOS/<name>`).
fn marker_in(layout: Layout, dir: &Path, name: &str) -> PathBuf {
    match layout {
        Layout::FlatBin => dir.join(name),
        Layout::MacApp => dir.join("Contents").join("MacOS").join(name),
    }
}

fn install_opts(
    data_dir: &Path,
    install_dir: &Path,
    key: &TestKey,
    relaunch: bool,
    wait: bool,
    ui_bin: Option<PathBuf>,
) -> InstallOptions {
    InstallOptions {
        install_dir: Some(install_dir.to_path_buf()),
        data_dir: Some(data_dir.to_path_buf()),
        relaunch,
        version: None,
        wait,
        ui_pid: None,
        ui_names: Vec::new(),
        ui_exit_timeout: Duration::from_millis(400),
        health_timeout: Duration::from_millis(1500),
        ui_bin,
        public_key: Some(key.pub_hex.clone()),
        cancel: CancelToken::new(),
        worker_exe: None,
    }
}

#[test]
fn install_wait_relaunch_success_swap_status_and_manual_rollback() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    assert!(Path::new(&staged).exists());
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");

    let mut opts = install_opts(&data, &install, &key, true, true, Some(ui.clone()));
    opts.health_timeout = Duration::from_secs(3);
    let report = install_update(&opts).unwrap();
    assert_eq!(report.status, "applied");
    assert_eq!(report.applied, Some(true));
    assert_eq!(report.boot_confirmed, Some(true));
    assert_eq!(report.current.as_deref(), Some("0.2.0"));
    assert_eq!(report.previous.as_deref(), Some("0.1.0"));

    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
    assert!(state.pending.is_none());
    assert!(state.pending_boot.is_none());
    assert!(state.rollback_reason.is_none());

    let layout = layout_for_target(&target).unwrap();
    let current = layout.current_dir(&install);
    let previous = layout.previous_dir(&install);
    assert!(marker_in(layout, &previous, "old-marker.txt").exists());
    match layout {
        Layout::FlatBin => {
            let (ui_name, core_name) = if target == "windows-x64" {
                ("scarpa-ui.exe", "scarpa-core.exe")
            } else {
                ("scarpa-ui", "scarpa-core")
            };
            assert_eq!(fs::read(current.join(ui_name)).unwrap(), b"new-ui-binary");
            assert_eq!(fs::read(current.join(core_name)).unwrap(), b"new-core-binary");
        }
        Layout::MacApp => {
            assert_eq!(
                fs::read(current.join("Contents/MacOS/scarpa-ui")).unwrap(),
                b"new-ui-binary"
            );
        }
    }
    // Staging cleaned on success.
    assert!(!Path::new(&staged).exists());

    // Status reports honestly.
    let status = status_update(&StatusOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
    })
    .unwrap();
    assert_eq!(status.current.as_deref(), Some("0.2.0"));
    assert_eq!(status.previous.as_deref(), Some("0.1.0"));
    assert!(status.pending.is_none());
    assert!(status.pending_boot.is_none());
    assert!(status.staged.is_empty());
    assert_eq!(status.current_payload_present, Some(true));
    assert_eq!(status.previous_payload_present, Some(true));
    assert_eq!(status.boot_ok.as_ref().map(|b| b.version.as_str()), Some("0.2.0"));
    assert!(status.state_present);

    // Idempotent apply: nothing pending -> success no-op, state unchanged.
    let noop = apply_update(&ApplyOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        ..ApplyOptions::default()
    })
    .unwrap();
    assert_eq!(noop.status, "nothing_pending");
    assert!(!noop.applied);
    assert_eq!(load_state(&data).unwrap(), state);

    // Manual rollback swaps back to 0.1.0 (and keeps the rolled-back version as previous).
    let rb = rollback_update(&RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(u32::MAX),
        ui_names: Vec::new(),
    })
    .unwrap();
    assert_eq!(rb.status, "rolled_back");
    assert_eq!(rb.current.as_deref(), Some("0.1.0"));
    assert_eq!(rb.previous.as_deref(), Some("0.2.0"));
    assert!(marker_in(layout, &current, "old-marker.txt").exists());
    assert!(previous.exists());
    let state = load_state(&data).unwrap();
    assert!(state.last_rollback.is_some());
    assert_eq!(state.last_rollback.as_ref().unwrap().reason, "manual rollback");
    assert_eq!(state.last_rollback.as_ref().unwrap().to_version.as_deref(), Some("0.1.0"));
    assert!(state.rollback_reason.as_deref().unwrap().contains("manual rollback"));
    // Rollback is symmetric: another rollback returns to 0.2.0.
    let rb2 = rollback_update(&RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(u32::MAX),
        ui_names: Vec::new(),
    })
    .unwrap();
    assert_eq!(rb2.current.as_deref(), Some("0.2.0"));
    assert_eq!(rb2.previous.as_deref(), Some("0.1.0"));
}

#[test]
fn health_failure_exit_rolls_back_records_reason_and_relaunches_previous() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let ui = fake_ui_exit(&scripts);

    let opts = install_opts(&data, &install, &key, true, true, Some(ui));
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Health(_)), "{err:?}");
    let reason = err.reason();
    assert!(reason.contains("rolled back to 0.1.0"), "{reason}");
    assert!(reason.contains("exited before boot-ok"), "{reason}");

    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.previous.is_none());
    assert!(state.pending.is_none());
    assert!(state.pending_boot.is_none());
    assert!(state.rollback_reason.as_deref().unwrap().contains("exited before boot-ok"));
    let rec = state.last_rollback.as_ref().unwrap();
    assert_eq!(rec.from_version, "0.2.0");
    assert_eq!(rec.to_version.as_deref(), Some("0.1.0"));
    let layout = layout_for_target(&target).unwrap();
    assert!(marker_in(layout, &layout.current_dir(&install), "old-marker.txt").exists());
    assert!(!layout.previous_dir(&install).exists());
    assert!(!Path::new(&staged).exists());
    assert!(scarpa_update::read_boot_ok(&data).unwrap().is_none());
}

#[test]
fn health_timeout_without_marker_rolls_back() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let ui = fake_ui_sleep(&scripts, 5);

    let mut opts = install_opts(&data, &install, &key, true, true, Some(ui));
    opts.health_timeout = Duration::from_millis(250);
    let started = Instant::now();
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Health(_)), "{err:?}");
    assert!(err.reason().contains("no boot-ok marker"), "{}", err.reason());
    assert!(started.elapsed() < Duration::from_secs(3));
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.rollback_reason.as_deref().unwrap().contains("no boot-ok marker"));
    let layout = layout_for_target(&target).unwrap();
    assert!(marker_in(layout, &layout.current_dir(&install), "old-marker.txt").exists());
    assert!(!Path::new(&staged).exists());
}

#[test]
fn install_without_relaunch_leaves_pending_boot_and_resume_confirms() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");

    let opts = install_opts(&data, &install, &key, false, true, None);
    let report = install_update(&opts).unwrap();
    assert_eq!(report.status, "applied_pending_boot");
    assert_eq!(report.applied, Some(true));
    assert_eq!(report.boot_confirmed, Some(false));
    assert!(report.pending_boot.is_some());
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
    assert_eq!(state.pending_boot.as_ref().unwrap().version, "0.2.0");
    assert!(state.pending.is_none());
    assert!(!Path::new(&staged).exists());

    // Status reports pending_boot honestly, and apply without --relaunch is a no-op.
    let status = status_update(&StatusOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
    })
    .unwrap();
    assert_eq!(status.pending_boot.as_ref().unwrap().version, "0.2.0");
    let noop = apply_update(&ApplyOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        ..ApplyOptions::default()
    })
    .unwrap();
    assert_eq!(noop.status, "pending_boot");
    assert!(!noop.boot_confirmed);

    // Resume health with --relaunch and a fake UI writing boot-ok: no re-swap needed.
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");
    let mut resume = ApplyOptions::default();
    resume.install_dir = Some(install.clone());
    resume.data_dir = Some(data.clone());
    resume.relaunch = Some(true);
    resume.ui_bin = Some(ui);
    resume.health_timeout = Duration::from_secs(3);
    resume.public_key = Some(key.pub_hex.clone());
    let report = apply_update(&resume).unwrap();
    assert_eq!(report.status, "applied");
    assert!(report.boot_confirmed);
    let state = load_state(&data).unwrap();
    assert!(state.pending_boot.is_none());
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
}

#[test]
fn apply_aborts_untouched_while_ui_running_and_waits_for_exit() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let running = spawn_script(&fake_ui_sleep(&scripts, 5));
    let running_pid = running.id();
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");

    let mut opts = install_opts(&data, &install, &key, true, true, Some(ui.clone()));
    opts.ui_pid = Some(running_pid);
    opts.ui_exit_timeout = Duration::from_millis(200);
    let err = install_update(&opts).unwrap_err();
    assert!(matches!(err, UpdateError::Process(_)), "{err:?}");
    assert!(err.reason().contains("still running"), "{}", err.reason());
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.pending.is_none());
    assert!(state.last_apply_error.as_deref().unwrap().contains("still running"));
    assert!(state.rollback_reason.is_none());
    let layout = layout_for_target(&target).unwrap();
    assert!(marker_in(layout, &layout.current_dir(&install), "old-marker.txt").exists());
    assert!(!Path::new(&staged).exists());
    kill_child(running);

    // UI exits before the timeout: the worker waits, then swaps and confirms.
    let staged2 = stage_host_update(&fixture, &key, &data, "0.2.0");
    let mut short_ui = spawn_script(&fake_ui_sleep(&scripts, 1));
    let short_pid = short_ui.id();
    let mut opts2 = install_opts(&data, &install, &key, true, true, Some(ui));
    opts2.ui_pid = Some(short_pid);
    opts2.ui_exit_timeout = Duration::from_secs(4);
    opts2.health_timeout = Duration::from_secs(3);
    let started = Instant::now();
    let report = install_update(&opts2).unwrap();
    assert_eq!(report.status, "applied");
    assert!(started.elapsed() >= Duration::from_millis(500));
    assert!(!Path::new(&staged2).exists());
    let _ = short_ui.wait();
}

#[test]
fn rollback_refusals_and_status_when_no_state() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let status = status_update(&StatusOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: None,
    })
    .unwrap();
    assert!(!status.state_present);
    assert!(status.current.is_none());
    assert!(status.previous.is_none());
    assert!(status.pending.is_none());
    assert!(status.pending_boot.is_none());
    assert!(status.staged.is_empty());
    assert_eq!(status.current_payload_present, Some(false));

    let err = rollback_update(&RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(u32::MAX),
        ui_names: Vec::new(),
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");

    // Corrupt state.json is a typed State error for status/load.
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("state.json"), b"{not json").unwrap();
    let err = status_update(&StatusOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: None,
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::State { .. }), "{err:?}");
    fs::write(
        data.join("state.json"),
        b"{\"schema\":\"scarpa.update.state/9\",\"current\":\"0.1.0\"}",
    )
    .unwrap();
    assert!(load_state(&data).is_err());

    // Rollback refused while UI running (after a real successful swap).
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    fs::remove_dir_all(&data).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    stage_host_update(&fixture, &key, &data, "0.2.0");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");
    let mut opts = install_opts(&data, &install, &key, true, true, Some(ui));
    opts.health_timeout = Duration::from_secs(3);
    install_update(&opts).unwrap();
    let running = spawn_script(&fake_ui_sleep(&scripts, 5));
    let pid = running.id();
    let err = rollback_update(&RollbackOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        ui_pid: Some(pid),
        ui_names: Vec::new(),
    })
    .unwrap_err();
    assert!(matches!(err, UpdateError::Process(_)), "{err:?}");
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    kill_child(running);
}

#[test]
fn install_refuses_target_mismatch_version_mismatch_and_tampered_staging() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");

    // No staged update -> typed Staged refusal.
    let err = install_update(&install_opts(&data, &install, &key, false, true, None)).unwrap_err();
    assert!(matches!(err, UpdateError::Staged(_)), "{err:?}");

    // Stage an artifact for a supported target other than the host: download succeeds for
    // an explicit target, then install refuses the host/target mismatch.
    let other_target = if host() == "macos-arm64" { "linux-x64" } else { "macos-arm64" };
    let other_artifact = make_host_artifact(other_target);
    let other_ext = if other_target == "windows-x64" { "zip" } else { "tar.gz" };
    let other_path = format!("/other.{other_ext}");
    fixture.route_bytes(&other_path, other_artifact.clone());
    let other_text = manifest_json(
        "0.2.0",
        "stable",
        &[(other_target, &fixture.url(&other_path), &other_artifact)],
    );
    let other_url = publish_manifest(&fixture, "/other-manifest.json", &other_text, &key);
    let other_opts = DownloadOptions {
        manifest: Some(other_url),
        signature: None,
        target: Some(other_target.to_string()),
        channel: "stable".to_string(),
        current: None,
        install_dir: None,
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        network: fast_net(),
        cancel: CancelToken::new(),
    };
    download_update(&other_opts).unwrap();
    let err = install_update(&install_opts(&data, &install, &key, false, true, None)).unwrap_err();
    assert!(matches!(err, UpdateError::Unsupported(_)), "{err:?}");
    assert!(load_state(&data).unwrap().pending.is_none());
    remove_dir_if_exists(&staged_root(&data).join("0.2.0")).unwrap();

    // Host staged version, but manifest version differs from staged payload version.
    let host = host();
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let staged_path = PathBuf::from(&staged);
    let meta_path = staged_path.join("staged.json");
    let mut meta: serde_json::Value =
        serde_json::from_slice(&fs::read(&meta_path).unwrap()).unwrap();
    meta["version"] = "0.9.0".into();
    fs::write(&meta_path, serde_json::to_vec_pretty(&meta).unwrap()).unwrap();
    let err = install_update(&install_opts(&data, &install, &key, false, true, None)).unwrap_err();
    assert_eq!(err.kind(), "version", "{err:?}");
    assert!(err.reason().contains("manifest version"), "{}", err.reason());
    assert!(load_state(&data).unwrap().pending.is_none());

    // Tampered manifest copy (invalid signature) refuses install.
    meta["version"] = "0.2.0".into();
    fs::write(&meta_path, serde_json::to_vec_pretty(&meta).unwrap()).unwrap();
    let manifest_copy = staged_path.join("manifest.json");
    let mut bytes = fs::read(&manifest_copy).unwrap();
    bytes.push(b' ');
    fs::write(&manifest_copy, bytes).unwrap();
    let err = install_update(&install_opts(&data, &install, &key, false, true, None)).unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");

    // Equal/older staged version vs current state -> refused.
    remove_dir_if_exists(&staged_path).unwrap();
    stage_host_update(&fixture, &key, &data, "0.2.0");
    seed_install(&data, &install, &host, "0.2.0");
    let err = install_update(&install_opts(&data, &install, &key, false, true, None)).unwrap_err();
    assert!(matches!(err, UpdateError::Version(_)), "{err:?}");
    assert!(err.reason().contains("not newer"), "{}", err.reason());
}

#[test]
fn detached_install_spawns_worker_and_reaches_applied() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let ui = fake_ui_boot_ok(&scripts, &data, "0.2.0");

    let mut opts = install_opts(&data, &install, &key, true, false, Some(ui));
    opts.health_timeout = Duration::from_secs(3);
    opts.ui_exit_timeout = Duration::from_secs(2);
    opts.worker_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_scarpa-update")));
    let report = install_update(&opts).unwrap();
    assert!(report.pending);
    assert_eq!(report.status, "pending");
    assert!(report.worker_pid.is_some());
    assert!(report.applied.is_none());

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let state = load_state(&data).unwrap();
        if state.current.as_deref() == Some("0.2.0")
            && state.pending.is_none()
            && state.pending_boot.is_none()
            && !Path::new(&staged).exists()
        {
            break;
        }
        if Instant::now() >= deadline {
            panic!("detached worker did not finish apply: {state:?}");
        }
        thread::sleep(Duration::from_millis(100));
    }
    let state = load_state(&data).unwrap();
    assert_eq!(state.previous.as_deref(), Some("0.1.0"));
    assert!(state.rollback_reason.is_none());
    assert!(!Path::new(&staged).exists());
    let layout = layout_for_target(&target).unwrap();
    assert!(marker_in(layout, &layout.previous_dir(&install), "old-marker.txt").exists());
}

#[test]
fn macos_layout_swap_functions_work_on_any_host() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Applications");
    fs::create_dir_all(&root).unwrap();
    let layout = Layout::MacApp;
    let current = layout.current_dir(&root);
    fs::create_dir_all(current.join("Contents/MacOS")).unwrap();
    fs::write(current.join("Contents/MacOS/version.txt"), b"old").unwrap();

    let staged = dir.path().join("staged-payload");
    fs::create_dir_all(staged.join("Scarpa.app/Contents/MacOS")).unwrap();
    fs::write(staged.join("Scarpa.app/Contents/MacOS/version.txt"), b"new").unwrap();
    let old_present =
        scarpa_update::apply::swap_in_new(layout, &root, &staged).unwrap();
    assert!(old_present);
    assert_eq!(
        fs::read(current.join("Contents/MacOS/version.txt")).unwrap(),
        b"new"
    );
    assert_eq!(
        fs::read(layout.previous_dir(&root).join("Contents/MacOS/version.txt")).unwrap(),
        b"old"
    );
    assert!(!layout.next_dir(&root).exists());

    // manual symmetric rollback
    scarpa_update::apply::manual_rollback_swap(layout, &root).unwrap();
    assert_eq!(
        fs::read(current.join("Contents/MacOS/version.txt")).unwrap(),
        b"old"
    );
    assert_eq!(
        fs::read(layout.previous_dir(&root).join("Contents/MacOS/version.txt")).unwrap(),
        b"new"
    );
    // discard-current restore used by health rollback
    scarpa_update::apply::restore_previous_discard_current(layout, &root).unwrap();
    assert_eq!(
        fs::read(current.join("Contents/MacOS/version.txt")).unwrap(),
        b"new"
    );
    assert!(!layout.previous_dir(&root).exists());
    assert!(!layout.rollback_tmp_dir(&root).exists());
    assert!(!layout.next_dir(&root).exists());
}

#[test]
fn apply_tampered_staged_clears_pending_and_cleans_staging() {
    use scarpa_update::state::{save_state, Pending};
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let install = dir.path().join("install");
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");
    let mut state = load_state(&data).unwrap();
    state.pending = Some(Pending {
        version: "0.2.0".to_string(),
        target: target.clone(),
        from_version: Some("0.1.0".to_string()),
        install_dir: install.display().to_string(),
        relaunch: false,
        created_at: "2027-01-01T00:00:00Z".to_string(),
    });
    save_state(&data, &state).unwrap();
    // Tamper the stored manifest copy after install marked pending.
    let manifest_copy = std::path::Path::new(&staged).join("manifest.json");
    let mut bytes = fs::read(&manifest_copy).unwrap();
    bytes.push(b' ');
    fs::write(&manifest_copy, bytes).unwrap();

    let report = apply_update(&ApplyOptions {
        install_dir: Some(install.clone()),
        data_dir: Some(data.clone()),
        public_key: Some(key.pub_hex.clone()),
        ..ApplyOptions::default()
    });
    let err = report.unwrap_err();
    assert!(matches!(err, UpdateError::Signature { .. }), "{err:?}");
    let state = load_state(&data).unwrap();
    assert!(state.pending.is_none());
    assert!(state.last_apply_error.as_deref().unwrap().contains("signature"));
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(!Path::new(&staged).exists());
    let layout = layout_for_target(&target).unwrap();
    assert!(marker_in(layout, &layout.current_dir(&install), "old-marker.txt").exists());
}

#[test]
fn state_writes_are_atomic_and_boot_ok_roundtrips() {
    use scarpa_update::state::{
        boot_ok_path, clear_boot_ok, read_boot_ok, save_state, State, write_boot_ok,
    };
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("updates");
    let mut state = State::default();
    state.current = Some("1.0.0".to_string());
    save_state(&data, &state).unwrap();
    assert_eq!(load_state(&data).unwrap(), state);
    state.current = Some("1.1.0".to_string());
    state.previous = Some("1.0.0".to_string());
    save_state(&data, &state).unwrap();
    let loaded = load_state(&data).unwrap();
    assert_eq!(loaded.current.as_deref(), Some("1.1.0"));
    assert_eq!(loaded.previous.as_deref(), Some("1.0.0"));
    // No temp sibling files left behind.
    for e in fs::read_dir(&data).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().to_string();
        assert!(!name.starts_with('.'), "leftover state temp {name}");
    }
    assert!(boot_ok_path(&data).ends_with("boot-ok.json"));
    assert!(read_boot_ok(&data).unwrap().is_none());
    write_boot_ok(&data, "1.1.0").unwrap();
    let marker = read_boot_ok(&data).unwrap().unwrap();
    assert_eq!(marker.version, "1.1.0");
    assert_eq!(marker.schema, "scarpa.update.boot-ok/1");
    clear_boot_ok(&data).unwrap();
    assert!(read_boot_ok(&data).unwrap().is_none());
    // Malformed boot-ok is a typed State error, not a panic.
    fs::write(boot_ok_path(&data), b"garbage").unwrap();
    let err = read_boot_ok(&data).unwrap_err();
    assert!(matches!(err, UpdateError::State { .. }), "{err:?}");
}

#[test]
fn flat_layout_swap_handles_first_install_and_failure_restore() {
    // linux-arm64 uses the same FlatBin layout as windows-x64 / linux-x64.
    for target in ["windows-x64", "linux-x64", "linux-arm64"] {
        let l = layout_for_target(target).unwrap();
        assert_eq!(l, Layout::FlatBin, "{target}");
        let probe = Path::new("install-root");
        assert_eq!(l.current_dir(probe), probe.join("bin"));
        assert_eq!(l.previous_dir(probe), probe.join("bin.previous"));
        assert_eq!(l.next_dir(probe), probe.join("bin.next"));
        assert_eq!(
            l.ui_binary(probe),
            probe
                .join("bin")
                .join(format!("scarpa-ui{}", std::env::consts::EXE_SUFFIX))
        );
    }
    assert_eq!(layout_for_target("macos-arm64").unwrap(), Layout::MacApp);
    assert!(layout_for_target("windows-arm64").is_err());

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("install");
    let layout = Layout::FlatBin;
    let staged = dir.path().join("payload");
    fs::create_dir(&staged).unwrap();
    fs::write(staged.join("scarpa-ui.exe"), b"v1").unwrap();
    // First install: no current payload -> old_present false, no previous.
    let old_present = scarpa_update::apply::swap_in_new(layout, &root, &staged).unwrap();
    assert!(!old_present);
    assert_eq!(fs::read(layout.current_dir(&root).join("scarpa-ui.exe")).unwrap(), b"v1");
    assert!(!layout.previous_dir(&root).exists());
    // Second install creates previous.
    fs::write(staged.join("scarpa-ui.exe"), b"v2").unwrap();
    let old_present = scarpa_update::apply::swap_in_new(layout, &root, &staged).unwrap();
    assert!(old_present);
    assert_eq!(fs::read(layout.current_dir(&root).join("scarpa-ui.exe")).unwrap(), b"v2");
    assert_eq!(fs::read(layout.previous_dir(&root).join("scarpa-ui.exe")).unwrap(), b"v1");
    // Restore previous discards failed v2.
    scarpa_update::apply::restore_previous_discard_current(layout, &root).unwrap();
    assert_eq!(fs::read(layout.current_dir(&root).join("scarpa-ui.exe")).unwrap(), b"v1");
    assert!(!layout.previous_dir(&root).exists());
}
