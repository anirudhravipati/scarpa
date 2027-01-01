//! Install, apply (worker), manual rollback and status.
//!
//! Safety rules enforced here:
//! - never swap while the UI process is running (bounded wait, then abort untouched);
//! - only the install payload (`bin/` or `Scarpa.app/`) and the two sibling swap
//!   directories are touched; user plans/settings/models/agent/bridge data are never
//!   modified;
//! - staged payload is re-verified against its stored signed manifest and refused if
//!   the staged version != manifest version;
//! - payload copy goes to a same-parent `next` sibling first, then renames are atomic
//!   on one volume; state writes are atomic temp + rename;
//! - apply is idempotent (nothing pending -> no-op; `pending_boot` resumes health
//!   confirmation without re-swapping);
//! - staging is cleaned on success, failure and cancel; rollback is available after a
//!   successful swap.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::archive::copy_payload_tree;
use crate::error::{UpdateError, UpdateResult};
use crate::net::CancelToken;
use crate::process::{
    current_parent_ui_pid, running_ui, spawn_detached_worker, spawn_ui, wait_for_ui_exit,
    DEFAULT_HEALTH_POLL, DEFAULT_HEALTH_TIMEOUT, DEFAULT_UI_EXIT_TIMEOUT, DEFAULT_UI_NAMES,
};
use crate::semver::SemVer;
use crate::sign::PUBKEY_ENV;
use crate::stage::{find_staged_dir, list_staged, verify_staged, StagedInfo};
use crate::state::{
    boot_ok_path, clear_boot_ok, default_install_dir, layout_for_target, load_state,
    read_boot_ok, remove_dir_if_exists, resolve_data_dir, resolve_install_dir, save_state,
    staged_root, BootOk, Layout, Pending, PendingBoot, RollbackRecord, State,
};
use crate::time::utc_now_iso8601;

fn default_ui_names() -> Vec<String> {
    DEFAULT_UI_NAMES.iter().map(|s| s.to_string()).collect()
}

fn names_or_default(names: &[String]) -> Vec<String> {
    if names.is_empty() {
        default_ui_names()
    } else {
        names.to_vec()
    }
}

fn ensure_plain_dir_or_absent(path: &Path) -> UpdateResult<()> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if m.file_type().is_symlink() || !m.is_dir() {
                return Err(UpdateError::io_reason(
                    path,
                    "refusing non-directory or symlink at swap path",
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(UpdateError::io(path, &e)),
    }
}

/// Swap the extracted staged payload into the install root via a same-parent `next`
/// directory. Returns true when an old current payload was moved to `previous`.
pub fn swap_in_new(layout: Layout, install_root: &Path, staged_payload: &Path) -> UpdateResult<bool> {
    fs::create_dir_all(install_root).map_err(|e| UpdateError::io(install_root, &e))?;
    let current = layout.current_dir(install_root);
    let previous = layout.previous_dir(install_root);
    let next = layout.next_dir(install_root);
    ensure_plain_dir_or_absent(&current)?;
    ensure_plain_dir_or_absent(&previous)?;
    remove_dir_if_exists(&next)?;

    let source = match layout {
        Layout::FlatBin => staged_payload.to_path_buf(),
        Layout::MacApp => staged_payload.join("Scarpa.app"),
    };
    copy_into_next(&source, &next)?;

    let old_present = fs::symlink_metadata(&current).is_ok();
    if fs::symlink_metadata(&previous).is_ok() {
        // Only one previous generation is retained (the current version becomes
        // previous after this swap).
        remove_dir_if_exists(&previous)?;
    }
    if old_present {
        if let Err(e) = fs::rename(&current, &previous) {
            let _ = remove_dir_if_exists(&next);
            return Err(UpdateError::io(&current, &e));
        }
    }
    if let Err(e) = fs::rename(&next, &current) {
        if old_present {
            let _ = fs::rename(&previous, &current);
        }
        let _ = remove_dir_if_exists(&next);
        return Err(UpdateError::io(&current, &e));
    }
    Ok(old_present)
}

/// Cleanup helper for the copy step so a failed copy leaves no partial `next` dir.
fn copy_into_next(source: &Path, next: &Path) -> UpdateResult<()> {
    if let Err(e) = copy_payload_tree(source, next) {
        let _ = remove_dir_if_exists(next);
        return Err(e);
    }
    Ok(())
}

/// Discard the current (failed new) payload and restore `previous` to `current`.
pub fn restore_previous_discard_current(layout: Layout, install_root: &Path) -> UpdateResult<()> {
    let current = layout.current_dir(install_root);
    let previous = layout.previous_dir(install_root);
    let tmp = layout.rollback_tmp_dir(install_root);
    ensure_plain_dir_or_absent(&current)?;
    ensure_plain_dir_or_absent(&previous)?;
    remove_dir_if_exists(&tmp)?;
    let had_current = fs::symlink_metadata(&current).is_ok();
    if had_current {
        fs::rename(&current, &tmp).map_err(|e| UpdateError::io(&current, &e))?;
    }
    if fs::symlink_metadata(&previous).is_ok() {
        if let Err(e) = fs::rename(&previous, &current) {
            if had_current {
                let _ = fs::rename(&tmp, &current);
            }
            return Err(UpdateError::io(&current, &e));
        }
    }
    remove_dir_if_exists(&tmp)?;
    Ok(())
}

/// Symmetric manual rollback: current <-> previous (so rollback can be reversed).
pub fn manual_rollback_swap(layout: Layout, install_root: &Path) -> UpdateResult<()> {
    let current = layout.current_dir(install_root);
    let previous = layout.previous_dir(install_root);
    let tmp = layout.rollback_tmp_dir(install_root);
    ensure_plain_dir_or_absent(&current)?;
    ensure_plain_dir_or_absent(&previous)?;
    if fs::symlink_metadata(&previous).is_err() {
        return Err(UpdateError::staged(format!(
            "no previous payload at {}",
            previous.display()
        )));
    }
    remove_dir_if_exists(&tmp)?;
    let had_current = fs::symlink_metadata(&current).is_ok();
    if had_current {
        fs::rename(&current, &tmp).map_err(|e| UpdateError::io(&current, &e))?;
    }
    if let Err(e) = fs::rename(&previous, &current) {
        if had_current {
            let _ = fs::rename(&tmp, &current);
        }
        return Err(UpdateError::io(&current, &e));
    }
    if had_current {
        if let Err(e) = fs::rename(&tmp, &previous) {
            // Roll back our partial swap: restore previous and old current.
            let _ = fs::rename(&current, &previous);
            let _ = fs::rename(&tmp, &current);
            return Err(UpdateError::io(&previous, &e));
        }
    }
    Ok(())
}

fn clean_staged_dir(staged_dir: &Path) {
    let _ = remove_dir_if_exists(staged_dir);
}

#[derive(Debug, Clone)]
pub struct ApplyOptions {
    pub install_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    /// `Some(true)` forces relaunch/health confirmation; `Some(false)` suppresses it.
    pub relaunch: Option<bool>,
    pub ui_pid: Option<u32>,
    pub ui_names: Vec<String>,
    pub ui_exit_timeout: Duration,
    pub health_timeout: Duration,
    pub ui_bin: Option<PathBuf>,
    pub public_key: Option<String>,
    pub cancel: CancelToken,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        ApplyOptions {
            install_dir: None,
            data_dir: None,
            relaunch: None,
            ui_pid: None,
            ui_names: Vec::new(),
            ui_exit_timeout: DEFAULT_UI_EXIT_TIMEOUT,
            health_timeout: DEFAULT_HEALTH_TIMEOUT,
            ui_bin: None,
            public_key: None,
            cancel: CancelToken::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyReport {
    pub status: String,
    pub applied: bool,
    pub boot_confirmed: bool,
    pub version: Option<String>,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub pending_boot: Option<PendingBoot>,
    pub rollback_reason: Option<String>,
    pub last_rollback: Option<RollbackRecord>,
    pub install_dir: String,
    pub data_dir: String,
}

fn apply_report(
    status: &str,
    applied: bool,
    boot_confirmed: bool,
    version: Option<String>,
    state: &State,
    install_root: &Path,
    data_dir: &Path,
) -> ApplyReport {
    ApplyReport {
        status: status.to_string(),
        applied,
        boot_confirmed,
        version,
        current: state.current.clone(),
        previous: state.previous.clone(),
        pending_boot: state.pending_boot.clone(),
        rollback_reason: state.rollback_reason.clone(),
        last_rollback: state.last_rollback.clone(),
        install_dir: install_root.display().to_string(),
        data_dir: data_dir.display().to_string(),
    }
}

fn resolve_apply_install_root(
    explicit: Option<&Path>,
    state: &State,
    pending_install_dir: Option<&str>,
    staged_install_dir: Option<&str>,
) -> UpdateResult<PathBuf> {
    if let Some(p) = explicit {
        return resolve_install_dir(Some(p));
    }
    if let Some(s) = state.install_dir.as_deref() {
        if !s.is_empty() {
            return Ok(PathBuf::from(s));
        }
    }
    if let Some(s) = pending_install_dir {
        if !s.is_empty() {
            return Ok(PathBuf::from(s));
        }
    }
    if let Some(s) = staged_install_dir {
        if !s.is_empty() {
            return Ok(PathBuf::from(s));
        }
    }
    default_install_dir()
}

fn host_target_or_err() -> UpdateResult<String> {
    crate::manifest::resolve_target(None)
}

fn record_apply_failure_before_swap(
    data_dir: &Path,
    state: &mut State,
    staged_dir: &Path,
    reason: String,
) -> UpdateResult<()> {
    state.pending = None;
    state.last_apply_error = Some(reason);
    save_state(data_dir, state)?;
    clean_staged_dir(staged_dir);
    Ok(())
}

/// Run the apply worker. Idempotent: nothing pending -> success no-op; `pending_boot`
/// -> resume first-launch confirmation when relaunching is requested.
pub fn apply_update(opts: &ApplyOptions) -> UpdateResult<ApplyReport> {
    let data_dir = resolve_data_dir(opts.data_dir.as_deref())?;
    let mut state = load_state(&data_dir)?;

    if let Some(pending) = state.pending.clone() {
        return apply_pending(opts, &data_dir, &mut state, pending);
    }
    if let Some(pb) = state.pending_boot.clone() {
        let relaunch = match opts.relaunch {
            Some(true) => true,
            Some(false) => false,
            None => pb.relaunch,
        };
        let install_root = resolve_apply_install_root(opts.install_dir.as_deref(), &state, None, None)?;
        if !relaunch {
            return Ok(apply_report(
                "pending_boot",
                false,
                false,
                Some(pb.version.clone()),
                &state,
                &install_root,
                &data_dir,
            ));
        }
        return confirm_boot_and_finish(opts, &data_dir, &install_root, &mut state, pb, None);
    }
    let install_root = resolve_apply_install_root(opts.install_dir.as_deref(), &state, None, None)?;
    Ok(apply_report(
        "nothing_pending",
        false,
        false,
        None,
        &state,
        &install_root,
        &data_dir,
    ))
}

fn apply_pending(
    opts: &ApplyOptions,
    data_dir: &Path,
    state: &mut State,
    pending: Pending,
) -> UpdateResult<ApplyReport> {
    let host = host_target_or_err()?;
    if pending.target != host {
        let staged_dir = staged_root(data_dir).join(&pending.version);
        let reason = format!(
            "staged update target {} does not match this host target {host}",
            pending.target
        );
        record_apply_failure_before_swap(data_dir, state, &staged_dir, reason.clone())?;
        return Err(UpdateError::Unsupported(reason));
    }
    let staged_dir = match find_staged_dir(data_dir, Some(&pending.version)) {
        Ok(d) => d,
        Err(e) => {
            let guessed = staged_root(data_dir).join(&pending.version);
            record_apply_failure_before_swap(data_dir, state, &guessed, e.reason())?;
            return Err(e);
        }
    };
    // Re-verify signature and refuse staged payload version != manifest version.
    let (meta, _manifest) = match verify_staged(&staged_dir, opts.public_key.as_deref()) {
        Ok(v) => v,
        Err(e) => {
            record_apply_failure_before_swap(data_dir, state, &staged_dir, e.reason())?;
            return Err(e);
        }
    };
    if meta.version != pending.version {
        let err = UpdateError::Version(format!(
            "staged payload version {} != pending version {}",
            meta.version, pending.version
        ));
        record_apply_failure_before_swap(data_dir, state, &staged_dir, err.reason())?;
        return Err(err);
    }
    if meta.target != pending.target {
        let err = UpdateError::staged(format!(
            "staged target {} != pending target {}",
            meta.target, pending.target
        ));
        record_apply_failure_before_swap(data_dir, state, &staged_dir, err.reason())?;
        return Err(err);
    }
    let install_root = resolve_apply_install_root(
        opts.install_dir.as_deref(),
        state,
        Some(&pending.install_dir),
        meta.install_dir.as_deref(),
    )?;
    let layout = layout_for_target(&pending.target)?;

    // Never swap while the UI process is running: wait up to the short timeout.
    let names = names_or_default(&opts.ui_names);
    match wait_for_ui_exit(opts.ui_pid, &names, opts.ui_exit_timeout, &opts.cancel) {
        Ok(true) => {}
        Ok(false) => {
            let reason = format!(
                "UI process is still running after {} ms; update not applied (quit Scarpa and retry)",
                opts.ui_exit_timeout.as_millis()
            );
            record_apply_failure_before_swap(data_dir, state, &staged_dir, reason.clone())?;
            return Err(UpdateError::Process(reason));
        }
        Err(e) => {
            record_apply_failure_before_swap(
                data_dir,
                state,
                &staged_dir,
                "cancelled while waiting for the UI process to exit".to_string(),
            )?;
            return Err(e);
        }
    }
    if opts.cancel.is_cancelled() {
        record_apply_failure_before_swap(
            data_dir,
            state,
            &staged_dir,
            "cancelled before swap".to_string(),
        )?;
        return Err(UpdateError::Cancelled(
            "cancelled before swapping payload".to_string(),
        ));
    }

    let old_version = state
        .current
        .clone()
        .or_else(|| pending.from_version.clone());
    let old_present = match swap_in_new(layout, &install_root, &staged_dir.join("payload")) {
        Ok(v) => v,
        Err(e) => {
            let reason = format!("swap failed: {}", e.reason());
            let _ = record_apply_failure_before_swap(data_dir, state, &staged_dir, reason.clone());
            return Err(e);
        }
    };

    state.install_dir = Some(install_root.display().to_string());
    state.current = Some(pending.version.clone());
    state.previous = if old_present { old_version.clone() } else { None };
    state.pending = None;
    state.pending_boot = Some(PendingBoot {
        version: pending.version.clone(),
        target: pending.target.clone(),
        previous_version: old_version.clone(),
        started_at: utc_now_iso8601(),
        relaunch: pending.relaunch,
    });
    state.last_apply_error = None;
    save_state(data_dir, state)?;

    if !pending.relaunch {
        clean_staged_dir(&staged_dir);
        return Ok(apply_report(
            "applied_pending_boot",
            true,
            false,
            Some(pending.version.clone()),
            state,
            &install_root,
            data_dir,
        ));
    }
    let pb = state.pending_boot.clone().expect("pending_boot just written");
    confirm_boot_and_finish(
        opts,
        data_dir,
        &install_root,
        state,
        pb,
        Some(staged_dir),
    )
}

fn kill_child(mut child: std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn confirm_boot_and_finish(
    opts: &ApplyOptions,
    data_dir: &Path,
    install_root: &Path,
    state: &mut State,
    pb: PendingBoot,
    staged_to_clean: Option<PathBuf>,
) -> UpdateResult<ApplyReport> {
    let target = if pb.target.is_empty() {
        host_target_or_err()?
    } else {
        pb.target.clone()
    };
    let layout = layout_for_target(&target)?;
    clear_boot_ok(data_dir)?;
    let ui_path = opts
        .ui_bin
        .clone()
        .unwrap_or_else(|| layout.ui_binary(install_root));

    let (mut child, spawn_failure) = match spawn_ui(&ui_path, data_dir) {
        Ok(c) => (Some(c), None),
        Err(e) => (
            None,
            Some(format!(
                "could not launch new UI at {}: {}",
                ui_path.display(),
                e.reason()
            )),
        ),
    };

    let mut failure: Option<String> = spawn_failure;
    if failure.is_none() {
        let started = Instant::now();
        let deadline = started + opts.health_timeout;
        loop {
            if opts.cancel.is_cancelled() {
                failure = Some("cancelled while waiting for boot-ok".to_string());
                break;
            }
            match read_boot_ok(data_dir) {
                Ok(Some(marker)) if marker.version == pb.version => {
                    failure = None;
                    break;
                }
                _ => {}
            }
            if let Some(c) = child.as_mut() {
                match c.try_wait() {
                    Ok(Some(status)) => {
                        // Re-check the marker in case it landed right before exit.
                        if let Ok(Some(marker)) = read_boot_ok(data_dir) {
                            if marker.version == pb.version {
                                failure = None;
                                break;
                            }
                        }
                        failure = Some(format!(
                            "new UI exited before boot-ok (status {status})"
                        ));
                        break;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        failure = Some(format!("waiting on new UI failed: {e}"));
                        break;
                    }
                }
            }
            let now = Instant::now();
            if now >= deadline {
                failure = Some(format!(
                    "no boot-ok marker for version {} within {} ms",
                    pb.version,
                    opts.health_timeout.as_millis()
                ));
                break;
            }
            let remaining = deadline - now;
            thread::sleep(remaining.min(DEFAULT_HEALTH_POLL));
        }
    }

    if let Some(reason) = failure {
        if let Some(c) = child.take() {
            kill_child(c);
        }
        return handle_health_failure(
            opts,
            data_dir,
            install_root,
            state,
            &pb,
            layout,
            reason,
            staged_to_clean,
        );
    }

    // Boot marker observed: the new UI is healthy. Keep the child running.
    state.pending_boot = None;
    state.pending = None;
    state.last_apply_error = None;
    save_state(data_dir, state)?;
    if let Some(dir) = staged_to_clean {
        clean_staged_dir(&dir);
    }
    Ok(apply_report(
        "applied",
        true,
        true,
        Some(pb.version.clone()),
        state,
        install_root,
        data_dir,
    ))
}

#[allow(clippy::too_many_arguments)]
fn handle_health_failure(
    opts: &ApplyOptions,
    data_dir: &Path,
    install_root: &Path,
    state: &mut State,
    pb: &PendingBoot,
    layout: Layout,
    reason: String,
    staged_to_clean: Option<PathBuf>,
) -> UpdateResult<ApplyReport> {
    let rollback = restore_previous_discard_current(layout, install_root);
    if let Err(e) = rollback {
        state.rollback_reason = Some(reason.clone());
        state.last_apply_error = Some(format!(
            "rollback failed after first-launch health failure: {}",
            e.reason()
        ));
        save_state(data_dir, state)?;
        if let Some(dir) = staged_to_clean {
            clean_staged_dir(&dir);
        }
        return Err(UpdateError::Health(format!(
            "new version {} failed first-launch health: {reason}; rollback failed: {}",
            pb.version,
            e.reason()
        )));
    }
    let old_version = pb.previous_version.clone();
    state.current = old_version.clone();
    state.previous = None;
    state.pending = None;
    state.pending_boot = None;
    state.rollback_reason = Some(reason.clone());
    state.last_rollback = Some(RollbackRecord {
        from_version: pb.version.clone(),
        to_version: old_version.clone(),
        reason: reason.clone(),
        at: utc_now_iso8601(),
    });
    state.last_apply_error = None;
    save_state(data_dir, state)?;

    // Relaunch the previous version after a rollback.
    let prev_ui = opts
        .ui_bin
        .clone()
        .unwrap_or_else(|| layout.ui_binary(install_root));
    if let Err(e) = spawn_ui(&prev_ui, data_dir) {
        state.last_apply_error = Some(format!(
            "failed to relaunch previous UI at {}: {}",
            prev_ui.display(),
            e.reason()
        ));
        save_state(data_dir, state)?;
    }
    if let Some(dir) = staged_to_clean {
        clean_staged_dir(&dir);
    }
    let to = old_version.as_deref().unwrap_or("no previous version");
    Err(UpdateError::Health(format!(
        "new version {} failed first-launch health: {reason}; rolled back to {to}",
        pb.version
    )))
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub install_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub relaunch: bool,
    pub version: Option<String>,
    pub wait: bool,
    pub ui_pid: Option<u32>,
    pub ui_names: Vec<String>,
    pub ui_exit_timeout: Duration,
    pub health_timeout: Duration,
    pub ui_bin: Option<PathBuf>,
    pub public_key: Option<String>,
    pub cancel: CancelToken,
    /// Override the worker executable (tests/dev); defaults to the current binary.
    pub worker_exe: Option<PathBuf>,
}

impl Default for InstallOptions {
    fn default() -> Self {
        InstallOptions {
            install_dir: None,
            data_dir: None,
            relaunch: false,
            version: None,
            wait: false,
            ui_pid: None,
            ui_names: Vec::new(),
            ui_exit_timeout: DEFAULT_UI_EXIT_TIMEOUT,
            health_timeout: DEFAULT_HEALTH_TIMEOUT,
            ui_bin: None,
            public_key: None,
            cancel: CancelToken::new(),
            worker_exe: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallReport {
    pub status: String,
    pub pending: bool,
    pub applied: Option<bool>,
    pub boot_confirmed: Option<bool>,
    pub version: String,
    pub target: String,
    pub install_dir: String,
    pub data_dir: String,
    pub relaunch: bool,
    pub worker_pid: Option<u32>,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub pending_boot: Option<PendingBoot>,
    pub rollback_reason: Option<String>,
}

/// Mark the selected staged version pending and spawn a detached apply worker (or
/// run the worker in-process when `wait` is true).
pub fn install_update(opts: &InstallOptions) -> UpdateResult<InstallReport> {
    let data_dir = resolve_data_dir(opts.data_dir.as_deref())?;
    let mut state = load_state(&data_dir)?;
    let staged_dir = find_staged_dir(&data_dir, opts.version.as_deref())?;
    let (meta, _manifest) = verify_staged(&staged_dir, opts.public_key.as_deref())?;
    let host = host_target_or_err()?;
    if meta.target != host {
        return Err(UpdateError::Unsupported(format!(
            "staged update target {} cannot be installed on this host ({host})",
            meta.target
        )));
    }
    if let Some(pb) = &state.pending_boot {
        return Err(UpdateError::Config(format!(
            "update {} is awaiting first-launch confirmation; run `scarpa-update apply --relaunch` or `scarpa-update rollback` first",
            pb.version
        )));
    }
    let staged_v = SemVer::parse(&meta.version)?;
    if let Some(cur) = &state.current {
        let cur_v = SemVer::parse(cur)?;
        if staged_v.precedence(&cur_v) != std::cmp::Ordering::Greater {
            return Err(UpdateError::Version(format!(
                "staged version {} is not newer than current {cur}",
                meta.version
            )));
        }
    }
    let install_root = resolve_apply_install_root(
        opts.install_dir.as_deref(),
        &state,
        None,
        meta.install_dir.as_deref(),
    )?;
    state.install_dir = Some(install_root.display().to_string());
    state.pending = Some(Pending {
        version: meta.version.clone(),
        target: meta.target.clone(),
        from_version: state.current.clone(),
        install_dir: install_root.display().to_string(),
        relaunch: opts.relaunch,
        created_at: utc_now_iso8601(),
    });
    state.last_apply_error = None;
    save_state(&data_dir, &state)?;

    if opts.wait {
        let apply_opts = ApplyOptions {
            install_dir: Some(install_root.clone()),
            data_dir: Some(data_dir.clone()),
            relaunch: None,
            ui_pid: opts.ui_pid,
            ui_names: opts.ui_names.clone(),
            ui_exit_timeout: opts.ui_exit_timeout,
            health_timeout: opts.health_timeout,
            ui_bin: opts.ui_bin.clone(),
            public_key: opts.public_key.clone(),
            cancel: opts.cancel.clone(),
        };
        let report = apply_update(&apply_opts)?;
        return Ok(InstallReport {
            status: report.status.clone(),
            pending: false,
            applied: Some(report.applied),
            boot_confirmed: Some(report.boot_confirmed),
            version: meta.version,
            target: meta.target,
            install_dir: report.install_dir,
            data_dir: data_dir.display().to_string(),
            relaunch: opts.relaunch,
            worker_pid: None,
            current: report.current,
            previous: report.previous,
            pending_boot: report.pending_boot,
            rollback_reason: report.rollback_reason,
        });
    }

    let names = names_or_default(&opts.ui_names);
    let ui_pid = opts
        .ui_pid
        .or_else(|| current_parent_ui_pid(&names));
    let mut args: Vec<String> = vec![
        "apply".to_string(),
        "--data-dir".to_string(),
        data_dir.display().to_string(),
        "--install-dir".to_string(),
        install_root.display().to_string(),
        "--ui-exit-timeout-ms".to_string(),
        opts.ui_exit_timeout.as_millis().to_string(),
        "--health-timeout-ms".to_string(),
        opts.health_timeout.as_millis().to_string(),
    ];
    if let Some(pid) = ui_pid {
        args.push("--ui-pid".to_string());
        args.push(pid.to_string());
    }
    for n in &names {
        args.push("--ui-name".to_string());
        args.push(n.clone());
    }
    if let Some(bin) = &opts.ui_bin {
        args.push("--ui-bin".to_string());
        args.push(bin.display().to_string());
    }
    let exe = match &opts.worker_exe {
        Some(p) => p.clone(),
        None => std::env::current_exe()
            .map_err(|e| UpdateError::Process(format!("cannot locate scarpa-update executable: {e}")))?,
    };
    let envs: Vec<(String, String)> = match &opts.public_key {
        Some(pk) => vec![(PUBKEY_ENV.to_string(), pk.clone())],
        None => Vec::new(),
    };
    match spawn_detached_worker(&exe, &args, &envs) {
        Ok(pid) => Ok(InstallReport {
            status: "pending".to_string(),
            pending: true,
            applied: None,
            boot_confirmed: None,
            version: meta.version,
            target: meta.target,
            install_dir: install_root.display().to_string(),
            data_dir: data_dir.display().to_string(),
            relaunch: opts.relaunch,
            worker_pid: Some(pid),
            current: state.current.clone(),
            previous: state.previous.clone(),
            pending_boot: state.pending_boot.clone(),
            rollback_reason: state.rollback_reason.clone(),
        }),
        Err(e) => {
            state.pending = None;
            state.last_apply_error = Some(format!("failed to spawn apply worker: {}", e.reason()));
            let _ = save_state(&data_dir, &state);
            Err(e)
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RollbackOptions {
    pub install_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub ui_pid: Option<u32>,
    pub ui_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RollbackReport {
    pub status: String,
    pub rolled_back: bool,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub install_dir: String,
    pub data_dir: String,
    pub rollback_reason: Option<String>,
    pub last_rollback: Option<RollbackRecord>,
}

/// Manual swap back to the previous version (refuses while the UI is running).
pub fn rollback_update(opts: &RollbackOptions) -> UpdateResult<RollbackReport> {
    let data_dir = resolve_data_dir(opts.data_dir.as_deref())?;
    let mut state = load_state(&data_dir)?;
    let host = host_target_or_err()?;
    let layout = layout_for_target(&host)?;
    let install_root = resolve_apply_install_root(
        opts.install_dir.as_deref(),
        &state,
        state.pending.as_ref().map(|p| p.install_dir.as_str()),
        None,
    )?;
    let names = names_or_default(&opts.ui_names);
    let running = running_ui(opts.ui_pid, &names);
    if !running.is_empty() {
        let list: Vec<String> = running
            .iter()
            .map(|(p, n)| format!("{n} (pid {p})"))
            .collect();
        return Err(UpdateError::Process(format!(
            "UI process is running ({}); quit Scarpa before rolling back",
            list.join(", ")
        )));
    }
    let previous_dir = layout.previous_dir(&install_root);
    match fs::symlink_metadata(&previous_dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
        _ => {
            return Err(UpdateError::Staged(format!(
                "no previous version payload at {} to roll back to",
                previous_dir.display()
            )))
        }
    }
    let old_current_version = state.current.clone();
    let rolled_to = state.previous.clone();
    let had_current = fs::symlink_metadata(layout.current_dir(&install_root)).is_ok();
    manual_rollback_swap(layout, &install_root)?;
    let reason = format!(
        "manual rollback to {}",
        rolled_to.clone().unwrap_or_else(|| "previous".to_string())
    );
    state.current = rolled_to.clone();
    state.previous = if had_current {
        old_current_version.clone()
    } else {
        None
    };
    state.pending = None;
    state.pending_boot = None;
    state.rollback_reason = Some(reason.clone());
    state.last_rollback = Some(RollbackRecord {
        from_version: old_current_version
            .clone()
            .unwrap_or_else(|| "unknown".to_string()),
        to_version: rolled_to.clone(),
        reason: "manual rollback".to_string(),
        at: utc_now_iso8601(),
    });
    state.last_apply_error = None;
    state.install_dir = Some(install_root.display().to_string());
    save_state(&data_dir, &state)?;
    Ok(RollbackReport {
        status: "rolled_back".to_string(),
        rolled_back: true,
        current: state.current.clone(),
        previous: state.previous.clone(),
        install_dir: install_root.display().to_string(),
        data_dir: data_dir.display().to_string(),
        rollback_reason: state.rollback_reason.clone(),
        last_rollback: state.last_rollback.clone(),
    })
}

#[derive(Debug, Clone, Default)]
pub struct StatusOptions {
    pub install_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub public_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusReport {
    pub schema: String,
    pub data_dir: String,
    pub install_dir: String,
    pub target: Option<String>,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub pending: Option<Pending>,
    pub pending_boot: Option<PendingBoot>,
    pub staged: Vec<StagedInfo>,
    pub rollback_reason: Option<String>,
    pub last_rollback: Option<RollbackRecord>,
    pub last_apply_error: Option<String>,
    pub boot_ok: Option<BootOk>,
    pub boot_ok_problem: Option<String>,
    pub current_payload_present: Option<bool>,
    pub previous_payload_present: Option<bool>,
    pub state_present: bool,
}

/// Honest status: staged, pending, pending_boot, current, previous, last rollback,
/// boot-ok marker and payload presence. Never claims installed beyond what state says.
pub fn status_update(opts: &StatusOptions) -> UpdateResult<StatusReport> {
    let data_dir = resolve_data_dir(opts.data_dir.as_deref())?;
    let state_path = crate::state::state_path(&data_dir);
    let state_present = fs::symlink_metadata(&state_path).is_ok();
    let state = load_state(&data_dir)?;
    let install_root = resolve_apply_install_root(opts.install_dir.as_deref(), &state, None, None)?;
    let host = crate::manifest::host_target().map(|s| s.to_string());
    let layout_target = state
        .pending_boot
        .as_ref()
        .map(|p| p.target.clone())
        .filter(|t| !t.is_empty())
        .or_else(|| state.pending.as_ref().map(|p| p.target.clone()))
        .or_else(|| host.clone());
    let (current_present, previous_present) = match layout_target
        .as_deref()
        .and_then(|t| layout_for_target(t).ok())
    {
        Some(layout) => (
            Some(fs::symlink_metadata(layout.current_dir(&install_root)).is_ok()),
            Some(fs::symlink_metadata(layout.previous_dir(&install_root)).is_ok()),
        ),
        None => (None, None),
    };
    let (boot_ok, boot_ok_problem) = match read_boot_ok(&data_dir) {
        Ok(m) => (m, None),
        Err(e) => (None, Some(e.reason())),
    };
    let staged = list_staged(&data_dir, opts.public_key.as_deref())?;
    let _ = boot_ok_path(&data_dir);
    let _ = staged_root(&data_dir);
    Ok(StatusReport {
        schema: "scarpa.update.status/1".to_string(),
        data_dir: data_dir.display().to_string(),
        install_dir: install_root.display().to_string(),
        target: host,
        current: state.current,
        previous: state.previous,
        pending: state.pending,
        pending_boot: state.pending_boot,
        staged,
        rollback_reason: state.rollback_reason,
        last_rollback: state.last_rollback,
        last_apply_error: state.last_apply_error,
        boot_ok,
        boot_ok_problem,
        current_payload_present: current_present,
        previous_payload_present: previous_present,
        state_present,
    })
}
