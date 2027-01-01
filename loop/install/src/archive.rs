//! Deterministic payload archive and the updater's safe path rules.
//!
//! Format (`SCARPA-AR/1`, little-endian):
//! - 12-byte magic `SCARPA-AR/1\0`
//! - `u32` entry count
//! - repeated, sorted by path bytes: `u32` path length, UTF-8 path, `u32` mode
//!   (permission bits only, e.g. 0o755), `u64` size, file bytes.
//!
//! Only regular files are represented. Paths are relative, canonical (`/`
//! separators, no empty/`.`/`..` components), and checked with the same rules as
//! `scarpa-update`'s safe archive extraction: no absolute/drive paths, no `..`,
//! no `:`, no NUL, no trailing space/dot components, no Windows reserved device
//! names, bounded path length/depth, bounded entry count/file size/total bytes,
//! and no duplicate entries.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::error::{InstallError, InstallResult};

pub const ARCHIVE_MAGIC: &[u8; 12] = b"SCARPA-AR/1\0";
pub const MAX_ARCHIVE_ENTRIES: usize = 2048;
pub const MAX_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_EXTRACTED_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_PATH_COMPONENTS: usize = 32;
pub const MAX_PATH_CHARS: usize = 512;
/// Uncompressed archive size cap (file bytes plus bounded entry headers).
pub const MAX_ARCHIVE_BYTES: u64 = MAX_EXTRACTED_BYTES + 4 * 1024 * 1024;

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

/// Normalize an archive path to a safe relative path. Returns `Ok(None)` for a
/// bare root/`.` directory entry. Every failure is a typed Archive error.
pub fn safe_relative_path(
    raw: &str,
    limits: &ExtractLimits,
    subject: &str,
) -> InstallResult<Option<PathBuf>> {
    if raw.is_empty() || raw.len() > limits.max_path_chars {
        return Err(InstallError::archive(
            subject,
            format!(
                "entry path length {} is outside 1..={}",
                raw.len(),
                limits.max_path_chars
            ),
        ));
    }
    if raw.contains('\0') {
        return Err(InstallError::archive(
            subject,
            format!("entry {raw:?} contains a NUL byte"),
        ));
    }
    let bytes = raw.as_bytes();
    if raw.starts_with('/') || raw.starts_with('\\') || (bytes.len() >= 2 && bytes[1] == b':') {
        return Err(InstallError::archive(
            subject,
            format!("absolute or drive-prefixed entry path {raw:?}"),
        ));
    }
    let mut parts: Vec<&str> = Vec::new();
    for comp in raw.split(['/', '\\']) {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            return Err(InstallError::archive(
                subject,
                format!("entry path {raw:?} contains '..'"),
            ));
        }
        if comp.contains(':') {
            return Err(InstallError::archive(
                subject,
                format!("entry path {raw:?} contains ':'"),
            ));
        }
        if comp.ends_with(' ') || comp.ends_with('.') {
            return Err(InstallError::archive(
                subject,
                format!("entry path {raw:?} has a component ending in space/dot"),
            ));
        }
        if is_windows_reserved(comp) {
            return Err(InstallError::archive(
                subject,
                format!("entry path {raw:?} uses a reserved device name {comp:?}"),
            ));
        }
        parts.push(comp);
    }
    if parts.is_empty() {
        return Ok(None);
    }
    if parts.len() > limits.max_path_components {
        return Err(InstallError::archive(
            subject,
            format!(
                "entry path {raw:?} has {} components, above the limit of {}",
                parts.len(),
                limits.max_path_components
            ),
        ));
    }
    let mut out = PathBuf::new();
    for p in parts {
        out.push(p);
    }
    Ok(Some(out))
}

/// Validate a canonical archive path (forward slashes, no `.`/empty parts).
pub fn validate_canonical_archive_path(
    raw: &str,
    limits: &ExtractLimits,
    subject: &str,
) -> InstallResult<PathBuf> {
    if raw.contains('\\') {
        return Err(InstallError::archive(
            subject,
            format!("archive path {raw:?} must use '/' separators"),
        ));
    }
    let Some(rel) = safe_relative_path(raw, limits, subject)? else {
        return Err(InstallError::archive(
            subject,
            format!("archive path {raw:?} has no components"),
        ));
    };
    let mut canonical_parts: Vec<&str> = Vec::new();
    for part in raw.split('/') {
        if part.is_empty() || part == "." {
            return Err(InstallError::archive(
                subject,
                format!("archive path {raw:?} is not canonical (empty or '.' component)"),
            ));
        }
        canonical_parts.push(part);
    }
    let canonical = canonical_parts.join("/");
    if canonical != raw {
        return Err(InstallError::archive(
            subject,
            format!("archive path {raw:?} is not canonical (expected {canonical:?})"),
        ));
    }
    Ok(rel)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveFile {
    pub path: String,
    pub mode: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveEntry<'a> {
    pub path: &'a str,
    pub mode: u32,
    pub data: &'a [u8],
}

fn check_mode(mode: u32, subject: &str) -> InstallResult<()> {
    if mode & !0o777 != 0 {
        return Err(InstallError::archive(
            subject,
            format!("archive entry mode {mode:#o} has bits outside permission bits"),
        ));
    }
    Ok(())
}

/// Build the deterministic archive. Entries are sorted by path bytes regardless
/// of input order; duplicates and unsafe paths/modes are refused.
pub fn build_archive(files: &[ArchiveFile]) -> InstallResult<Vec<u8>> {
    let subject = "payload archive";
    if files.is_empty() {
        return Err(InstallError::archive(subject, "payload archive has no files"));
    }
    let limits = ExtractLimits::default();
    let mut sorted: Vec<&ArchiveFile> = files.iter().collect();
    sorted.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    let mut seen: HashSet<&str> = HashSet::new();
    let mut total: u64 = 0;
    let mut size_estimate: usize = 16;
    for f in &sorted {
        validate_canonical_archive_path(&f.path, &limits, subject)?;
        if !seen.insert(f.path.as_str()) {
            return Err(InstallError::archive(
                subject,
                format!("duplicate archive entry {:?}", f.path),
            ));
        }
        check_mode(f.mode, subject)?;
        let len = f.data.len() as u64;
        if len > limits.max_file_bytes {
            return Err(InstallError::limit(
                format!("archive file {:?} bytes", f.path),
                limits.max_file_bytes,
                len,
            ));
        }
        total = total.saturating_add(len);
        if total > limits.max_total_bytes {
            return Err(InstallError::limit(
                "archive total bytes",
                limits.max_total_bytes,
                total,
            ));
        }
        size_estimate = size_estimate
            .saturating_add(16 + f.path.len())
            .saturating_add(f.data.len());
    }
    if sorted.len() > limits.max_entries {
        return Err(InstallError::limit(
            "archive entries",
            limits.max_entries as u64,
            sorted.len() as u64,
        ));
    }
    let mut out = Vec::with_capacity(size_estimate);
    out.extend_from_slice(ARCHIVE_MAGIC);
    out.extend_from_slice(&(sorted.len() as u32).to_le_bytes());
    for f in sorted {
        out.extend_from_slice(&(f.path.len() as u32).to_le_bytes());
        out.extend_from_slice(f.path.as_bytes());
        out.extend_from_slice(&f.mode.to_le_bytes());
        out.extend_from_slice(&(f.data.len() as u64).to_le_bytes());
        out.extend_from_slice(&f.data);
    }
    Ok(out)
}

fn take<'a>(bytes: &'a [u8], offset: &mut usize, n: usize, subject: &str) -> InstallResult<&'a [u8]> {
    let end = offset
        .checked_add(n)
        .ok_or_else(|| InstallError::archive(subject, "archive offset overflow"))?;
    if end > bytes.len() {
        return Err(InstallError::archive(
            subject,
            format!(
                "archive is truncated at offset {offset} (need {n} bytes, have {})",
                bytes.len().saturating_sub(*offset)
            ),
        ));
    }
    let slice = &bytes[*offset..end];
    *offset = end;
    Ok(slice)
}

fn take_u32(bytes: &[u8], offset: &mut usize, subject: &str) -> InstallResult<u32> {
    let s = take(bytes, offset, 4, subject)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn take_u64(bytes: &[u8], offset: &mut usize, subject: &str) -> InstallResult<u64> {
    let s = take(bytes, offset, 8, subject)?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

/// Parse and validate an archive. `expected_entries` (from the setup footer)
/// must match when supplied. No byte may follow the last entry.
pub fn parse_archive<'a>(
    bytes: &'a [u8],
    limits: &ExtractLimits,
    expected_entries: Option<u64>,
    subject: &str,
) -> InstallResult<Vec<ArchiveEntry<'a>>> {
    let mut offset = 0usize;
    let magic = take(bytes, &mut offset, ARCHIVE_MAGIC.len(), subject)?;
    if magic != ARCHIVE_MAGIC {
        return Err(InstallError::archive(
            subject,
            "payload archive magic is not SCARPA-AR/1",
        ));
    }
    let count = take_u32(bytes, &mut offset, subject)?;
    let count_usize = count as usize;
    if count_usize == 0 {
        return Err(InstallError::archive(subject, "payload archive is empty"));
    }
    if count_usize > limits.max_entries {
        return Err(InstallError::limit(
            "archive entries",
            limits.max_entries as u64,
            count_usize as u64,
        ));
    }
    if let Some(expected) = expected_entries {
        if expected != count as u64 {
            return Err(InstallError::archive(
                subject,
                format!(
                    "payload archive entry count {count} does not match the setup footer count {expected}"
                ),
            ));
        }
    }
    let mut entries = Vec::with_capacity(count_usize.min(4096));
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut total: u64 = 0;
    for i in 0..count_usize {
        let path_len = take_u32(bytes, &mut offset, subject)? as usize;
        if path_len == 0 || path_len > limits.max_path_chars {
            return Err(InstallError::archive(
                subject,
                format!("archive entry {i} path length {path_len} is out of range"),
            ));
        }
        let path_bytes = take(bytes, &mut offset, path_len, subject)?;
        let path = std::str::from_utf8(path_bytes).map_err(|_| {
            InstallError::archive(subject, format!("archive entry {i} path is not UTF-8"))
        })?;
        let rel = validate_canonical_archive_path(path, limits, subject)?;
        if !seen.insert(rel) {
            return Err(InstallError::archive(
                subject,
                format!("duplicate archive entry {path:?}"),
            ));
        }
        let mode = take_u32(bytes, &mut offset, subject)?;
        check_mode(mode, subject)?;
        let size = take_u64(bytes, &mut offset, subject)?;
        if size > limits.max_file_bytes {
            return Err(InstallError::limit(
                format!("archive entry {path:?} bytes"),
                limits.max_file_bytes,
                size,
            ));
        }
        let size_usize = usize::try_from(size).map_err(|_| {
            InstallError::archive(
                subject,
                format!("archive entry {path:?} size {size} does not fit usize"),
            )
        })?;
        total = total.checked_add(size).ok_or_else(|| {
            InstallError::archive(subject, "archive total bytes overflow")
        })?;
        if total > limits.max_total_bytes {
            return Err(InstallError::limit(
                "archive total bytes",
                limits.max_total_bytes,
                total,
            ));
        }
        let data = take(bytes, &mut offset, size_usize, subject)?;
        entries.push(ArchiveEntry { path, mode, data });
    }
    if offset != bytes.len() {
        return Err(InstallError::archive(
            subject,
            format!(
                "archive has {} trailing bytes after the last entry",
                bytes.len() - offset
            ),
        ));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> ExtractLimits {
        ExtractLimits::default()
    }

    #[test]
    fn safe_paths_accept_expected_relative_entries() {
        let l = limits();
        assert_eq!(
            safe_relative_path("scarpa-ui.exe", &l, "t").unwrap(),
            Some(PathBuf::from("scarpa-ui.exe"))
        );
        assert_eq!(
            safe_relative_path("examples/gallery.json", &l, "t").unwrap(),
            Some(PathBuf::from("examples").join("gallery.json"))
        );
        assert!(safe_relative_path(".", &l, "t").unwrap().is_none());
        assert!(safe_relative_path("", &l, "t").is_err());
        // Backslash-separated paths are normalized by the safety rule (the
        // canonical archive validator refuses them separately).
        assert_eq!(
            safe_relative_path("examples\\gallery.json", &l, "t").unwrap(),
            Some(PathBuf::from("examples").join("gallery.json"))
        );
        assert!(validate_canonical_archive_path("examples\\gallery.json", &l, "t").is_err());
        assert!(validate_canonical_archive_path("examples//gallery.json", &l, "t").is_err());
        assert!(validate_canonical_archive_path("./a", &l, "t").is_err());
        assert!(validate_canonical_archive_path("a/", &l, "t").is_err());
    }

    #[test]
    fn safe_paths_refuse_traversal_absolute_and_device_names() {
        let l = limits();
        for bad in [
            "../a",
            "a/../b",
            "..\\a",
            "/etc/passwd",
            "\\windows\\system32",
            "C:relative",
            "C:\\absolute",
            "a/b:c",
            "a/CON",
            "a/NUL.txt",
            "a/trailing.",
            "a/trailing ",
            "a\0b",
        ] {
            let res = validate_canonical_archive_path(bad, &l, "t");
            // `a\0b` / backslash cases may fail canonical rules rather than path
            // rules; every listed string must be refused.
            assert!(res.is_err(), "expected {bad:?} to be refused");
        }
    }

    #[test]
    fn safe_paths_enforce_length_and_depth_caps() {
        let l = limits();
        let too_deep = (0..l.max_path_components + 1)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join("/");
        assert!(safe_relative_path(&too_deep, &l, "t").is_err());
        let too_long = "a".repeat(l.max_path_chars + 1);
        assert!(safe_relative_path(&too_long, &l, "t").is_err());
        let exact = (0..l.max_path_components)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join("/");
        assert!(safe_relative_path(&exact, &l, "t").is_ok());
    }

    #[test]
    fn archive_roundtrips_and_is_deterministic_regardless_of_input_order() {
        let a = ArchiveFile {
            path: "b.txt".into(),
            mode: 0o644,
            data: b"second".to_vec(),
        };
        let b = ArchiveFile {
            path: "examples/gallery.json".into(),
            mode: 0o644,
            data: b"{}".to_vec(),
        };
        let c = ArchiveFile {
            path: "scarpa-ui".into(),
            mode: 0o755,
            data: b"#!/bin/sh\n".to_vec(),
        };
        let bytes1 = build_archive(&[a.clone(), b.clone(), c.clone()]).unwrap();
        let bytes2 = build_archive(&[c.clone(), a.clone(), b.clone()]).unwrap();
        assert_eq!(bytes1, bytes2);
        let entries = parse_archive(&bytes1, &limits(), Some(3), "t").unwrap();
        assert_eq!(
            entries.iter().map(|e| e.path).collect::<Vec<_>>(),
            vec!["b.txt", "examples/gallery.json", "scarpa-ui"]
        );
        assert_eq!(entries[2].mode, 0o755);
        assert_eq!(entries[1].data, b"{}");
        assert_eq!(entries[0].data, b"second");
    }

    #[test]
    fn archive_builder_refuses_unsafe_or_duplicate_inputs() {
        let bad_path = ArchiveFile {
            path: "../evil".into(),
            mode: 0o644,
            data: b"x".to_vec(),
        };
        assert!(matches!(
            build_archive(&[bad_path]),
            Err(InstallError::Archive { .. })
        ));
        let bad_mode = ArchiveFile {
            path: "a".into(),
            mode: 0o100755,
            data: b"x".to_vec(),
        };
        assert!(build_archive(&[bad_mode]).is_err());
        let dup1 = ArchiveFile {
            path: "a".into(),
            mode: 0o644,
            data: b"1".to_vec(),
        };
        let dup2 = ArchiveFile {
            path: "a".into(),
            mode: 0o644,
            data: b"2".to_vec(),
        };
        assert!(build_archive(&[dup1, dup2]).is_err());
        assert!(build_archive(&[]).is_err());
    }

    fn raw_archive(entries: &[(&str, u32, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(ARCHIVE_MAGIC);
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (path, mode, data) in entries {
            out.extend_from_slice(&(path.len() as u32).to_le_bytes());
            out.extend_from_slice(path.as_bytes());
            out.extend_from_slice(&mode.to_le_bytes());
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn archive_parser_refuses_malformed_archives() {
        let l = limits();
        // Wrong magic.
        let mut bad = raw_archive(&[("a", 0o644, b"x")]);
        bad[0] = b'X';
        assert!(parse_archive(&bad, &l, None, "t").is_err());
        // Duplicate entries.
        let dup = raw_archive(&[("a", 0o644, b"1"), ("a", 0o644, b"2")]);
        assert!(parse_archive(&dup, &l, None, "t").is_err());
        // Unsafe path.
        for p in ["../a", "/a", "C:/a", "a/b\\c", "CON"] {
            let bad = raw_archive(&[(p, 0o644, b"x")]);
            assert!(parse_archive(&bad, &l, None, "t").is_err(), "{p}");
        }
        // Truncated data.
        let mut trunc = raw_archive(&[("a", 0o644, b"hello")]);
        trunc.pop();
        assert!(parse_archive(&trunc, &l, None, "t").is_err());
        // Trailing bytes.
        let mut extra = raw_archive(&[("a", 0o644, b"x")]);
        extra.push(0);
        assert!(parse_archive(&extra, &l, None, "t").is_err());
        // Footer count mismatch.
        let ok = raw_archive(&[("a", 0o644, b"x")]);
        assert!(parse_archive(&ok, &l, Some(2), "t").is_err());
        // Empty archive.
        let empty = raw_archive(&[]);
        assert!(parse_archive(&empty, &l, None, "t").is_err());
        // Mode with non-permission bits.
        let bad_mode = raw_archive(&[("a", 0o100755, b"x")]);
        assert!(parse_archive(&bad_mode, &l, None, "t").is_err());
    }

    #[test]
    fn archive_parser_enforces_limits() {
        let small = ExtractLimits {
            max_entries: 2,
            max_total_bytes: 5,
            max_file_bytes: 4,
            max_path_components: 2,
            max_path_chars: 16,
        };
        let three = raw_archive(&[("a", 0o644, b"1"), ("b", 0o644, b"1"), ("c", 0o644, b"1")]);
        assert!(matches!(
            parse_archive(&three, &small, None, "t"),
            Err(InstallError::Limit { .. })
        ));
        let big_file = raw_archive(&[("a", 0o644, b"12345")]);
        assert!(matches!(
            parse_archive(&big_file, &small, None, "t"),
            Err(InstallError::Limit { .. })
        ));
        let big_total = raw_archive(&[("a", 0o644, b"123"), ("b", 0o644, b"123")]);
        assert!(parse_archive(&big_total, &small, None, "t").is_err());
    }
}
