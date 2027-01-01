//! Small shared helpers: SHA-256 hashing, timestamps, atomic writes and text bounding.

use crate::error::{codes, AgentError, AgentResult};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Lowercase hex SHA-256 of bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Lowercase hex SHA-256 of a file's bytes.
pub fn sha256_file(path: &Path) -> AgentResult<String> {
    let bytes = fs::read(path).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot read '{}': {e}", path.display()),
        )
    })?;
    Ok(sha256_hex(&bytes))
}

/// UTC timestamp in RFC 3339 with milliseconds, e.g. `2027-01-01T12:00:00.000Z`.
/// Host clock is used for audit/proposal records only; scripts cannot reach it.
pub fn rfc3339_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();
    let millis = dur.subsec_millis();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{millis:03}Z")
}

/// Days since 1970-01-01 → (year, month, day). Howard Hinnant's civil_from_days.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Process-local unique suffix for scratch file names (not a secret, not script-visible).
pub fn unique_suffix() -> String {
    let n = UNIQUE_COUNTER.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{n}", nanos)
}

/// Write `bytes` atomically: write to a sibling temp file, flush+sync, then rename over `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> AgentResult<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| {
        AgentError::new(
            codes::IO,
            format!("cannot create directory '{}': {e}", parent.display()),
        )
    })?;
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp: PathBuf = parent.join(format!(".{file_name}.tmp-{}", unique_suffix()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| {
            AgentError::new(codes::IO, format!("cannot create '{}': {e}", tmp.display()))
        })?;
        f.write_all(bytes).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            AgentError::new(codes::IO, format!("cannot write '{}': {e}", tmp.display()))
        })?;
        f.sync_all().map_err(|e| {
            let _ = fs::remove_file(&tmp);
            AgentError::new(codes::IO, format!("cannot sync '{}': {e}", tmp.display()))
        })?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        AgentError::new(
            codes::IO,
            format!(
                "cannot replace '{}' with '{}': {e}",
                path.display(),
                tmp.display()
            ),
        )
    })?;
    Ok(())
}

/// Truncate `text` to at most `max_bytes` UTF-8 bytes on a char boundary, appending a marker
/// when anything was dropped.
pub fn truncate_text(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    const MARKER: &str = "\n…[truncated]";
    if max_bytes == 0 {
        return String::new();
    }
    if max_bytes <= MARKER.len() {
        // The bound is smaller than the marker: return a char-boundary prefix of the marker
        // so the result still never exceeds `max_bytes`.
        let mut end = max_bytes.min(MARKER.len());
        while end > 0 && !MARKER.is_char_boundary(end) {
            end -= 1;
        }
        return MARKER[..end].to_string();
    }
    let budget = max_bytes - MARKER.len();
    let mut end = budget.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &text[..end], MARKER)
}

/// Truncate a JSON value's serialized form and return a JSON object noting the truncation.
pub fn bound_json(value: &serde_json::Value, max_bytes: usize) -> serde_json::Value {
    match serde_json::to_string(value) {
        Ok(text) if text.len() <= max_bytes => value.clone(),
        Ok(text) => {
            let cut = truncate_text(&text, max_bytes);
            serde_json::json!({
                "truncated": true,
                "original_bytes": text.len(),
                "note": "result exceeded the tool-result bound; this is not the full value",
                "preview": cut,
            })
        }
        Err(_) => serde_json::Value::Null,
    }
}

/// Strip the Windows verbatim (`\\?\`) prefix from a canonical path for readable display and
/// storage. The result is still absolute and normalized; ordinary-length paths work unchanged.
pub fn normalize_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest.to_string())
    } else {
        path.to_path_buf()
    }
}

/// Make a filesystem- and token-safe identifier from an arbitrary name (for script ids etc.).
pub fn sanitize_token(input: &str, fallback: &str) -> String {
    let mut out = String::new();
    for c in input.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_shape_and_epoch_conversion() {
        let now = rfc3339_now();
        assert_eq!(now.len(), 24, "{now}");
        assert!(now.ends_with('Z'));
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_454), (2026, 1, 1));
        assert_eq!(civil_from_days(20_819), (2027, 1, 1));
    }

    #[test]
    fn truncation_respects_char_boundaries() {
        let s = "héllo wörld, this text is longer than twenty bytes";
        let cut = truncate_text(s, 24);
        assert!(cut.len() <= 24 && cut.contains("truncated"), "{cut:?}");
        let tiny = truncate_text(s, 4);
        assert!(tiny.len() <= 4, "{tiny:?}");
        assert_eq!(truncate_text("short", 8), "short");
        assert_eq!(truncate_text("short", 0), "");
        // Multi-byte boundaries never split a code point.
        for max in 1..40 {
            let t = truncate_text("αβγδεζηθικλμνξοπρστυφχψω", max);
            assert!(t.len() <= max);
        }
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn sanitize_and_bound() {
        assert_eq!(sanitize_token("my script/1.rhai", "script"), "my-script-1.rhai");
        assert_eq!(sanitize_token("///", "script"), "script");
        let big = serde_json::json!({ "items": vec!["x"; 100] });
        let bounded = bound_json(&big, 64);
        assert_eq!(bounded["truncated"], true);
    }
}
