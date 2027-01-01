//! Safe archive extraction (zip / tar.gz) and bounded payload copying.
//!
//! Refuses absolute paths, `..`, drive/ADS colons, Windows-reserved/odd names,
//! symlinks/hardlinks/special entries, duplicate entries, encrypted zip entries,
//! too many entries, too-large files and too-large totals. Limits are enforced on
//! declared sizes before reading and on actual bytes while reading.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{UpdateError, UpdateResult};

pub const MAX_ARCHIVE_ENTRIES: usize = 2048;
pub const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_EXTRACTED_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_PATH_COMPONENTS: usize = 32;
pub const MAX_PATH_CHARS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractLimits {
    pub max_entries: usize,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
    pub max_path_components: usize,
    pub max_path_chars: usize,
}

impl Default for ExtractLimits {
    fn default() -> Self {
        ExtractLimits {
            max_entries: MAX_ARCHIVE_ENTRIES,
            max_total_bytes: MAX_EXTRACTED_BYTES,
            max_file_bytes: MAX_EXTRACTED_FILE_BYTES,
            max_path_components: MAX_PATH_COMPONENTS,
            max_path_chars: MAX_PATH_CHARS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    TarGz,
}

/// Archive format for an update target id.
pub fn archive_kind_for_target(target: &str) -> UpdateResult<ArchiveKind> {
    match target {
        "windows-x64" => Ok(ArchiveKind::Zip),
        "linux-x64" | "linux-arm64" | "macos-arm64" => Ok(ArchiveKind::TarGz),
        other => Err(UpdateError::Unsupported(format!(
            "no archive format for target {other:?}"
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtractReport {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
}

fn is_windows_reserved(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or(component)
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

/// Normalize an archive path to a safe relative path. Returns `Ok(None)` for a bare
/// root/`.` directory entry. Every failure is a typed Archive error.
pub fn safe_relative_path(
    raw: &str,
    limits: &ExtractLimits,
    archive: &str,
) -> UpdateResult<Option<PathBuf>> {
    if raw.is_empty() || raw.len() > limits.max_path_chars {
        return Err(UpdateError::Archive {
            subject: archive.to_string(),
            reason: format!(
                "entry path length {} is outside 1..={}",
                raw.len(),
                limits.max_path_chars
            ),
        });
    }
    if raw.contains('\0') {
        return Err(UpdateError::Archive {
            subject: archive.to_string(),
            reason: format!("entry {raw:?} contains a NUL byte"),
        });
    }
    let bytes = raw.as_bytes();
    if raw.starts_with('/') || raw.starts_with('\\') || (bytes.len() >= 2 && bytes[1] == b':') {
        return Err(UpdateError::Archive {
            subject: archive.to_string(),
            reason: format!("absolute or drive-prefixed entry path {raw:?}"),
        });
    }
    let mut parts: Vec<&str> = Vec::new();
    for comp in raw.split(|c| c == '/' || c == '\\') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            return Err(UpdateError::Archive {
                subject: archive.to_string(),
                reason: format!("entry path {raw:?} contains '..'"),
            });
        }
        if comp.contains(':') {
            return Err(UpdateError::Archive {
                subject: archive.to_string(),
                reason: format!("entry path {raw:?} contains ':'"),
            });
        }
        if comp.ends_with(' ') || comp.ends_with('.') {
            return Err(UpdateError::Archive {
                subject: archive.to_string(),
                reason: format!("entry path {raw:?} has a component ending in space/dot"),
            });
        }
        if is_windows_reserved(comp) {
            return Err(UpdateError::Archive {
                subject: archive.to_string(),
                reason: format!("entry path {raw:?} uses a reserved device name {comp:?}"),
            });
        }
        parts.push(comp);
    }
    if parts.is_empty() {
        return Ok(None);
    }
    if parts.len() > limits.max_path_components {
        return Err(UpdateError::Archive {
            subject: archive.to_string(),
            reason: format!(
                "entry path {raw:?} has {} components, above the limit of {}",
                parts.len(),
                limits.max_path_components
            ),
        });
    }
    let mut out = PathBuf::new();
    for p in parts {
        out.push(p);
    }
    Ok(Some(out))
}

fn extract_error(dest: impl AsRef<Path>, reason: impl Into<String>) -> UpdateError {
    UpdateError::archive(dest, reason)
}

/// Extract `archive_path` into `dest` (which must be an existing directory) with
/// the default limits.
pub fn extract_archive(
    kind: ArchiveKind,
    archive_path: &Path,
    dest: &Path,
) -> UpdateResult<ExtractReport> {
    extract_archive_with_limits(kind, archive_path, dest, &ExtractLimits::default())
}

pub fn extract_archive_with_limits(
    kind: ArchiveKind,
    archive_path: &Path,
    dest: &Path,
    limits: &ExtractLimits,
) -> UpdateResult<ExtractReport> {
    let subject = archive_path.display().to_string();
    match kind {
        ArchiveKind::Zip => extract_zip(archive_path, dest, limits, &subject),
        ArchiveKind::TarGz => extract_tar_gz(archive_path, dest, limits, &subject),
    }
}

fn create_parents(dest: &Path, rel: &Path, archive: &str) -> UpdateResult<()> {
    let mut cur = dest.to_path_buf();
    if let Some(parent) = rel.parent() {
        for comp in parent.components() {
            cur.push(comp);
            match fs::symlink_metadata(&cur) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err(UpdateError::Archive {
                            subject: archive.to_string(),
                            reason: format!("path component {} is not a plain directory", cur.display()),
                        });
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&cur).map_err(|e| UpdateError::io(&cur, &e))?;
                }
                Err(e) => return Err(UpdateError::io(&cur, &e)),
            }
        }
    }
    Ok(())
}

fn extract_zip(
    archive_path: &Path,
    dest: &Path,
    limits: &ExtractLimits,
    subject: &str,
) -> UpdateResult<ExtractReport> {
    let file = File::open(archive_path).map_err(|e| UpdateError::io(archive_path, &e))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| extract_error(subject, format!("invalid zip: {e}")))?;
    if zip.len() > limits.max_entries {
        return Err(UpdateError::limit(
            "archive entries",
            limits.max_entries as u64,
            zip.len() as u64,
        ));
    }
    let mut report = ExtractReport::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut buf = [0u8; 64 * 1024];
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| extract_error(subject, format!("zip entry {i}: {e}")))?;
        if entry.encrypted() {
            return Err(extract_error(subject, "encrypted zip entries are refused"));
        }
        let name = entry
            .name()
            .map_err(|e| extract_error(subject, format!("zip entry {i} name: {e}")))?
            .to_string();
        let is_dir = entry.is_dir();
        if let Some(mode) = entry.unix_mode() {
            let ftype = mode & 0o170000;
            if ftype == 0o120000 {
                return Err(extract_error(
                    subject,
                    format!("zip entry {name:?} is a symlink"),
                ));
            }
            if ftype != 0 && ftype != 0o100000 && ftype != 0o040000 {
                return Err(extract_error(
                    subject,
                    format!("zip entry {name:?} is a special file (mode {mode:o})"),
                ));
            }
        }
        let Some(rel) = safe_relative_path(&name, limits, subject)? else {
            if is_dir {
                continue;
            }
            return Err(extract_error(subject, "zip entry has an empty path"));
        };
        if !seen.insert(rel.clone()) {
            return Err(extract_error(
                subject,
                format!("duplicate archive entry {name:?}"),
            ));
        }
        if is_dir {
            create_parents(dest, &rel, subject)?;
            let out = dest.join(&rel);
            match fs::symlink_metadata(&out) {
                Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
                Ok(_) => {
                    return Err(extract_error(
                        subject,
                        format!("archive entry {name:?} collides with a non-directory"),
                    ))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&out).map_err(|e| UpdateError::io(&out, &e))?;
                }
                Err(e) => return Err(UpdateError::io(&out, &e)),
            }
            report.dirs += 1;
            continue;
        }
        let declared = entry.size();
        if declared > limits.max_file_bytes {
            return Err(UpdateError::limit(
                format!("archive file {name:?} bytes"),
                limits.max_file_bytes,
                declared,
            ));
        }
        let projected = report.bytes.saturating_add(declared);
        if projected > limits.max_total_bytes {
            return Err(UpdateError::limit(
                "archive extracted bytes",
                limits.max_total_bytes,
                projected,
            ));
        }
        create_parents(dest, &rel, subject)?;
        let out = dest.join(&rel);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out)
            .map_err(|e| UpdateError::io(&out, &e))?;
        let mut actual = 0u64;
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| extract_error(subject, format!("read entry {name:?}: {e}")))?;
            if n == 0 {
                break;
            }
            actual += n as u64;
            if actual > declared || actual > limits.max_file_bytes {
                return Err(extract_error(
                    subject,
                    format!("zip entry {name:?} exceeds its declared size or the cap"),
                ));
            }
            if report.bytes + actual > limits.max_total_bytes {
                return Err(UpdateError::limit(
                    "archive extracted bytes",
                    limits.max_total_bytes,
                    report.bytes + actual,
                ));
            }
            f.write_all(&buf[..n])
                .map_err(|e| UpdateError::io(&out, &e))?;
        }
        if actual != declared {
            return Err(extract_error(
                subject,
                format!("zip entry {name:?} size mismatch: header {declared}, read {actual}"),
            ));
        }
        drop(f);
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o777));
        }
        report.files += 1;
        report.bytes += actual;
    }
    Ok(report)
}

fn extract_tar_gz(
    archive_path: &Path,
    dest: &Path,
    limits: &ExtractLimits,
    subject: &str,
) -> UpdateResult<ExtractReport> {
    let file = File::open(archive_path).map_err(|e| UpdateError::io(archive_path, &e))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(gz);
    let entries = tar
        .entries()
        .map_err(|e| extract_error(subject, format!("invalid tar.gz: {e}")))?;
    let mut report = ExtractReport::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut count = 0usize;
    let mut buf = [0u8; 64 * 1024];
    for entry in entries {
        let mut entry =
            entry.map_err(|e| extract_error(subject, format!("tar entry {count}: {e}")))?;
        count += 1;
        if count > limits.max_entries {
            return Err(UpdateError::limit(
                "archive entries",
                limits.max_entries as u64,
                count as u64,
            ));
        }
        let etype = entry.header().entry_type();
        let is_dir = etype.is_dir();
        let is_file = etype.is_file();
        if !is_dir && !is_file {
            let kind = if etype.is_symlink() {
                "symlink"
            } else if etype.is_hard_link() {
                "hardlink"
            } else {
                "special entry"
            };
            return Err(extract_error(
                subject,
                format!("tar entry uses a refused type ({kind})"),
            ));
        }
        let raw = std::str::from_utf8(&entry.path_bytes())
            .map_err(|_| extract_error(subject, "tar entry path is not UTF-8"))?
            .to_string();
        let Some(rel) = safe_relative_path(&raw, limits, subject)? else {
            if is_dir {
                continue;
            }
            return Err(extract_error(subject, "tar entry has an empty path"));
        };
        if !seen.insert(rel.clone()) {
            return Err(extract_error(
                subject,
                format!("duplicate archive entry {raw:?}"),
            ));
        }
        if is_dir {
            create_parents(dest, &rel, subject)?;
            let out = dest.join(&rel);
            match fs::symlink_metadata(&out) {
                Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
                Ok(_) => {
                    return Err(extract_error(
                        subject,
                        format!("archive entry {raw:?} collides with a non-directory"),
                    ))
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&out).map_err(|e| UpdateError::io(&out, &e))?;
                }
                Err(e) => return Err(UpdateError::io(&out, &e)),
            }
            report.dirs += 1;
            continue;
        }
        let declared = entry.size();
        if declared > limits.max_file_bytes {
            return Err(UpdateError::limit(
                format!("archive file {raw:?} bytes"),
                limits.max_file_bytes,
                declared,
            ));
        }
        let projected = report.bytes.saturating_add(declared);
        if projected > limits.max_total_bytes {
            return Err(UpdateError::limit(
                "archive extracted bytes",
                limits.max_total_bytes,
                projected,
            ));
        }
        create_parents(dest, &rel, subject)?;
        let out = dest.join(&rel);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out)
            .map_err(|e| UpdateError::io(&out, &e))?;
        let mut actual = 0u64;
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| extract_error(subject, format!("read entry {raw:?}: {e}")))?;
            if n == 0 {
                break;
            }
            actual += n as u64;
            if actual > declared || actual > limits.max_file_bytes {
                return Err(extract_error(
                    subject,
                    format!("tar entry {raw:?} exceeds its declared size or the cap"),
                ));
            }
            if report.bytes + actual > limits.max_total_bytes {
                return Err(UpdateError::limit(
                    "archive extracted bytes",
                    limits.max_total_bytes,
                    report.bytes + actual,
                ));
            }
            f.write_all(&buf[..n])
                .map_err(|e| UpdateError::io(&out, &e))?;
        }
        if actual != declared {
            return Err(extract_error(
                subject,
                format!("tar entry {raw:?} size mismatch: header {declared}, read {actual}"),
            ));
        }
        drop(f);
        #[cfg(unix)]
        {
            let mode = entry.header().mode().unwrap_or(0o644);
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o777));
        }
        report.files += 1;
        report.bytes += actual;
    }
    Ok(report)
}

/// Check the extracted payload layout for a target: macOS must contain `Scarpa.app/`
/// as a real directory; every target must contain at least one regular file and no
/// symlinks/special files.
pub fn validate_payload_layout(target: &str, payload: &Path) -> UpdateResult<()> {
    let meta = fs::symlink_metadata(payload).map_err(|e| UpdateError::io(payload, &e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(UpdateError::staged(format!(
            "staged payload {} is not a directory",
            payload.display()
        )));
    }
    if target == "macos-arm64" {
        let app = payload.join("Scarpa.app");
        match fs::symlink_metadata(&app) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(UpdateError::staged(
                    "macos-arm64 payload Scarpa.app is not a plain directory",
                ))
            }
            Err(_) => {
                return Err(UpdateError::staged(
                    "macos-arm64 payload is missing Scarpa.app/",
                ))
            }
        }
    }
    let mut seen_file = false;
    let mut stack = vec![payload.to_path_buf()];
    let mut entries = 0usize;
    while let Some(dir) = stack.pop() {
        for item in fs::read_dir(&dir).map_err(|e| UpdateError::io(&dir, &e))? {
            let item = item.map_err(|e| UpdateError::io(&dir, &e))?;
            entries += 1;
            if entries > MAX_ARCHIVE_ENTRIES * 4 {
                return Err(UpdateError::limit(
                    "payload entries",
                    (MAX_ARCHIVE_ENTRIES * 4) as u64,
                    entries as u64,
                ));
            }
            let p = item.path();
            let m = fs::symlink_metadata(&p).map_err(|e| UpdateError::io(&p, &e))?;
            if m.file_type().is_symlink() {
                return Err(UpdateError::staged(format!(
                    "staged payload contains a symlink: {}",
                    p.display()
                )));
            }
            if m.is_dir() {
                stack.push(p);
            } else if m.is_file() {
                seen_file = true;
            } else {
                return Err(UpdateError::staged(format!(
                    "staged payload contains a special file: {}",
                    p.display()
                )));
            }
        }
    }
    if !seen_file {
        return Err(UpdateError::staged(format!(
            "staged payload {} contains no regular files",
            payload.display()
        )));
    }
    Ok(())
}

/// Copy a plain directory tree to `dst` (must not exist), refusing symlinks and
/// special files and enforcing the default extraction bounds.
pub fn copy_payload_tree(src: &Path, dst: &Path) -> UpdateResult<ExtractReport> {
    let limits = ExtractLimits::default();
    let meta = fs::symlink_metadata(src).map_err(|e| UpdateError::io(src, &e))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(UpdateError::staged(format!(
            "payload source {} is not a directory",
            src.display()
        )));
    }
    if fs::symlink_metadata(dst).is_ok() {
        return Err(UpdateError::io_reason(
            dst,
            "copy destination already exists",
        ));
    }
    fs::create_dir(dst).map_err(|e| UpdateError::io(dst, &e))?;
    let mut report = ExtractReport::default();
    let mut count = 0usize;
    let mut stack: Vec<(PathBuf, PathBuf)> = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((sdir, ddir)) = stack.pop() {
        for item in fs::read_dir(&sdir).map_err(|e| UpdateError::io(&sdir, &e))? {
            let item = item.map_err(|e| UpdateError::io(&sdir, &e))?;
            let name = item.file_name();
            let name_str = name.to_string_lossy();
            // Refuse path shapes that are not safe relative components.
            let Some(rel) = safe_relative_path(&name_str, &limits, &src.display().to_string())?
            else {
                return Err(UpdateError::staged("payload contains an empty entry name"));
            };
            count += 1;
            if count > limits.max_entries {
                return Err(UpdateError::limit(
                    "payload entries",
                    limits.max_entries as u64,
                    count as u64,
                ));
            }
            let sp = item.path();
            let dp = ddir.join(&rel);
            let m = fs::symlink_metadata(&sp).map_err(|e| UpdateError::io(&sp, &e))?;
            if m.file_type().is_symlink() {
                return Err(UpdateError::staged(format!(
                    "payload contains a symlink: {}",
                    sp.display()
                )));
            }
            if m.is_dir() {
                fs::create_dir(&dp).map_err(|e| UpdateError::io(&dp, &e))?;
                report.dirs += 1;
                stack.push((sp, dp));
            } else if m.is_file() {
                let declared = m.len();
                if declared > limits.max_file_bytes {
                    return Err(UpdateError::limit(
                        format!("payload file {} bytes", sp.display()),
                        limits.max_file_bytes,
                        declared,
                    ));
                }
                if report.bytes + declared > limits.max_total_bytes {
                    return Err(UpdateError::limit(
                        "payload copied bytes",
                        limits.max_total_bytes,
                        report.bytes + declared,
                    ));
                }
                fs::copy(&sp, &dp).map_err(|e| UpdateError::io(&dp, &e))?;
                report.files += 1;
                report.bytes += declared;
            } else {
                return Err(UpdateError::staged(format!(
                    "payload contains a special file: {}",
                    sp.display()
                )));
            }
        }
    }
    Ok(report)
}
