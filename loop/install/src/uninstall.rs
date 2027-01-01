//! Uninstall orchestration: process guard, shell integration removal, payload
//! and manifest removal. User plans/settings/models and updater state
//! (`updates/`, `bin.previous`, `bin.next`, `Scarpa.previous.app`,
//! `Scarpa.next.app`) are never touched.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{InstallError, InstallResult};
use crate::install::{detect_installed, InstalledState};
use crate::process::{format_running_processes, wait_for_installed_processes, DEFAULT_PROCESS_WAIT};
use crate::shell;
use crate::target::{
    default_install_root, host_layout, host_target, manifest_path, payload_dir, uninstaller_path,
    Layout,
};
use crate::time::PhaseTimer;
use crate::util::{remove_dir_if_exists, remove_file_if_exists};

pub const UNINSTALL_SCHEMA: &str = "scarpa.install.uninstall.result/1";

#[derive(Debug, Clone)]
pub struct UninstallOptions {
    pub dir: Option<PathBuf>,
    pub no_shell_integration: bool,
    /// Bounded wait for processes from this install to exit before refusing.
    pub wait: Duration,
}

impl Default for UninstallOptions {
    fn default() -> Self {
        UninstallOptions {
            dir: None,
            no_shell_integration: false,
            wait: DEFAULT_PROCESS_WAIT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UninstallReport {
    pub schema: String,
    pub ok: bool,
    pub action: String,
    pub status: String,
    pub root: String,
    pub payload_dir: String,
    pub version: Option<String>,
    pub target: String,
    pub payload_removed: bool,
    pub manifest_removed: bool,
    pub uninstaller_removed: bool,
    pub shell_integration_skipped: bool,
    pub integration_actions: Vec<String>,
    pub elapsed_ms: u64,
}

/// Cargo profile directories (`target/debug`, `target/release`, or under a
/// custom `CARGO_TARGET_DIR` such as `cargo-target/debug`), where a directly
/// built `scarpa-uninstall` binary lives rather than an installed copy.
fn is_cargo_artifact_dir(dir: &Path) -> bool {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let profile_like = name == "debug"
        || name == "release"
        || name.starts_with("debug-")
        || name.starts_with("release-")
        || name.contains("-unknown-");
    let parent_like_target = dir
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase().ends_with("target"))
        .unwrap_or(false);
    profile_like && parent_like_target
}

/// Resolve the root to uninstall:
/// 1. explicit `--dir`,
/// 2. the parent directory of a running installed `scarpa-uninstall` binary
///    (a cargo-built standalone binary under `.../target|*-target/debug|release`
///    falls through),
/// 3. the platform default install root.
pub fn resolve_uninstall_root(
    explicit: Option<&Path>,
    current_exe: Option<&Path>,
) -> InstallResult<PathBuf> {
    if let Some(dir) = explicit {
        if dir.as_os_str().is_empty() {
            return Err(InstallError::usage("--dir must not be empty"));
        }
        return Ok(dir.to_path_buf());
    }
    if let Some(exe) = current_exe {
        let is_uninstaller_name = exe
            .file_name()
            .map(|n| {
                let s = n.to_string_lossy().to_ascii_lowercase();
                s == "scarpa-uninstall" || s == "scarpa-uninstall.exe"
            })
            .unwrap_or(false);
        if is_uninstaller_name {
            if let Some(parent) = exe.parent() {
                if !parent.as_os_str().is_empty() && !is_cargo_artifact_dir(parent) {
                    return Ok(parent.to_path_buf());
                }
            }
        }
    }
    default_install_root()
}

/// Uninstall the payload and shell integration at the resolved root.
pub fn uninstall(
    opts: &UninstallOptions,
    progress: &mut dyn FnMut(&str),
) -> InstallResult<UninstallReport> {
    let current_exe = std::env::current_exe().ok();
    uninstall_with_current_exe(opts, progress, current_exe.as_deref())
}

/// Testable entry: `current_exe` decides root inference and self-removal.
pub fn uninstall_with_current_exe(
    opts: &UninstallOptions,
    progress: &mut dyn FnMut(&str),
    current_exe: Option<&Path>,
) -> InstallResult<UninstallReport> {
    let timer = PhaseTimer::start();
    let target = host_target()?;
    let layout = host_layout()?;
    let root = resolve_uninstall_root(opts.dir.as_deref(), current_exe)?;
    let payload = payload_dir(&root, layout);
    let manifest = manifest_path(&root, layout);
    let uninstaller = uninstaller_path(&root, layout);
    let self_canon = current_exe.and_then(|p| fs::canonicalize(p).ok());
    let uninstaller_is_self = self_canon.is_some()
        && fs::canonicalize(&uninstaller)
            .map(|u| Some(u) == self_canon)
            .unwrap_or(false);

    let payload_exists = fs::symlink_metadata(&payload).is_ok();
    let manifest_exists = manifest
        .as_ref()
        .map(|p| fs::symlink_metadata(p).is_ok())
        .unwrap_or(false);
    if !payload_exists && !manifest_exists && !uninstaller_is_self {
        return Err(InstallError::layout(
            root.display().to_string(),
            format!(
                "Scarpa is not installed at {} (no payload, install manifest or installed uninstaller found)",
                root.display()
            ),
        ));
    }
    let version = match detect_installed(&root, target, layout) {
        InstalledState::VersionKnown(v) => Some(v),
        InstalledState::NotInstalled | InstalledState::VersionUnknown => None,
    };

    // Process guard: refuse while anything runs from the installed payload.
    // Wait bounded so an exiting UI can finish; never force through.
    progress("checking for running Scarpa processes");
    let running = wait_for_installed_processes(&payload, opts.wait);
    if !running.is_empty() {
        return Err(InstallError::process(
            root.display().to_string(),
            format!(
                "processes from this install are still running: {}; close them and retry",
                format_running_processes(&running)
            ),
        ));
    }

    // Remove shell integration first: if it fails, the payload is still intact
    // and the failure is reported honestly.
    progress("removing shell integration");
    let integration = shell::remove_integration(&root, opts.no_shell_integration)?;

    let mut payload_removed = false;
    if payload_exists {
        progress(&format!("removing payload {}", payload.display()));
        remove_dir_if_exists(&payload)?;
        payload_removed = true;
    }
    let mut manifest_removed = false;
    if let Some(mp) = &manifest {
        if fs::symlink_metadata(mp).is_ok() {
            remove_file_if_exists(mp)?;
            manifest_removed = true;
        }
    }
    let mut uninstaller_removed = false;
    if fs::symlink_metadata(&uninstaller).is_ok() {
        if uninstaller_is_self && cfg!(windows) {
            // Windows cannot delete the running executable; it stays beside the
            // (now removed) payload. The root directory itself is preserved
            // because it may also hold updater state siblings.
        } else {
            match fs::remove_file(&uninstaller) {
                Ok(()) => uninstaller_removed = true,
                Err(e) if uninstaller_is_self => {
                    // Some Unix filesystems/AV scanners can briefly lock it;
                    // payload removal already succeeded, so report honestly.
                    let _ = e;
                }
                Err(e) => return Err(InstallError::io(&uninstaller, &e)),
            }
        }
    }
    // FlatBin: remove the root only if it is now empty (updater siblings and
    // any user-placed files keep it alive). macOS root is ~/Applications or a
    // user-chosen parent: never remove it.
    if layout == Layout::FlatBin {
        let _ = fs::remove_dir(&root);
    }

    let integration_actions = integration.actions;
    Ok(UninstallReport {
        schema: UNINSTALL_SCHEMA.to_string(),
        ok: true,
        action: "uninstall".to_string(),
        status: "uninstalled".to_string(),
        root: root.display().to_string(),
        payload_dir: payload.display().to_string(),
        version,
        target: target.to_string(),
        payload_removed,
        manifest_removed,
        uninstaller_removed,
        shell_integration_skipped: opts.no_shell_integration,
        integration_actions,
        elapsed_ms: timer.total_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::atomic_write_bytes;

    #[test]
    fn root_resolution_prefers_flag_then_installed_uninstaller_then_default() {
        let dir = tempfile::tempdir().unwrap();
        let flag_root = dir.path().join("explicit");
        let resolved = resolve_uninstall_root(Some(&flag_root), None).unwrap();
        assert_eq!(resolved, flag_root);
        assert!(resolve_uninstall_root(Some(Path::new("")), None).is_err());

        // An installed uninstaller infers its parent when that parent looks like
        // an install root.
        let root = dir.path().join("Scarpa");
        fs::create_dir_all(root.join("bin")).unwrap();
        let exe = root.join(format!("scarpa-uninstall{}", std::env::consts::EXE_SUFFIX));
        fs::write(&exe, b"stub").unwrap();
        assert_eq!(
            resolve_uninstall_root(None, Some(&exe)).unwrap(),
            root
        );
        // A cargo-target uninstaller binary outside an install root falls back
        // to the platform default root.
        let elsewhere = dir.path().join("target").join("debug").join("scarpa-uninstall");
        assert_eq!(
            resolve_uninstall_root(None, Some(&elsewhere)).unwrap(),
            default_install_root().unwrap()
        );
    }

    #[test]
    fn uninstall_refuses_when_nothing_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("empty-root");
        fs::create_dir_all(&root).unwrap();
        let opts = UninstallOptions {
            dir: Some(root),
            no_shell_integration: true,
            wait: Duration::from_millis(0),
        };
        let mut progress = |_: &str| {};
        let err = uninstall_with_current_exe(&opts, &mut progress, None).unwrap_err();
        assert!(matches!(err, InstallError::Layout { .. }), "{err:?}");
    }

    #[test]
    fn uninstall_removes_payload_manifest_and_uninstaller_but_keeps_user_state() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Scarpa");
        let layout = host_layout().unwrap();
        let payload = payload_dir(&root, layout);
        let (sibling_a, sibling_b) = match layout {
            Layout::FlatBin => {
                fs::create_dir_all(payload.join("examples")).unwrap();
                let ui_name = if cfg!(windows) { "scarpa-ui.exe" } else { "scarpa-ui" };
                fs::write(payload.join(ui_name), b"ui").unwrap();
                fs::write(payload.join("examples").join("gallery.json"), b"{}").unwrap();
                let manifest = crate::install::InstallManifest {
                    schema: crate::install::INSTALL_MANIFEST_SCHEMA.to_string(),
                    version: "0.1.0".to_string(),
                    target: host_target().unwrap_or("windows-x64").to_string(),
                    files: vec![format!("bin/{ui_name}")],
                    file_count: 1,
                    created_at: "2027-01-01T00:00:00Z".to_string(),
                };
                let mut text = serde_json::to_string_pretty(&manifest).unwrap();
                text.push('\n');
                atomic_write_bytes(&root.join("install.json"), text.as_bytes()).unwrap();
                // Updater state siblings and user data that must survive.
                fs::create_dir_all(root.join("bin.previous")).unwrap();
                fs::write(root.join("bin.previous").join(ui_name), b"old").unwrap();
                fs::create_dir_all(root.join("bin.next")).unwrap();
                fs::write(root.join("bin.next").join(ui_name), b"next").unwrap();
                ("bin.previous", "bin.next")
            }
            Layout::MacApp => {
                let macos = payload.join("Contents").join("MacOS");
                fs::create_dir_all(&macos).unwrap();
                fs::write(macos.join("scarpa-ui"), b"ui").unwrap();
                fs::write(
                    payload.join("Contents").join("Info.plist"),
                    b"<?xml version=\"1.0\"?><plist><dict><key>CFBundleShortVersionString</key><string>0.1.0</string></dict></plist>",
                )
                .unwrap();
                fs::create_dir_all(root.join("Scarpa.previous.app")).unwrap();
                fs::write(root.join("Scarpa.previous.app").join("marker"), b"old").unwrap();
                fs::create_dir_all(root.join("Scarpa.next.app")).unwrap();
                fs::write(root.join("Scarpa.next.app").join("marker"), b"next").unwrap();
                ("Scarpa.previous.app", "Scarpa.next.app")
            }
        };
        let uninstaller = root.join(format!("scarpa-uninstall{}", std::env::consts::EXE_SUFFIX));
        fs::write(&uninstaller, b"stub").unwrap();
        let settings_dir = dir.path().join("settings");
        fs::create_dir_all(&settings_dir).unwrap();
        fs::write(settings_dir.join("settings.json"), b"{\"keep\":true}").unwrap();

        let opts = UninstallOptions {
            dir: Some(root.clone()),
            no_shell_integration: true,
            wait: Duration::from_millis(0),
        };
        let mut progress = |_: &str| {};
        let report = uninstall_with_current_exe(&opts, &mut progress, None).unwrap();
        assert!(report.payload_removed);
        match layout {
            Layout::FlatBin => assert!(report.manifest_removed),
            Layout::MacApp => assert!(!report.manifest_removed),
        }
        assert!(report.uninstaller_removed);
        assert_eq!(report.version, Some("0.1.0".to_string()));
        assert!(!payload.exists());
        assert!(!root.join("install.json").exists());
        assert!(!uninstaller.exists());
        // Updater state siblings are untouched, so the root remains.
        assert!(root.join(sibling_a).exists());
        assert!(root.join(sibling_b).exists());
        assert_eq!(
            fs::read(settings_dir.join("settings.json")).unwrap(),
            b"{\"keep\":true}"
        );
        // Running it again now reports not installed (typed error).
        let err = uninstall_with_current_exe(&opts, &mut progress, None).unwrap_err();
        assert!(matches!(err, InstallError::Layout { .. }));
    }
}
