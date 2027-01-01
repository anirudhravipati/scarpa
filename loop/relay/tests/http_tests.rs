//! HTTP control-plane tests against a live `--no-tls` server on 127.0.0.1:0.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, HeaderValue};
use common::*;
use scarpa_relay::error::RelayError;
use scarpa_relay::registry::Role;
use scarpa_relay::server::{authorize_control, ControlAuth, RelayServer};
use scarpa_relay::state::{RelayState, ServerConfig, TokenSpec};
use scarpa_relay::token::SessionAuth;

async fn start() -> RelayServer {
    RelayServer::start(test_config()).await.expect("start server")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn phone_page_is_embedded_served_at_root_and_join_and_is_self_contained() {
    let server = start().await;
    let addr = server.addr();
    for path in ["/", "/join?token=anything", "/join?code=123456"] {
        let r = http_get(addr, path).await;
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("content-type"), Some("text/html; charset=utf-8"));
        assert_eq!(r.header("cache-control"), Some("no-store"));
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
        let html = r.text();
        assert!(html.starts_with("<!doctype html>"));
        // Phone interface page: four tabs, state-driven Talk/Review/Camera/View, camera
        // relay controls, TTS/voice/intent protocol names and honest placeholders.
        for needle in [
            "getUserMedia",
            "facingMode",
            "environment",
            "SCF1",
            "SCA1",
            "SCV1",
            "/ws?token=",
            "/ws/phone?token=",
            "/api/pair",
            "Start sensing",
            "Stop",
            "Hold to talk",
            "SENSING",
            "NOT SENSING",
            "Also send microphone",
            "MediaRecorder",
            "toBlob",
            "bufferedAmount",
            "Resolution (long side)",
            "Frames per second",
            "6-digit",
            "role=\"tab\"",
            "data-tab=\"talk\"",
            "data-tab=\"review\"",
            "data-tab=\"camera\"",
            "data-tab=\"view\"",
            "aria-selected=\"true\"",
            "panel-talk",
            "panel-review",
            "panel-camera",
            "panel-view",
            "Demo — synthetic",
            "qs.get('demo') === 'state'",
            "demo_status",
            "scarpa.phone/1",
            "voice_start",
            "voice_stop",
            "proposal_accept",
            "proposal_reject",
            "proposal_edit",
            "cancel_run",
            "proposal_update",
            "tts_stop",
            "aria-label=\"Hold or tap to talk\"",
            "Calibration known",
            "Calibration unclaimed",
            "Calibration not reported",
            "Error Inbox",
            "No errors or skipped items in this plan",
            "FACTS",
            "DERIVED",
            "ESTIMATES",
            "PROPOSED",
            "not claimed",
            "Error",
            "Warning",
            "Info",
            "Feedback overlay is not in this build",
            "prefers-color-scheme",
            "100dvh",
            "safe-area-inset",
            "viewport-fit=cover",
            "interactive-widget=resizes-content",
            "env(safe-area-inset-bottom",
            "env(safe-area-inset-top",
            "tap-highlight-color: transparent",
            "overscroll-behavior: none",
            "overscroll-behavior: contain",
            "touch-action: manipulation",
            "touch-action: none",
            "font-size: 16px",
            "min-height: 44px",
            "focus-visible",
            "prefers-reduced-motion",
            "hover: hover) and (pointer: fine)",
            "Opus TTS chunk",
            "PCM16",
            // Review 008b additions: TTS stop gate/epochs, capture cleanup, Map acks, QR fp.
            "tts_begin",
            "tts_stop",
            "gateOpen",
            "activeEpoch",
            "closedEpoch",
            "lateIgnored",
            "MAX_TTS_QUEUE_BYTES",
            "MAX_TTS_QUEUE_CHUNKS",
            "silencePlayback",
            "closeTtsGate",
            "openTtsEpoch",
            "applyTtsStop",
            "haltLocalCapture",
            "teardownForPageExit",
            "visibilitychange",
            "stopTtsLocal('page hidden')",
            "pagehide",
            "beforeunload",
            "pageshow",
            "voice_stop",
            "camStopInternal",
            "proposalAck: new Map()",
            "pairFp",
            "viewSession",
            "Certificate fingerprint from QR",
            "fpColon",
            "window.__scarpaDebug",
        ] {
            assert!(html.contains(needle), "page missing {needle:?}");
        }
        // No external resources: the page must not reference any absolute URL, CDN,
        // external script/style/font or network API other than same-origin fetch/WS.
        for forbidden in [
            "http://",
            "https://",
            "//cdn",
            "<script src",
            "<link ",
            "@import",
            "url(",
            "XMLHttpRequest",
            "sendBeacon",
            "WebSocket('ws://",
            "WebSocket(\"ws://",
            "localStorage",
            "sessionStorage",
            "document.cookie",
            "user-scalable=no",
            "maximum-scale",
            "createElementNS",
            "<img",
        ] {
            assert!(!html.contains(forbidden), "page contains forbidden {forbidden:?}");
        }
        assert!(!html.contains(" src="), "page must not load external src assets");
    }
    server.shutdown().await.unwrap();
}

#[test]
fn embedded_page_script_parses_with_node_when_available() {
    use std::process::Command;
    let node_ok = Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    if !node_ok {
        eprintln!("node not available; skipping page JS syntax check");
        return;
    }
    let page = scarpa_relay::page::PAGE_HTML;
    let start = page.find("<script>").expect("inline script start");
    let end = page.rfind("</script>").expect("inline script end");
    assert!(start < end);
    let script = &page[start + "<script>".len()..end];
    assert!(script.len() > 10_000, "page script unexpectedly small: {}", script.len());
    // The page has exactly one inline script and no external script/link references.
    assert_eq!(page.matches("<script").count(), 1);
    assert!(!page.contains("<script src"));
    let path = std::env::temp_dir().join(format!("scarpa-relay-page-check-{}.js", std::process::id()));
    std::fs::write(&path, script).unwrap();
    let out = Command::new("node").arg("--check").arg(&path).output().expect("run node --check");
    let _ = std::fs::remove_file(&path);
    assert!(
        out.status.success(),
        "node --check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_api_reports_config_pairing_and_empty_state() {
    let server = start().await;
    let addr = server.addr();
    let r = http_get(addr, "/api/status").await;
    assert_eq!(r.status, 200);
    assert!(r.header("content-type").unwrap().starts_with("application/json"));
    let st = r.json();
    assert_eq!(st["schema"], "scarpa.relay/1");
    assert_eq!(st["service"], "scarpa-relay");
    assert_eq!(st["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(st["tls"], false);
    assert_eq!(st["bind"], "127.0.0.1");
    assert_eq!(st["port"], server.port());
    assert_eq!(st["sensing"], false);
    assert_eq!(st["sensing_devices"], 0);
    assert_eq!(st["connected_devices"], 0);
    assert_eq!(st["devices"].as_array().unwrap().len(), 0);

    let cfg = &st["config"];
    assert_eq!(cfg["protocol"], 1);
    assert_eq!(cfg["fps"], 12);
    assert_eq!(cfg["fps_cap"], 30);
    assert_eq!(cfg["max_width"], 1280);
    assert_eq!(cfg["max_side"], 4096);
    assert_eq!(cfg["max_frame_bytes"], 8 * 1024 * 1024);
    assert_eq!(cfg["max_audio_bytes"], 1024 * 1024);
    assert_eq!(cfg["max_devices"], 8);
    assert_eq!(cfg["ring_frames"], 8);
    assert_eq!(cfg["scheme"], "http");

    // Loopback status includes the pairing secrets and URLs.
    assert_eq!(st["pairing"]["token"], TEST_TOKEN);
    let code = st["pairing"]["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.bytes().all(|b| b.is_ascii_digit()));
    assert_eq!(st["pairing"]["revoked"], false);
    assert_eq!(st["pairing"]["code_locked"], false);
    assert_eq!(st["pairing"]["generation"], 0);
    assert!(st["pairing"]["ttl_ms"].as_u64().unwrap() > 0);
    let local_url = st["urls"]["local"].as_str().unwrap();
    assert_eq!(
        local_url,
        format!("http://127.0.0.1:{}/join?token={}", server.port(), TEST_TOKEN)
    );
    assert!(st["urls"]["lan"].is_null(), "loopback bind has no LAN URL");
    let _ = Duration::from_secs(1);
    let _ = Instant::now();

    // Empty ingest stats.
    let f = &st["frames"];
    assert_eq!(f["total_received"], 0);
    assert_eq!(f["total_accepted"], 0);
    assert_eq!(f["total_dropped"], 0);
    assert_eq!(f["snapshots_saved"], 0);
    assert_eq!(f["ring_count"], 0);
    assert_eq!(f["ring_capacity"], 8);
    assert_eq!(f["ring_max_bytes"], 64 * 1024 * 1024);
    assert!(f["latest"].is_null());

    // Visible event log includes server_started.
    let events = st["events"].as_array().unwrap();
    assert!(events
        .iter()
        .any(|e| e["kind"] == "server_started" && e["message"].as_str().unwrap().contains("sensing OFF")));

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn snapshot_and_latest_frame_are_typed_404_before_any_frame() {
    let server = start().await;
    let addr = server.addr();

    let r = http_request(addr, "POST", "/api/snapshot", &[], b"").await;
    assert_eq!(r.status, 404);
    let j = r.json();
    assert_eq!(j["ok"], false);
    assert_eq!(j["error"], "no_frame");
    assert!(j["message"].as_str().unwrap().contains("no frame"));

    let r = http_get(addr, "/api/snapshot?raw=1").await;
    assert_eq!(r.status, 405, "snapshot is POST only");

    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["error"], "no_frame");
    assert!(r.json()["message"].as_str().unwrap().contains("JPEG"));
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pair_endpoint_exchanges_code_and_locks_after_wrong_guesses() {
    let server = start().await;
    let addr = server.addr();
    let st = status_json(addr).await;
    let code = st["pairing"]["code"].as_str().unwrap().to_string();

    // Malformed bodies are typed 400s.
    let r = http_post_json(addr, "/api/pair", "{not json").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "bad_request");
    let r = http_post_json(addr, "/api/pair", r#"{"code":123456}"#).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "bad_request");
    let r = http_post_json(addr, "/api/pair", r#"{}"#).await;
    assert_eq!(r.status, 400);

    // First wrong code: failure 1 of 5.
    let wrong = if code == "000000" { "000001" } else { "000000" };
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{wrong}"}}"#)).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["error"], "invalid_code");
    // Failures 2..4 are still plain invalid_code.
    for _ in 0..3 {
        let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{wrong}"}}"#)).await;
        assert_eq!(r.status, 401);
        assert_eq!(r.json()["error"], "invalid_code");
    }
    // Failure 5 locks the code for 60 s.
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{wrong}"}}"#)).await;
    assert_eq!(r.status, 429);
    let j = r.json();
    assert_eq!(j["error"], "too_many_attempts");
    assert!(j["message"].as_str().unwrap().contains("locked"));
    // Even the correct code is refused while locked.
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{code}"}}"#)).await;
    assert_eq!(r.status, 429);
    assert_eq!(r.json()["error"], "too_many_attempts");
    assert_eq!(status_json(addr).await["pairing"]["code_locked"], true);

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pair_endpoint_returns_the_session_token_for_the_current_code() {
    let server = start().await;
    let addr = server.addr();
    let st = status_json(addr).await;
    let code = st["pairing"]["code"].as_str().unwrap().to_string();
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{code}"}}"#)).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["ok"], true);
    assert_eq!(j["token"], TEST_TOKEN);
    // The pairing code is single use: reusing it is refused typed code_used, while the
    // token itself keeps working.
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{code}"}}"#)).await;
    assert_eq!(r.status, 401, "{}", r.text());
    let j = r.json();
    assert_eq!(j["error"], "code_used");
    assert!(j["message"].as_str().unwrap().contains("already been used"));
    let st = status_json(addr).await;
    assert_eq!(st["pairing"]["code_used"], true);
    assert_eq!(server.state().validate_token(TEST_TOKEN), Ok(()));
    server.shutdown().await.unwrap();
}

#[test]
fn pairing_code_lockout_is_per_source_and_redemption_is_single_use() {
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::{Duration, Instant};
    use scarpa_relay::state::{RelayState, TokenSpec};
    use scarpa_relay::token::SessionAuth;
    let now = Instant::now();
    let mut cfg = test_config();
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    let state = RelayState::new(
        cfg,
        SessionAuth::from_parts(TEST_TOKEN, "123456", now + Duration::from_secs(300), Duration::from_secs(300)),
        None,
    )
    .unwrap();
    let ip = |last: u8| IpAddr::V4(Ipv4Addr::new(192, 168, 1, last));
    let attacker = ip(10);
    let neighbour = ip(20);
    let other = ip(30);
    // Five wrong guesses lock only the attacker's source bucket.
    for i in 0..4 {
        assert_eq!(state.exchange_code_from(attacker, "000000"), Err(RelayError::InvalidCode), "attempt {i}");
    }
    assert_eq!(
        state.exchange_code_from(attacker, "000000"),
        Err(RelayError::TooManyAttempts { retry_after_secs: 60 })
    );
    // The attacker is locked even with the correct code; the neighbour is not.
    assert!(matches!(
        state.exchange_code_from(attacker, "123456"),
        Err(RelayError::TooManyAttempts { .. })
    ));
    let st = state.build_status(true);
    assert_eq!(st.pairing.code_locked, true, "some source is locked");
    assert_eq!(st.pairing.code_used, false);
    assert_eq!(state.exchange_code_from(neighbour, "123456"), Ok(TEST_TOKEN.to_string()));
    let st = state.build_status(true);
    assert_eq!(st.pairing.code_used, true);
    // Any other source now gets code_used (the code was consumed by the neighbour).
    assert_eq!(state.exchange_code_from(other, "123456"), Err(RelayError::CodeUsed));
    assert_eq!(state.exchange_code_from(neighbour, "123456"), Err(RelayError::CodeUsed));
    assert_eq!(state.exchange_code_from(other, "000000"), Err(RelayError::InvalidCode));
    // Token joins keep working regardless of code lockout/usage.
    assert_eq!(state.validate_token(TEST_TOKEN), Ok(()));
    // Rotation issues a fresh unused code; another (unlocked) source can redeem it.
    let new_token = state.rotate_token().unwrap();
    let new_code = state.build_status(true).pairing.code.as_ref().unwrap().clone();
    assert_eq!(state.build_status(true).pairing.code_used, false);
    assert_eq!(state.exchange_code_from(other, &new_code), Ok(new_token));
    assert_eq!(state.exchange_code_from(other, &new_code), Err(RelayError::CodeUsed));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_device_selectors_are_refused_typed() {
    let server = start().await;
    let addr = server.addr();
    {
        let mut reg = server.state().registry_lock().unwrap();
        reg.register("phone", Role::Camera, "127.0.0.1:1", 1, Instant::now())
            .unwrap();
    }
    // Unknown device id: 404 unknown_device.
    let r = http_post_json(addr, "/api/snapshot", r#"{"device":"dev-999"}"#).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["error"], "unknown_device");
    let r = http_get(addr, "/api/snapshot?device=dev-999").await;
    assert_eq!(r.status, 405);
    let r = http_request(addr, "POST", "/api/snapshot?device=dev-999", &[], b"").await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["error"], "unknown_device");
    // Known device with no frame yet: 404 no_frame naming the device.
    let r = http_post_json(addr, "/api/snapshot", r#"{"device":"dev-1"}"#).await;
    assert_eq!(r.status, 404);
    let j = r.json();
    assert_eq!(j["error"], "no_frame");
    assert!(j["message"].as_str().unwrap().contains("dev-1"));
    // Unknown device on revoke: 404 unknown_device.
    let r = http_post_json(addr, "/api/revoke", r#"{"device_id":"dev-999"}"#).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["error"], "unknown_device");
    // Garbage snapshot body: 400 bad_request.
    let r = http_post_json(addr, "/api/snapshot", "{oops").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "bad_request");
    // Unknown routes and wrong methods.
    assert_eq!(http_get(addr, "/nope").await.status, 404);
    assert_eq!(http_post_json(addr, "/api/status", "{}").await.status, 405);
    server.shutdown().await.unwrap();
}

fn headers_with(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut h = HeaderMap::new();
    for (k, v) in pairs {
        h.insert(
            axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
            HeaderValue::from_str(v).unwrap(),
        );
    }
    h
}

#[test]
fn control_api_authorization_rules_are_loopback_or_valid_token() {
    let config = test_config();
    let now = Instant::now();
    let state: RelayState = RelayState::new(
        config.clone(),
        SessionAuth::from_parts(TEST_TOKEN, "123456", now + Duration::from_secs(60), Duration::from_secs(60)),
        None,
    )
    .unwrap();
    let loopback: SocketAddr = "127.0.0.1:5000".parse().unwrap();
    let loopback_v6: SocketAddr = "[::1]:5000".parse().unwrap();
    let remote: SocketAddr = "192.168.1.50:5555".parse().unwrap();
    let empty = HeaderMap::new();

    // Loopback is trusted without a token.
    assert_eq!(authorize_control(&state, loopback, &empty, None), Ok(ControlAuth::Loopback));
    assert_eq!(authorize_control(&state, loopback_v6, &empty, None), Ok(ControlAuth::Loopback));

    // Remote peers: no token -> unauthorized; wrong token -> invalid_token.
    match authorize_control(&state, remote, &empty, None) {
        Err(e) => {
            assert!(matches!(e, RelayError::Unauthorized(_)));
            assert_eq!(e.code(), "unauthorized");
            assert_eq!(e.http_status(), 401);
        }
        other => panic!("expected unauthorized, got {other:?}"),
    }
    let wrong = headers_with(&[("authorization", "Bearer nope")]);
    assert_eq!(
        authorize_control(&state, remote, &wrong, None),
        Err(RelayError::InvalidToken)
    );
    // Valid token via Authorization: Bearer, X-Scarpa-Token, or ?token=.
    let bearer = headers_with(&[("authorization", &format!("Bearer {TEST_TOKEN}"))]);
    assert_eq!(authorize_control(&state, remote, &bearer, None), Ok(ControlAuth::Token));
    let direct = headers_with(&[("x-scarpa-token", TEST_TOKEN)]);
    assert_eq!(authorize_control(&state, remote, &direct, None), Ok(ControlAuth::Token));
    assert_eq!(
        authorize_control(&state, remote, &empty, Some(TEST_TOKEN)),
        Ok(ControlAuth::Token)
    );
    // Non-Bearer Authorization schemes and empty tokens do not authenticate.
    let basic = headers_with(&[("authorization", &format!("Basic {TEST_TOKEN}"))]);
    assert!(matches!(
        authorize_control(&state, remote, &basic, None),
        Err(RelayError::Unauthorized(_))
    ));
    assert!(matches!(
        authorize_control(&state, remote, &empty, Some("   ")),
        Err(RelayError::Unauthorized(_))
    ));
    // Revoked token: remote refused typed; loopback still trusted for desktop control.
    state.revoke_token().unwrap();
    assert_eq!(
        authorize_control(&state, remote, &bearer, None),
        Err(RelayError::TokenRevoked)
    );
    assert_eq!(authorize_control(&state, loopback, &empty, None), Ok(ControlAuth::Loopback));

    // Expired token: typed refusal.
    let expired_state = RelayState::new(
        config,
        SessionAuth::from_parts(
            TEST_TOKEN,
            "123456",
            now.checked_sub(Duration::from_secs(1)).unwrap_or(now),
            Duration::from_secs(1),
        ),
        None,
    )
    .unwrap();
    assert_eq!(
        authorize_control(&expired_state, remote, &bearer, None),
        Err(RelayError::TokenExpired)
    );
}

#[test]
fn remote_status_hides_pairing_secrets_and_loopback_shows_them() {
    let config = test_config();
    let now = Instant::now();
    let state = RelayState::new(
        config,
        SessionAuth::from_parts(TEST_TOKEN, "123456", now + Duration::from_secs(60), Duration::from_secs(60)),
        None,
    )
    .unwrap();
    let local = state.build_status(true);
    assert_eq!(local.pairing.token.as_deref(), Some(TEST_TOKEN));
    assert_eq!(local.pairing.code.as_deref(), Some("123456"));
    assert!(local.urls.local.is_some());

    let remote = state.build_status(false);
    assert!(remote.pairing.token.is_none());
    assert!(remote.pairing.code.is_none());
    assert!(remote.urls.local.is_none());
    assert!(remote.urls.lan.is_none());
    assert_eq!(remote.schema, "scarpa.relay/1");
    let v = serde_json::to_value(&remote).unwrap();
    assert!(v["pairing"]["token"].is_null());
    assert!(!v.to_string().contains(TEST_TOKEN));
    assert!(!v.to_string().contains("123456"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rotate_endpoint_replaces_the_token_for_new_joins() {
    let server = start().await;
    let addr = server.addr();
    let r = http_post_json(addr, "/api/token/rotate", "{}").await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    let new_token = j["token"].as_str().unwrap().to_string();
    assert_ne!(new_token, TEST_TOKEN);
    assert_eq!(new_token.len(), 32);
    let st = status_json(addr).await;
    assert_eq!(st["pairing"]["token"], new_token);
    assert_eq!(st["pairing"]["generation"], 1);
    let local_url = st["urls"]["local"].as_str().unwrap();
    assert!(local_url.ends_with(&format!("/join?token={new_token}")));
    assert_eq!(server.state().validate_token(TEST_TOKEN), Err(RelayError::InvalidToken));
    assert_eq!(server.state().validate_token(&new_token), Ok(()));
    // Old pairing code no longer works; the new code does.
    let new_code = st["pairing"]["code"].as_str().unwrap().to_string();
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{new_code}"}}"#)).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["token"], new_token);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn token_ttl_expires_the_session_for_new_joins() {
    let mut cfg: ServerConfig = test_config();
    cfg.token_ttl = Duration::from_millis(120);
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    let server = RelayServer::start(cfg).await.unwrap();
    let addr = server.addr();
    let st = status_json(addr).await;
    let code = st["pairing"]["code"].as_str().unwrap().to_string();
    assert!(st["pairing"]["expires_in_ms"].as_u64().unwrap() <= 120);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let st = status_json(addr).await;
    assert_eq!(st["pairing"]["expires_in_ms"], 0);
    let r = http_post_json(addr, "/api/pair", &format!(r#"{{"code":"{code}"}}"#)).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["error"], "token_expired");
    assert_eq!(server.state().validate_token(TEST_TOKEN), Err(RelayError::TokenExpired));
    server.shutdown().await.unwrap();
}
