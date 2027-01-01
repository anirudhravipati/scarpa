//! Install orchestration: version gate, atomic sibling staging/swap, uninstaller
//! copy, install manifest, shell integration, commit/rollback, optional launch.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::archive::{parse_archive, ExtractLimits};
use crate::error::{InstallError, InstallResult};
use crate::extract::{extract_entries_to_dir, validate_extracted_layout};
use crate::payload::{read_current_setup_payload, read_setup_payload, write_stub_prefix};
use crate::semver::{parse_version, SemVer};
use crate::shell::{self, IntegrationReport};
use crate::target::{
    host_target, layout_for_target, manifest_path, payload_dir, resolve_install_root, ui_binary,
    uninstaller_path, Layout,
};
use crate::time::{utc_now_iso8601, millis_u64, PhaseTimer};
use crate::util::{
    atomic_write_bytes, hidden_sibling, remove_dir_if_exists, remove_file_if_exists, temp_suffix,
};

pub const INSTALL_MANIFEST_SCHEMA: &str = "scarpa.install/1";
pub const RESULT_SCHEMA: &str = "scarpa.install.result/1";
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallManifest {
    pub schema: String,
    pub version: String,
    pub target: String,
    /// Payload files relative to the install root (e.g. `bin/scarpa-ui.exe`).
    pub files: Vec<String>,
    pub file_count: u64,
    pub created_at: String,
}

/// Read and validate `<root>/install.json`; `None` when missing or unreadable
/// (an unreadable manifest means "installed version unknown", never a guess).
pub fn read_install_manifest(path: &Path) -> Option<InstallManifest> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let m: InstallManifest = serde_json::from_slice(&bytes).ok()?;
    if m.schema != INSTALL_MANIFEST_SCHEMA || m.version.is_empty() || m.target.is_empty() {
        return None;
    }
    Some(m)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledState {
    NotInstalled,
    VersionKnown(String),
    VersionUnknown,
}

/// Determine whether a payload already exists at `root` and, if so, its version
/// from the install manifest (FlatBin), HKCU registry (Windows fallback) or
/// `Scarpa.app/Contents/Info.plist` (macOS).
pub fn detect_installed(root: &Path, target: &str, layout: Layout) -> InstalledState {
    let payload = payload_dir(root, layout);
    if fs::symlink_metadata(&payload).is_err() {
        return InstalledState::NotInstalled;
    }
    if let Some(mp) = manifest_path(root, layout) {
        if let Some(m) = read_install_manifest(&mp) {
            if m.target == target && SemVer::parse(&m.version).is_ok() {
                return InstalledState::VersionKnown(m.version);
            }
        }
    }
    #[cfg(windows)]
    {
        if target == "windows-x64" {
            if let Some(v) = crate::win_shell::registry_version_for_root(root) {
                if SemVer::parse(&v).is_ok() {
                    return InstalledState::VersionKnown(v);
                }
            }
        }
    }
    if layout == Layout::MacApp {
        if let Some(v) = crate::macos_shell::macos_installed_version(root) {
            if SemVer::parse(&v).is_ok() {
                return InstalledState::VersionKnown(v);
            }
        }
    }
    InstalledState::VersionUnknown
}

#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    pub dir: Option<PathBuf>,
    pub launch: bool,
    pub no_shell_integration: bool,
    pub force: bool,
    /// Accepted for CLI symmetry: Linux uses it automatically when
    /// `~/.local/bin` exists; macOS only with this flag.
    pub bin_link: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TimingReport {
    pub read_verify_ms: u64,
    pub decompress_ms: u64,
    pub extract_ms: u64,
    pub swap_ms: u64,
    pub shell_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallReport {
    pub schema: String,
    pub ok: bool,
    pub action: String,
    pub status: String,
    pub root: String,
    pub payload_dir: String,
    pub version: String,
    pub target: String,
    pub files: u64,
    pub bytes: u64,
    pub elapsed_ms: u64,
    pub shell_integration: bool,
    pub shell_integration_skipped: bool,
    pub integration_actions: Vec<String>,
    pub launched: bool,
    pub created_at: String,
    pub timings: TimingReport,
}

/// Install from the currently running setup executable (`current_exe`).
pub fn install_self(
    opts: &InstallOptions,
    progress: &mut dyn FnMut(&str),
) -> InstallResult<InstallReport> {
    let setup = read_current_setup_payload()?;
    install_validated(&setup, opts, progress)
}

/// Install from an arbitrary setup executable path (library/tests).
pub fn install_from_path(
    setup_path: &Path,
    opts: &InstallOptions,
    progress: &mut dyn FnMut(&str),
) -> InstallResult<InstallReport> {
    let setup = read_setup_payload(setup_path)?;
    install_validated(&setup, opts, progress)
}

/// Install using a setup payload that has already been read and validated.
pub fn install_validated(
    setup: &crate::payload::SetupPayload,
    opts: &InstallOptions,
    progress: &mut dyn FnMut(&str),
) -> InstallResult<InstallReport> {
    let mut timer = PhaseTimer::start();
    let target = host_target()?;
    let layout = layout_for_target(target)?;
    let root = resolve_install_root(opts.dir.as_deref())?;
    let footer = &setup.footer;
    if footer.target != target {
        return Err(InstallError::layout(
            setup.setup_path.display().to_string(),
            format!(
                "setup target {} does not match this host target {target}",
                footer.target
            ),
        ));
    }
    let subject = setup.setup_path.display().to_string();
    let limits = ExtractLimits::default();
    let entries = parse_archive(
        &setup.archive_bytes,
        &limits,
        Some(footer.entry_count as u64),
        &subject,
    )?;
    let file_count = entries.len() as u64;
    let total_bytes: u64 = entries.iter().map(|e| e.data.len() as u64).sum();
    let version = footer.version.clone();
    timer.split_ms();

    // Version gate: refuse same/newer/unknown unless --force.
    let existing = detect_installed(&root, target, layout);
    let existing_version: Option<String> = match &existing {
        InstalledState::NotInstalled => None,
        InstalledState::VersionKnown(v) => Some(v.clone()),
        InstalledState::VersionUnknown => None,
    };
    match &existing {
        InstalledState::NotInstalled => {}
        InstalledState::VersionUnknown => {
            if !opts.force {
                return Err(InstallError::AlreadyInstalled {
                    root: root.display().to_string(),
                    installed: "unknown".to_string(),
                    incoming: version,
                });
            }
        }
        InstalledState::VersionKnown(installed) => {
            let installed_v = parse_version(installed, &root.display().to_string())?;
            let incoming_v = parse_version(&version, &root.display().to_string())?;
            if !opts.force && incoming_v.precedence(&installed_v) != Ordering::Greater {
                return Err(InstallError::AlreadyInstalled {
                    root: root.display().to_string(),
                    installed: installed.clone(),
                    incoming: version,
                });
            }
        }
    }

    // Root must be a directory if it exists.
    match fs::metadata(&root) {
        Ok(m) if !m.is_dir() => {
            return Err(InstallError::io_reason(
                &root,
                "install root exists and is not a directory",
            ))
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(InstallError::io(&root, &e)),
    }
    let root_created = !root.exists();
    fs::create_dir_all(&root).map_err(|e| InstallError::io(&root, &e))?;

    let suffix = temp_suffix();
    let staging = hidden_sibling(&root, "stage", &suffix);
    let target_dir = payload_dir(&root, layout);
    progress(&format!(
        "extracting {file_count} files ({total_bytes} bytes) into {}",
        target_dir.display()
    ));
    let extract_res = extract_entries_to_dir(&entries, &staging, &limits);
    let extract_ms = timer.split_ms();
    if let Err(e) = extract_res {
        let _ = remove_dir_if_exists(&staging);
        if root_created {
            let _ = fs::remove_dir(&root);
        }
        return Err(e);
    }
    if let Err(e) = validate_extracted_layout(target, &staging, &entries) {
        let _ = remove_dir_if_exists(&staging);
        if root_created {
            let _ = fs::remove_dir(&root);
        }
        return Err(e);
    }

    // ---- Swap payload into place (sibling rename, old moved aside) ---------
    let backup = hidden_sibling(&root, "previous", &suffix);
    let staged_payload = match layout {
        Layout::FlatBin => staging.clone(),
        Layout::MacApp => staging.join("Scarpa.app"),
    };
    let had_existing = fs::symlink_metadata(&target_dir).is_ok();
    if had_existing {
        if let Err(e) = fs::rename(&target_dir, &backup) {
            let _ = remove_dir_if_exists(&staging);
            if root_created {
                let _ = fs::remove_dir(&root);
            }
            return Err(InstallError::io(&target_dir, &e));
        }
    }
    if let Err(e) = fs::rename(&staged_payload, &target_dir) {
        if had_existing {
            let _ = fs::rename(&backup, &target_dir);
        }
        let _ = remove_dir_if_exists(&staging);
        if root_created {
            let _ = fs::remove_dir(&root);
        }
        return Err(InstallError::io(&target_dir, &e));
    }
    if layout == Layout::MacApp {
        // staging now holds only an empty parent directory.
        let _ = fs::remove_dir(&staging);
    }

    // ---- Uninstaller (bare stub prefix copied as scarpa-uninstall) ---------
    let uninstaller = uninstaller_path(&root, layout);
    let mut uninstaller_backup: Option<PathBuf> = None;
    if fs::symlink_metadata(&uninstaller).is_ok() {
        let bak = hidden_sibling(&root, "uninstaller-old", &suffix);
        if let Err(e) = fs::rename(&uninstaller, &bak) {
            let _ = remove_dir_if_exists(&target_dir);
            if had_existing {
                let _ = fs::rename(&backup, &target_dir);
            }
            return Err(InstallError::io(&uninstaller, &e));
        }
        uninstaller_backup = Some(bak);
    }
    let uninstaller_tmp = hidden_sibling(&root, "uninstaller-new", &suffix);
    if let Err(e) = write_stub_prefix(&setup.setup_path, setup.stub_len, &uninstaller_tmp) {
        let _ = remove_file_if_exists(&uninstaller_tmp);
        if let Some(b) = &uninstaller_backup {
            let _ = fs::rename(b, &uninstaller);
        }
        let _ = remove_dir_if_exists(&target_dir);
        if had_existing {
            let _ = fs::rename(&backup, &target_dir);
        }
        let _ = remove_dir_if_exists(&staging);
        return Err(e);
    }
    if let Err(e) = fs::rename(&uninstaller_tmp, &uninstaller) {
        let _ = remove_file_if_exists(&uninstaller_tmp);
        if let Some(b) = &uninstaller_backup {
            let _ = fs::rename(b, &uninstaller);
        }
        let _ = remove_dir_if_exists(&target_dir);
        if had_existing {
            let _ = fs::rename(&backup, &target_dir);
        }
        return Err(InstallError::io(&uninstaller, &e));
    }
    progress(&format!("installed payload into {}", target_dir.display()));

    // ---- install.json manifest (FlatBin roots) ----------------------------
    let manifest_path_opt = manifest_path(&root, layout);
    let old_manifest_bytes: Option<Vec<u8>> = manifest_path_opt
        .as_ref()
        .and_then(|p| fs::read(p).ok());
    let created_at = utc_now_iso8601();
    if let Some(mp) = &manifest_path_opt {
        let manifest = InstallManifest {
            schema: INSTALL_MANIFEST_SCHEMA.to_string(),
            version: version.clone(),
            target: target.to_string(),
            files: entries
                .iter()
                .map(|e| format!("{}/{}", layout.payload_dir_name(), e.path))
                .collect(),
            file_count,
            created_at: created_at.clone(),
        };
        let mut text = match serde_json::to_string_pretty(&manifest) {
            Ok(t) => t,
            Err(e) => {
                rollback_after_swap(
                    &root,
                    &target_dir,
                    &backup,
                    had_existing,
                    &uninstaller,
                    uninstaller_backup.as_deref(),
                    None,
                    None,
                );
                return Err(InstallError::io_reason(
                    mp,
                    format!("cannot serialize install manifest: {e}"),
                ));
            }
        };
        text.push('\n');
        if let Err(e) = atomic_write_bytes(mp, text.as_bytes()) {
            rollback_after_swap(
                &root,
                &target_dir,
                &backup,
                had_existing,
                &uninstaller,
                uninstaller_backup.as_deref(),
                None,
                None,
            );
            return Err(e);
        }
    }
    let swap_ms = timer.split_ms();

    // ---- Shell integration -------------------------------------------------
    progress("applying shell integration");
    let integration: IntegrationReport = match shell::apply_integration(
        &root,
        &version,
        opts.no_shell_integration,
        opts.bin_link,
    ) {
        Ok(r) => r,
        Err(e) => {
            // Restore prior integration if there was a previous install, else
            // remove anything partially created for this root.
            if let Some(old_v) = existing_version.as_deref() {
                let _ = shell::apply_integration(&root, old_v, false, false);
            } else {
                let _ = shell::remove_integration(&root, false);
            }
            rollback_after_swap(
                &root,
                &target_dir,
                &backup,
                had_existing,
                &uninstaller,
                uninstaller_backup.as_deref(),
                manifest_path_opt.as_deref(),
                old_manifest_bytes.as_deref(),
            );
            return Err(e);
        }
    };
    let shell_ms = timer.split_ms();

    // ---- Commit ------------------------------------------------------------
    if had_existing {
        let _ = remove_dir_if_exists(&backup);
    }
    if let Some(b) = &uninstaller_backup {
        let _ = remove_file_if_exists(b);
    }
    let _ = remove_dir_if_exists(&staging);
    let _ = remove_file_if_exists(&uninstaller_tmp);

    // ---- Optional launch ---------------------------------------------------
    let mut launched = false;
    if opts.launch {
        let ui = ui_binary(&root, layout);
        spawn_ui_detached(&ui).map_err(|reason| {
            InstallError::launch(
                ui.display().to_string(),
                format!(
                    "{reason} (Scarpa {version} is installed at {}, but could not be launched)",
                    root.display()
                ),
            )
        })?;
        launched = true;
    }

    // The setup read/verify/decompress happened before `install_validated`
    // started its timer; include those phases so elapsed_ms covers the whole
    // install operation (from reading the setup executable to layout present).
    let total_ms = timer
        .total_ms()
        .saturating_add(setup.read_verify_ms)
        .saturating_add(setup.decompress_ms);
    let timings = TimingReport {
        read_verify_ms: setup.read_verify_ms,
        decompress_ms: setup.decompress_ms,
        extract_ms,
        swap_ms,
        shell_ms,
        total_ms,
    };
    let integration_actions = integration.actions;
    // Honest report: true only when integration was requested and actually
    // wrote/linked something (macOS without --bin-link has nothing to write).
    let shell_integration = !opts.no_shell_integration && !integration_actions.is_empty();
    Ok(InstallReport {
        schema: RESULT_SCHEMA.to_string(),
        ok: true,
        action: "install".to_string(),
        status: "installed".to_string(),
        root: root.display().to_string(),
        payload_dir: target_dir.display().to_string(),
        version,
        target: target.to_string(),
        files: file_count,
        bytes: total_bytes,
        elapsed_ms: total_ms,
        shell_integration,
        shell_integration_skipped: opts.no_shell_integration,
        integration_actions,
        launched,
        created_at,
        timings,
    })
}

#[allow(clippy::too_many_arguments)]
fn rollback_after_swap(
    root: &Path,
    target_dir: &Path,
    backup: &Path,
    had_existing: bool,
    uninstaller: &Path,
    uninstaller_backup: Option<&Path>,
    manifest_path: Option<&Path>,
    old_manifest: Option<&[u8]>,
) {
    let _ = remove_dir_if_exists(target_dir);
    if had_existing {
        let _ = fs::rename(backup, target_dir);
    }
    let _ = remove_file_if_exists(uninstaller);
    if let Some(b) = uninstaller_backup {
        let _ = fs::rename(b, uninstaller);
    }
    if let Some(mp) = manifest_path {
        match old_manifest {
            Some(bytes) => {
                let _ = atomic_write_bytes(mp, bytes);
            }
            None => {
                let _ = remove_file_if_exists(mp);
            }
        }
    }
    let _ = root;
}

fn spawn_ui_detached(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("UI binary {} is missing: {e}", path.display()))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    let mut cmd = Command::new(path);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                extern "C" {
                    fn setsid() -> i32;
                }
                let _ = setsid();
                Ok(())
            });
        }
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("launching {} failed: {e}", path.display()))?;
    drop(child);
    Ok(())
}

/// Helper for tests/timing tools: convert a duration to integer milliseconds.
pub fn duration_ms(d: Duration) -> u64 {
    millis_u64(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_roundtrip_and_rejection_of_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("install.json");
        let manifest = InstallManifest {
            schema: INSTALL_MANIFEST_SCHEMA.to_string(),
            version: "0.2.0-beta.1".to_string(),
            target: "windows-x64".to_string(),
            files: vec!["bin/scarpa-ui.exe".into(), "bin/examples/gallery.json".into()],
            file_count: 2,
            created_at: "2027-01-01T00:00:00Z".to_string(),
        };
        let mut text = serde_json::to_string_pretty(&manifest).unwrap();
        text.push('\n');
        atomic_write_bytes(&path, text.as_bytes()).unwrap();
        assert_eq!(read_install_manifest(&path), Some(manifest.clone()));
        // The contract-required fields are present with the expected names.
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["version"], "0.2.0-beta.1");
        assert_eq!(v["target"], "windows-x64");
        assert_eq!(v["files"][0], "bin/scarpa-ui.exe");
        assert_eq!(v["created_at"], "2027-01-01T00:00:00Z");
        // Wrong schema, corrupt JSON, or empty version are treated as unreadable.
        let mut bad = manifest.clone();
        bad.schema = "other/1".into();
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(read_install_manifest(&path).is_none());
        fs::write(&path, b"not json").unwrap();
        assert!(read_install_manifest(&path).is_none());
        let mut bad = manifest;
        bad.version.clear();
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(read_install_manifest(&path).is_none());
        assert!(read_install_manifest(&dir.path().join("missing.json")).is_none());
    }

    #[test]
    fn detect_installed_reads_manifest_only_when_payload_exists() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Scarpa");
        assert_eq!(
            detect_installed(&root, "windows-x64", Layout::FlatBin),
            InstalledState::NotInstalled
        );
        // Manifest without payload is not an install.
        fs::create_dir_all(&root).unwrap();
        let manifest = InstallManifest {
            schema: INSTALL_MANIFEST_SCHEMA.to_string(),
            version: "0.3.0".to_string(),
            target: "windows-x64".to_string(),
            files: vec![],
            file_count: 0,
            created_at: "2027-01-01T00:00:00Z".to_string(),
        };
        fs::write(
            root.join("install.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert_eq!(
            detect_installed(&root, "windows-x64", Layout::FlatBin),
            InstalledState::NotInstalled
        );
        // With payload + manifest → known version.
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin").join("scarpa-ui.exe"), b"ui").unwrap();
        assert_eq!(
            detect_installed(&root, "windows-x64", Layout::FlatBin),
            InstalledState::VersionKnown("0.3.0".to_string())
        );
        // With payload but corrupt manifest → unknown (except registry fallback
        // on Windows, where a real HKCU entry for this temp root will not exist).
        fs::write(root.join("install.json"), b"garbage").unwrap();
        if cfg!(windows) {
            // Guard against a coincidental real registry entry for this temp path.
            if crate::win_shell::registry_version_for_root(&root).is_none() {
                assert_eq!(
                    detect_installed(&root, "windows-x64", Layout::FlatBin),
                    InstalledState::VersionUnknown
                );
            }
        } else {
            assert_eq!(
                detect_installed(&root, "windows-x64", Layout::FlatBin),
                InstalledState::VersionUnknown
            );
        }
        // Wrong target in manifest → unknown.
        let mut wrong = manifest;
        wrong.target = "linux-x64".into();
        fs::write(root.join("install.json"), serde_json::to_vec(&wrong).unwrap()).unwrap();
        if cfg!(windows) {
            if crate::win_shell::registry_version_for_root(&root).is_none() {
                assert_eq!(
                    detect_installed(&root, "windows-x64", Layout::FlatBin),
                    InstalledState::VersionUnknown
                );
            }
        } else {
            assert_eq!(
                detect_installed(&root, "windows-x64", Layout::FlatBin),
                InstalledState::VersionUnknown
            );
        }
    }
}
