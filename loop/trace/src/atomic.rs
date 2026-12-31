//! All-or-nothing multi-file writes (pattern borrowed from `loop/sense/src/atomic.rs`).
//!
//! Every output is staged to a sibling temp file (write → flush → sync_all); only after
//! all temp writes succeed are targets replaced by rename, with pre-existing regular files
//! moved to sibling backups first and restored if any rename fails.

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

fn rollback(entries: &mut [Entry]) {
    for e in entries.iter_mut().rev() {
        if e.placed {
            let _ = fs::remove_file(&e.target);
            e.placed = false;
        }
        if let Some(b) = &e.backup {
            let _ = fs::rename(b, &e.target);
            e.backup = None;
        }
        let _ = fs::remove_file(&e.tmp);
    }
}

/// Write all `(target, bytes)` pairs all-or-nothing. On failure nothing is left behind,
/// already-placed outputs are removed and pre-existing targets are restored.
pub fn write_atomic_many(files: &[(PathBuf, Vec<u8>)]) -> Result<(), TraceError> {
    for (i, (path, _)) in files.iter().enumerate() {
        if files[..i].iter().any(|(other, _)| other == path) {
            return Err(TraceError::Io(format!(
                "duplicate output path: {}",
                path.display()
            )));
        }
    }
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

    for i in 0..entries.len() {
        let target = entries[i].target.clone();
        if target.is_file() {
            if let Some(backup) = sibling_aux(&target, "bak") {
                if fs::rename(&target, &backup).is_ok() {
                    entries[i].backup = Some(backup);
                }
            }
        }
        match fs::rename(&entries[i].tmp, &target) {
            Ok(()) => entries[i].placed = true,
            Err(_) => {
                // Remove any stray temp created by the failed rename source/target state.
                if entries[i].backup.is_some() {
                    if let Some(b) = entries[i].backup.take() {
                        let _ = fs::rename(&b, &target);
                    }
                }
                rollback(&mut entries[..i]);
                for e in &entries[i..] {
                    let _ = fs::remove_file(&e.tmp);
                }
                let _ = fs::remove_file(&target);
                return Err(TraceError::Io(format!(
                    "cannot place output {}",
                    target.display()
                )));
            }
        }
    }
    for e in &entries {
        if let Some(b) = &e.backup {
            let _ = fs::remove_file(b);
        }
    }
    Ok(())
}
