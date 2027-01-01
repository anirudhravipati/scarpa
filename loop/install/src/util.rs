//! Small shared helpers: hex, random suffixes, bounded reads, atomic writes.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{InstallError, InstallResult};

/// Lowercase hex encoding.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Lowercase hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    hex_encode(&h.finalize())
}

pub fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    let out = h.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&out);
    arr
}

/// Process-unique-ish suffix: pid + 6 random bytes (hex).
pub fn temp_suffix() -> String {
    let mut bytes = [0u8; 6];
    let _ = getrandom::fill(&mut bytes);
    format!("{}-{}", std::process::id(), hex_encode(&bytes))
}

/// Read at most `max` bytes from `reader`; returns `Limit` when more follow.
pub fn read_bounded(
    reader: &mut impl Read,
    max: u64,
    what: &str,
) -> InstallResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| InstallError::io_reason(what, format!("read failed: {e}")))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > max {
            return Err(InstallError::limit(what, max, total));
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

/// Atomic file write: sibling temp file, fsync, rename over destination.
/// On Windows the destination is replaced via a backup rename when it exists.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> InstallResult<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| InstallError::io(parent, &e))?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let tmp = parent.join(format!(".{file_name}.tmp-{}", temp_suffix()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(InstallError::io(&tmp, &e));
    }
    if let Err(e) = replace_file(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Rename `src` over `dst`, tolerating an existing destination on Windows.
pub fn replace_file(src: &Path, dst: &Path) -> InstallResult<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Windows refuses to rename over an existing file. Move the old one
            // aside first, then retry; restore it if the retry fails.
            if fs::symlink_metadata(dst).is_err() {
                return Err(InstallError::io(dst, &first));
            }
            let backup = dst.with_file_name(format!(
                ".{}.old-{}",
                dst.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string()),
                temp_suffix()
            ));
            fs::rename(dst, &backup).map_err(|e| InstallError::io(dst, &e))?;
            match fs::rename(src, dst) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(e) => {
                    let _ = fs::rename(&backup, dst);
                    Err(InstallError::io(dst, &e))
                }
            }
        }
    }
}

/// Copy a file from `reader` (already positioned) to a new file with `mode`
/// Unix permission bits applied where supported.
pub fn write_new_file(path: &Path, bytes: &[u8], mode: u32) -> InstallResult<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| InstallError::io(path, &e))?;
    f.write_all(bytes).map_err(|e| InstallError::io(path, &e))?;
    drop(f);
    set_file_mode(path, mode)?;
    Ok(())
}

/// Apply permission bits (no-op on Windows beyond read-only clearing).
pub fn set_file_mode(path: &Path, mode: u32) -> InstallResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))
            .map_err(|e| InstallError::io(path, &e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
    }
    Ok(())
}

/// Remove a file if it exists (ignores NotFound).
pub fn remove_file_if_exists(path: &Path) -> InstallResult<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(InstallError::io(path, &e)),
    }
}

/// Remove a directory tree if it exists (does not follow symlinks at the top).
pub fn remove_dir_if_exists(path: &Path) -> InstallResult<()> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if m.file_type().is_symlink() || m.is_file() {
                fs::remove_file(path).map_err(|e| InstallError::io(path, &e))
            } else {
                fs::remove_dir_all(path).map_err(|e| InstallError::io(path, &e))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(InstallError::io(path, &e)),
    }
}

/// Path of a sibling temp/staging directory in the install root.
pub fn hidden_sibling(root: &Path, tag: &str, suffix: &str) -> PathBuf {
    root.join(format!(".scarpa-install-{tag}-{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn hex_and_sha_are_lowercase_and_stable() {
        assert_eq!(hex_encode(&[0x00, 0xab, 0xff]), "00abff");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn bounded_read_enforces_limit() {
        let mut c = Cursor::new(vec![1u8; 10]);
        assert_eq!(read_bounded(&mut c, 10, "x").unwrap().len(), 10);
        let mut c = Cursor::new(vec![1u8; 11]);
        assert!(matches!(
            read_bounded(&mut c, 10, "x"),
            Err(InstallError::Limit { .. })
        ));
    }

    #[test]
    fn atomic_write_replaces_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("install.json");
        atomic_write_bytes(&path, b"one").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"one");
        atomic_write_bytes(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let names: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["install.json".to_string()]);
    }
}
