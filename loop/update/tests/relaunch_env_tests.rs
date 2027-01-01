//! Relaunch env tests: the apply worker must pass
//! `SCARPA_UPDATE_DATA_DIR=<resolved data_dir>` to every UI it launches (new UI and
//! previous UI after rollback) so the UI writes `boot-ok.json` into the same custom
//! `--data-dir` the worker polls.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use common::{
    make_host_artifact, manifest_json, publish_manifest, seed_install, write_script, HttpFixture,
    TestKey,
};
use scarpa_update::apply::{install_update, InstallOptions};
use scarpa_update::manifest::host_target;
use scarpa_update::net::{CancelToken, NetworkOptions};
use scarpa_update::stage::{download_update, DownloadOptions};
use scarpa_update::state::{load_state, read_boot_ok};

fn host() -> String {
    host_target().expect("supported test host").to_string()
}

fn fast_net() -> NetworkOptions {
    NetworkOptions {
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        idle_timeout: Duration::from_secs(2),
        poll_interval: Duration::from_millis(20),
        total_timeout: Some(Duration::from_secs(5)),
    }
}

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
    download_update(&opts)
        .expect("staging download")
        .staged_dir
}

fn install_opts(
    data_dir: &Path,
    install_dir: &Path,
    key: &TestKey,
    ui_bin: PathBuf,
) -> InstallOptions {
    InstallOptions {
        install_dir: Some(install_dir.to_path_buf()),
        data_dir: Some(data_dir.to_path_buf()),
        relaunch: true,
        version: None,
        wait: true,
        ui_pid: None,
        ui_names: Vec::new(),
        ui_exit_timeout: Duration::from_millis(300),
        health_timeout: Duration::from_secs(3),
        ui_bin: Some(ui_bin),
        public_key: Some(key.pub_hex.clone()),
        cancel: CancelToken::new(),
        worker_exe: None,
    }
}

fn boot_ok_json(version: &str) -> String {
    format!(
        "{{\"schema\":\"scarpa.update.boot-ok/1\",\"version\":\"{version}\",\"at\":\"2027-01-01T00:00:00Z\"}}"
    )
}

fn shell_quote(s: &str) -> String {
    format!("\"{}\"", s)
}

/// Fake UI that records `SCARPA_UPDATE_DATA_DIR` to `log` and writes the boot-ok marker
/// into that env directory (never into a hard-coded path). Exits 3 if the env is missing.
fn fake_ui_env_boot_ok(dir: &Path, name: &str, log: &Path, version: &str) -> PathBuf {
    let json = boot_ok_json(version);
    let log_win = shell_quote(&log.display().to_string());
    let win = format!(
        "if \"%SCARPA_UPDATE_DATA_DIR%\"==\"\" exit /b 3\n\
         echo \"%SCARPA_UPDATE_DATA_DIR%\">> {log_win}\n\
         > \"%SCARPA_UPDATE_DATA_DIR%\\boot-ok.json\" echo {json}"
    );
    let log_unix = log.display().to_string().replace('\'', "'\\''");
    let unix = format!(
        "if [ -z \"$SCARPA_UPDATE_DATA_DIR\" ]; then exit 3; fi\n\
         printf '%s\\n' \"$SCARPA_UPDATE_DATA_DIR\" >> '{log_unix}'\n\
         cat > \"$SCARPA_UPDATE_DATA_DIR/boot-ok.json\" <<'EOF'\n{json}\nEOF"
    );
    write_script(dir, name, &win, &unix)
}

/// Fake UI that records `SCARPA_UPDATE_DATA_DIR` and exits non-zero without writing
/// boot-ok (drives health failure + previous-version relaunch).
fn fake_ui_env_fail(dir: &Path, name: &str, log: &Path) -> PathBuf {
    let log_win = shell_quote(&log.display().to_string());
    let win = format!(
        "if \"%SCARPA_UPDATE_DATA_DIR%\"==\"\" exit /b 3\n\
         echo \"%SCARPA_UPDATE_DATA_DIR%\">> {log_win}\n\
         exit /b 7"
    );
    let log_unix = log.display().to_string().replace('\'', "'\\''");
    let unix = format!(
        "if [ -z \"$SCARPA_UPDATE_DATA_DIR\" ]; then exit 3; fi\n\
         printf '%s\\n' \"$SCARPA_UPDATE_DATA_DIR\" >> '{log_unix}'\n\
         exit 7"
    );
    write_script(dir, name, &win, &unix)
}

fn logged_data_dirs(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().trim_matches('"').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[test]
fn relaunch_receives_custom_data_dir_and_boot_ok_lands_there() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    // Deliberately custom, non-default data dir.
    let data = dir.path().join("custom-updates-dir");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");

    let env_log = dir.path().join("relaunch-env.log");
    let ui = fake_ui_env_boot_ok(&scripts, "fake-ui-env-ok", &env_log, "0.2.0");
    let opts = install_opts(&data, &install, &key, ui);
    let report = install_update(&opts).unwrap();
    assert_eq!(report.status, "applied");
    assert_eq!(report.applied, Some(true));
    assert_eq!(report.boot_confirmed, Some(true));
    assert_eq!(report.current.as_deref(), Some("0.2.0"));
    assert_eq!(report.previous.as_deref(), Some("0.1.0"));

    // The UI received the resolved custom data dir via SCARPA_UPDATE_DATA_DIR.
    let dirs = logged_data_dirs(&env_log);
    assert_eq!(dirs.len(), 1, "expected one relaunch env record: {dirs:?}");
    assert_eq!(
        PathBuf::from(&dirs[0]),
        data,
        "SCARPA_UPDATE_DATA_DIR was {dirs:?}, expected {}",
        data.display()
    );
    // The marker written through the env var landed in the same custom data dir the
    // worker polls, and the state confirms boot.
    let marker = read_boot_ok(&data)
        .unwrap()
        .expect("boot-ok written into SCARPA_UPDATE_DATA_DIR");
    assert_eq!(marker.version, "0.2.0");
    assert_eq!(marker.schema, "scarpa.update.boot-ok/1");
    let on_disk: serde_json::Value =
        serde_json::from_slice(&fs::read(data.join("boot-ok.json")).unwrap()).unwrap();
    assert_eq!(on_disk["version"], "0.2.0");
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.2.0"));
    assert!(state.pending_boot.is_none());
    assert!(state.last_apply_error.is_none());
    assert!(!Path::new(&staged).exists());
    // No marker was written to the platform default or a sibling dir.
    assert!(!dir.path().join("boot-ok.json").exists());
}

#[test]
fn previous_ui_relaunch_after_rollback_also_receives_custom_data_dir() {
    let fixture = HttpFixture::new();
    let key = TestKey::new();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("custom-updates-rollback");
    let install = dir.path().join("install");
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let target = host();
    seed_install(&data, &install, &target, "0.1.0");
    let staged = stage_host_update(&fixture, &key, &data, "0.2.0");

    let env_log = dir.path().join("relaunch-env-fail.log");
    let ui = fake_ui_env_fail(&scripts, "fake-ui-env-fail", &env_log);
    let opts = install_opts(&data, &install, &key, ui);
    let err = install_update(&opts).unwrap_err();
    assert!(
        err.reason().contains("rolled back to 0.1.0"),
        "{}",
        err.reason()
    );

    // New UI and previous-UI relaunch are separate processes; wait briefly for the
    // second (async) fake script to append its record.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let dirs = logged_data_dirs(&env_log);
        if dirs.len() >= 2 || Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let dirs = logged_data_dirs(&env_log);
    assert!(
        dirs.len() >= 2,
        "expected new + previous relaunch env records, got {dirs:?}"
    );
    for d in &dirs {
        assert_eq!(
            PathBuf::from(d),
            data,
            "every relaunch must receive the resolved custom data dir, got {dirs:?}"
        );
    }
    // The failing new UI never wrote a marker; rollback state is honest.
    assert!(read_boot_ok(&data).unwrap().is_none());
    let state = load_state(&data).unwrap();
    assert_eq!(state.current.as_deref(), Some("0.1.0"));
    assert!(state.pending_boot.is_none());
    assert!(state.rollback_reason.is_some());
    assert!(!Path::new(&staged).exists());
}
