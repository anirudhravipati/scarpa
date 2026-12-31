//! All-or-nothing multi-file writes (mirrors `loop/sense/src/atomic.rs`).
//!
//! Every output is first staged to a sibling temp file (`write` → `flush` → `sync_all`).
//! Only after every temp write succeeded are targets put in place by rename. An existing
//! non-directory target is moved to a sibling backup before its temp is renamed over it.
//! If any backup or placement fails: outputs newly placed by this call are removed, every
//! pre-existing target is restored from its backup (a backup that cannot be restored is
//! left in place, never deleted), and all temps are cleaned up. A failed call never
//! creates, truncates, removes or deletes a target (or its old content) that existed
//! before it was called.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::TraceError;

static NONCE: AtomicU64 = AtomicU64::new(0);

fn sibling_aux(path: &Path, ext: &str) -> Option<PathBuf> {
    let file_name = path.file_name()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let n = NONCE.fetch_add(1, Ordering::SeqCst);
    Some(parent.join(format!(
        ".{}.{}.{}.{}",
        file_name.to_string_lossy(),
        std::process::id(),
        n,
        ext
    )))
}

struct Entry {
    tmp: PathBuf,
    target: PathBuf,
    backup: Option<PathBuf>,
    placed: bool,
}

fn cleanup_temps(entries: &[Entry]) {
    for e in entries {
        let _ = fs::remove_file(&e.tmp);
    }
}

/// Write all `(target, bytes)` pairs all-or-nothing. See the module docs for the
/// rollback contract.
pub fn write_atomic_many(files: &[(PathBuf, Vec<u8>)]) -> Result<(), TraceError> {
    write_atomic_many_with(files, |from, to| fs::rename(from, to))
}

/// Core writer with an injectable rename (`rename(from, to)`), used for every backup
/// move, temp→target placement and backup restore. Tests use the hook to force a failure
/// after earlier outputs were placed (placement rename) or during restore (backup rename).
fn write_atomic_many_with<F>(
    files: &[(PathBuf, Vec<u8>)],
    mut rename: F,
) -> Result<(), TraceError>
where
    F: FnMut(&Path, &Path) -> std::io::Result<()>,
{
    // Reject duplicate targets: renaming one over the other would silently lose a file.
    for (i, (path, _)) in files.iter().enumerate() {
        if files[..i].iter().any(|(other, _)| other == path) {
            return Err(TraceError::Io(format!(
                "duplicate output path: {}",
                path.display()
            )));
        }
    }

    // Stage every output to a sibling temp file.
    let mut entries: Vec<Entry> = Vec::with_capacity(files.len());
    for (path, data) in files {
        if path.file_name().is_none() {
            cleanup_temps(&entries);
            return Err(TraceError::Io(format!(
                "output path has no file name: {}",
                path.display()
            )));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.is_dir() {
            cleanup_temps(&entries);
            return Err(TraceError::Io(format!(
                "output directory does not exist: {}",
                parent.display()
            )));
        }
        let Some(tmp) = sibling_aux(path, "tmp") else {
            cleanup_temps(&entries);
            return Err(TraceError::Io(format!(
                "invalid output path: {}",
                path.display()
            )));
        };
        let write_res = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(data)?;
            f.flush()?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            cleanup_temps(&entries);
            return Err(TraceError::Io(format!(
                "cannot write {}: {e}",
                path.display()
            )));
        }
        entries.push(Entry {
            tmp,
            target: path.clone(),
            backup: None,
            placed: false,
        });
    }

    // Put every target in place, keeping a backup of any pre-existing non-directory entry.
    // A directory target is not moved aside: its placement fails and triggers the rollback.
    let mut failure: Option<String> = None;
    for i in 0..entries.len() {
        let target = entries[i].target.clone();
        match fs::symlink_metadata(&target) {
            Ok(meta) if !meta.file_type().is_dir() => {
                let Some(backup) = sibling_aux(&target, "bak") else {
                    failure = Some(format!("invalid output path: {}", target.display()));
                    break;
                };
                match rename(&target, &backup) {
                    Ok(()) => entries[i].backup = Some(backup),
                    Err(e) => {
                        failure = Some(format!(
                            "cannot back up existing {}: {e}",
                            target.display()
                        ));
                        break;
                    }
                }
            }
            _ => {}
        }
        match rename(&entries[i].tmp, &target) {
            Ok(()) => entries[i].placed = true,
            Err(e) => {
                failure = Some(format!("cannot replace {}: {e}", target.display()));
                break;
            }
        }
    }

    if let Some(msg) = failure {
        // 1. Remove outputs newly placed by this call, in reverse order. A placed target
        //    either had no predecessor or its predecessor is held in a backup, so this
        //    never removes pre-existing content.
        for e in entries.iter_mut().rev() {
            if e.placed {
                let _ = fs::remove_file(&e.target);
                e.placed = false;
            }
        }
        // 2. Restore every pre-existing target from its backup. A backup that cannot be
        //    restored is left in place rather than deleted, so the old data is never lost.
        //    Restored targets are NOT deleted afterwards.
        for e in entries.iter_mut() {
            if let Some(backup) = e.backup.take() {
                if rename(&backup, &e.target).is_err() {
                    e.backup = Some(backup);
                }
            }
        }
        // 3. Clean up all temps (temps of placed entries no longer exist). Targets and
        //    backups are never touched here.
        cleanup_temps(&entries);
        return Err(TraceError::Io(msg));
    }

    // Success: the old contents live only in backups now, so delete them.
    for e in &mut entries {
        if let Some(backup) = e.backup.take() {
            let _ = fs::remove_file(&backup);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-trace-atomic-{}-{}-{}",
            std::process::id(),
            tag,
            NONCE.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    fn assert_no_aux(dir: &Path) {
        for n in names(dir) {
            assert!(
                !n.ends_with(".tmp") && !n.ends_with(".bak"),
                "leftover temp/backup file {n} in {}",
                dir.display()
            );
        }
    }

    #[test]
    fn writes_multiple_new_files_without_leftovers() {
        let dir = temp_dir("new");
        let a = dir.join("result.json");
        let b = dir.join("overlay.png");
        write_atomic_many(&[(a.clone(), b"AAA".to_vec()), (b.clone(), b"bbb".to_vec())]).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"AAA");
        assert_eq!(fs::read(&b).unwrap(), b"bbb");
        assert_eq!(names(&dir), vec!["overlay.png", "result.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_existing_files_and_deletes_backups() {
        let dir = temp_dir("replace");
        let a = dir.join("result.json");
        let b = dir.join("overlay.png");
        fs::write(&a, b"OLD_RESULT").unwrap();
        fs::write(&b, b"OLD_OVERLAY").unwrap();
        write_atomic_many(&[(a.clone(), b"NEW_A".to_vec()), (b.clone(), b"NEW_B".to_vec())]).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"NEW_A");
        assert_eq!(fs::read(&b).unwrap(), b"NEW_B");
        assert_eq!(names(&dir), vec!["overlay.png", "result.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// P0-1 regression: `result.json` is placed and the pre-existing `overlay.png` has
    /// already been moved to a backup when the overlay placement fails. The old overlay
    /// must be restored and KEPT, the new result must be rolled back to the old result,
    /// and no temp/backup files may remain.
    #[test]
    fn injected_failure_after_first_placement_restores_and_keeps_both_old_files() {
        let dir = temp_dir("inject-second");
        let a = dir.join("result.json");
        let b = dir.join("overlay.png");
        fs::write(&a, b"OLD_RESULT").unwrap();
        fs::write(&b, b"OLD_OVERLAY").unwrap();
        let err = write_atomic_many_with(
            &[(a.clone(), b"NEW_RESULT".to_vec()), (b.clone(), b"NEW_OVERLAY".to_vec())],
            |from, to| {
                // Fail only the placement rename (from a staged .tmp file) of the overlay;
                // backup moves and restores pass through.
                if from.to_string_lossy().ends_with(".tmp") && to.ends_with("overlay.png") {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "injected overlay freshness failure",
                    ))
                } else {
                    fs::rename(from, to)
                }
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        assert!(err.to_string().contains("overlay.png"), "{err}");
        // Pre-existing content is preserved byte for byte — including the restored overlay.
        assert_eq!(fs::read(&a).unwrap(), b"OLD_RESULT");
        assert_eq!(fs::read(&b).unwrap(), b"OLD_OVERLAY");
        assert_eq!(names(&dir), vec!["overlay.png", "result.json"]);
        assert_no_aux(&dir);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Failure on the very first placement after its target was moved to a backup.
    #[test]
    fn injected_failure_on_first_placement_restores_pre_existing_target() {
        let dir = temp_dir("inject-first");
        let a = dir.join("result.json");
        fs::write(&a, b"OLD_RESULT").unwrap();
        let err = write_atomic_many_with(&[(a.clone(), b"NEW".to_vec())], |from, to| {
            // Fail only the placement rename; the backup restore must succeed.
            if from.to_string_lossy().ends_with(".tmp") {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "injected failure",
                ))
            } else {
                fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        assert_eq!(fs::read(&a).unwrap(), b"OLD_RESULT");
        assert_eq!(names(&dir), vec!["result.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A newly created output placed before the failure is removed (it had no predecessor);
    /// a pre-existing second target is restored; nothing else is left behind.
    #[test]
    fn injected_failure_removes_new_output_and_restores_pre_existing_one() {
        let dir = temp_dir("inject-mixed");
        let a = dir.join("result.json"); // new target (no predecessor)
        let b = dir.join("overlay.png"); // pre-existing target
        fs::write(&b, b"OLD_OVERLAY").unwrap();
        let err = write_atomic_many_with(
            &[(a.clone(), b"NEW_RESULT".to_vec()), (b.clone(), b"NEW_OVERLAY".to_vec())],
            |from, to| {
                if from.to_string_lossy().ends_with(".tmp") && to.ends_with("overlay.png") {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "injected failure",
                    ))
                } else {
                    fs::rename(from, to)
                }
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        assert!(!a.exists(), "newly placed output must be removed on rollback");
        assert_eq!(fs::read(&b).unwrap(), b"OLD_OVERLAY");
        assert_eq!(names(&dir), vec!["overlay.png"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// If restoring a backup fails, the backup file keeps the old bytes and is NOT deleted
    /// (the rollback never destroys pre-existing content); temps and the new output are gone.
    #[test]
    fn restore_failure_keeps_the_backup_with_the_old_bytes() {
        let dir = temp_dir("restore-fail");
        let a = dir.join("result.json");
        let b = dir.join("overlay.png");
        fs::write(&a, b"OLD_RESULT").unwrap();
        fs::write(&b, b"OLD_OVERLAY").unwrap();
        let err = write_atomic_many_with(
            &[(a.clone(), b"NEW_RESULT".to_vec()), (b.clone(), b"NEW_OVERLAY".to_vec())],
            |from, to| {
                let from_s = from.to_string_lossy();
                let to_s = to.to_string_lossy();
                if from_s.ends_with(".tmp") && to_s.ends_with("overlay.png") {
                    // Placement of the second output fails after the first was placed.
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "injected placement failure",
                    ));
                }
                if from_s.ends_with(".bak") {
                    // Every backup restore fails too.
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "injected restore failure",
                    ));
                }
                fs::rename(from, to)
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        // New outputs are gone; the old bytes survive in the backups (never deleted).
        assert!(!a.exists());
        assert!(!b.exists());
        let mut baks: Vec<String> = names(&dir).into_iter().filter(|n| n.ends_with(".bak")).collect();
        baks.sort();
        assert_eq!(baks.len(), 2, "backups kept: {:?}", names(&dir));
        let mut contents: Vec<Vec<u8>> = baks
            .iter()
            .map(|n| fs::read(dir.join(n)).unwrap())
            .collect();
        contents.sort();
        assert_eq!(contents, vec![b"OLD_OVERLAY".to_vec(), b"OLD_RESULT".to_vec()]);
        assert!(names(&dir).iter().all(|n| !n.ends_with(".tmp")), "temps cleaned");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Real-filesystem failure without injection: a directory target cannot be replaced.
    /// The earlier pre-existing file is restored and kept; the directory is untouched.
    #[test]
    fn directory_target_fails_rolls_back_and_keeps_restored_existing_target() {
        let dir = temp_dir("dir-target");
        let a = dir.join("result.json");
        let blocked = dir.join("overlay.png");
        fs::write(&a, b"OLD_RESULT").unwrap();
        fs::create_dir_all(&blocked).unwrap();
        fs::write(blocked.join("keep.txt"), b"DIR_CONTENT").unwrap();
        let err = write_atomic_many(&[
            (a.clone(), b"NEW_RESULT".to_vec()),
            (blocked.clone(), b"NEW_OVERLAY".to_vec()),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        assert!(err.to_string().contains("overlay.png"), "{err}");
        assert_eq!(fs::read(&a).unwrap(), b"OLD_RESULT");
        assert!(blocked.is_dir());
        assert_eq!(fs::read(blocked.join("keep.txt")).unwrap(), b"DIR_CONTENT");
        assert_eq!(names(&dir), vec!["overlay.png", "result.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Real-filesystem failure with no pre-existing first target: nothing is left behind.
    #[test]
    fn directory_target_failure_leaves_no_new_first_output() {
        let dir = temp_dir("dir-target-new");
        let a = dir.join("result.json");
        let blocked = dir.join("overlay.png");
        fs::create_dir_all(&blocked).unwrap();
        let err = write_atomic_many(&[
            (a.clone(), b"NEW_A".to_vec()),
            (blocked.clone(), b"NEW_B".to_vec()),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("cannot replace"), "{err}");
        assert!(!a.exists());
        assert!(blocked.is_dir());
        assert_eq!(names(&dir), vec!["overlay.png"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_targets_and_missing_parent_are_rejected_without_writing() {
        let dir = temp_dir("reject");
        let a = dir.join("result.json");
        let err = write_atomic_many(&[(a.clone(), b"ONE".to_vec()), (a.clone(), b"TWO".to_vec())])
            .unwrap_err();
        assert!(err.to_string().contains("duplicate output path"), "{err}");
        assert!(!a.exists());
        let missing = dir.join("nope").join("x.bin");
        let err = write_atomic_many(&[(a.clone(), b"ONE".to_vec()), (missing, b"TWO".to_vec())])
            .unwrap_err();
        assert!(err.to_string().contains("output directory does not exist"), "{err}");
        assert!(!a.exists(), "staging failure must not place earlier outputs");
        assert_eq!(names(&dir), Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }
}
