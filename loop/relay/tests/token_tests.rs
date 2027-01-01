//! Pairing credential tests: randomness shape, accept/reject, expiry, revocation,
//! rotation, single-use code redemption, per-source rate limiting, URL/QR formatting.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use scarpa_relay::error::RelayError;
use scarpa_relay::token::*;

fn auth_at(now: Instant) -> SessionAuth {
    SessionAuth::from_parts("fixed-token-1234567890", "042917", now + Duration::from_secs(60), Duration::from_secs(60))
}

fn ip(last: u8) -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(192, 168, 1, last))
}

#[test]
fn generated_tokens_and_codes_have_the_documented_shape_and_entropy() {
    let mut tokens = HashSet::new();
    let mut codes = HashSet::new();
    for _ in 0..200 {
        let t = generate_token().unwrap();
        assert_eq!(t.len(), TOKEN_HEX_LEN);
        assert_eq!(t.len(), 32);
        assert!(t.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        tokens.insert(t);
        let c = generate_code().unwrap();
        assert_eq!(c.len(), 6);
        assert!(c.bytes().all(|b| b.is_ascii_digit()));
        codes.insert(c);
    }
    // 128-bit tokens: collisions impossible in practice.
    assert_eq!(tokens.len(), 200);
    // 6-digit codes: 200 draws from 1e6; allow an astronomically unlikely few collisions.
    assert!(codes.len() >= 195, "only {} distinct codes", codes.len());
    // Generated session has one of the generated tokens and a 6-digit code.
    let auth = SessionAuth::generate(Duration::from_secs(30)).unwrap();
    assert_eq!(auth.token().len(), 32);
    assert_eq!(auth.code().len(), 6);
    assert_eq!(auth.generation(), 0);
    assert!(!auth.is_revoked());
    assert!(!auth.code_used());
}

#[test]
fn validate_token_accepts_only_the_exact_current_token() {
    let now = Instant::now();
    let a = auth_at(now);
    assert_eq!(a.validate_token("fixed-token-1234567890", now), Ok(()));
    assert_eq!(a.validate_token("fixed-token-1234567891", now), Err(RelayError::InvalidToken));
    assert_eq!(a.validate_token("FIXED-TOKEN-1234567890", now), Err(RelayError::InvalidToken));
    assert_eq!(a.validate_token("fixed-token", now), Err(RelayError::InvalidToken));
    assert_eq!(a.validate_token("", now), Err(RelayError::MissingToken));
    // Whitespace is not trimmed from tokens.
    assert_eq!(a.validate_token(" fixed-token-1234567890", now), Err(RelayError::InvalidToken));
}

#[test]
fn token_expiry_is_strict_at_the_deadline() {
    let now = Instant::now();
    let ttl = Duration::from_secs(60);
    let a = auth_at(now);
    assert_eq!(a.expires_at(), now + ttl);
    assert_eq!(a.expires_in_secs(now), 60);
    assert_eq!(a.validate_token("fixed-token-1234567890", now + Duration::from_millis(59_999)), Ok(()));
    // Exactly at expiry is expired.
    assert_eq!(
        a.validate_token("fixed-token-1234567890", now + ttl),
        Err(RelayError::TokenExpired)
    );
    assert_eq!(
        a.validate_token("fixed-token-1234567890", now + ttl + Duration::from_secs(5)),
        Err(RelayError::TokenExpired)
    );
    // Even a wrong token at/after expiry reports expiry (not invalid_token).
    assert_eq!(a.validate_token("wrong", now + ttl + Duration::from_secs(1)), Err(RelayError::TokenExpired));
    assert_eq!(a.expires_in_secs(now + Duration::from_secs(120)), 0);
    // Pairing code is expired too.
    let mut a2 = auth_at(now);
    assert_eq!(a2.redeem_code("042917", now + ttl), Err(RelayError::TokenExpired));
    // Rotating refreshes expiry.
    let mut a3 = auth_at(now);
    let later = now + Duration::from_secs(30);
    let fresh = a3.rotate(later).unwrap();
    assert_eq!(a3.expires_at(), later + ttl);
    assert_eq!(a3.validate_token(&fresh, later + Duration::from_secs(59)), Ok(()));
    assert_eq!(a3.validate_token(&fresh, later + ttl), Err(RelayError::TokenExpired));
}

#[test]
fn revoked_token_and_code_are_refused_typed() {
    let now = Instant::now();
    let mut a = auth_at(now);
    a.revoke();
    assert!(a.is_revoked());
    assert_eq!(a.generation(), 1);
    assert_eq!(a.validate_token("fixed-token-1234567890", now), Err(RelayError::TokenRevoked));
    assert_eq!(a.redeem_code("042917", now), Err(RelayError::TokenRevoked));
    // Revocation wins over expiry.
    assert_eq!(
        a.validate_token("fixed-token-1234567890", now + Duration::from_secs(600)),
        Err(RelayError::TokenRevoked)
    );
}

#[test]
fn rotate_replaces_token_and_code_and_invalidates_the_old_pair() {
    let now = Instant::now();
    let mut a = SessionAuth::generate(Duration::from_secs(60)).unwrap();
    let old_token = a.token().to_string();
    let old_code = a.code().to_string();
    let new_token = a.rotate(now).unwrap();
    assert_ne!(new_token, old_token);
    assert_eq!(a.generation(), 1);
    assert!(!a.code_used());
    assert_eq!(a.validate_token(&old_token, now), Err(RelayError::InvalidToken));
    assert_eq!(a.validate_token(&new_token, now), Ok(()));
    let new_code = a.code().to_string();
    if new_code != old_code {
        assert_eq!(a.redeem_code(&old_code, now), Err(RelayError::InvalidCode));
    }
    assert_eq!(a.redeem_code(&new_code, now), Ok(new_token.clone()));
    // A successful redemption consumes the code.
    assert!(a.code_used());
    assert_eq!(a.redeem_code(&new_code, now), Err(RelayError::CodeUsed));
    // Rotating issues a fresh code that is unused again (even after a used code/revoke).
    let fresh_code = a.code().to_string();
    let t2 = a.rotate(now).unwrap();
    assert!(!a.code_used());
    let fresh_code2 = a.code().to_string();
    if fresh_code2 != fresh_code {
        assert_eq!(a.redeem_code(&fresh_code, now), Err(RelayError::InvalidCode));
    }
    assert_eq!(a.redeem_code(&fresh_code2, now), Ok(t2));
    // rotate clears a previous revocation
    a.revoke();
    assert!(a.is_revoked());
    let t3 = a.rotate(now).unwrap();
    assert!(!a.is_revoked());
    assert_eq!(a.validate_token(&t3, now), Ok(()));
    assert_eq!(a.generation(), 4);
}

#[test]
fn pairing_code_is_single_use_and_requires_exact_digits() {
    let now = Instant::now();
    let mut a = auth_at(now);
    // Wrong shapes are ordinary invalid-code refusals and do not consume the code.
    for wrong in ["042918", " 042917", "042917 ", "", "42917"] {
        assert_eq!(a.redeem_code(wrong, now), Err(RelayError::InvalidCode), "{wrong:?}");
    }
    assert!(!a.code_used());
    assert_eq!(a.redeem_code("042917", now), Ok("fixed-token-1234567890".to_string()));
    assert!(a.code_used());
    // Reusing the consumed code is typed code_used; a wrong code after use is still invalid_code.
    assert_eq!(a.redeem_code("042917", now), Err(RelayError::CodeUsed));
    assert_eq!(a.redeem_code("042918", now), Err(RelayError::InvalidCode));
    assert_eq!(RelayError::CodeUsed.code(), "code_used");
    assert_eq!(RelayError::CodeUsed.http_status(), 401);
    // The token keeps working after the code is consumed.
    assert_eq!(a.validate_token("fixed-token-1234567890", now), Ok(()));
}

#[test]
fn code_limiter_is_per_source_and_locks_after_five_wrong_attempts_for_sixty_seconds() {
    let now = Instant::now();
    let mut limiter = CodeLimiter::new();
    let attacker = ip(10);
    let neighbour = ip(20);
    for i in 0..4 {
        assert_eq!(limiter.check(attacker, now), Ok(()));
        assert_eq!(limiter.record_failure(attacker, now), RelayError::InvalidCode, "attempt {i}");
        assert!(limiter.locked_for(attacker, now).is_none());
    }
    // Fifth wrong attempt locks only that source.
    assert_eq!(limiter.record_failure(attacker, now), RelayError::TooManyAttempts { retry_after_secs: 60 });
    assert_eq!(limiter.locked_for(attacker, now), Some(Duration::from_secs(60)));
    assert!(limiter.any_locked(now));
    assert_eq!(
        limiter.check(attacker, now + Duration::from_secs(1)),
        Err(RelayError::TooManyAttempts { retry_after_secs: 59 })
    );
    assert_eq!(
        limiter.check(attacker, now + Duration::from_secs(59)),
        Err(RelayError::TooManyAttempts { retry_after_secs: 1 })
    );
    // A different source is NOT locked by the attacker's failures.
    assert_eq!(limiter.check(neighbour, now), Ok(()));
    assert_eq!(limiter.locked_for(neighbour, now), None);
    // Lock expires after 60 s for the attacker.
    let after = now + Duration::from_secs(60);
    assert_eq!(limiter.check(attacker, after), Ok(()));
    assert!(!limiter.locked_for(attacker, after).is_some());
    // A success clears that source's bucket; other buckets stay.
    assert_eq!(limiter.record_failure(neighbour, after), RelayError::InvalidCode);
    limiter.record_success(neighbour);
    assert_eq!(limiter.check(neighbour, after), Ok(()));
    assert!(!limiter.any_locked(after));
}

#[test]
fn code_limiter_bounds_source_buckets_and_prunes_idle_entries() {
    let now = Instant::now();
    let mut limiter = CodeLimiter::new();
    for i in 0..(CODE_LIMITER_MAX_SOURCES as u32 + 20) {
        let addr = IpAddr::V4(Ipv4Addr::from(0x0a00_0000u32 + i));
        assert_eq!(limiter.check(addr, now), Ok(()));
        let _ = limiter.record_failure(addr, now);
    }
    // Bounded bucket map never grows beyond the cap.
    assert!(limiter.tracked_sources() <= CODE_LIMITER_MAX_SOURCES);
    // Idle buckets are forgotten after the idle window.
    let later = now + Duration::from_secs(CODE_LIMITER_IDLE_SECS + 1);
    assert_eq!(limiter.check(ip(1), later), Ok(()));
    assert!(
        limiter.tracked_sources() <= 1,
        "idle buckets pruned, got {}",
        limiter.tracked_sources()
    );
}

#[test]
fn custom_tokens_are_validated_and_url_safe() {
    assert!(validate_custom_token("abcd1234").is_ok());
    assert!(validate_custom_token("A-Z_a-z_0-9-0123456789").is_ok());
    assert!(validate_custom_token(&"a".repeat(128)).is_ok());
    for bad in ["", "short", "abcd123", &"a".repeat(129), "has space1", "has/slash1", "has.dot.123", "has%pct123", "ümlaut1234"] {
        let err = validate_custom_token(bad).unwrap_err();
        assert!(matches!(err, RelayError::Usage(_)), "{bad:?} -> {err:?}");
        assert_eq!(err.exit_code(), 2);
    }
    let err = SessionAuth::with_token("bad token", Duration::from_secs(10)).unwrap_err();
    assert!(err.is_usage());
    let mut a = SessionAuth::with_token("fixed-token-1234567890", Duration::from_secs(30)).unwrap();
    let now = Instant::now();
    assert_eq!(a.token(), "fixed-token-1234567890");
    assert_eq!(a.validate_token("fixed-token-1234567890", now), Ok(()));
    let code = a.code().to_string();
    assert_eq!(a.redeem_code(&code, now), Ok("fixed-token-1234567890".to_string()));
    assert_eq!(a.redeem_code(&code, now), Err(RelayError::CodeUsed));
}

#[test]
fn pairing_urls_and_qr_fingerprint_payload_are_well_formed() {
    assert_eq!(
        pairing_url("https", "192.168.1.23", 47653, "abcdef0123456789abcdef0123456789"),
        "https://192.168.1.23:47653/join?token=abcdef0123456789abcdef0123456789"
    );
    assert_eq!(
        pairing_url("http", "127.0.0.1", 8080, "tok"),
        "http://127.0.0.1:8080/join?token=tok"
    );
    // IPv6 hosts are bracketed; IPv6 literals passed in brackets are not double-bracketed.
    assert_eq!(
        pairing_url("https", "::1", 47653, "tok"),
        "https://[::1]:47653/join?token=tok"
    );
    assert_eq!(
        pairing_url("https", "[fe80::1]", 47653, "tok"),
        "https://[fe80::1]:47653/join?token=tok"
    );
    // Characters outside the unreserved set are percent-encoded.
    assert_eq!(percent_encode("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
    assert_eq!(pairing_url("https", "10.0.0.5", 443, "a b"), "https://10.0.0.5:443/join?token=a%20b");

    // QR payload carries the certificate fingerprint as lowercase 64-hex `&fp=`; printed
    // URLs stay in the short `token=` form (qr_payload_url takes the base URL).
    let base = pairing_url("https", "192.168.1.23", 47653, "tok");
    let fp = "ab".repeat(32);
    assert_eq!(qr_payload_url(&base, Some(&fp)), format!("{base}&fp={fp}"));
    let upper = "AB".repeat(32);
    assert_eq!(qr_payload_url(&base, Some(&upper)), format!("{base}&fp={fp}"));
    assert_eq!(qr_payload_url(&base, None), base);
    // Non-fingerprint values are ignored rather than embedded in the QR.
    assert_eq!(qr_payload_url(&base, Some("not-a-fingerprint")), base);
    assert_eq!(qr_payload_url(&base, Some("")), base);
}

#[test]
fn constant_time_eq_matches_equality() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
    assert!(!constant_time_eq(b"", b"a"));
    assert!(constant_time_eq(b"", b""));
    let _ = hex_encode(&[0x00, 0x0f, 0xa5, 0xff]);
    assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
}

#[test]
fn auth_error_codes_and_http_statuses_are_stable() {
    assert_eq!(RelayError::MissingToken.code(), "missing_token");
    assert_eq!(RelayError::InvalidToken.code(), "invalid_token");
    assert_eq!(RelayError::TokenExpired.code(), "token_expired");
    assert_eq!(RelayError::TokenRevoked.code(), "token_revoked");
    assert_eq!(RelayError::InvalidCode.code(), "invalid_code");
    assert_eq!(RelayError::CodeUsed.code(), "code_used");
    assert_eq!(RelayError::TooManyAttempts { retry_after_secs: 1 }.code(), "too_many_attempts");
    assert_eq!(RelayError::MissingToken.http_status(), 401);
    assert_eq!(RelayError::InvalidToken.http_status(), 401);
    assert_eq!(RelayError::TokenExpired.http_status(), 401);
    assert_eq!(RelayError::TokenRevoked.http_status(), 403);
    assert_eq!(RelayError::InvalidCode.http_status(), 401);
    assert_eq!(RelayError::CodeUsed.http_status(), 401);
    assert_eq!(RelayError::TooManyAttempts { retry_after_secs: 1 }.http_status(), 429);
    assert_eq!(RelayError::MaxDevices { max: 1 }.http_status(), 503);
}
