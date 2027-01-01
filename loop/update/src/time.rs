//! UTC timestamp helpers (no chrono dependency).

use std::time::{SystemTime, UNIX_EPOCH};

/// Format Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (Howard Hinnant's civil-from-days).
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

/// Basic RFC 3339 UTC timestamp check (`YYYY-MM-DDTHH:MM:SS` + `Z` or `±HH:MM`).
pub fn is_rfc3339_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return false;
    }
    let digits = |start: usize, len: usize| -> bool {
        b.len() >= start + len && b[start..start + len].iter().all(|c| c.is_ascii_digit())
    };
    if !(digits(0, 4) && digits(5, 2) && digits(8, 2) && digits(11, 2) && digits(14, 2) && digits(17, 2)) {
        return false;
    }
    // Optional fractional seconds.
    let mut i = 19;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if i >= b.len() {
        return false;
    }
    match b[i] {
        b'Z' => i + 1 == b.len(),
        b'+' | b'-' => {
            i + 6 == b.len()
                && b[i + 3] == b':'
                && b[i + 1..i + 3].iter().all(|c| c.is_ascii_digit())
                && b[i + 4..i + 6].iter().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}
