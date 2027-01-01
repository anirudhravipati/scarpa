//! Safe extraction of a validated archive into a fresh staging directory,
//! bounded parallel file writes, and target layout validation.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::archive::{ArchiveEntry, ExtractLimits};
use crate::error::{InstallError, InstallResult};
use crate::util::write_new_file;

/// Maximum worker threads for file writes ("bounded parallel extraction").
pub const MAX_EXTRACT_WORKERS: usize = 4;
/// Below this total archive byte size extraction stays sequential (thread
/// setup would cost more than it saves on tiny test payloads).
pub const PARALLEL_EXTRACT_MIN_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtractReport {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
}

/// Executable suffix expected inside a payload for a target id.
pub fn exe_suffix_for_target(target: &str) -> &'static str {
    if target == "windows-x64" {
        ".exe"
    } else {
        ""
    }
}

/// Validate that an extracted staging tree matches the target's updater layout
/// requirements before it is swapped into place.
///
/// - FlatBin targets: `<staging>/scarpa-ui[.exe]` and `<staging>/scarpa-loop[.exe]`
///   must be regular files.
/// - macos-arm64: every archive entry lives under `Scarpa.app/`; the staging
///   root must contain `Scarpa.app/Contents/MacOS/scarpa-ui`,
///   `Scarpa.app/Contents/MacOS/scarpa-loop` and
///   `Scarpa.app/Contents/Info.plist` as regular files.
pub fn validate_extracted_layout(
    target: &str,
    staging_root: &Path,
    entries: &[ArchiveEntry<'_>],
) -> InstallResult<()> {
    let subject = staging_root.display().to_string();
    if entries.is_empty() {
        return Err(InstallError::layout(&subject, "payload contains no files"));
    }
    if target == "macos-arm64" {
        if !entries.iter().all(|e| e.path.starts_with("Scarpa.app/")) {
            return Err(InstallError::layout(
                &subject,
                "macos-arm64 payload has entries outside Scarpa.app/",
            ));
        }
        let app = staging_root.join("Scarpa.app");
        match fs::symlink_metadata(&app) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
            _ => {
                return Err(InstallError::layout(
                    &subject,
                    "macos-arm64 payload is missing Scarpa.app/",
                ))
            }
        }
        for required in [
            "Contents/MacOS/scarpa-ui",
            "Contents/MacOS/scarpa-loop",
            "Contents/Info.plist",
        ] {
            require_regular_file(&app.join(required), &subject)?;
        }
        return Ok(());
    }
    let suffix = exe_suffix_for_target(target);
    for name in ["scarpa-ui", "scarpa-loop"] {
        let rel = format!("{name}{suffix}");
        if !entries.iter().any(|e| e.path == rel) {
            return Err(InstallError::layout(
                &subject,
                format!("payload is missing required file {rel}"),
            ));
        }
        require_regular_file(&staging_root.join(&rel), &subject)?;
    }
    Ok(())
}

fn require_regular_file(path: &Path, subject: &str) -> InstallResult<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && !m.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(InstallError::layout(
            subject,
            format!("{} is not a regular file", path.display()),
        )),
        Err(_) => Err(InstallError::layout(
            subject,
            format!("missing required file {}", path.display()),
        )),
    }
}

fn write_entry(dest: &Path, entry: &ArchiveEntry<'_>) -> InstallResult<u64> {
    let path = dest.join(entry.path);
    write_new_file(&path, entry.data, entry.mode)?;
    Ok(entry.data.len() as u64)
}

/// Extract entries into `dest` (which must not exist yet). Every parent
/// directory is created first; file writes may run on up to
/// [`MAX_EXTRACT_WORKERS`] threads once the payload is large enough.
pub fn extract_entries_to_dir(
    entries: &[ArchiveEntry<'_>],
    dest: &Path,
    _limits: &ExtractLimits,
) -> InstallResult<ExtractReport> {
    if fs::symlink_metadata(dest).is_ok() {
        return Err(InstallError::io_reason(
            dest,
            "extraction destination already exists",
        ));
    }
    fs::create_dir(dest).map_err(|e| InstallError::io(dest, &e))?;
    let mut parents: BTreeSet<String> = BTreeSet::new();
    for e in entries {
        if let Some(parent) = Path::new(e.path).parent() {
            let mut cur = String::new();
            for comp in parent.components() {
                let c = comp.as_os_str().to_string_lossy();
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(&c);
                if parents.insert(cur.clone()) {
                    let dir = dest.join(&cur);
                    match fs::create_dir(&dir) {
                        Ok(()) => {}
                        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(err) => return Err(InstallError::io(&dir, &err)),
                    }
                }
            }
        }
    }
    let total_bytes: u64 = entries.iter().map(|e| e.data.len() as u64).sum();
    let parallelism = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, MAX_EXTRACT_WORKERS);
    let workers = if entries.len() > 1 && total_bytes >= PARALLEL_EXTRACT_MIN_BYTES && parallelism > 1 {
        parallelism.min(entries.len())
    } else {
        1
    };
    let bytes = if workers <= 1 {
        let mut total = 0u64;
        for e in entries {
            total += write_entry(dest, e)?;
        }
        total
    } else {
        let next = AtomicUsize::new(0);
        let results: Vec<InstallResult<u64>> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for _ in 0..workers {
                let next = &next;
                handles.push(scope.spawn(move || -> InstallResult<u64> {
                    let mut total = 0u64;
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= entries.len() {
                            break;
                        }
                        total += write_entry(dest, &entries[i])?;
                    }
                    Ok(total)
                }));
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or_else(|_| {
                        Err(InstallError::archive(
                            dest.display().to_string(),
                            "extraction worker panicked",
                        ))
                    })
                })
                .collect()
        });
        let mut total = 0u64;
        for r in results {
            total += r?;
        }
        total
    };
    Ok(ExtractReport {
        files: entries.len() as u64,
        dirs: parents.len() as u64,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::parse_archive;
    use crate::payload::build_payload_archive;
    use std::fs;

    fn tiny_payload(dir: &Path) {
        fs::create_dir_all(dir.join("examples")).unwrap();
        fs::write(dir.join("scarpa-loop.exe"), b"loop").unwrap();
        fs::write(dir.join("scarpa-ui.exe"), b"ui-binary").unwrap();
        fs::write(dir.join("examples").join("gallery.json"), b"{}").unwrap();
    }

    #[test]
    fn extracts_flat_payload_and_validates_layout() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        tiny_payload(&payload);
        let archive = build_payload_archive(&payload, "windows-x64", "0.1.0").unwrap();
        let entries = parse_archive(&archive, &ExtractLimits::default(), Some(3), "t").unwrap();
        let dest = dir.path().join("stage");
        let report = extract_entries_to_dir(&entries, &dest, &ExtractLimits::default()).unwrap();
        assert_eq!(report.files, 3);
        assert_eq!(report.dirs, 1);
        assert_eq!(
            fs::read(dest.join("examples").join("gallery.json")).unwrap(),
            b"{}"
        );
        validate_extracted_layout("windows-x64", &dest, &entries).unwrap();
        // Missing required binary is refused.
        let entries_no_ui: Vec<ArchiveEntry<'_>> = entries
            .iter()
            .filter(|e| e.path != "scarpa-ui.exe")
            .copied()
            .collect();
        assert!(matches!(
            validate_extracted_layout("windows-x64", &dest, &entries_no_ui),
            Err(InstallError::Layout { .. })
        ));
        // Destination must be new.
        assert!(extract_entries_to_dir(&entries, &dest, &ExtractLimits::default()).is_err());
    }

    #[test]
    fn validates_macos_bundle_layout() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        fs::write(dir.path().join("placeholder"), b"").unwrap();
        fs::create_dir_all(&payload).unwrap();
        fs::write(payload.join("scarpa-ui"), b"ui").unwrap();
        fs::write(payload.join("scarpa-loop"), b"loop").unwrap();
        let archive = build_payload_archive(&payload, "macos-arm64", "0.1.0").unwrap();
        let entries = parse_archive(&archive, &ExtractLimits::default(), None, "t").unwrap();
        let dest = dir.path().join("stage");
        let report = extract_entries_to_dir(&entries, &dest, &ExtractLimits::default()).unwrap();
        assert_eq!(report.files, entries.len() as u64);
        validate_extracted_layout("macos-arm64", &dest, &entries).unwrap();
        assert!(dest.join("Scarpa.app").join("Contents").join("Info.plist").is_file());
        // An entry outside Scarpa.app/ is refused.
        let outside = ArchiveEntry {
            path: "outside.txt",
            mode: 0o644,
            data: b"x",
        };
        let mut mixed = entries.clone();
        mixed.push(outside);
        assert!(validate_extracted_layout("macos-arm64", &dest, &mixed).is_err());
    }

    #[test]
    fn parallel_extraction_matches_sequential_output() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        fs::create_dir_all(&payload).unwrap();
        fs::write(payload.join("scarpa-loop.exe"), b"loop").unwrap();
        fs::write(payload.join("scarpa-ui.exe"), b"ui").unwrap();
        // 5 MiB across four files crosses the parallel threshold.
        for i in 0..4 {
            let data: Vec<u8> = (0..(1300 * 1024 + i)).map(|j| (j % 251) as u8).collect();
            fs::write(payload.join(format!("blob{i}.bin")), &data).unwrap();
        }
        let archive = build_payload_archive(&payload, "windows-x64", "0.1.0").unwrap();
        let entries = parse_archive(&archive, &ExtractLimits::default(), Some(6), "t").unwrap();
        let dest = dir.path().join("stage");
        let report = extract_entries_to_dir(&entries, &dest, &ExtractLimits::default()).unwrap();
        assert_eq!(report.files, 6);
        for e in &entries {
            assert_eq!(fs::read(dest.join(e.path)).unwrap(), e.data, "{}", e.path);
        }
        validate_extracted_layout("windows-x64", &dest, &entries).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn applies_unix_permission_modes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        fs::create_dir_all(&payload).unwrap();
        fs::write(payload.join("scarpa-loop"), b"loop").unwrap();
        fs::write(payload.join("scarpa-ui"), b"ui").unwrap();
        let archive = build_payload_archive(&payload, "linux-x64", "0.1.0").unwrap();
        let entries = parse_archive(&archive, &ExtractLimits::default(), None, "t").unwrap();
        let dest = dir.path().join("stage");
        extract_entries_to_dir(&entries, &dest, &ExtractLimits::default()).unwrap();
        let mode = fs::metadata(dest.join("scarpa-ui")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);
    }
}
