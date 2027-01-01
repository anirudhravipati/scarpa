//! Per-session pairing credentials: random token, 6-digit code, expiry, revocation and
//! rotation. Tokens come from the operating system CSPRNG (`getrandom`); no network or
//! wall-clock state beyond the caller-supplied `Instant` is used, so tests can drive
//! expiry deterministically.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

use crate::error::RelayError;

/// Random token: 16 bytes = 128 bits, rendered as 32 lowercase hex characters.
pub const TOKEN_BYTES: usize = 16;
pub const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;
pub const CODE_DIGITS: u32 = 6;
/// Wrong-code attempts allowed per source before that source locks the code.
pub const CODE_MAX_FAILURES: u32 = 5;
/// Lockout duration after `CODE_MAX_FAILURES` wrong attempts.
pub const CODE_LOCKOUT_SECS: u64 = 60;
/// Per-source attempt buckets kept in memory (oldest source evicted beyond this).
pub const CODE_LIMITER_MAX_SOURCES: usize = 256;
/// Idle unlocked source buckets are forgotten after this many seconds.
pub const CODE_LIMITER_IDLE_SECS: u64 = 600;
pub const DEFAULT_TOKEN_TTL_SECS: u64 = 1800;
pub const MIN_CUSTOM_TOKEN_LEN: usize = 8;
pub const MAX_CUSTOM_TOKEN_LEN: usize = 128;

/// Fill `buf` from the OS CSPRNG. Failure is a typed IO error (never a weak fallback).
pub fn random_bytes(buf: &mut [u8]) -> Result<(), RelayError> {
    getrandom::fill(buf).map_err(|e| RelayError::Io {
        context: "os-random".to_string(),
        reason: e.to_string(),
    })
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// 128-bit random session token (32 lowercase hex chars).
pub fn generate_token() -> Result<String, RelayError> {
    let mut bytes = [0u8; TOKEN_BYTES];
    random_bytes(&mut bytes)?;
    Ok(hex_encode(&bytes))
}

/// Uniform 6-digit pairing code (`000000`..=`999999`), rejection-sampled to avoid
/// modulo bias.
pub fn generate_code() -> Result<String, RelayError> {
    // Largest multiple of 1_000_000 that fits in u32 is 4294000000.
    const LIMIT: u32 = (u32::MAX / 1_000_000) * 1_000_000;
    loop {
        let mut b = [0u8; 4];
        random_bytes(&mut b)?;
        let v = u32::from_le_bytes(b);
        if v < LIMIT {
            return Ok(format!("{:0width$}", v % 1_000_000, width = CODE_DIGITS as usize));
        }
    }
}

/// Length-checked, branch-free-ish byte comparison for secrets.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Validate a user-supplied fixed token (`--token TOKEN`): 8–128 chars of
/// `[A-Za-z0-9_-]` so it is URL-safe and long enough to matter.
pub fn validate_custom_token(token: &str) -> Result<(), RelayError> {
    let n = token.len();
    if !(MIN_CUSTOM_TOKEN_LEN..=MAX_CUSTOM_TOKEN_LEN).contains(&n) {
        return Err(RelayError::Usage(format!(
            "--token must be auto or {MIN_CUSTOM_TOKEN_LEN}-{MAX_CUSTOM_TOKEN_LEN} characters of [A-Za-z0-9_-]"
        )));
    }
    if !token
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(RelayError::Usage(
            "--token must be auto or 8-128 characters of [A-Za-z0-9_-]".to_string(),
        ));
    }
    Ok(())
}

/// Percent-encode everything except unreserved URL characters.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Pairing URL `scheme://host:port/join?token=...`. IPv6 hosts are bracketed.
pub fn pairing_url(scheme: &str, host: &str, port: u16, token: &str) -> String {
    let host_part = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    format!(
        "{scheme}://{host_part}:{port}/join?token={}",
        percent_encode(token)
    )
}

/// QR payload: the pairing URL plus `&fp=<64-char lowercase SHA-256 hex>` when the
/// session has a TLS certificate, so a scanned QR carries the certificate fingerprint
/// that the startup log also prints (`cert sha256:<hex>`). The `/join` page reads `fp`
/// and shows it for comparison; the printed `local url` / `lan url` keep the shorter
/// `token=` form.
pub fn qr_payload_url(pairing_url: &str, fingerprint_hex: Option<&str>) -> String {
    match fingerprint_hex {
        Some(fp) if fp.len() == 64 && fp.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("{pairing_url}&fp={}", fp.to_ascii_lowercase())
        }
        _ => pairing_url.to_string(),
    }
}

/// Per-session pairing/authentication state.
///
/// The 6-digit pairing code is **single-use**: a successful redemption consumes it
/// (`code_used`); later code attempts answer `code_used`. Rotation issues a new code and
/// resets the flag. Wrong-code rate limiting is per source IP and lives in
/// [`CodeLimiter`] on the relay state, so one LAN client cannot globally lock the code
/// for other clients.
#[derive(Debug, Clone)]
pub struct SessionAuth {
    token: String,
    code: String,
    expires_at: Instant,
    ttl: Duration,
    revoked: bool,
    code_used: bool,
    generation: u64,
}

impl SessionAuth {
    /// Fresh random session (random 128-bit token + random 6-digit code).
    pub fn generate(ttl: Duration) -> Result<Self, RelayError> {
        Ok(Self {
            token: generate_token()?,
            code: generate_code()?,
            expires_at: Instant::now() + ttl,
            ttl,
            revoked: false,
            code_used: false,
            generation: 0,
        })
    }

    /// Session with a fixed (validated) token and a fresh random code.
    pub fn with_token(token: &str, ttl: Duration) -> Result<Self, RelayError> {
        validate_custom_token(token)?;
        Ok(Self {
            token: token.to_string(),
            code: generate_code()?,
            expires_at: Instant::now() + ttl,
            ttl,
            revoked: false,
            code_used: false,
            generation: 0,
        })
    }

    /// Deterministic constructor for tests (no randomness; no format validation).
    pub fn from_parts(token: &str, code: &str, expires_at: Instant, ttl: Duration) -> Self {
        Self {
            token: token.to_string(),
            code: code.to_string(),
            expires_at,
            ttl,
            revoked: false,
            code_used: false,
            generation: 0,
        }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    pub fn expires_at(&self) -> Instant {
        self.expires_at
    }

    /// Seconds until the session credentials expire (0 when already expired).
    pub fn expires_in_secs(&self, now: Instant) -> u64 {
        self.expires_at.saturating_duration_since(now).as_secs()
    }

    pub fn is_revoked(&self) -> bool {
        self.revoked
    }

    /// True once the 6-digit code has been redeemed (single-use).
    pub fn code_used(&self) -> bool {
        self.code_used
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Accept only the current, unrevoked, unexpired session token.
    pub fn validate_token(&self, candidate: &str, now: Instant) -> Result<(), RelayError> {
        if self.revoked {
            return Err(RelayError::TokenRevoked);
        }
        if now >= self.expires_at {
            return Err(RelayError::TokenExpired);
        }
        if candidate.is_empty() {
            return Err(RelayError::MissingToken);
        }
        if !constant_time_eq(candidate.as_bytes(), self.token.as_bytes()) {
            return Err(RelayError::InvalidToken);
        }
        Ok(())
    }

    /// Revoke the session: token and code stop working immediately.
    pub fn revoke(&mut self) {
        self.revoked = true;
        self.generation += 1;
    }

    /// Rotate credentials: new random token, new pairing code (fresh, unused), fresh
    /// expiry, unrevoked.
    pub fn rotate(&mut self, now: Instant) -> Result<String, RelayError> {
        let token = generate_token()?;
        let code = generate_code()?;
        self.token = token.clone();
        self.code = code;
        self.expires_at = now + self.ttl;
        self.revoked = false;
        self.code_used = false;
        self.generation += 1;
        Ok(token)
    }

    /// Redeem the single-use 6-digit pairing code for the session token. No per-session
    /// rate limiting here: the relay applies a per-source [`CodeLimiter`] around this
    /// call. A successful redemption consumes the code (`CodeUsed` on reuse).
    pub fn redeem_code(&mut self, code: &str, now: Instant) -> Result<String, RelayError> {
        if self.revoked {
            return Err(RelayError::TokenRevoked);
        }
        if now >= self.expires_at {
            return Err(RelayError::TokenExpired);
        }
        if !constant_time_eq(code.as_bytes(), self.code.as_bytes()) {
            return Err(RelayError::InvalidCode);
        }
        if self.code_used {
            return Err(RelayError::CodeUsed);
        }
        self.code_used = true;
        Ok(self.token.clone())
    }
}

/// Why a pairing-code attempt was refused by the limiter, and whether it should be
/// counted as a failure against the source bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CodeAttempt {
    failures: u32,
    locked_until: Option<Instant>,
    last_seen: Instant,
}

/// Per-source pairing-code attempt limiter. Each source IP gets its own bucket: after
/// `CODE_MAX_FAILURES` wrong codes that source is locked for `CODE_LOCKOUT_SECS`; other
/// sources are unaffected, so an unauthenticated LAN client cannot keep the code locked
/// for everyone by repeatedly guessing. Buckets are bounded (`CODE_LIMITER_MAX_SOURCES`,
/// FIFO eviction) and idle unlocked buckets expire after `CODE_LIMITER_IDLE_SECS`.
#[derive(Debug, Clone, Default)]
pub struct CodeLimiter {
    entries: HashMap<IpAddr, CodeAttempt>,
    order: VecDeque<IpAddr>,
}

impl CodeLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    fn prune_idle(&mut self, now: Instant) {
        let idle = Duration::from_secs(CODE_LIMITER_IDLE_SECS);
        loop {
            let Some(ip) = self.order.front().copied() else {
                break;
            };
            let remove = match self.entries.get(&ip) {
                Some(a) => {
                    let unlocked = a.locked_until.map_or(true, |u| now >= u);
                    unlocked && now.saturating_duration_since(a.last_seen) > idle
                }
                None => true,
            };
            if !remove {
                break;
            }
            self.order.pop_front();
            self.entries.remove(&ip);
        }
    }

    fn touch(&mut self, ip: IpAddr, now: Instant) -> &mut CodeAttempt {
        self.prune_idle(now);
        if !self.entries.contains_key(&ip) {
            while self.entries.len() >= CODE_LIMITER_MAX_SOURCES {
                if let Some(old) = self.order.pop_front() {
                    self.entries.remove(&old);
                } else {
                    break;
                }
            }
            self.order.push_back(ip);
            self.entries.insert(
                ip,
                CodeAttempt {
                    failures: 0,
                    locked_until: None,
                    last_seen: now,
                },
            );
        }
        let entry = self.entries.get_mut(&ip).expect("just inserted");
        entry.last_seen = now;
        entry
    }

    /// Number of source buckets currently tracked (bounded by `CODE_LIMITER_MAX_SOURCES`).
    pub fn tracked_sources(&self) -> usize {
        self.entries.len()
    }

    /// Remaining lockout for a source, if locked.
    pub fn locked_for(&self, ip: IpAddr, now: Instant) -> Option<Duration> {
        match self.entries.get(&ip) {
            Some(a) => match a.locked_until {
                Some(until) if now < until => Some(until - now),
                _ => None,
            },
            None => None,
        }
    }

    /// True if any source is currently locked (reported as `pairing.code_locked`).
    pub fn any_locked(&self, now: Instant) -> bool {
        self.entries
            .values()
            .any(|a| a.locked_until.is_some_and(|u| now < u))
    }

    /// Check whether `ip` may attempt the code now.
    pub fn check(&mut self, ip: IpAddr, now: Instant) -> Result<(), RelayError> {
        self.prune_idle(now);
        if let Some(until) = self.entries.get(&ip).and_then(|a| a.locked_until) {
            if now < until {
                let retry = (until - now).as_secs().max(1);
                return Err(RelayError::TooManyAttempts {
                    retry_after_secs: retry,
                });
            }
            if let Some(a) = self.entries.get_mut(&ip) {
                a.locked_until = None;
                a.failures = 0;
            }
        }
        Ok(())
    }

    /// Record one wrong code from `ip` and return the refusal to send back. The failure
    /// that reaches `CODE_MAX_FAILURES` returns `TooManyAttempts` and starts that
    /// source's lockout.
    pub fn record_failure(&mut self, ip: IpAddr, now: Instant) -> RelayError {
        let entry = self.touch(ip, now);
        entry.failures = entry.failures.saturating_add(1);
        if entry.failures >= CODE_MAX_FAILURES {
            entry.failures = 0;
            entry.locked_until = Some(now + Duration::from_secs(CODE_LOCKOUT_SECS));
            return RelayError::TooManyAttempts {
                retry_after_secs: CODE_LOCKOUT_SECS,
            };
        }
        RelayError::InvalidCode
    }

    /// A successful redemption clears the source's failure bucket.
    pub fn record_success(&mut self, ip: IpAddr) {
        self.entries.remove(&ip);
        self.order.retain(|x| *x != ip);
    }
}
