//! End-to-end CLI integration tests: build a tiny setup executable with the
//! library append helper, install it into a temp `--dir` with
//! `--no-shell-integration`, verify layout/JSON/version gate/rollback-safe
//! refusals, the installed companion uninstaller, the process guard and
//! uninstall while preserving user/updater state.
//!
//! Portable across the supported hosts: tiny payload names adapt to the host
//! target/layout (`bin/` for FlatBin, `Scarpa.app` for macOS).

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use scarpa_install::{append_setup, host_target, layout_for_target, Compression, Layout};

fn stub_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_scarpa-install"))
}

fn uninstall_bin_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_scarpa-uninstall"))
}

fn host() -> &'static str {
    host_target().expect("tests run on a supported target")
}

fn layout() -> Layout {
    layout_for_target(host()).unwrap()
}

fn payload_ui_name() -> &'static str {
    match layout() {
        Layout::FlatBin if cfg!(windows) => "scarpa-ui.exe",
        Layout::FlatBin => "scarpa-ui",
        Layout::MacApp => "scarpa-ui",
    }
}

fn payload_core_name() -> &'static str {
    match layout() {
        Layout::FlatBin if cfg!(windows) => "scarpa-loop.exe",
        Layout::FlatBin => "scarpa-loop",
        Layout::MacApp => "scarpa-loop",
    }
}

fn installed_ui(root: &Path) -> PathBuf {
    match layout() {
        Layout::FlatBin => root.join("bin").join(payload_ui_name()),
        Layout::MacApp => root
            .join("Scarpa.app")
            .join("Contents")
            .join("MacOS")
            .join("scarpa-ui"),
    }
}

fn installed_payload_dir(root: &Path) -> PathBuf {
    match layout() {
        Layout::FlatBin => root.join("bin"),
        Layout::MacApp => root.join("Scarpa.app"),
    }
}

fn installed_examples_dir(root: &Path) -> PathBuf {
    match layout() {
        Layout::FlatBin => root.join("bin").join("examples"),
        Layout::MacApp => root
            .join("Scarpa.app")
            .join("Contents")
            .join("Resources")
            .join("examples"),
    }
}

fn installed_uninstaller(root: &Path) -> PathBuf {
    root.join(format!(
        "scarpa-uninstall{}",
        std::env::consts::EXE_SUFFIX
    ))
}

/// Create a tiny flat payload directory and return its path.
fn make_tiny_payload(parent: &Path, ui_bytes: &[u8]) -> PathBuf {
    let payload = parent.join("tiny-payload");
    fs::create_dir_all(payload.join("examples")).unwrap();
    fs::write(payload.join(payload_ui_name()), ui_bytes).unwrap();
    fs::write(payload.join(payload_core_name()), b"tiny loop core binary").unwrap();
    fs::write(
        payload.join("examples").join("gallery.json"),
        b"{\"schema\":\"scarpa.gallery/1\",\"examples\":[]}\n",
    )
    .unwrap();
    fs::write(payload.join("examples").join("starter.scarpa"), b"SCMBtiny").unwrap();
    payload
}

fn build_setup(
    dir: &Path,
    payload: &Path,
    version: &str,
    compression: Compression,
) -> PathBuf {
    let out = dir.join(format!(
        "Scarpa-Setup-{version}-{}{}",
        host(),
        if cfg!(windows) { ".exe" } else { "" }
    ));
    let report = append_setup(
        &stub_path(),
        payload,
        host(),
        version,
        compression,
        &out,
    )
    .unwrap();
    assert!(report.verified);
    out
}

fn run(exe: &Path, args: &[&OsStr]) -> Output {
    // On Unix (observed on Linux CI), a sibling test thread can fork while another
    // test has just written a fresh fixture executable; the child inherits the
    // writable descriptor until it execs, so exec of that fixture can transiently
    // fail with ETXTBSY (errno 26). Retry briefly; any persistent error still fails.
    let mut busy_retries = 0;
    loop {
        match Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .output()
        {
            Ok(out) => return out,
            Err(e) if cfg!(unix)
                && e.raw_os_error() == Some(26)
                && busy_retries < 100 =>
            {
                busy_retries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(e) => panic!("spawn command: {e}"),
        }
    }
}

fn run_str(exe: &Path, args: &[&str]) -> Output {
    let os: Vec<&OsStr> = args.iter().map(|s| OsStr::new(s)).collect();
    run(exe, &os)
}

fn payload_total_bytes(payload: &Path) -> u64 {
    let mut stack = vec![payload.to_path_buf()];
    let mut total = 0u64;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let p = entry.path();
            let meta = fs::metadata(&p).unwrap();
            if meta.is_dir() {
                stack.push(p);
            } else {
                total += meta.len();
            }
        }
    }
    total
}

fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

fn stdout_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr_text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn json_stdout(out: &Output) -> serde_json::Value {
    let text = stdout_text(out);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "expected exactly one JSON line, got: {text:?}");
    serde_json::from_str(lines[0]).expect("stdout must be valid JSON")
}

fn dir_arg(path: &Path) -> &OsStr {
    path.as_os_str()
}

fn hidden_install_siblings(root: &Path) -> Vec<String> {
    match fs::read_dir(root) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".scarpa-install-"))
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn cli_version_help_and_usage_exit_codes() {
    let out = run_str(&stub_path(), &["--version"]);
    assert!(out.status.success());
    let line = stdout_text(&out);
    assert!(line.starts_with("scarpa-install "), "{line:?}");
    assert!(line.contains(scarpa_install::TARGET_TRIPLE));
    assert!(out.stderr.is_empty());

    let out = run_str(&uninstall_bin_path(), &["--version"]);
    assert!(out.status.success());
    assert!(stdout_text(&out).starts_with("scarpa-uninstall "));

    let out = run_str(&stub_path(), &["--help"]);
    assert!(out.status.success());
    let help = stdout_text(&out);
    for flag in [
        "--dir",
        "--yes",
        "--launch",
        "--no-shell-integration",
        "--force",
        "--json",
        "--quiet",
    ] {
        assert!(help.contains(flag), "help missing {flag}");
    }

    let out = run_str(&stub_path(), &["--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let err = stderr_text(&out);
    assert!(
        err.starts_with("scarpa-install for usage: "),
        "usage error line was {err:?}"
    );
    assert!(err.contains("--bogus"));

    let out = run_str(&stub_path(), &["positional"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run_str(&uninstall_bin_path(), &["--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).starts_with("scarpa-uninstall for usage: "));

    let out = run_str(&uninstall_bin_path(), &["--wait-ms", "999999"]);
    assert_eq!(out.status.code(), Some(2));

    // The bare stub has no appended payload: typed setup error, exit 1.
    let out = run_str(&stub_path(), &["--yes", "--json", "--no-shell-integration"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "json errors keep stdout empty");
    let err = stderr_text(&out);
    assert!(
        err.starts_with("scarpa-install for "),
        "typed error line was {err:?}"
    );
    assert!(
        err.contains("SCARPA-SETUP/1") || err.contains("payload footer"),
        "err was {err:?}"
    );
}

#[test]
fn install_json_layout_and_version_gate() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui 0.2.0");
    // Payload archive entry count and byte total. The FlatBin archive contains
    // the 4 staged payload files; the macOS bundle archive additionally
    // contains the generated Contents/Info.plist and Contents/PkgInfo.
    let (expected_files, expected_bytes) = match layout() {
        Layout::FlatBin => (4, payload_total_bytes(&payload)),
        Layout::MacApp => (
            6,
            payload_total_bytes(&payload)
                + scarpa_install::payload::info_plist_bytes("0.2.0").len() as u64
                + scarpa_install::payload::PKG_INFO_BYTES.len() as u64,
        ),
    };
    let setup_020 = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);

    // First install: --no-shell-integration, --yes, --json.
    let out = run(
        &setup_020,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--json"),
        ],
    );
    assert!(
        out.status.success(),
        "install failed: {}",
        stderr_text(&out)
    );
    assert!(out.stderr.is_empty(), "json mode suppresses progress");
    let report = json_stdout(&out);
    assert_eq!(report["ok"], true);
    assert_eq!(report["action"], "install");
    assert_eq!(report["status"], "installed");
    assert_eq!(report["version"], "0.2.0");
    assert_eq!(report["target"], host());
    assert_eq!(report["files"], expected_files);
    assert_eq!(report["bytes"], expected_bytes);
    assert!(report["elapsed_ms"].is_u64());
    assert_eq!(report["shell_integration"], false);
    assert_eq!(report["shell_integration_skipped"], true);
    assert_eq!(report["launched"], false);
    assert_eq!(
        fs::canonicalize(report["root"].as_str().unwrap()).unwrap(),
        fs::canonicalize(&root).unwrap()
    );
    assert!(report["timings"]["extract_ms"].is_u64());

    // Payload contents and layout.
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"tiny ui 0.2.0");
    assert_eq!(
        fs::read(installed_examples_dir(&root).join("gallery.json")).unwrap(),
        b"{\"schema\":\"scarpa.gallery/1\",\"examples\":[]}\n"
    );
    assert!(installed_examples_dir(&root)
        .join("starter.scarpa")
        .is_file());
    // No staging/backup leftovers.
    assert!(hidden_install_siblings(&root).is_empty());

    // Installed small uninstaller is the bare stub prefix.
    let uninstaller = installed_uninstaller(&root);
    assert!(uninstaller.is_file());
    assert_eq!(
        uninstaller.metadata().unwrap().len(),
        fs::metadata(stub_path()).unwrap().len()
    );

    // install.json manifest on FlatBin roots.
    if layout() == Layout::FlatBin {
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("install.json")).unwrap()).unwrap();
        assert_eq!(manifest["schema"], "scarpa.install/1");
        assert_eq!(manifest["version"], "0.2.0");
        assert_eq!(manifest["target"], host());
        assert_eq!(manifest["files"].as_array().unwrap().len(), 4);
        assert!(manifest["created_at"].as_str().unwrap().ends_with('Z'));
        let listed: Vec<&str> = manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(listed.iter().all(|f| f.starts_with("bin/")));
        assert!(
            listed.contains(&format!("bin/{}", payload_ui_name()).as_str()),
            "manifest files were {listed:?}"
        );
        assert!(listed.contains(&"bin/examples/gallery.json"));
    } else {
        assert!(!root.join("install.json").exists());
        let contents = root.join("Scarpa.app").join("Contents");
        let plist = fs::read_to_string(contents.join("Info.plist")).unwrap();
        assert!(plist.contains("<string>0.2.0</string>"), "plist: {plist}");
        assert_eq!(
            fs::read(contents.join("PkgInfo")).unwrap(),
            scarpa_install::payload::PKG_INFO_BYTES
        );
    }

    // Same version without --force is refused honestly (typed, exit 1, stdout empty).
    let out = run(
        &setup_020,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--json"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = stderr_text(&out);
    assert!(err.starts_with("scarpa-install for "), "{err:?}");
    assert!(err.contains("already installed"), "{err:?}");
    assert!(err.contains("--force"), "{err:?}");
    assert!(err.contains("scarpa-update"), "{err:?}");
    assert!(err.contains("0.2.0"), "{err:?}");
    // Existing install untouched.
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"tiny ui 0.2.0");

    // Older version without --force is refused too.
    let setup_010 = build_setup(tmp.path(), &payload, "0.1.0", Compression::Zstd);
    let out = run(
        &setup_010,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr_text(&out).contains("already installed"));
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"tiny ui 0.2.0");

    // A newer version replaces the old payload without --force.
    let payload_new = {
        let p = tmp.path().join("tiny-payload-030");
        fs::create_dir_all(p.join("examples")).unwrap();
        fs::write(p.join(payload_ui_name()), b"tiny ui 0.3.0").unwrap();
        fs::write(p.join(payload_core_name()), b"tiny loop 0.3.0").unwrap();
        fs::write(p.join("examples").join("gallery.json"), b"{}").unwrap();
        fs::write(p.join("examples").join("starter.scarpa"), b"SCMB030").unwrap();
        p
    };
    let setup_030 = build_setup(tmp.path(), &payload_new, "0.3.0", Compression::Deflate);
    let out = run(
        &setup_030,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "upgrade failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["version"], "0.3.0");
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"tiny ui 0.3.0");
    if layout() == Layout::FlatBin {
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("install.json")).unwrap()).unwrap();
        assert_eq!(manifest["version"], "0.3.0");
    }
    assert!(hidden_install_siblings(&root).is_empty());

    // --force allows replacing with an older version cleanly.
    let payload_forced = {
        let p = tmp.path().join("tiny-payload-015");
        fs::create_dir_all(p.join("examples")).unwrap();
        fs::write(p.join(payload_ui_name()), b"tiny ui 0.1.5").unwrap();
        fs::write(p.join(payload_core_name()), b"tiny loop 0.1.5").unwrap();
        fs::write(p.join("examples").join("gallery.json"), b"{}").unwrap();
        fs::write(p.join("examples").join("starter.scarpa"), b"SCMB015").unwrap();
        p
    };
    let setup_015 = build_setup(tmp.path(), &payload_forced, "0.1.5", Compression::Zstd);
    let out = run(
        &setup_015,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--force"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "force install failed: {}", stderr_text(&out));
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"tiny ui 0.1.5");
    // No .tmp files or staging leftovers in the root.
    let names: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(
        !names.iter().any(|n| n.contains(".tmp-") || n.starts_with(".scarpa-install-")),
        "unexpected leftover files: {names:?}"
    );
}

#[test]
fn corrupted_and_bare_setup_are_refused_before_writing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"good ui 0.2.0");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));

    // Corrupt one byte inside the appended payload (before the 256-byte footer).
    let good = fs::read(&setup).unwrap();
    let mut bad = good.clone();
    let idx = good.len() - 256 - 1;
    bad[idx] ^= 0x55;
    let bad_setup = tmp.path().join(format!(
        "bad-setup{}",
        if cfg!(windows) { ".exe" } else { "" }
    ));
    fs::write(&bad_setup, &bad).unwrap();
    make_executable(&bad_setup);
    let out = run(
        &bad_setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--force"),
            OsStr::new("--json"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = stderr_text(&out);
    assert!(err.starts_with("scarpa-install for "), "{err:?}");
    assert!(err.contains("sha256 mismatch"), "{err:?}");
    // Existing install is completely untouched, new staged copy never created.
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"good ui 0.2.0");
    assert!(hidden_install_siblings(&root).is_empty());

    // A setup targeting another target id is refused (typed layout error).
    let other_target = if host() == "windows-x64" {
        "linux-x64"
    } else {
        "windows-x64"
    };
    let foreign = tmp.path().join(format!(
        "foreign-setup{}",
        if cfg!(windows) { ".exe" } else { "" }
    ));
    append_setup(
        &stub_path(),
        &payload,
        other_target,
        "0.2.0",
        Compression::Zstd,
        &foreign,
    )
    .unwrap();
    make_executable(&foreign);
    let out = run(
        &foreign,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--force"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = stderr_text(&out);
    assert!(err.contains("does not match this host target"), "{err:?}");
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"good ui 0.2.0");

    // Truncated setup (footer cut off) is refused before writing.
    let trunc = tmp.path().join(format!(
        "trunc-setup{}",
        if cfg!(windows) { ".exe" } else { "" }
    ));
    fs::write(&trunc, &good[..good.len() - 10]).unwrap();
    make_executable(&trunc);
    let out = run(
        &trunc,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--force"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read(installed_ui(&root)).unwrap(), b"good ui 0.2.0");
}

#[test]
fn progress_and_quiet_modes() {
    let tmp = tempfile::tempdir().unwrap();
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);

    // Default human mode: progress on stderr, summary on stdout.
    let root1 = tmp.path().join("root-human");
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root1),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));
    let summary = stdout_text(&out);
    assert!(summary.contains("installed Scarpa 0.2.0"), "{summary:?}");
    let progress = stderr_text(&out);
    assert!(progress.contains("scarpa-install: extracting"), "{progress:?}");
    assert!(progress.contains("applying shell integration"), "{progress:?}");

    // --quiet suppresses both progress and the human summary (exit 0).
    let root2 = tmp.path().join("root-quiet");
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root2),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--quiet"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));
    assert!(out.stdout.is_empty(), "stdout was {:?}", stdout_text(&out));
    assert!(out.stderr.is_empty(), "stderr was {:?}", stderr_text(&out));
    assert!(installed_ui(&root2).is_file());
}

#[test]
fn launch_spawns_ui_when_requested() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root-launch");
    // Use a real tiny executable that exits immediately as the fake UI.
    let (ui_source, ui_name): (PathBuf, &str) = if cfg!(windows) {
        (
            PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
                .join("System32")
                .join("where.exe"),
            "scarpa-ui.exe",
        )
    } else if cfg!(target_os = "macos") {
        (PathBuf::from("/usr/bin/true"), "scarpa-ui")
    } else {
        (PathBuf::from("/bin/true"), "scarpa-ui")
    };
    assert!(ui_source.is_file(), "missing fixture exe {}", ui_source.display());
    let payload = tmp.path().join("launch-payload");
    fs::create_dir_all(payload.join("examples")).unwrap();
    fs::copy(&ui_source, payload.join(ui_name)).unwrap();
    fs::write(
        payload.join(payload_core_name()),
        b"tiny loop",
    )
    .unwrap();
    fs::write(payload.join("examples").join("gallery.json"), b"{}").unwrap();
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--json"),
            OsStr::new("--launch"),
        ],
    );
    assert!(out.status.success(), "launch install failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["launched"], true);
}

/// Guard kills a spawned fixture process even if an assertion fails.
struct ChildGuard(Option<Child>);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn spawn_fixture_process_in_payload(root: &Path) -> ChildGuard {
    let payload_dir = installed_payload_dir(root);
    if cfg!(windows) {
        let ping = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()))
            .join("System32")
            .join("PING.EXE");
        let fake = payload_dir.join("scarpa-relay.exe");
        fs::copy(&ping, &fake).unwrap();
        let child = Command::new(&fake)
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn copied ping as scarpa-relay.exe");
        ChildGuard(Some(child))
    } else {
        let sleep_src = if Path::new("/bin/sleep").exists() {
            PathBuf::from("/bin/sleep")
        } else {
            PathBuf::from("/usr/bin/sleep")
        };
        let fake = payload_dir.join("scarpa-relay");
        fs::copy(&sleep_src, &fake).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        }
        // As in run(), a sibling test thread holding a writable fixture descriptor
        // across fork can transiently yield ETXTBSY (errno 26) for this exec.
        let mut busy_retries = 0;
        let child = loop {
            match Command::new(&fake)
                .arg("30")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => break child,
                Err(e) if cfg!(unix)
                    && e.raw_os_error() == Some(26)
                    && busy_retries < 100 =>
                {
                    busy_retries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => panic!("spawn copied sleep as scarpa-relay: {e}"),
            }
        };
        ChildGuard(Some(child))
    }
}

#[test]
fn uninstall_removes_install_only_and_preserves_user_and_updater_state() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));

    // Simulated updater state siblings in the root (must be preserved).
    fs::create_dir_all(root.join("bin.previous")).unwrap();
    fs::write(root.join("bin.previous").join("scarpa-ui.exe"), b"old").unwrap();
    fs::create_dir_all(root.join("bin.next")).unwrap();
    fs::write(root.join("bin.next").join("scarpa-ui.exe"), b"next").unwrap();
    // Simulated user data dirs (must be untouched).
    let user = tmp.path().join("user-state");
    fs::create_dir_all(user.join("plans")).unwrap();
    fs::create_dir_all(user.join("models")).unwrap();
    fs::create_dir_all(user.join("updates")).unwrap();
    fs::write(user.join("plans").join("my-house.scarpa"), b"SCMB plan").unwrap();
    fs::write(user.join("settings.json"), b"{\"theme\":\"dark\"}").unwrap();
    fs::write(user.join("models").join("voice.bin"), b"model-bytes").unwrap();
    fs::write(user.join("updates").join("state.json"), b"{}").unwrap();

    let out = run(
        &uninstall_bin_path(),
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--wait-ms"),
            OsStr::new("0"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "uninstall failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["ok"], true);
    assert_eq!(report["action"], "uninstall");
    assert_eq!(report["status"], "uninstalled");
    assert_eq!(report["payload_removed"], true);
    assert_eq!(report["manifest_removed"], layout() == Layout::FlatBin);
    assert_eq!(report["uninstaller_removed"], true);
    assert_eq!(report["version"], "0.2.0");
    assert_eq!(report["shell_integration_skipped"], true);
    assert!(!installed_payload_dir(&root).exists());
    assert!(!installed_uninstaller(&root).exists());
    if layout() == Layout::FlatBin {
        assert!(!root.join("install.json").exists());
    }
    // Updater state siblings preserved; user data untouched.
    assert!(root.join("bin.previous").join("scarpa-ui.exe").is_file());
    assert!(root.join("bin.next").join("scarpa-ui.exe").is_file());
    assert_eq!(fs::read(user.join("plans").join("my-house.scarpa")).unwrap(), b"SCMB plan");
    assert_eq!(fs::read(user.join("settings.json")).unwrap(), b"{\"theme\":\"dark\"}");
    assert_eq!(fs::read(user.join("models").join("voice.bin")).unwrap(), b"model-bytes");
    assert_eq!(fs::read(user.join("updates").join("state.json")).unwrap(), b"{}");

    // Second uninstall with no payload/manifest/uninstaller is a typed error.
    let out = run(
        &uninstall_bin_path(),
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--json"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = stderr_text(&out);
    assert!(err.starts_with("scarpa-uninstall for "), "{err:?}");
    assert!(err.contains("not installed"), "{err:?}");
}

#[test]
fn installed_uninstaller_infers_root_from_its_location() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));
    let uninstaller = installed_uninstaller(&root);
    assert!(uninstaller.is_file());
    // Capture the canonical root before uninstall: on FlatBin hosts the
    // uninstaller removes the now-empty root directory itself.
    let expected_root = fs::canonicalize(&root).unwrap();
    // Run the installed copy with no --dir: it infers the root from its own path.
    let out = run(
        &uninstaller,
        &[
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--wait-ms"),
            OsStr::new("0"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "installed uninstaller failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    let reported_root = Path::new(report["root"].as_str().unwrap());
    let reported_canon = match fs::canonicalize(reported_root) {
        Ok(p) => p,
        Err(_) => {
            // The flat root is removed when empty; its parent still exists.
            let parent = reported_root.parent().expect("reported root has a parent");
            fs::canonicalize(parent)
                .expect("reported root parent exists")
                .join(reported_root.file_name().expect("reported root has a name"))
        }
    };
    assert_eq!(reported_canon, expected_root);
    assert_eq!(report["payload_removed"], true);
    assert!(!installed_payload_dir(&root).exists());
    if cfg!(windows) {
        // Windows cannot remove the running uninstaller executable; running it
        // again is an honest no-op success (nothing left to remove).
        assert_eq!(report["uninstaller_removed"], false);
        assert!(uninstaller.is_file());
        let out = run(
            &uninstaller,
            &[
                OsStr::new("--no-shell-integration"),
                OsStr::new("--yes"),
                OsStr::new("--wait-ms"),
                OsStr::new("0"),
                OsStr::new("--json"),
            ],
        );
        assert!(out.status.success(), "{}", stderr_text(&out));
        let again = json_stdout(&out);
        assert_eq!(again["payload_removed"], false);
    } else {
        assert_eq!(report["uninstaller_removed"], true);
        assert!(!uninstaller.exists());
    }
}

#[test]
fn uninstall_refuses_while_a_process_from_this_install_is_running() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));

    let guard = spawn_fixture_process_in_payload(&root);
    // Give the OS a moment to make the process image path visible.
    std::thread::sleep(std::time::Duration::from_millis(250));
    let started = std::time::Instant::now();
    let out = run(
        &uninstall_bin_path(),
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--wait-ms"),
            OsStr::new("100"),
            OsStr::new("--json"),
        ],
    );
    let elapsed = started.elapsed();
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr_text(&out));
    assert!(out.stdout.is_empty());
    let err = stderr_text(&out);
    assert!(err.starts_with("scarpa-uninstall for "), "{err:?}");
    assert!(err.contains("processes from this install are still running"), "{err:?}");
    assert!(err.contains("scarpa-relay"), "{err:?}");
    // Bounded wait: returned after the 100 ms wait, not some long timeout.
    assert!(elapsed < std::time::Duration::from_secs(5), "took {elapsed:?}");
    // Refusal leaves the payload untouched.
    assert!(installed_ui(&root).is_file());
    assert!(installed_payload_dir(&root).exists());

    drop(guard);
    // Give Windows a moment to release the image file handle.
    std::thread::sleep(std::time::Duration::from_millis(150));
    let out = run(
        &uninstall_bin_path(),
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--wait-ms"),
            OsStr::new("2000"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "uninstall after exit failed: {}", stderr_text(&out));
    assert!(!installed_payload_dir(&root).exists());
}

#[cfg(windows)]
fn reg_query(key: &str, value: Option<&str>) -> Output {
    let mut cmd = Command::new("reg.exe");
    cmd.args(["query", key]);
    if let Some(v) = value {
        cmd.args(["/v", v]);
    }
    cmd.stdin(Stdio::null()).output().expect("run reg.exe query")
}

#[cfg(windows)]
struct RegCleanup(String);
#[cfg(windows)]
impl Drop for RegCleanup {
    fn drop(&mut self) {
        let _ = Command::new("reg.exe")
            .args(["delete", &self.0, "/f"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(windows)]
#[test]
fn windows_shell_integration_end_to_end_in_isolated_registry_and_appdata() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let appdata = tmp.path().join("appdata-roaming");
    fs::create_dir_all(&appdata).unwrap();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let test_root = format!(
        r"Software\ScarpaInstallTest\t{}_{}",
        std::process::id(),
        nanos
    );
    let _cleanup = RegCleanup(test_root.clone());
    let hkcu = format!(r"HKCU\{test_root}");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);

    // Real shell integration: COM shortcut into temp APPDATA + HKCU registry
    // under the isolated test prefix (never the user's real Software\Scarpa).
    let out = Command::new(&setup)
        .args(["--dir"])
        .arg(&root)
        .args(["--yes", "--json"])
        .env("APPDATA", &appdata)
        .env("SCARPA_INSTALL_TEST_REGISTRY_ROOT", &test_root)
        .stdin(Stdio::null())
        .output()
        .expect("run setup");
    assert!(out.status.success(), "install failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["shell_integration"], true);
    assert_eq!(report["shell_integration_skipped"], false);
    let actions = report["integration_actions"].as_array().unwrap();
    assert!(actions.iter().any(|a| a.as_str().unwrap().contains("shortcut")));
    assert!(actions.iter().any(|a| a.as_str().unwrap().contains("registry")));

    let shortcut = appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Scarpa.lnk");
    assert!(shortcut.is_file(), "shortcut missing at {}", shortcut.display());
    assert!(shortcut.metadata().unwrap().len() > 0);
    assert!(hidden_install_siblings(&root).is_empty());

    // Registry contents.
    let software = format!(r"{hkcu}\Software\Scarpa");
    let q = reg_query(&software, Some("InstallDir"));
    assert!(q.status.success(), "{}", stderr_text(&q));
    assert!(
        stdout_text(&q).to_ascii_lowercase().contains(&root.display().to_string().to_ascii_lowercase()),
        "InstallDir query: {}",
        stdout_text(&q)
    );
    let q = reg_query(&software, Some("Version"));
    assert!(q.status.success());
    assert!(stdout_text(&q).contains("0.2.0"));
    let uninstall = format!(r"{hkcu}\Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa");
    for (value, expected) in [
        ("DisplayName", "Scarpa"),
        ("DisplayVersion", "0.2.0"),
        ("Publisher", "Scarpa"),
    ] {
        let q = reg_query(&uninstall, Some(value));
        assert!(q.status.success(), "{value}: {}", stderr_text(&q));
        assert!(stdout_text(&q).contains(expected), "{value}: {}", stdout_text(&q));
    }
    let q = reg_query(&uninstall, Some("UninstallString"));
    assert!(q.status.success());
    assert!(stdout_text(&q).contains("scarpa-uninstall.exe"));
    let q = reg_query(&uninstall, Some("NoModify"));
    assert!(q.status.success());
    assert!(stdout_text(&q).contains("0x1"));
    let q = reg_query(&uninstall, Some("NoRepair"));
    assert!(q.status.success());
    let assoc_cmd = format!(r"{hkcu}\Software\Classes\Scarpa.Plan\shell\open\command");
    let q = reg_query(&assoc_cmd, None);
    assert!(q.status.success(), "{}", stderr_text(&q));
    assert!(stdout_text(&q).contains("scarpa-ui.exe"));
    assert!(stdout_text(&q).contains("\"%1\""));
    let ext = format!(r"{hkcu}\Software\Classes\.scarpa");
    let q = reg_query(&ext, None);
    assert!(q.status.success(), "{}", stderr_text(&q));
    assert!(stdout_text(&q).contains("Scarpa.Plan"));
    let q = reg_query(&format!(r"{hkcu}\Software\Classes\.scarra"), None);
    assert!(!q.status.success(), "typo extension must not be registered");

    // Uninstall with real integration removal: removes shortcut + our keys and
    // the payload, and leaves unrelated test-root siblings alone.
    let marker_key = format!(r"{hkcu}\Software\ScarpaInstallTestOther");
    let _ = Command::new("reg.exe")
        .args(["add", &marker_key, "/ve", "/d", "keep", "/f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let out = Command::new(uninstall_bin_path())
        .args(["--dir"])
        .arg(&root)
        .args(["--yes", "--wait-ms", "0", "--json"])
        .env("APPDATA", &appdata)
        .env("SCARPA_INSTALL_TEST_REGISTRY_ROOT", &test_root)
        .stdin(Stdio::null())
        .output()
        .expect("run uninstaller");
    assert!(out.status.success(), "uninstall failed: {}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["payload_removed"], true);
    let actions = report["integration_actions"].as_array().unwrap();
    assert!(actions.iter().any(|a| a.as_str().unwrap().contains("removed shortcut")));
    assert!(actions.iter().any(|a| a.as_str().unwrap().contains("Software\\Scarpa")));
    assert!(!shortcut.exists(), "shortcut must be removed");
    assert!(!reg_query(&software, None).status.success());
    assert!(!reg_query(&uninstall, None).status.success());
    assert!(!reg_query(&format!(r"{hkcu}\Software\Classes\Scarpa.Plan"), None).status.success());
    assert!(!reg_query(&ext, None).status.success());
    assert!(!installed_payload_dir(&root).exists());
    let _ = Command::new("reg.exe")
        .args(["delete", &marker_key, "/f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[test]
fn uninstall_alias_flag_on_installer_binary() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("install-root");
    let payload = make_tiny_payload(tmp.path(), b"tiny ui");
    let setup = build_setup(tmp.path(), &payload, "0.2.0", Compression::Zstd);
    let out = run(
        &setup,
        &[
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));
    let out = run(
        &stub_path(),
        &[
            OsStr::new("--uninstall"),
            OsStr::new("--dir"),
            dir_arg(&root),
            OsStr::new("--no-shell-integration"),
            OsStr::new("--yes"),
            OsStr::new("--wait-ms=0"),
            OsStr::new("--json"),
        ],
    );
    assert!(out.status.success(), "{}", stderr_text(&out));
    let report = json_stdout(&out);
    assert_eq!(report["action"], "uninstall");
    assert_eq!(report["payload_removed"], true);
    assert!(!installed_payload_dir(&root).exists());
}
