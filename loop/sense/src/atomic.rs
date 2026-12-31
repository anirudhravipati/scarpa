//! All-or-nothing multi-file writes.
//!
//! Every output is first staged to a sibling temp file (`write` → `flush` → `sync_all`).
//! Only after every temp write succeeded are targets put in place by rename. An existing
//! regular-file target is moved to a sibling backup before its temp is renamed over it, so a
//! failure at any rename removes the already-placed outputs, restores the pre-existing
//! targets from their backups, and deletes every temp and backup file. A failed call never
//! creates, truncates or removes a target that existed before it was called.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::SenseError;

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

/// Write all `(target, bytes)` pairs all-or-nothing. On failure returns the target path that
/// failed and a typed I/O error; no temp or backup file is left behind, already-placed
/// outputs are removed, and pre-existing targets are restored.
pub fn write_atomic_many(files: &[(PathBuf, Vec<u8>)]) -> Result<(), (PathBuf, SenseError)> {
    // Reject duplicate targets: renaming one over the other would silently lose a file.
    for (i, (path, _)) in files.iter().enumerate() {
        if files[..i].iter().any(|(other, _)| other == path) {
            return Err((
                path.clone(),
                SenseError::Io(format!("duplicate output path: {}", path.display())),
            ));
        }
    }

    // Stage every output to a sibling temp file.
    let mut entries: Vec<Entry> = Vec::with_capacity(files.len());
    for (path, data) in files {
        if path.file_name().is_none() {
            cleanup_temps(&entries);
            return Err((
                path.clone(),
                SenseError::Io(format!("output path has no file name: {}", path.display())),
            ));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.is_dir() {
            cleanup_temps(&entries);
            return Err((
                path.clone(),
                SenseError::Io(format!("output directory does not exist: {}", parent.display())),
            ));
        }
        let Some(tmp) = sibling_aux(path, "tmp") else {
            cleanup_temps(&entries);
            return Err((
                path.clone(),
                SenseError::Io(format!("invalid output path: {}", path.display())),
            ));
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
            return Err((
                path.clone(),
                SenseError::Io(format!("cannot write {}: {e}", path.display())),
            ));
        }
        entries.push(Entry { tmp, target: path.clone(), backup: None, placed: false });
    }

    // Put every target in place, keeping a backup of any pre-existing regular file. A
    // directory target is not moved aside: its rename fails and triggers the rollback.
    let mut failure: Option<(usize, String)> = None;
    for i in 0..entries.len() {
        let target = entries[i].target.clone();
        match fs::symlink_metadata(&target) {
            Ok(meta) if !meta.file_type().is_dir() => {
                let Some(backup) = sibling_aux(&target, "bak") else {
                    failure = Some((
                        i,
                        format!("invalid output path: {}", target.display()),
                    ));
                    break;
                };
                match fs::rename(&target, &backup) {
                    Ok(()) => entries[i].backup = Some(backup),
                    Err(e) => {
                        failure = Some((
                            i,
                            format!("cannot back up existing {}: {e}", target.display()),
                        ));
                        break;
                    }
                }
            }
            _ => {}
        }
        match fs::rename(&entries[i].tmp, &target) {
            Ok(()) => entries[i].placed = true,
            Err(e) => {
                failure = Some((
                    i,
                    format!("cannot replace {}: {e}", target.display()),
                ));
                break;
            }
        }
    }

    if let Some((idx, msg)) = failure {
        // Remove outputs already placed by this call, in reverse order.
        for e in entries.iter_mut().rev() {
            if e.placed {
                let _ = fs::remove_file(&e.target);
                e.placed = false;
            }
        }
        // Restore every pre-existing target from its backup. A backup that cannot be
        // restored is left in place rather than deleting the old data.
        for e in entries.iter_mut() {
            if let Some(backup) = e.backup.take() {
                if fs::rename(&backup, &e.target).is_err() {
                    e.backup = Some(backup);
                }
            }
        }
        // Delete all temps (already-renamed ones no longer exist).
        cleanup_temps(&entries);
        return Err((entries[idx].target.clone(), SenseError::Io(msg)));
    }

    // Success: the old contents live only in backups now, so delete them.
    for e in &mut entries {
        if let Some(backup) = e.backup.take() {
            let _ = fs::remove_file(&backup);
        }
    }
    Ok(())
}

fn cleanup_temps(entries: &[Entry]) {
    for e in entries {
        let _ = fs::remove_file(&e.tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scarpa-sense-atomic-{}-{}-{}",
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

    #[test]
    fn writes_multiple_new_files_without_leftovers() {
        let dir = temp_dir("new");
        let a = dir.join("a.bin");
        let b = dir.join("b.json");
        write_atomic_many(&[(a.clone(), b"AAA".to_vec()), (b.clone(), b"bbb".to_vec())]).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"AAA");
        assert_eq!(fs::read(&b).unwrap(), b"bbb");
        assert_eq!(names(&dir), vec!["a.bin", "b.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_existing_files_and_deletes_backups() {
        let dir = temp_dir("replace");
        let a = dir.join("a.bin");
        let b = dir.join("b.json");
        fs::write(&a, b"OLD_A").unwrap();
        fs::write(&b, b"OLD_B").unwrap();
        write_atomic_many(&[(a.clone(), b"NEW_A".to_vec()), (b.clone(), b"NEW_B".to_vec())]).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"NEW_A");
        assert_eq!(fs::read(&b).unwrap(), b"NEW_B");
        assert_eq!(names(&dir), vec!["a.bin", "b.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_failure_rolls_back_and_restores_existing_target() {
        let dir = temp_dir("rollback");
        let a = dir.join("a.bin");
        let blocked = dir.join("blocked");
        fs::write(&a, b"OLD_A").unwrap();
        fs::create_dir_all(&blocked).unwrap();
        let err = write_atomic_many(&[
            (a.clone(), b"NEW_A".to_vec()),
            (blocked.clone(), b"NEW_B".to_vec()),
        ])
        .unwrap_err();
        assert_eq!(err.0, blocked);
        assert!(matches!(err.1, SenseError::Io(_)), "{:?}", err.1);
        // The pre-existing first target is restored to its old bytes.
        assert_eq!(fs::read(&a).unwrap(), b"OLD_A");
        // The directory target is untouched and no temp/backup/target file remains.
        assert!(blocked.is_dir());
        assert_eq!(names(&dir), vec!["a.bin", "blocked"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_failure_leaves_no_new_first_output() {
        let dir = temp_dir("rollback-new");
        let a = dir.join("a.bin");
        let blocked = dir.join("blocked");
        fs::create_dir_all(&blocked).unwrap();
        let err = write_atomic_many(&[
            (a.clone(), b"NEW_A".to_vec()),
            (blocked.clone(), b"NEW_B".to_vec()),
        ])
        .unwrap_err();
        assert_eq!(err.0, blocked);
        assert!(!a.exists());
        assert!(blocked.is_dir());
        assert_eq!(names(&dir), vec!["blocked"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_targets_are_rejected_without_writing() {
        let dir = temp_dir("dup");
        let a = dir.join("a.bin");
        let err = write_atomic_many(&[(a.clone(), b"ONE".to_vec()), (a.clone(), b"TWO".to_vec())])
            .unwrap_err();
        assert_eq!(err.0, a);
        assert!(matches!(err.1, SenseError::Io(_)), "{:?}", err.1);
        assert!(!a.exists());
        assert_eq!(names(&dir), Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_parent_fails_before_writing_anything() {
        let dir = temp_dir("missing");
        let a = dir.join("a.bin");
        let b = dir.join("nope").join("b.json");
        let err = write_atomic_many(&[(a.clone(), b"A".to_vec()), (b.clone(), b"B".to_vec())])
            .unwrap_err();
        assert_eq!(err.0, b);
        assert!(!a.exists());
        assert_eq!(names(&dir), Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }
}
