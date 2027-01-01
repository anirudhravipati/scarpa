//! UTC timestamp and monotonic timing helpers (no chrono dependency).

use std::time::{Instant, SystemTime, UNIX_EPOCH};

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

/// Milliseconds-as-integer helper used by reports: sub-millisecond work reports
/// `0`; rounding is never used to overstate precision.
pub fn millis_u64(d: std::time::Duration) -> u64 {
    d.as_millis().min(u64::MAX as u128) as u64
}

/// Two-decimal millisecond rendering used by the human summary and benchmarks.
pub fn format_ms(d: std::time::Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1000.0)
}

/// Phase stopwatch for the install pipeline. Every mark is monotonic; the
/// timestamp helper never goes backwards.
#[derive(Debug, Clone)]
pub struct PhaseTimer {
    started: Instant,
    last: Instant,
}

impl PhaseTimer {
    pub fn start() -> Self {
        let now = Instant::now();
        PhaseTimer {
            started: now,
            last: now,
        }
    }

    /// Milliseconds since the previous mark (or start), and move the mark.
    pub fn split_ms(&mut self) -> u64 {
        let now = Instant::now();
        let d = now.saturating_duration_since(self.last);
        self.last = now;
        millis_u64(d)
    }

    /// Total milliseconds since start.
    pub fn total_ms(&self) -> u64 {
        millis_u64(self.started.elapsed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_unix_utc_dates() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_798_761_599), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn timer_marks_are_monotonic_and_bounded() {
        let mut t = PhaseTimer::start();
        let a = t.split_ms();
        let b = t.split_ms();
        let total = t.total_ms();
        // Split marks and total are monotonic; they may all be 0 on a fast host.
        assert!(a <= b || a == b);
        assert!(total >= a);
        let s = format_ms(Duration::from_micros(1500));
        assert_eq!(s, "1.50 ms");
        assert_eq!(millis_u64(Duration::from_micros(999)), 0);
        assert_eq!(millis_u64(Duration::from_millis(42)), 42);
        // A later total is never smaller than an earlier total.
        let t0 = t.total_ms();
        std::thread::sleep(Duration::from_millis(2));
        assert!(t.total_ms() >= t0);
    }
}
