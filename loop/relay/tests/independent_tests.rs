//! Independent test/property pod — relay + phone bridge contract tests (review 008b P1-4).
//!
//! Authored independently of the implementation from docs/paper-loop/relay.md,
//! docs/paper-loop/phone-interface.md and the review acceptance criteria. All randomized
//! loops use fixed-seed deterministic LCGs (no wall-clock or OS randomness in decisions);
//! wall-clock is used only for bounded IO timeouts and token expiry instants.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, HeaderValue};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

use scarpa_relay::error::RelayError;
use scarpa_relay::files::{atomic_write_in_dir, confine_join, OutDir};
use scarpa_relay::interface::{
    parse_interface_message, parse_say_request, state_envelope_json, AgentState, AgentStatus,
    Calibration, CameraState, ErrorCounts, IntentAck, InterfaceInbound, InterfaceOut,
    InterfaceState, PhoneIntent, PlanState, Proposal, ProposalState, PromptContext, RegisterState,
    TranscriptEntry, TranscriptRole, TtsChunkInput, TtsState, MAX_AFFECTED_ID_CHARS,
    MAX_AFFECTED_IDS, MAX_AGENT_FIELD_CHARS, MAX_CONTEXT_CHARS, MAX_DECIDED_PROPOSALS,
    MAX_ERROR_COUNT, MAX_INTERFACE_EVENTS, MAX_INTENT_ID_CHARS, MAX_PLAN_NAME_CHARS,
    MAX_PLAN_SHEETS, MAX_PROPOSALS, MAX_PROPOSAL_SUMMARY_CHARS, MAX_PROMPT_TEXT_CHARS,
    MAX_REGISTER_DELTA_CHARS, MAX_REGISTER_ITEM_CHARS, MAX_REGISTER_ITEMS, MAX_STATE_BODY_BYTES,
    MAX_TRANSCRIPT_CHARS, MAX_TRANSCRIPT_ENTRIES, MAX_TTS_BODY_BYTES, MAX_TTS_CHUNKS_PER_REQUEST,
    MAX_TTS_QUEUED_BYTES_PER_PHONE, MAX_TTS_QUEUED_BYTES_TOTAL, MAX_TTS_TOTAL_PAYLOAD,
    PHONE_SCHEMA,
};
use scarpa_relay::protocol::{
    decode_audio, decode_audio_header, decode_binary, decode_frame, decode_frame_header,
    decode_scv1, encode_audio, encode_frame, encode_scv1, parse_client_control, AudioCodec,
    AudioHeader, ClientControl, FrameFormat, FrameHeader, IncomingBinary, Scv1Header, TtsCodec,
    AUDIO_HEADER_LEN, FRAME_HEADER_LEN, MAX_AUDIO_BYTES, MAX_CONTROL_TEXT_BYTES, MAX_FRAME_BYTES,
    MAX_FRAME_SIDE, MAX_TTS_BYTES, MAX_TTS_SAMPLE_RATE, MIN_TTS_SAMPLE_RATE, SCV1_HEADER_LEN,
};
use scarpa_relay::qr;
use scarpa_relay::registry::Role;
use scarpa_relay::server::{authorize_control, ControlAuth, RelayServer};
use scarpa_relay::state::{RelayState, ServerConfig, TokenSpec};
use scarpa_relay::tls::{cert_fingerprint_hex, colon_fingerprint, TlsIdentity};
use scarpa_relay::token::{
    constant_time_eq, generate_code, generate_token, pairing_url, percent_encode, qr_payload_url,
    validate_custom_token, CodeLimiter, SessionAuth, CODE_LIMITER_IDLE_SECS,
    CODE_LIMITER_MAX_SOURCES, CODE_LOCKOUT_SECS, CODE_MAX_FAILURES,
};
use serde_json::{json, Value};

const TEST_TOKEN: &str = "test-token-0123456789";
const TEST_CODE: &str = "042917";

// ---------------------------------------------------------------------------
// Deterministic PRNG + small helpers
// ---------------------------------------------------------------------------

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0);
        self.next_u32() % n
    }
    fn byte(&mut self) -> u8 {
        self.below(256) as u8
    }
}

fn bare_state() -> RelayState {
    let mut cfg = ServerConfig::default();
    cfg.bind = "127.0.0.1".parse().unwrap();
    cfg.no_tls = true;
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    let now = Instant::now();
    RelayState::new(
        cfg,
        SessionAuth::from_parts(
            TEST_TOKEN,
            TEST_CODE,
            now + Duration::from_secs(3600),
            Duration::from_secs(3600),
        ),
        None,
    )
    .unwrap()
}

fn test_config() -> ServerConfig {
    let mut c = ServerConfig::default();
    c.bind = "127.0.0.1".parse().unwrap();
    c.port = 0;
    c.no_tls = true;
    c.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    c
}

async fn start_server(cfg: ServerConfig) -> RelayServer {
    RelayServer::start(cfg).await.expect("start relay server")
}

async fn stop_server(server: RelayServer) {
    let res = tokio::time::timeout(Duration::from_secs(5), server.shutdown())
        .await
        .expect("server shutdown timed out");
    res.expect("server shutdown failed");
}

fn minimal_state(seq: u64) -> InterfaceState {
    InterfaceState {
        schema: PHONE_SCHEMA.to_string(),
        seq,
        plan: PlanState::default(),
        agent: AgentState::default(),
        transcript: Vec::new(),
        proposals: Vec::new(),
        register: RegisterState::default(),
        errors: ErrorCounts::default(),
        camera: CameraState::default(),
        tts: TtsState::default(),
    }
}

fn make_proposal(id: &str, state: ProposalState) -> Proposal {
    Proposal {
        id: id.to_string(),
        agent: "agent".to_string(),
        summary: "summary".to_string(),
        affected_ids: Vec::new(),
        register_delta: String::new(),
        state,
        created_seq: 0,
    }
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-relay-indep-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------------------
// Minimal loopback HTTP/WS test clients (with bounded reads, no shared test helpers)
// ---------------------------------------------------------------------------

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("non-JSON body ({e}): {}", self.text()))
    }
}

fn header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

fn content_length_of(head: &str) -> Option<usize> {
    head.split("\r\n").find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("content-length") {
            v.trim().parse().ok()
        } else {
            None
        }
    })
}

async fn http_req(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Resp {
    let mut stream = TcpStream::connect(addr)
        .await
        .unwrap_or_else(|e| panic!("HTTP connect to {addr} failed: {e}"));
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    if !body.is_empty() {
        stream.write_all(body).await.unwrap();
    }
    stream.flush().await.unwrap();

    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let step = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await;
        match step {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => {
                raw.extend_from_slice(&buf[..n]);
                if let Some(end) = header_end(&raw) {
                    let head = String::from_utf8_lossy(&raw[..end - 4]).into_owned();
                    if let Some(cl) = content_length_of(&head) {
                        if raw.len() >= end + cl {
                            break;
                        }
                    }
                }
            }
            Ok(Err(_)) => break,
            Err(_) => panic!("HTTP {method} {path} timed out"),
        }
    }
    let end = header_end(&raw)
        .unwrap_or_else(|| panic!("no HTTP response headers in {:?}", String::from_utf8_lossy(&raw)));
    let head = String::from_utf8_lossy(&raw[..end - 4]).into_owned();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().expect("HTTP status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad HTTP status line {status_line:?}"));
    let mut parsed_headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            parsed_headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let mut decoded_body = raw[end..].to_vec();
    if let Some(cl) = content_length_of(&head) {
        if decoded_body.len() > cl {
            decoded_body.truncate(cl);
        }
    }
    Resp {
        status,
        headers: parsed_headers,
        body: decoded_body,
    }
}

async fn http_get(addr: SocketAddr, path: &str) -> Resp {
    http_req(addr, "GET", path, &[], &[]).await
}

async fn http_post(
    addr: SocketAddr,
    path: &str,
    content_type: Option<&str>,
    body: &[u8],
) -> Resp {
    let mut headers = Vec::new();
    if let Some(ct) = content_type {
        headers.push(("Content-Type", ct));
    }
    http_req(addr, "POST", path, &headers, body).await
}

async fn http_post_json(addr: SocketAddr, path: &str, body: &str) -> Resp {
    http_post(addr, path, Some("application/json"), body.as_bytes()).await
}

async fn http_delete(addr: SocketAddr, path: &str) -> Resp {
    http_req(addr, "DELETE", path, &[], &[]).await
}

type Ws = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<TcpStream>,
>;

async fn ws_connect(
    addr: SocketAddr,
    path_and_query: &str,
) -> Result<Ws, tokio_tungstenite::tungstenite::Error> {
    let url = format!("ws://{addr}{path_and_query}");
    tokio_tungstenite::connect_async(url)
        .await
        .map(|(ws, _)| ws)
}

fn ws_refusal(err: tokio_tungstenite::tungstenite::Error) -> (u16, Value) {
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            let resp = *resp;
            let status = resp.status().as_u16();
            let body = resp.body().clone().unwrap_or_default();
            let json: Value = serde_json::from_slice(&body).unwrap_or_else(|_| {
                panic!("non-JSON WS refusal: {:?}", String::from_utf8_lossy(&body))
            });
            (status, json)
        }
        other => panic!("expected HTTP WS refusal, got {other:?}"),
    }
}

async fn ws_send_text(ws: &mut Ws, text: &str) {
    ws.send(Message::Text(text.to_string().into()))
        .await
        .expect("ws send text");
}

async fn ws_send_json(ws: &mut Ws, v: &Value) {
    ws_send_text(ws, &v.to_string()).await;
}

async fn ws_send_binary(ws: &mut Ws, bytes: Vec<u8>) {
    ws.send(Message::Binary(bytes.into()))
        .await
        .expect("ws send binary");
}

async fn ws_try_recv(ws: &mut Ws, dur: Duration) -> Option<Message> {
    match tokio::time::timeout(dur, ws.next()).await {
        Ok(Some(Ok(m))) => Some(m),
        Ok(Some(Err(e))) => panic!("ws receive error: {e}"),
        Ok(None) => None,
        Err(_) => None,
    }
}

async fn ws_recv(ws: &mut Ws) -> Message {
    ws_try_recv(ws, Duration::from_secs(3))
        .await
        .expect("timed out waiting for ws message")
}

async fn ws_recv_json(ws: &mut Ws) -> Value {
    loop {
        match ws_recv(ws).await {
            Message::Text(t) => return serde_json::from_str(&t).expect("server control JSON"),
            Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {
                continue
            }
            Message::Close(c) => panic!("ws closed while waiting for JSON: {c:?}"),
        }
    }
}

async fn ws_recv_type(ws: &mut Ws, ty: &str) -> Value {
    loop {
        let v = ws_recv_json(ws).await;
        if v.get("type").and_then(|t| t.as_str()) == Some(ty) {
            return v;
        }
    }
}

async fn ws_recv_ack(ws: &mut Ws, kind: &str, seq: u32) -> Value {
    loop {
        let v = ws_recv_json(ws).await;
        if v.get("type").and_then(|t| t.as_str()) == Some("ack")
            && v.get("kind").and_then(|t| t.as_str()) == Some(kind)
            && v.get("seq").and_then(|s| s.as_u64()) == Some(seq as u64)
        {
            return v;
        }
    }
}

async fn open_phone(addr: SocketAddr, device: &str) -> Ws {
    let mut ws = ws_connect(
        addr,
        &format!("/ws/phone?token={TEST_TOKEN}&device={device}"),
    )
    .await
    .expect("phone ws connect");
    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["protocol"], 1);
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["role"], "interface");
    assert_eq!(st["paired"], true);
    ws
}

async fn wait_until<F, Fut>(what: &str, mut check: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..150 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("timed out waiting for {what}");
}

// ---------------------------------------------------------------------------
// A. Wire protocol bounds and seeded fuzzing
// ---------------------------------------------------------------------------

fn raw_frame_header(seq: u32, w: u16, h: u16, format: u8, reserved: u8, len: u32) -> Vec<u8> {
    let mut b = vec![0u8; FRAME_HEADER_LEN];
    b[0..4].copy_from_slice(b"SCF1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
    b[16..18].copy_from_slice(&w.to_le_bytes());
    b[18..20].copy_from_slice(&h.to_le_bytes());
    b[20] = format;
    b[21] = reserved;
    b[22..26].copy_from_slice(&len.to_le_bytes());
    b
}

fn raw_audio_header(seq: u32, codec: u8, len: u32) -> Vec<u8> {
    let mut b = vec![0u8; AUDIO_HEADER_LEN];
    b[0..4].copy_from_slice(b"SCA1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
    b[16] = codec;
    b[17..21].copy_from_slice(&len.to_le_bytes());
    b
}

fn raw_scv1_header(seq: u32, codec: u8, rate: u32, len: u32) -> Vec<u8> {
    let mut b = vec![0u8; SCV1_HEADER_LEN];
    b[0..4].copy_from_slice(b"SCV1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
    b[16] = codec;
    b[17..21].copy_from_slice(&rate.to_le_bytes());
    b[21..25].copy_from_slice(&len.to_le_bytes());
    b
}

fn good_frame() -> Vec<u8> {
    encode_frame(
        FrameHeader {
            seq: 7,
            timestamp_us: 123_456,
            width: 16,
            height: 8,
            format: FrameFormat::Jpeg,
            payload_len: 4,
        },
        &[1, 2, 3, 4],
    )
    .unwrap()
}

fn good_audio() -> Vec<u8> {
    encode_audio(
        AudioHeader {
            seq: 3,
            timestamp_us: 42,
            codec: AudioCodec::Pcm16Mono16k,
            payload_len: 4,
        },
        &[9, 8, 7, 6],
    )
    .unwrap()
}

fn good_scv1() -> Vec<u8> {
    encode_scv1(
        Scv1Header {
            seq: 5,
            timestamp_us: 99,
            codec: TtsCodec::Pcm16,
            sample_rate: 16000,
            payload_len: 4,
        },
        &[1, 2, 3, 4],
    )
    .unwrap()
}

#[test]
fn protocol_header_boundaries_are_strict_and_typed() {
    assert_eq!(FRAME_HEADER_LEN, 26);
    assert_eq!(AUDIO_HEADER_LEN, 21);
    assert_eq!(SCV1_HEADER_LEN, 25);

    let frame = good_frame();
    let audio = good_audio();
    let scv1 = good_scv1();
    assert_eq!(frame.len(), 26 + 4);
    assert_eq!(audio.len(), 21 + 4);
    assert_eq!(scv1.len(), 25 + 4);

    // Every truncation of a valid header is a typed Truncated error, for header and full decode.
    for n in 0..FRAME_HEADER_LEN {
        let e = decode_frame_header(&frame[..n]).unwrap_err();
        assert_eq!(e.code(), "truncated", "frame header len {n}");
        assert!(matches!(e, RelayError::Truncated { need: 26, got } if got == n));
        let e2 = decode_frame(&frame[..n]).unwrap_err();
        assert_eq!(e2.code(), "truncated", "frame len {n}");
    }
    for n in 0..AUDIO_HEADER_LEN {
        let e = decode_audio_header(&audio[..n]).unwrap_err();
        assert_eq!(e.code(), "truncated", "audio header len {n}");
        assert!(matches!(e, RelayError::Truncated { need: 21, got } if got == n));
        assert_eq!(decode_audio(&audio[..n]).unwrap_err().code(), "truncated");
    }
    for n in 0..SCV1_HEADER_LEN {
        let e = decode_scv1(&scv1[..n]).unwrap_err();
        assert_eq!(e.code(), "truncated", "scv1 len {n}");
        assert!(matches!(e, RelayError::Truncated { need: 25, got } if got == n));
    }
    for n in 0..4 {
        let e = decode_binary(&frame[..n]).unwrap_err();
        assert_eq!(e.code(), "truncated", "binary len {n}");
        assert!(matches!(e, RelayError::Truncated { need: 4, got } if got == n));
    }

    // Magic and reserved byte checks.
    let mut bad = frame.clone();
    bad[0] = b'X';
    assert_eq!(decode_frame(&bad).unwrap_err().code(), "bad_magic");
    let mut bad = audio.clone();
    bad[3] = b'X';
    assert_eq!(decode_audio(&bad).unwrap_err().code(), "bad_magic");
    let mut bad = scv1.clone();
    bad[0] = b'x';
    assert_eq!(decode_scv1(&bad).unwrap_err().code(), "bad_magic");
    let mut bad = frame.clone();
    bad[21] = 1;
    assert_eq!(decode_frame(&bad).unwrap_err().code(), "reserved_non_zero");
    bad[21] = 255;
    assert_eq!(decode_frame(&bad).unwrap_err().code(), "reserved_non_zero");

    // Frame format and dimension matrix.
    for (fmt, expected) in [(0u8, "ok"), (1, "ok"), (2, "ok"), (3, "unsupported_format"), (255, "unsupported_format")] {
        let payload_len = if fmt == 2 { 2 * 3 * 3 } else { 1 };
        let h = raw_frame_header(1, 2, 3, fmt, 0, payload_len);
        let res = decode_frame_header(&h);
        if expected == "ok" {
            assert!(res.is_ok(), "format {fmt} should decode");
        } else {
            assert_eq!(res.unwrap_err().code(), expected, "format {fmt}");
        }
    }
    for (w, h, expected) in [
        (0u16, 10u16, "zero_dimension"),
        (10, 0, "zero_dimension"),
        (0, 0, "zero_dimension"),
        (MAX_FRAME_SIDE, 1, "ok"),
        (1, MAX_FRAME_SIDE, "ok"),
        (MAX_FRAME_SIDE + 1, 1, "dimension_too_large"),
        (1, MAX_FRAME_SIDE + 1, "dimension_too_large"),
        (u16::MAX, u16::MAX, "dimension_too_large"),
    ] {
        let hdr = raw_frame_header(1, w, h, 0, 0, 1);
        let res = decode_frame_header(&hdr);
        if expected == "ok" {
            assert!(res.is_ok(), "dims {w}x{h}");
        } else {
            assert_eq!(res.unwrap_err().code(), expected, "dims {w}x{h}");
        }
    }
    // RGB payload must equal width*height*3 exactly; length is checked before allocation.
    let rgb_hdr = raw_frame_header(1, 2, 3, 2, 0, 18);
    assert!(decode_frame_header(&rgb_hdr).is_ok());
    let bad_rgb = raw_frame_header(1, 2, 3, 2, 0, 17);
    assert_eq!(decode_frame_header(&bad_rgb).unwrap_err().code(), "rgb_length_mismatch");
    let mut rgb_msg = rgb_hdr.clone();
    rgb_msg.extend_from_slice(&[0u8; 18]);
    let decoded = decode_frame(&rgb_msg).unwrap();
    assert_eq!(decoded.header.format, FrameFormat::Rgb);
    assert_eq!(decoded.payload.len(), 18);

    // Frame payload_len bounds.
    assert_eq!(
        decode_frame_header(&raw_frame_header(1, 8, 8, 0, 0, 0)).unwrap_err().code(),
        "empty_payload"
    );
    assert_eq!(
        decode_frame_header(&raw_frame_header(1, 8, 8, 0, 0, (MAX_FRAME_BYTES + 1) as u32))
            .unwrap_err()
            .code(),
        "payload_too_large"
    );
    assert_eq!(
        decode_frame_header(&raw_frame_header(1, 8, 8, 0, 0, u32::MAX)).unwrap_err().code(),
        "payload_too_large"
    );
    // Declared cap-length payload in a 26-byte message: no allocation, typed length mismatch.
    let cap_hdr = raw_frame_header(1, 8, 8, 0, 0, MAX_FRAME_BYTES as u32);
    assert!(decode_frame_header(&cap_hdr).is_ok());
    let e = decode_frame(&cap_hdr).unwrap_err();
    assert_eq!(e.code(), "length_mismatch");
    assert!(matches!(
        e,
        RelayError::LengthMismatch { declared, actual }
            if declared == MAX_FRAME_BYTES && actual == 0
    ));
    // Under/over payload by one byte is a typed length mismatch.
    for cut in [frame.len() - 1, frame.len() + 1] {
        let mut m = frame.clone();
        if cut > frame.len() {
            m.push(0);
        } else {
            m.truncate(cut);
        }
        assert_eq!(decode_frame(&m).unwrap_err().code(), "length_mismatch");
    }

    // Audio codec / PCM parity / caps.
    for (codec, len, expected) in [
        (0u8, 2u32, "ok"),
        (0, 4, "ok"),
        (0, 1, "pcm_length_mismatch"),
        (0, 3, "pcm_length_mismatch"),
        (1, 1, "ok"),
        (1, 3, "ok"),
        (0, 0, "empty_payload"),
        (1, 0, "empty_payload"),
        (2, 4, "unsupported_codec"),
        (255, 4, "unsupported_codec"),
        (0, (MAX_AUDIO_BYTES + 2) as u32, "payload_too_large"),
        (1, (MAX_AUDIO_BYTES + 1) as u32, "payload_too_large"),
        (1, u32::MAX, "payload_too_large"),
    ] {
        let h = raw_audio_header(1, codec, len);
        let res = decode_audio_header(&h);
        if expected == "ok" {
            assert!(res.is_ok(), "audio codec {codec} len {len}");
        } else {
            assert_eq!(res.unwrap_err().code(), expected, "audio codec {codec} len {len}");
        }
    }
    let mut max_audio = raw_audio_header(1, 1, MAX_AUDIO_BYTES as u32);
    assert!(decode_audio_header(&max_audio).is_ok());
    assert_eq!(decode_audio(&max_audio).unwrap_err().code(), "length_mismatch");
    max_audio.push(0);
    // Still length mismatch (declared cap vs actual+1), typed without allocating.
    assert_eq!(decode_audio(&max_audio).unwrap_err().code(), "length_mismatch");
    for cut in [audio.len() - 1, audio.len() + 1] {
        let mut m = audio.clone();
        if cut > audio.len() {
            m.push(0);
        } else {
            m.truncate(cut);
        }
        assert_eq!(decode_audio(&m).unwrap_err().code(), "length_mismatch");
    }

    // SCV1 codec / sample-rate / parity / caps.
    for (codec, rate, len, expected) in [
        (0u8, 8000u32, 2u32, "ok"),
        (0, 48000, 4, "ok"),
        (1, 16000, 1, "ok"),
        (1, 8000, 2, "ok"),
        (0, 16000, 1, "pcm_length_mismatch"),
        (0, 16000, 3, "pcm_length_mismatch"),
        (2, 16000, 2, "unsupported_codec"),
        (255, 16000, 2, "unsupported_codec"),
        (0, 0, 2, "invalid_sample_rate"),
        (0, 7999, 2, "invalid_sample_rate"),
        (0, 48001, 2, "invalid_sample_rate"),
        (0, u32::MAX, 2, "invalid_sample_rate"),
        (0, 16000, 0, "empty_payload"),
        (1, 16000, 0, "empty_payload"),
        (0, 16000, (MAX_TTS_BYTES + 2) as u32, "payload_too_large"),
        (1, 16000, (MAX_TTS_BYTES + 1) as u32, "payload_too_large"),
        (1, 16000, u32::MAX, "payload_too_large"),
    ] {
        let h = raw_scv1_header(1, codec, rate, len);
        let res = decode_scv1(&h);
        if expected == "ok" {
            assert!(res.is_err(), "scv1 header alone still needs payload (codec {codec} rate {rate} len {len})");
            assert_eq!(res.unwrap_err().code(), "length_mismatch");
        } else {
            assert_eq!(
                res.unwrap_err().code(),
                expected,
                "scv1 codec {codec} rate {rate} len {len}"
            );
        }
    }
    for cut in [scv1.len() - 1, scv1.len() + 1] {
        let mut m = scv1.clone();
        if cut > scv1.len() {
            m.push(0);
        } else {
            m.truncate(cut);
        }
        assert_eq!(decode_scv1(&m).unwrap_err().code(), "length_mismatch");
    }

    // decode_binary dispatch: only SCF1/SCA1; SCV1 is not valid device-to-server binary.
    assert!(matches!(decode_binary(&frame).unwrap(), IncomingBinary::Frame(_)));
    assert!(matches!(decode_binary(&audio).unwrap(), IncomingBinary::Audio(_)));
    assert_eq!(decode_binary(&scv1).unwrap_err().code(), "bad_magic");
    let mut unknown = vec![b'Z'; 30];
    assert_eq!(decode_binary(&unknown).unwrap_err().code(), "bad_magic");
    unknown[0..4].copy_from_slice(b"SCF1");
    // 30 bytes >= 26-byte header, so the format byte (index 20, 'Z') is rejected
    // before any length check; still typed and allocation-free.
    assert_eq!(decode_binary(&unknown).unwrap_err().code(), "unsupported_format");

    // Encoder validates lengths/headers too.
    let e = encode_frame(
        FrameHeader {
            seq: 1,
            timestamp_us: 1,
            width: 8,
            height: 8,
            format: FrameFormat::Jpeg,
            payload_len: 5,
        },
        &[1, 2],
    )
    .unwrap_err();
    assert_eq!(e.code(), "length_mismatch");
    assert_eq!(
        encode_frame(
            FrameHeader {
                seq: 1,
                timestamp_us: 1,
                width: 0,
                height: 8,
                format: FrameFormat::Jpeg,
                payload_len: 1,
            },
            &[1],
        )
        .unwrap_err()
        .code(),
        "zero_dimension"
    );
    assert_eq!(
        encode_scv1(
            Scv1Header {
                seq: 1,
                timestamp_us: 1,
                codec: TtsCodec::Pcm16,
                sample_rate: 16000,
                payload_len: 1,
            },
            &[1],
        )
        .unwrap_err()
        .code(),
        "pcm_length_mismatch"
    );
}

#[test]
fn protocol_seeded_fuzz_and_mutation_never_panic_and_roundtrip_when_valid() {
    let mut rng = Lcg::new(0x5ca4_fa01_2027_0001);

    // Structured random valid roundtrips (encode -> decode -> field equality).
    for i in 0..400u32 {
        let seq = rng.next_u32();
        let ts = ((rng.next_u32() as u64) << 32) | rng.next_u32() as u64;
        let format = match rng.below(3) {
            0 => FrameFormat::Jpeg,
            1 => FrameFormat::Png,
            _ => FrameFormat::Rgb,
        };
        let w = (1 + rng.below(64)) as u16;
        let h = (1 + rng.below(64)) as u16;
        let payload_len = if format == FrameFormat::Rgb {
            w as usize * h as usize * 3
        } else {
            1 + rng.below(64) as usize
        };
        let payload: Vec<u8> = (0..payload_len).map(|_| rng.byte()).collect();
        let header = FrameHeader {
            seq,
            timestamp_us: ts,
            width: w,
            height: h,
            format,
            payload_len: payload_len as u32,
        };
        let encoded = encode_frame(header, &payload).unwrap();
        let decoded = decode_frame(&encoded).unwrap();
        assert_eq!(decoded.header, header, "iteration {i}");
        assert_eq!(decoded.payload, &payload[..]);
        assert_eq!(encode_frame(decoded.header, decoded.payload).unwrap(), encoded);

        // Audio with random codec and legal payload length.
        let codec = if rng.below(2) == 0 {
            AudioCodec::Pcm16Mono16k
        } else {
            AudioCodec::WebmOpus
        };
        let mut alen = 1 + rng.below(64) as usize;
        if codec == AudioCodec::Pcm16Mono16k && alen % 2 == 1 {
            alen += 1;
        }
        let apayload: Vec<u8> = (0..alen).map(|_| rng.byte()).collect();
        let aheader = AudioHeader {
            seq,
            timestamp_us: ts,
            codec,
            payload_len: apayload.len() as u32,
        };
        let aencoded = encode_audio(aheader, &apayload).unwrap();
        let adecoded = decode_audio(&aencoded).unwrap();
        assert_eq!(adecoded.header, aheader);
        assert_eq!(adecoded.payload, &apayload[..]);

        // SCV1 with legal sample rate and codec/payload parity.
        let tcodec = if rng.below(2) == 0 {
            TtsCodec::Pcm16
        } else {
            TtsCodec::Opus
        };
        let rate = MIN_TTS_SAMPLE_RATE
            + rng.below(MAX_TTS_SAMPLE_RATE - MIN_TTS_SAMPLE_RATE + 1);
        let mut tlen = 1 + rng.below(64) as usize;
        if tcodec == TtsCodec::Pcm16 && tlen % 2 == 1 {
            tlen += 1;
        }
        let tpayload: Vec<u8> = (0..tlen).map(|_| rng.byte()).collect();
        let theader = Scv1Header {
            seq,
            timestamp_us: ts,
            codec: tcodec,
            sample_rate: rate,
            payload_len: tpayload.len() as u32,
        };
        let tencoded = encode_scv1(theader, &tpayload).unwrap();
        let tdecoded = decode_scv1(&tencoded).unwrap();
        assert_eq!(tdecoded.header, theader);
        assert_eq!(tdecoded.payload, &tpayload[..]);
    }

    // Random byte buffers: never panic; every error is typed; any full decode roundtrips.
    for _ in 0..2500 {
        let len = rng.below(96) as usize;
        let mut buf: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        if len >= 4 && rng.below(2) == 0 {
            let magic: &[u8; 4] = match rng.below(3) {
                0 => b"SCF1",
                1 => b"SCA1",
                _ => b"SCV1",
            };
            buf[0..4].copy_from_slice(magic);
        }
        let check_err = |e: RelayError| {
            assert!(!e.code().is_empty(), "typed error must have a code: {e:?}");
        };
        if let Err(e) = decode_frame_header(&buf) {
            check_err(e);
        }
        match decode_frame(&buf) {
            Ok(d) => {
                let re = encode_frame(d.header, d.payload).expect("re-encode valid frame");
                assert_eq!(re, buf, "canonical frame encoding must roundtrip");
            }
            Err(e) => check_err(e),
        }
        if let Err(e) = decode_audio_header(&buf) {
            check_err(e);
        }
        match decode_audio(&buf) {
            Ok(d) => {
                let re = encode_audio(d.header, d.payload).expect("re-encode valid audio");
                assert_eq!(re, buf, "canonical audio encoding must roundtrip");
            }
            Err(e) => check_err(e),
        }
        match decode_scv1(&buf) {
            Ok(d) => {
                let re = encode_scv1(d.header, d.payload).expect("re-encode valid scv1");
                assert_eq!(re, buf, "canonical scv1 encoding must roundtrip");
            }
            Err(e) => check_err(e),
        }
        match decode_binary(&buf) {
            Ok(IncomingBinary::Frame(d)) => {
                assert!(buf.len() >= 4 && &buf[0..4] == b"SCF1");
                assert_eq!(d.header.payload_len as usize, d.payload.len());
            }
            Ok(IncomingBinary::Audio(d)) => {
                assert!(buf.len() >= 4 && &buf[0..4] == b"SCA1");
                assert_eq!(d.header.payload_len as usize, d.payload.len());
            }
            Err(e) => check_err(e),
        }
        // Random junk as control text must not panic and must be a typed BadControl.
        let text = String::from_utf8_lossy(&buf);
        if let Err(e) = parse_client_control(&text) {
            check_err(e);
        }
    }

    // Exhaustive single-byte mutation of each valid binary encoding, with truncation cuts.
    let seeds = [good_frame(), good_audio(), good_scv1()];
    let replacements = [0u8, 1, 2, 0x7f, 0x80, 0xff];
    for seed in &seeds {
        for pos in 0..seed.len() {
            for &value in &replacements {
                let mut m = seed.clone();
                m[pos] = value;
                let check = |e: RelayError| assert!(!e.code().is_empty());
                match decode_binary(&m) {
                    Ok(_) => {
                        // A mutated buffer that still decodes must be canonical for its magic.
                        if &m[0..4] == b"SCF1" {
                            let d = decode_frame(&m).unwrap();
                            assert_eq!(encode_frame(d.header, d.payload).unwrap(), m);
                        } else if &m[0..4] == b"SCA1" {
                            let d = decode_audio(&m).unwrap();
                            assert_eq!(encode_audio(d.header, d.payload).unwrap(), m);
                        }
                    }
                    Err(e) => check(e),
                }
                if let Err(e) = decode_scv1(&m) {
                    check(e);
                }
            }
            // Truncations at every length, 0..=full.
            for cut in 0..=seed.len() {
                let part = &seed[..cut];
                if let Err(e) = decode_binary(part) {
                    assert!(!e.code().is_empty());
                }
                if let Err(e) = decode_scv1(part) {
                    assert!(!e.code().is_empty());
                }
            }
        }
    }
}

#[test]
fn control_json_parser_is_bounded_and_typed() {
    // Oversized text (over 16 KiB) refused before JSON parsing.
    let big = "x".repeat(MAX_CONTROL_TEXT_BYTES + 1);
    let e = parse_client_control(&big).unwrap_err();
    assert_eq!(e.code(), "bad_control");
    let big_json = format!("{{\"type\":\"error\",\"message\":\"{}\"}}", "x".repeat(MAX_CONTROL_TEXT_BYTES));
    assert_eq!(parse_client_control(&big_json).unwrap_err().code(), "bad_control");

    for bad in [
        "",
        "{",
        "[]",
        "null",
        "{}",
        "{\"type\":123}",
        "{\"type\":\"unknown\"}",
        "{\"type\":\"hello\",\"width\":\"wide\"}",
        "{\"type\":\"ack\",\"seq\":-1}",
    ] {
        let e = parse_client_control(bad).unwrap_err();
        assert_eq!(e.code(), "bad_control", "input {bad:?}");
        assert!(!e.to_string().is_empty());
    }

    assert_eq!(
        parse_client_control("{\"type\":\"hello\"}").unwrap(),
        ClientControl::Hello {
            protocol: None,
            device: None,
            role: None,
            width: None,
            height: None,
            fps: None,
        }
    );
    assert_eq!(
        parse_client_control(
            "{\"type\":\"hello\",\"protocol\":1,\"device\":\"p\",\"role\":\"camera\",\"width\":1280,\"height\":720,\"fps\":12}"
        )
        .unwrap(),
        ClientControl::Hello {
            protocol: Some(1),
            device: Some("p".into()),
            role: Some("camera".into()),
            width: Some(1280),
            height: Some(720),
            fps: Some(12),
        }
    );
    assert_eq!(parse_client_control("{\"type\":\"status\"}").unwrap(), ClientControl::Status);
    assert_eq!(parse_client_control("{\"type\":\"stop\"}").unwrap(), ClientControl::Stop);
    assert_eq!(
        parse_client_control("{\"type\":\"ack\",\"seq\":7,\"kind\":\"frame\",\"accepted\":true}").unwrap(),
        ClientControl::Ack {
            seq: Some(7),
            kind: Some("frame".into()),
            accepted: Some(true),
        }
    );
    assert_eq!(
        parse_client_control("{\"type\":\"error\",\"code\":\"x\",\"message\":\"y\"}").unwrap(),
        ClientControl::Error {
            code: Some("x".into()),
            message: Some("y".into()),
        }
    );
    // Unknown extra fields must never panic; either ignored or a typed BadControl.
    match parse_client_control("{\"type\":\"status\",\"future\":1}") {
        Ok(ClientControl::Status) => {}
        Ok(other) => panic!("unexpected parse of status with extra field: {other:?}"),
        Err(e) => assert_eq!(e.code(), "bad_control"),
    }
}

// ---------------------------------------------------------------------------
// B. State snapshot validation
// ---------------------------------------------------------------------------

fn full_state_value(seq: u64) -> Value {
    json!({
        "schema": "scarpa.phone/1",
        "seq": seq,
        "plan": {"name": "Hana House", "sheets": ["A101"], "active_space": "Living"},
        "agent": {"id": "scarpa-agent", "name": "Scarpa Agent", "status": "idle"},
        "transcript": [{"id": "t1", "role": "user", "text": "hi", "at_seq": 1}],
        "proposals": [{"id": "p-1", "agent": "a", "summary": "s", "affected_ids": ["e1"], "register_delta": "d", "state": "pending", "created_seq": 1}],
        "register": {"facts": ["f"], "derived": ["d"], "estimates": ["e"], "proposed": ["p"], "not_claimed": ["n"]},
        "errors": {"error": 1, "warn": 2, "info": 3},
        "camera": {"sensing": false, "calibration": "known", "device": "phone", "last_frame_ms": null},
        "tts": {"speaking": false, "seq": 0}
    })
}

fn parse_state(v: &Value) -> Result<InterfaceState, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

fn assert_invalid_state(state: &InterfaceState, label: &str) {
    let e = state.validate().expect_err(label);
    assert_eq!(e.code(), "invalid_state", "{label}: {e}");
    assert!(matches!(e, RelayError::InvalidState(_)), "{label}: {e:?}");
}

#[test]
fn state_validation_covers_schema_enums_defaults_unknown_fields_and_bounds() {
    // Minimal required fields; all sections default.
    let minimal = parse_state(&json!({"schema": "scarpa.phone/1", "seq": 1})).unwrap();
    minimal.validate().unwrap();
    assert_eq!(minimal.agent.status, AgentStatus::Idle);
    assert_eq!(minimal.camera.calibration, Calibration::Unclaimed);

    // Full document parses and validates; unknown forward-compatible fields are ignored.
    let mut full = full_state_value(5);
    full["future_top"] = json!(123);
    full["plan"]["future_plan"] = json!("ignored");
    full["agent"]["future_agent"] = json!(true);
    full["transcript"][0]["future_entry"] = json!(null);
    full["proposals"][0]["future_prop"] = json!({});
    full["camera"]["future_cam"] = json!([]);
    full["tts"]["future_tts"] = json!("x");
    let parsed = parse_state(&full).unwrap();
    parsed.validate().unwrap();

    // Missing required root / nested fields are parse errors (never silently invented).
    for (label, value) in [
        ("missing schema", json!({"seq": 1})),
        ("missing seq", json!({"schema": "scarpa.phone/1"})),
        ("non-string schema", json!({"schema": 1, "seq": 1})),
        ("non-number seq", json!({"schema": "scarpa.phone/1", "seq": "1"})),
        ("negative seq", json!({"schema": "scarpa.phone/1", "seq": -1})),
        (
            "proposal missing state",
            json!({"schema": "scarpa.phone/1", "seq": 1, "proposals": [{"id": "p"}]}),
        ),
        (
            "proposal missing id",
            json!({"schema": "scarpa.phone/1", "seq": 1, "proposals": [{"state": "pending"}]}),
        ),
        (
            "transcript missing role",
            json!({"schema": "scarpa.phone/1", "seq": 1, "transcript": [{"id": "t", "text": "x"}]}),
        ),
        (
            "transcript missing id",
            json!({"schema": "scarpa.phone/1", "seq": 1, "transcript": [{"role": "user", "text": "x"}]}),
        ),
    ] {
        assert!(parse_state(&value).is_err(), "{label} must fail to parse");
    }

    // Unknown enum values are refused typed (serde parse error).
    for (label, mutate) in [
        ("agent status", json!({"schema": "scarpa.phone/1", "seq": 1, "agent": {"status": "dancing"}})),
        ("calibration", json!({"schema": "scarpa.phone/1", "seq": 1, "camera": {"calibration": "maybe"}})),
        ("transcript role", json!({"schema": "scarpa.phone/1", "seq": 1, "transcript": [{"id": "t", "role": "robot"}]})),
        ("proposal state", json!({"schema": "scarpa.phone/1", "seq": 1, "proposals": [{"id": "p", "state": "pending2"}]})),
    ] {
        assert!(parse_state(&mutate).is_err(), "{label} enum must be refused");
    }

    // Wrong schema is refused by validate(), typed invalid_state.
    let mut s = minimal_state(1);
    s.schema = "scarpa.phone/2".to_string();
    assert_invalid_state(&s, "wrong schema");
    s.schema = String::new();
    assert_invalid_state(&s, "empty schema");

    // ---- Bounds: boundary values accepted, one over refused ----
    let ok_state = minimal_state(1);
    ok_state.validate().unwrap();

    // plan.name / plan.active_space / sheets
    let mut s = minimal_state(1);
    s.plan.name = "n".repeat(MAX_PLAN_NAME_CHARS);
    s.plan.active_space = "a".repeat(MAX_PLAN_NAME_CHARS);
    s.plan.sheets = vec!["s".repeat(MAX_PLAN_NAME_CHARS); MAX_PLAN_SHEETS];
    s.validate().unwrap();
    for label in ["plan.name", "plan.active_space", "sheets len", "sheet item"] {
        let mut bad = minimal_state(1);
        match label {
            "plan.name" => bad.plan.name = "n".repeat(MAX_PLAN_NAME_CHARS + 1),
            "plan.active_space" => bad.plan.active_space = "a".repeat(MAX_PLAN_NAME_CHARS + 1),
            "sheets len" => bad.plan.sheets = vec!["s".to_string(); MAX_PLAN_SHEETS + 1],
            _ => bad.plan.sheets = vec!["s".repeat(MAX_PLAN_NAME_CHARS + 1)],
        }
        assert_invalid_state(&bad, label);
    }

    // agent.id / agent.name / camera.device
    let mut s = minimal_state(1);
    s.agent.id = "i".repeat(MAX_AGENT_FIELD_CHARS);
    s.agent.name = "n".repeat(MAX_AGENT_FIELD_CHARS);
    s.camera.device = "d".repeat(MAX_AGENT_FIELD_CHARS);
    s.validate().unwrap();
    for label in ["agent.id", "agent.name", "camera.device"] {
        let mut bad = minimal_state(1);
        match label {
            "agent.id" => bad.agent.id = "i".repeat(MAX_AGENT_FIELD_CHARS + 1),
            "agent.name" => bad.agent.name = "n".repeat(MAX_AGENT_FIELD_CHARS + 1),
            _ => bad.camera.device = "d".repeat(MAX_AGENT_FIELD_CHARS + 1),
        }
        assert_invalid_state(&bad, label);
    }

    // transcript: count, entry id 1..=96, text <=2000 chars (chars, not bytes)
    let mut s = minimal_state(1);
    s.transcript = (0..MAX_TRANSCRIPT_ENTRIES)
        .map(|i| TranscriptEntry {
            id: format!("t{i}"),
            role: match i % 3 {
                0 => TranscriptRole::User,
                1 => TranscriptRole::Agent,
                _ => TranscriptRole::System,
            },
            text: "x".repeat(MAX_TRANSCRIPT_CHARS),
            at_seq: i as u64,
        })
        .collect();
    s.validate().unwrap();
    let mut bad = minimal_state(1);
    bad.transcript = vec![
        TranscriptEntry { id: "t".into(), role: TranscriptRole::User, text: "x".into(), at_seq: 0 };
        MAX_TRANSCRIPT_ENTRIES + 1
    ];
    assert_invalid_state(&bad, "too many transcript entries");
    for (label, entry) in [
        ("empty transcript id", TranscriptEntry { id: String::new(), role: TranscriptRole::User, text: "x".into(), at_seq: 0 }),
        ("long transcript id", TranscriptEntry { id: "t".repeat(97), role: TranscriptRole::User, text: "x".into(), at_seq: 0 }),
        ("long transcript text", TranscriptEntry { id: "t".into(), role: TranscriptRole::User, text: "x".repeat(MAX_TRANSCRIPT_CHARS + 1), at_seq: 0 }),
    ] {
        let mut bad = minimal_state(1);
        bad.transcript = vec![entry];
        assert_invalid_state(&bad, label);
    }
    let mut unicode = minimal_state(1);
    unicode.transcript = vec![TranscriptEntry {
        id: "t".into(),
        role: TranscriptRole::Agent,
        text: "é".repeat(MAX_TRANSCRIPT_CHARS), // 2000 chars / 4000 bytes: must be accepted
        at_seq: 0,
    }];
    unicode.validate().unwrap();
    unicode.transcript[0].text = "é".repeat(MAX_TRANSCRIPT_CHARS + 1);
    assert_invalid_state(&unicode, "unicode transcript text over chars");

    // proposals: count, ids, duplicate ids, fields, affected ids
    let make_state_with_props = |n: usize| {
        let mut s = minimal_state(1);
        s.proposals = (0..n)
            .map(|i| make_proposal(&format!("p-{i}"), ProposalState::Pending))
            .collect();
        s
    };
    make_state_with_props(MAX_PROPOSALS).validate().unwrap();
    assert_invalid_state(&make_state_with_props(MAX_PROPOSALS + 1), "too many proposals");

    let proto_ids = ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf"];
    let mut s = minimal_state(1);
    s.proposals = proto_ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut p = make_proposal(id, ProposalState::Pending);
            p.agent = "a".repeat(MAX_AGENT_FIELD_CHARS);
            p.summary = "s".repeat(MAX_PROPOSAL_SUMMARY_CHARS);
            p.register_delta = "d".repeat(MAX_REGISTER_DELTA_CHARS);
            p.affected_ids = vec!["e".repeat(MAX_AFFECTED_ID_CHARS); MAX_AFFECTED_IDS];
            p.created_seq = i as u64;
            p
        })
        .collect();
    s.validate().unwrap();

    let mut dup = minimal_state(1);
    dup.proposals = vec![
        make_proposal("same", ProposalState::Pending),
        make_proposal("same", ProposalState::Pending),
    ];
    assert_invalid_state(&dup, "duplicate proposal id");

    for (label, p) in [
        ("empty proposal id", make_proposal("", ProposalState::Pending)),
        ("long proposal id", make_proposal(&"p".repeat(MAX_INTENT_ID_CHARS + 1), ProposalState::Pending)),
        ("control proposal id NUL", make_proposal("p\0x", ProposalState::Pending)),
        ("control proposal id newline", make_proposal("p\nx", ProposalState::Pending)),
        ("control proposal id ESC", make_proposal("p\u{1b}x", ProposalState::Pending)),
        ("long proposal agent", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.agent = "a".repeat(MAX_AGENT_FIELD_CHARS + 1);
            p
        }),
        ("long proposal summary", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.summary = "s".repeat(MAX_PROPOSAL_SUMMARY_CHARS + 1);
            p
        }),
        ("long register delta", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.register_delta = "d".repeat(MAX_REGISTER_DELTA_CHARS + 1);
            p
        }),
        ("too many affected ids", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.affected_ids = vec!["e".to_string(); MAX_AFFECTED_IDS + 1];
            p
        }),
        ("empty affected id", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.affected_ids = vec![String::new()];
            p
        }),
        ("long affected id", {
            let mut p = make_proposal("p", ProposalState::Pending);
            p.affected_ids = vec!["e".repeat(MAX_AFFECTED_ID_CHARS + 1)];
            p
        }),
    ] {
        let mut bad = minimal_state(1);
        bad.proposals = vec![p];
        assert_invalid_state(&bad, label);
    }
    let mut ok_id = minimal_state(1);
    ok_id.proposals = vec![make_proposal(&"p".repeat(MAX_INTENT_ID_CHARS), ProposalState::Accepted)];
    ok_id.validate().unwrap();

    // register sections: all five bounded identically (items <=32, item chars <=200).
    let sections: [fn(&mut RegisterState) -> &mut Vec<String>; 5] = [
        |r| &mut r.facts,
        |r| &mut r.derived,
        |r| &mut r.estimates,
        |r| &mut r.proposed,
        |r| &mut r.not_claimed,
    ];
    for (idx, pick) in sections.iter().enumerate() {
        let mut ok = minimal_state(1);
        *pick(&mut ok.register) = vec!["x".repeat(MAX_REGISTER_ITEM_CHARS); MAX_REGISTER_ITEMS];
        ok.validate().unwrap();
        let mut too_many = minimal_state(1);
        *pick(&mut too_many.register) = vec!["x".to_string(); MAX_REGISTER_ITEMS + 1];
        assert_invalid_state(&too_many, &format!("register section {idx} count"));
        let mut long_item = minimal_state(1);
        *pick(&mut long_item.register) = vec!["x".repeat(MAX_REGISTER_ITEM_CHARS + 1)];
        assert_invalid_state(&long_item, &format!("register section {idx} item"));
    }

    // errors counts 0..=1_000_000 inclusive.
    let mut ok_counts = minimal_state(1);
    ok_counts.errors = ErrorCounts {
        error: MAX_ERROR_COUNT,
        warn: MAX_ERROR_COUNT,
        info: MAX_ERROR_COUNT,
    };
    ok_counts.validate().unwrap();
    for field in 0..3 {
        let mut bad = minimal_state(1);
        bad.errors = match field {
            0 => ErrorCounts { error: MAX_ERROR_COUNT + 1, ..Default::default() },
            1 => ErrorCounts { warn: MAX_ERROR_COUNT + 1, ..Default::default() },
            _ => ErrorCounts { info: MAX_ERROR_COUNT + 1, ..Default::default() },
        };
        assert_invalid_state(&bad, &format!("errors count field {field}"));
    }

    // Envelope serialization: {type:"state", schema, seq, ...} flattened.
    let env = state_envelope_json(&minimal_state(42));
    let v: Value = serde_json::from_str(&env).unwrap();
    assert_eq!(v["type"], "state");
    assert_eq!(v["schema"], PHONE_SCHEMA);
    assert_eq!(v["seq"], 42);
    assert!(v.get("plan").is_some() && v.get("tts").is_some());
}

// ---------------------------------------------------------------------------
// C. Phone intent validation
// ---------------------------------------------------------------------------

fn parse_intent(v: &Value) -> Result<InterfaceInbound, RelayError> {
    parse_interface_message(&v.to_string())
}

#[test]
fn intent_parser_covers_all_types_invalid_matrix_and_seeded_fuzz() {
    let valid_intents = [
        (json!({"type":"prompt","text":"hello","context":{"selection":"e1","proposal_id":"p-1"}}), "prompt"),
        (json!({"type":"prompt","text":"hello"}), "prompt"),
        (json!({"type":"voice_start"}), "voice_start"),
        (json!({"type":"voice_stop"}), "voice_stop"),
        (json!({"type":"interrupt"}), "interrupt"),
        (json!({"type":"cancel_run"}), "cancel_run"),
        (json!({"type":"proposal_accept","id":"p-1"}), "proposal_accept"),
        (json!({"type":"proposal_reject","id":"__proto__"}), "proposal_reject"),
        (json!({"type":"proposal_edit","id":"constructor","text":"change"}), "proposal_edit"),
        (json!({"type":"proposal_edit","id":"p-1"}), "proposal_edit"),
        (json!({"type":"tab","name":"talk"}), "tab"),
        (json!({"type":"tab","name":"review"}), "tab"),
        (json!({"type":"tab","name":"camera"}), "tab"),
        (json!({"type":"tab","name":"view"}), "tab"),
        (json!({"type":"camera_start"}), "camera_start"),
        (json!({"type":"camera_stop"}), "camera_stop"),
        (json!({"type":"ping"}), "ping"),
    ];
    for (v, kind) in &valid_intents {
        match parse_intent(v).unwrap_or_else(|e| panic!("{v} should parse: {e}")) {
            InterfaceInbound::Intent(i) => {
                i.validate().unwrap();
                assert_eq!(i.kind(), *kind);
            }
            other => panic!("{v} parsed as {other:?}"),
        }
    }
    // Control messages are delegated to the relay control parser.
    for (v, is_stop) in [
        (json!({"type":"hello","device":"p"}), false),
        (json!({"type":"status"}), false),
        (json!({"type":"ack","seq":1}), false),
        (json!({"type":"error","code":"x","message":"y"}), false),
        (json!({"type":"stop"}), true),
    ] {
        match parse_intent(&v).unwrap() {
            InterfaceInbound::Control(c) => assert_eq!(matches!(c, ClientControl::Stop), is_stop),
            other => panic!("{v} parsed as {other:?}"),
        }
    }

    let long_text = "x".repeat(MAX_PROMPT_TEXT_CHARS + 1);
    let long_ctx = "c".repeat(MAX_CONTEXT_CHARS + 1);
    let long_id = "i".repeat(MAX_INTENT_ID_CHARS + 1);
    let long_json = "x".repeat(MAX_CONTROL_TEXT_BYTES + 1);

    // Semantic / wrong-type / shape errors from known intent types -> bad_intent.
    let bad_intent_cases: Vec<(String, Value)> = vec![
        ("empty prompt".into(), json!({"type":"prompt","text":""})),
        ("whitespace prompt".into(), json!({"type":"prompt","text":" \t\n "})),
        ("long prompt".into(), json!({"type":"prompt","text":long_text})),
        ("long context selection".into(), json!({"type":"prompt","text":"hi","context":{"selection":long_ctx}})),
        ("long context proposal id".into(), json!({"type":"prompt","text":"hi","context":{"proposal_id":long_ctx}})),
        ("prompt text wrong type".into(), json!({"type":"prompt","text":123})),
        ("prompt missing text".into(), json!({"type":"prompt"})),
        ("context wrong type".into(), json!({"type":"prompt","text":"hi","context":"e1"})),
        ("accept empty id".into(), json!({"type":"proposal_accept","id":""})),
        ("accept long id".into(), json!({"type":"proposal_accept","id":long_id})),
        ("accept control id".into(), json!({"type":"proposal_accept","id":"p\u{0007}"})),
        ("reject newline id".into(), json!({"type":"proposal_reject","id":"p\nx"})),
        ("accept id wrong type".into(), json!({"type":"proposal_accept","id":5})),
        ("accept missing id".into(), json!({"type":"proposal_accept"})),
        ("edit control id".into(), json!({"type":"proposal_edit","id":"p\0x"})),
        ("edit long text".into(), json!({"type":"proposal_edit","id":"p-1","text":long_text})),
        ("edit text wrong type".into(), json!({"type":"proposal_edit","id":"p-1","text":7})),
        ("tab unknown".into(), json!({"type":"tab","name":"settings"})),
        ("tab uppercase".into(), json!({"type":"tab","name":"Talk"})),
        ("tab empty".into(), json!({"type":"tab","name":""})),
        ("tab wrong type".into(), json!({"type":"tab","name":1})),
    ];
    for (label, v) in &bad_intent_cases {
        let e = parse_intent(v).unwrap_err();
        assert_eq!(e.code(), "bad_intent", "{label}: {v} -> {e:?}");
    }
    // Unknown extra fields never panic; each outcome is either valid or typed.
    match parse_intent(&json!({"type":"voice_start","x":1})) {
        Ok(InterfaceInbound::Intent(intent)) => intent.validate().unwrap(),
        Ok(other) => panic!("unexpected parse: {other:?}"),
        Err(e) => assert_eq!(e.code(), "bad_intent"),
    }

    // Structural / text-level errors -> bad_control.
    for (label, text) in [
        ("empty", String::new()),
        ("malformed", "{not json".to_string()),
        ("array", "[]".to_string()),
        ("missing type", "{\"text\":\"hi\"}".to_string()),
        ("non-string type", "{\"type\":1}".to_string()),
        ("unknown type", "{\"type\":\"frobnicate\"}".to_string()),
        ("oversize text", format!("{{\"type\":\"prompt\",\"text\":\"{}\"}}", long_json)),
    ] {
        let e = parse_interface_message(&text).unwrap_err();
        assert_eq!(e.code(), "bad_control", "{label}");
        assert!(!e.to_string().is_empty());
    }

    // Seeded fuzz: random valid-shaped JSON mutations never panic; Ok intents always validate.
    let mut rng = Lcg::new(0x1a7e_0002_2027_0101);
    let tabs = ["talk", "review", "camera", "view", "Talk", "nope", ""];
    let types = [
        "prompt",
        "voice_start",
        "voice_stop",
        "interrupt",
        "cancel_run",
        "proposal_accept",
        "proposal_reject",
        "proposal_edit",
        "tab",
        "camera_start",
        "camera_stop",
        "ping",
        "hello",
        "status",
        "stop",
        "unknown",
    ];
    for i in 0..600 {
        let case = rng.below(5);
        let text = match case {
            0 => {
                let n = rng.below(80) as usize;
                String::from_utf8_lossy(&(0..n).map(|_| rng.byte()).collect::<Vec<u8>>()).into_owned()
            }
            1 => {
                let ty = types[rng.below(types.len() as u32) as usize];
                let len = rng.below(30) as usize;
                let text: String = (0..len)
                    .map(|_| {
                        let choices = ['a', ' ', '\t', '\u{0007}', 'é', '0'];
                        choices[rng.below(choices.len() as u32) as usize]
                    })
                    .collect();
                if ty == "tab" {
                    json!({"type":"tab","name": tabs[rng.below(tabs.len() as u32) as usize]}).to_string()
                } else {
                    json!({"type":ty, "text": text, "id": text, "name": text}).to_string()
                }
            }
            2 => {
                let idlen = rng.below(140) as usize;
                let mut id: String = (0..idlen).map(|_| 'p').collect();
                if rng.below(2) == 0 && idlen > 0 {
                    let pos = rng.below(idlen as u32) as usize;
                    id.replace_range(pos..=pos, "\u{0001}");
                }
                let ty = if rng.below(2) == 0 { "proposal_accept" } else { "proposal_edit" };
                json!({"type":ty,"id":id,"text": if rng.below(2)==0 { Some("x") } else { None }}).to_string()
            }
            3 => {
                let tlen = rng.below(4100) as usize;
                let text: String = core::iter::repeat('x').take(tlen).collect();
                json!({"type":"prompt","text":text,"context":{"selection": if rng.below(2)==0 { Some(text) } else { None }}}).to_string()
            }
            _ => {
                let ty = types[rng.below(types.len() as u32) as usize];
                json!({"type": ty, "seq": rng.next_u32()}).to_string()
            }
        };
        match parse_interface_message(&text) {
            Ok(InterfaceInbound::Intent(intent)) => intent
                .validate()
                .unwrap_or_else(|e| panic!("iteration {i}: parsed intent must validate: {e}")),
            Ok(InterfaceInbound::Control(_)) => {}
            Err(e) => {
                assert!(
                    matches!(e.code(), "bad_control" | "bad_intent"),
                    "iteration {i}: unexpected error code {} for text {text:?}",
                    e.code()
                );
                assert!(!e.to_string().is_empty());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// D. Queue bounds, seq monotonicity, proposal idempotency
// ---------------------------------------------------------------------------

#[test]
fn event_queue_and_proposal_idempotency_seeded_property_matches_reference_model() {
    let state = bare_state();
    let mut rng = Lcg::new(0x5eed_1001_2027);

    #[derive(Clone, Debug)]
    struct ModelEvent {
        seq: u64,
        kind: String,
        id: Option<String>,
        text: Option<String>,
        name: Option<String>,
    }

    let mut events: VecDeque<ModelEvent> = VecDeque::new();
    let mut next_seq = 1u64;
    let mut decided: HashMap<String, ()> = HashMap::new();
    let mut order: VecDeque<String> = VecDeque::new();
    let mut duplicates = 0u64;
    let mut queued_total = 0u64;
    let mut evictions = 0u64;
    let mut max_decided = 0usize;

    let mut ids: Vec<String> = (0..530).map(|i| format!("p-{i}")).collect();
    ids.extend(
        ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf"]
            .iter()
            .map(|s| s.to_string()),
    );

    let push_event = |events: &mut VecDeque<ModelEvent>, seq: u64, intent: &PhoneIntent| {
        if events.len() >= MAX_INTERFACE_EVENTS {
            events.pop_front();
        }
        let (id, text, name) = match intent {
            PhoneIntent::Prompt { text, .. } => (None, Some(text.clone()), None),
            PhoneIntent::ProposalEdit { id, text } => {
                (Some(id.clone()), text.clone().filter(|t| !t.is_empty()), None)
            }
            PhoneIntent::ProposalAccept { id } | PhoneIntent::ProposalReject { id } => {
                (Some(id.clone()), None, None)
            }
            PhoneIntent::Tab { name } => (None, None, Some(name.clone())),
            _ => (None, None, None),
        };
        events.push_back(ModelEvent {
            seq,
            kind: intent.kind().to_string(),
            id,
            text,
            name,
        });
    };

    let mut state_seq = 0u64;
    let mut sweep: usize = 0;
    for step in 0..1200u64 {
        // Occasional desktop-published state with a proposal decision (no phone event).
        if step % 47 == 46 {
            state_seq += 1;
            let id = ids[(rng.below(ids.len() as u32)) as usize].clone();
            let pstate = match rng.below(4) {
                0 => ProposalState::Pending,
                1 => ProposalState::Accepted,
                2 => ProposalState::Rejected,
                _ => ProposalState::Pending,
            };
            let mut st = minimal_state(state_seq);
            st.proposals = vec![make_proposal(&id, pstate)];
            state.publish_interface_state(st, step).unwrap();
            if pstate != ProposalState::Pending && !decided.contains_key(&id) {
                decided.insert(id.clone(), ());
                order.push_back(id.clone());
                while order.len() > MAX_DECIDED_PROPOSALS {
                    let old = order.pop_front().unwrap();
                    decided.remove(&old);
                    evictions += 1;
                }
                max_decided = max_decided.max(decided.len());
            }
        }

        if rng.below(4) == 0 {
            // Non-proposal intent.
            let intent = match rng.below(7) {
                0 => PhoneIntent::Prompt {
                    text: format!("message {step}"),
                    context: if rng.below(2) == 0 {
                        Some(PromptContext { selection: Some("e1".into()), proposal_id: None })
                    } else {
                        None
                    },
                },
                1 => PhoneIntent::Tab { name: ["talk", "review", "camera", "view"][rng.below(4) as usize].into() },
                2 => PhoneIntent::VoiceStart,
                3 => PhoneIntent::VoiceStop,
                4 => PhoneIntent::CameraStart,
                5 => PhoneIntent::CameraStop,
                _ => PhoneIntent::CancelRun,
            };
            let ack = state
                .submit_interface_intent("dev-1", "phone-a", &intent, step * 10)
                .unwrap();
            assert_eq!(ack, IntentAck::Queued { seq: next_seq, kind: intent.kind() });
            push_event(&mut events, next_seq, &intent);
            next_seq += 1;
            queued_total += 1;
        } else {
            // Proposal action. The deterministic sweep cursor covers every id so the
            // 512-entry decision bound evicts; hot ids add seeded duplicate pressure.
            let idx = if rng.below(3) == 0 {
                rng.below(24) as usize
            } else {
                let i = (sweep * 7) % ids.len();
                sweep += 1;
                i
            };
            let id = ids[idx].clone();
            let intent = match rng.below(3) {
                0 => PhoneIntent::ProposalAccept { id: id.clone() },
                1 => PhoneIntent::ProposalReject { id: id.clone() },
                _ => PhoneIntent::ProposalEdit {
                    id: id.clone(),
                    text: if rng.below(2) == 0 { Some("change".into()) } else { None },
                },
            };
            let kind = intent.kind();
            let ack = state
                .submit_interface_intent("dev-1", "phone-a", &intent, step * 10 + 5)
                .unwrap();
            if decided.contains_key(&id) {
                assert_eq!(
                    ack,
                    IntentAck::AlreadyDecided { kind, id: id.clone() },
                    "step {step}: duplicate decision for {id}"
                );
                duplicates += 1;
            } else {
                assert_eq!(ack, IntentAck::Queued { seq: next_seq, kind });
                decided.insert(id.clone(), ());
                order.push_back(id.clone());
                while order.len() > MAX_DECIDED_PROPOSALS {
                    let old = order.pop_front().unwrap();
                    decided.remove(&old);
                    evictions += 1;
                }
                max_decided = max_decided.max(decided.len());
                push_event(&mut events, next_seq, &intent);
                next_seq += 1;
                queued_total += 1;
            }
        }

        let st = state.interface_status();
        assert_eq!(st.last_intent_seq, next_seq - 1, "step {step}");
        assert_eq!(st.queued_events, events.len(), "step {step}");
        assert_eq!(st.oldest_event_seq, events.front().map(|e| e.seq), "step {step}");
        assert_eq!(st.decided_proposals, decided.len(), "step {step}");
        assert_eq!(st.duplicates_rejected, duplicates, "step {step}");

        if step % 13 == 0 {
            let last = next_seq - 1;
            let after = if last == 0 {
                0
            } else {
                let choice = rng.below(5);
                match choice {
                    0 => 0,
                    1 => last,
                    2 => last + 1,
                    3 => last + 1000,
                    _ => rng.below(last as u32 + 3) as u64,
                }
            };
            let limit = rng.below((MAX_INTERFACE_EVENTS as u32) + 5) as usize;
            let expected: Vec<(u64, &str, Option<&str>, Option<&str>, Option<&str>)> = events
                .iter()
                .filter(|e| e.seq > after)
                .take(limit)
                .map(|e| {
                    (
                        e.seq,
                        e.kind.as_str(),
                        e.id.as_deref(),
                        e.text.as_deref(),
                        e.name.as_deref(),
                    )
                })
                .collect();
            let got = state.interface_events_after(after, limit);
            let got_tuples: Vec<(u64, &str, Option<&str>, Option<&str>, Option<&str>)> = got
                .iter()
                .map(|e| {
                    (
                        e.seq,
                        e.kind.as_str(),
                        e.id.as_deref(),
                        e.text.as_deref(),
                        e.name.as_deref(),
                    )
                })
                .collect();
            assert_eq!(got_tuples, expected, "step {step}: after={after} limit={limit}");
        }
    }

    // Coverage: the sweep must have exercised the event ring, duplicates and the 512 cap.
    assert_eq!(events.len(), MAX_INTERFACE_EVENTS);
    assert!(queued_total > 400, "queued {queued_total}");
    assert!(duplicates > 50, "duplicates {duplicates}");
    assert_eq!(max_decided, MAX_DECIDED_PROPOSALS);
    assert!(evictions > 0, "decision FIFO must evict oldest entries");
    assert_eq!(state.interface_status().decided_proposals, MAX_DECIDED_PROPOSALS);
    let remaining = state.interface_events_after(0, usize::MAX);
    assert_eq!(remaining.len(), MAX_INTERFACE_EVENTS);
    let seqs: Vec<u64> = remaining.iter().map(|e| e.seq).collect();
    let mut sorted = seqs.clone();
    sorted.sort_unstable();
    assert_eq!(seqs, sorted, "events must be ordered by seq");
    assert_eq!(seqs.last().copied(), Some(next_seq - 1));
    assert_eq!(seqs[0], next_seq - MAX_INTERFACE_EVENTS as u64);
    assert!(state.interface_events_after(next_seq - 1, 10).is_empty());
    assert!(state.interface_events_after(0, 0).is_empty());
}

#[test]
fn proposal_idempotency_first_wins_desktop_decisions_prototype_ids_and_bounds() {
    let state = bare_state();

    // First phone action wins; any other proposal action from any device is already_decided.
    let first = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "p-1".into() },
            10,
        )
        .unwrap();
    assert_eq!(first, IntentAck::Queued { seq: 1, kind: "proposal_accept" });
    for intent in [
        PhoneIntent::ProposalAccept { id: "p-1".into() },
        PhoneIntent::ProposalReject { id: "p-1".into() },
        PhoneIntent::ProposalEdit { id: "p-1".into(), text: Some("x".into()) },
    ] {
        let ack = state
            .submit_interface_intent("dev-2", "phone-b", &intent, 11)
            .unwrap();
        assert_eq!(
            ack,
            IntentAck::AlreadyDecided { kind: intent.kind(), id: "p-1".into() }
        );
    }
    let events = state.interface_events_after(0, 10);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].id.as_deref(), Some("p-1"));
    assert_eq!(events[0].kind, "proposal_accept");
    assert_eq!(state.interface_status().duplicates_rejected, 3);

    // Desktop-published decisions (accepted/rejected) block phone actions and are not requeued.
    let mut st = minimal_state(1);
    st.proposals = vec![
        make_proposal("p-1", ProposalState::Accepted),
        make_proposal("p-2", ProposalState::Pending),
        make_proposal("p-3", ProposalState::Rejected),
    ];
    let out = state.publish_interface_state(st, 100).unwrap();
    assert!(!out.duplicate);
    // Only p-1/p-3 terminal states were recorded; pending p-2 stays open and the
    // phone's first decision for p-1 is not overwritten by the desktop state.
    let status = state.interface_status();
    assert_eq!(status.decided_proposals, 2); // p-1 (phone accept) + p-3 (desktop rejected)
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalReject { id: "p-1".into() },
            110,
        )
        .unwrap();
    assert_eq!(
        ack,
        IntentAck::AlreadyDecided { kind: "proposal_reject", id: "p-1".into() }
    );
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "p-3".into() },
            111,
        )
        .unwrap();
    assert_eq!(
        ack,
        IntentAck::AlreadyDecided { kind: "proposal_accept", id: "p-3".into() }
    );
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalEdit {
                id: "p-2".into(),
                text: Some("edit".into()),
            },
            112,
        )
        .unwrap();
    assert_eq!(ack, IntentAck::Queued { seq: 2, kind: "proposal_edit" });

    // Republishing pending does not clear decisions; terminal republish keeps decisions.
    let mut st2 = minimal_state(2);
    st2.proposals = vec![
        make_proposal("p-1", ProposalState::Pending),
        make_proposal("p-2", ProposalState::Pending),
        make_proposal("p-3", ProposalState::Pending),
    ];
    state.publish_interface_state(st2, 120).unwrap();
    for id in ["p-1", "p-2", "p-3"] {
        let ack = state
            .submit_interface_intent(
                "dev-2",
                "phone-b",
                &PhoneIntent::ProposalAccept { id: id.into() },
                121,
            )
            .unwrap();
        assert_eq!(
            ack,
            IntentAck::AlreadyDecided { kind: "proposal_accept", id: id.into() },
            "pending republish must not clear decision for {id}"
        );
    }
    let events = state.interface_events_after(0, 10);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].id.as_deref(), Some("p-2"));

    // Prototype-like ids are ordinary opaque Map/HashMap keys.
    let mut seq = 3u64;
    for id in ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf"] {
        let ack = state
            .submit_interface_intent(
                "dev-1",
                "phone-a",
                &PhoneIntent::ProposalAccept { id: id.into() },
                200,
            )
            .unwrap();
        assert_eq!(ack, IntentAck::Queued { seq, kind: "proposal_accept" }, "id {id}");
        seq += 1;
        let dup = state
            .submit_interface_intent(
                "dev-2",
                "phone-b",
                &PhoneIntent::ProposalReject { id: id.into() },
                201,
            )
            .unwrap();
        assert_eq!(
            dup,
            IntentAck::AlreadyDecided { kind: "proposal_reject", id: id.into() },
            "id {id}"
        );
    }
    let ids_in_events: Vec<String> = state
        .interface_events_after(0, 100)
        .into_iter()
        .filter_map(|e| e.id)
        .collect();
    assert!(ids_in_events.iter().any(|id| id == "__proto__"));
    assert!(ids_in_events.iter().any(|id| id == "constructor"));

    // Control characters in ids are refused typed, not recorded or queued.
    for bad in ["", "p\u{0000}", "p\u{0007}", "p\nq", "p\u{001b}"] {
        let e = state
            .submit_interface_intent(
                "dev-1",
                "phone-a",
                &PhoneIntent::ProposalAccept { id: bad.into() },
                300,
            )
            .unwrap_err();
        assert_eq!(e.code(), "bad_intent", "id {bad:?}");
    }
    let before = state.interface_status();
    assert_eq!(before.decided_proposals, 9); // p-1,p-2,p-3 + 6 prototype-like ids
    assert_eq!(before.last_intent_seq, seq - 1);

    // Ping is answered directly and never queued through submit_interface_intent.
    let e = state
        .submit_interface_intent("dev-1", "phone-a", &PhoneIntent::Ping, 400)
        .unwrap_err();
    assert_eq!(e.code(), "bad_intent");
    assert_eq!(state.interface_status().last_intent_seq, seq - 1);

    // Bounded 512-entry FIFO: deciding 520 new ids evicts the oldest entries in order.
    let mut next = seq;
    for i in 0..520 {
        let id = format!("bound-{i}");
        let ack = state
            .submit_interface_intent(
                "dev-1",
                "phone-a",
                &PhoneIntent::ProposalAccept { id: id.clone() },
                500 + i,
            )
            .unwrap();
        assert_eq!(ack, IntentAck::Queued { seq: next, kind: "proposal_accept" });
        next += 1;
    }
    let status = state.interface_status();
    assert_eq!(status.decided_proposals, MAX_DECIDED_PROPOSALS);
    // 9 earlier + 520 new = 529 insertions -> 17 evicted: older ids and bound-0..7.
    // bound-8 is the oldest retained entry and bound-519 is the newest.
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "bound-8".into() },
            2000,
        )
        .unwrap();
    assert_eq!(
        ack,
        IntentAck::AlreadyDecided { kind: "proposal_accept", id: "bound-8".into() }
    );
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "bound-519".into() },
            2001,
        )
        .unwrap();
    assert_eq!(
        ack,
        IntentAck::AlreadyDecided { kind: "proposal_accept", id: "bound-519".into() }
    );
    // Evicted ids can be decided again (each new decision evicts the next oldest).
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "bound-0".into() },
            2002,
        )
        .unwrap();
    assert_eq!(ack, IntentAck::Queued { seq: next, kind: "proposal_accept" });
    next += 1;
    assert_eq!(state.interface_status().decided_proposals, MAX_DECIDED_PROPOSALS);
    let ack = state
        .submit_interface_intent(
            "dev-1",
            "phone-a",
            &PhoneIntent::ProposalAccept { id: "bound-9".into() },
            2003,
        )
        .unwrap();
    assert_eq!(
        ack,
        IntentAck::AlreadyDecided { kind: "proposal_accept", id: "bound-9".into() },
        "bound-9 is still retained after bound-8 was evicted by bound-0"
    );
    assert_eq!(state.interface_status().last_intent_seq, next - 1);
}

// ---------------------------------------------------------------------------
// E. TTS budgets, epochs, stop priority
// ---------------------------------------------------------------------------

fn register_interface_sink(
    state: &RelayState,
    name: &str,
) -> (String, tokio::sync::mpsc::Receiver<InterfaceOut>, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let id = state
        .registry_lock()
        .unwrap()
        .register(name, Role::Interface, "127.0.0.1:1", 1, Instant::now())
        .unwrap();
    let (rx, queued) = state.interface_out_register(&id);
    assert_eq!(queued.load(Ordering::Acquire), 0);
    (id, rx, queued)
}

#[test]
fn tts_stop_watch_is_delivered_under_full_queue_and_new_speech_advances_epoch() {
    let state = bare_state();
    let (id0, mut rx0, _q0) = register_interface_sink(&state, "tts-phone-0");
    let (id1, _rx1, _q1) = register_interface_sink(&state, "tts-phone-1");
    let mut stop_rx = state.subscribe_tts_stop();
    assert!(!stop_rx.has_changed().unwrap());

    let payload_size = 16 * 1024usize; // even PCM16 payload
    let chunk = |seed: usize| TtsChunkInput {
        codec: TtsCodec::Pcm16,
        sample_rate: 16_000,
        timestamp_us: Some(seed as u64),
        payload: vec![(seed & 0xff) as u8; payload_size],
    };

    // Push 8 chunks at a time until the 64-slot per-phone audio queues overflow.
    let mut total_chunks = 0u64;
    let mut dropped = 0u64;
    let mut epoch = 0u64;
    let mut saw_full = false;
    for req in 0..60usize {
        let chunks: Vec<TtsChunkInput> = (0..8).map(|j| chunk(req * 8 + j)).collect();
        let out = state.interface_say(chunks, 1_000 + req as u64).unwrap();
        if req == 0 {
            epoch = out.epoch;
            assert_eq!(epoch, 1);
        } else {
            assert_eq!(out.epoch, epoch, "active speech keeps its epoch");
        }
        assert_eq!(out.phones, 2);
        assert_eq!(out.chunks, 8);
        assert_eq!(out.queued + out.dropped, 16, "every per-phone enqueue counted");
        let expected_seqs: Vec<u32> = (total_chunks as u32 + 1..=total_chunks as u32 + 8).collect();
        assert_eq!(out.seqs, expected_seqs);
        total_chunks += 8;
        dropped += out.dropped as u64;
        if out.dropped > 0 {
            saw_full = true;
            break;
        }
    }
    assert!(saw_full, "sustained say traffic must fill the 64-slot audio queues");
    assert!(dropped > 0);

    let status = state.interface_status();
    assert!(status.tts.speaking);
    assert_eq!(status.tts.epoch, epoch);
    assert_eq!(status.tts.chunks_sent, total_chunks);
    assert_eq!(status.tts.dropped, dropped);
    assert_eq!(status.tts.last_seq, total_chunks as u32);
    assert!(status.tts.queued_bytes_total > 0);
    assert!(status.tts.queued_bytes_total <= MAX_TTS_QUEUED_BYTES_TOTAL);
    let sum: usize = status.phones.iter().map(|p| p.tts_queued_bytes).sum();
    assert_eq!(sum, status.tts.queued_bytes_total);
    for p in &status.phones {
        assert!(p.tts_queued_bytes <= MAX_TTS_QUEUED_BYTES_PER_PHONE);
    }

    // Stop must be observable through the watch even though both audio queues are full.
    let delivered = state.interface_tts_stop("interrupt");
    assert_eq!(delivered, 2);
    assert!(stop_rx.has_changed().unwrap());
    let signal = stop_rx.borrow_and_update().clone().expect("stop signal");
    assert_eq!(signal.epoch, epoch);
    assert_eq!(signal.reason, "interrupt");
    assert!(!stop_rx.has_changed().unwrap());
    assert!(!state.interface_status().tts.speaking);

    // Stopped queues are not silently wiped from the accounting before the task drains them.
    assert!(state.interface_status().tts.queued_bytes_total > 0);

    // A new say after stop starts a fresh epoch and continues the SCV1 seq.
    let out2 = state
        .interface_say(
            vec![TtsChunkInput {
                codec: TtsCodec::Pcm16,
                sample_rate: 16_000,
                timestamp_us: None,
                payload: vec![7u8; 320],
            }],
            9_999,
        )
        .unwrap();
    assert_eq!(out2.epoch, epoch + 1);
    assert_eq!(out2.seqs, vec![total_chunks as u32 + 1]);
    assert_eq!(out2.chunks, 1);
    assert_eq!(out2.phones, 2);
    assert_eq!(out2.queued + out2.dropped, 2, "full queues drop the new epoch audio");
    let status2 = state.interface_status();
    assert!(status2.tts.speaking);
    assert_eq!(status2.tts.epoch, epoch + 1);

    // The frames still sitting in the queue carry the old epoch and stay bounded/valid SCV1.
    match rx0.try_recv().expect("queued old-epoch frame") {
        InterfaceOut::Tts { epoch: frame_epoch, bytes } => {
            assert_eq!(frame_epoch, epoch);
            let decoded = decode_scv1(&bytes).expect("queued frame is valid SCV1");
            assert_eq!(decoded.header.seq, 1);
            assert_eq!(decoded.payload.len(), payload_size);
            assert_eq!(bytes.len(), SCV1_HEADER_LEN + payload_size);
        }
    }

    // Unregistering phones releases all queued bytes from the aggregate budget.
    state.interface_out_unregister(&id0);
    state.interface_out_unregister(&id1);
    assert_eq!(state.interface_phone_count(), 0);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);

    // Stop signals continue to advance/coalesce on the watch with the current epoch.
    let _ = state.interface_tts_stop("stopped");
    assert!(stop_rx.has_changed().unwrap());
    let s2 = stop_rx.borrow_and_update().clone().expect("second stop signal");
    assert_eq!(s2.epoch, epoch + 1);
    assert_eq!(s2.reason, "stopped");
}

#[test]
fn tts_aggregate_budget_bounds_five_phone_queues() {
    let state = bare_state();
    let mut ids = Vec::new();
    let mut _rxs = Vec::new();
    for i in 0..5 {
        let (id, rx, _q) = register_interface_sink(&state, &format!("agg-{i}"));
        ids.push(id);
        _rxs.push(rx);
    }
    // 450_000-byte PCM16 chunks (even); 4 chunks = 1.8 MB payload <= 2 MiB request cap.
    let chunks: Vec<TtsChunkInput> = (0..4)
        .map(|i| TtsChunkInput {
            codec: TtsCodec::Pcm16,
            sample_rate: 16_000,
            timestamp_us: Some(i as u64),
            payload: vec![(i as u8).wrapping_add(1); 450_000],
        })
        .collect();
    let out = state.interface_say(chunks, 1).unwrap();
    assert_eq!(out.phones, 5);
    assert_eq!(out.chunks, 4);
    assert_eq!(out.queued + out.dropped, 20);
    // 18 frames fit the 8 MiB aggregate budget (4 per phone fits 2 MiB/phone); 2 drop.
    assert_eq!(out.queued, 18, "aggregate budget allows 18 x 450_025 bytes");
    assert_eq!(out.dropped, 2);
    let frame_len = SCV1_HEADER_LEN + 450_000;
    let st = state.interface_status();
    assert_eq!(st.tts.dropped, 2);
    assert_eq!(st.tts.queued_bytes_total, 18 * frame_len);
    assert!(st.tts.queued_bytes_total <= MAX_TTS_QUEUED_BYTES_TOTAL);
    let sum: usize = st.phones.iter().map(|p| p.tts_queued_bytes).sum();
    assert_eq!(sum, st.tts.queued_bytes_total);
    // Three phones got a 4th frame from the final chunk, two phones stopped at 3 frames.
    let four = st.phones.iter().filter(|p| p.tts_queued_bytes == 4 * frame_len).count();
    let three = st.phones.iter().filter(|p| p.tts_queued_bytes == 3 * frame_len).count();
    assert_eq!((four, three), (3, 2), "per-phone distribution: {:?}", st.phones);
    for p in &st.phones {
        assert!(p.tts_queued_bytes <= MAX_TTS_QUEUED_BYTES_PER_PHONE);
    }

    // A second burst while the aggregate budget is nearly exhausted drops every attempt.
    let chunks2: Vec<TtsChunkInput> = (0..4)
        .map(|i| TtsChunkInput {
            codec: TtsCodec::Pcm16,
            sample_rate: 16_000,
            timestamp_us: Some(i as u64),
            payload: vec![9u8; 450_000],
        })
        .collect();
    let out2 = state.interface_say(chunks2, 2).unwrap();
    assert_eq!(out2.phones, 5);
    assert_eq!(out2.queued, 0);
    assert_eq!(out2.dropped, 20);
    assert_eq!(out2.seqs.len(), 4);
    let st2 = state.interface_status();
    assert_eq!(st2.tts.dropped, 22);
    assert_eq!(st2.tts.queued_bytes_total, 18 * frame_len);

    // Unregistering all phones releases every queued byte from the aggregate counter.
    for id in &ids {
        state.interface_out_unregister(id);
    }
    assert_eq!(state.interface_phone_count(), 0);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
}

#[test]
fn tts_state_false_stops_and_stale_or_invalid_states_do_not() {
    let state = bare_state();
    let (id, _rx, _q) = register_interface_sink(&state, "state-tts");
    let mut stop_rx = state.subscribe_tts_stop();
    let pcm = |n: usize| TtsChunkInput {
        codec: TtsCodec::Pcm16,
        sample_rate: 16_000,
        timestamp_us: None,
        payload: vec![3u8; n],
    };

    let out = state.interface_say(vec![pcm(64), pcm(64)], 1).unwrap();
    assert_eq!(out.epoch, 1);
    assert!(state.interface_status().tts.speaking);

    // speaking:true snapshot does not stop; stale seq speaking:false is refused without side effects.
    let mut s1 = minimal_state(1);
    s1.tts.speaking = true;
    state.publish_interface_state(s1, 10).unwrap();
    assert!(!stop_rx.has_changed().unwrap());

    let mut stale = minimal_state(0);
    stale.tts.speaking = false;
    let e = state.publish_interface_state(stale, 11).unwrap_err();
    assert!(matches!(e, RelayError::StaleState { got: 0, last: 1 }));
    assert_eq!(e.code(), "stale_seq");
    assert!(!stop_rx.has_changed().unwrap());
    assert!(state.interface_status().tts.speaking);

    // Invalid state is refused before any TTS side effect.
    let mut invalid = minimal_state(2);
    invalid.schema = "nope".into();
    invalid.tts.speaking = false;
    assert_eq!(state.publish_interface_state(invalid, 12).unwrap_err().code(), "invalid_state");
    assert!(!stop_rx.has_changed().unwrap());
    assert!(state.interface_status().tts.speaking);

    // speaking:false snapshot stops via the watch with reason "state".
    let mut s2 = minimal_state(2);
    s2.tts.speaking = false;
    state.publish_interface_state(s2, 13).unwrap();
    assert!(stop_rx.has_changed().unwrap());
    let sig = stop_rx.borrow_and_update().clone().unwrap();
    assert_eq!(sig.epoch, 1);
    assert_eq!(sig.reason, "state");
    assert!(!state.interface_status().tts.speaking);
    assert!(!stop_rx.has_changed().unwrap());

    // A second false snapshot does not emit another stop.
    let mut s3 = minimal_state(3);
    s3.tts.speaking = false;
    state.publish_interface_state(s3, 14).unwrap();
    assert!(!stop_rx.has_changed().unwrap());

    // New speech after stop gets epoch 2; true state does not start/stop it; false stops it.
    let out = state.interface_say(vec![pcm(64)], 20).unwrap();
    assert_eq!(out.epoch, 2);
    let mut s4 = minimal_state(4);
    s4.tts.speaking = true;
    state.publish_interface_state(s4, 21).unwrap();
    assert!(!stop_rx.has_changed().unwrap());
    let mut s5 = minimal_state(5);
    s5.tts.speaking = false;
    state.publish_interface_state(s5, 22).unwrap();
    assert!(stop_rx.has_changed().unwrap());
    let sig2 = stop_rx.borrow_and_update().clone().unwrap();
    assert_eq!(sig2.epoch, 2);
    assert_eq!(sig2.reason, "state");

    // Direct stop helper reasons are preserved.
    let out = state.interface_say(vec![pcm(64)], 30).unwrap();
    assert_eq!(out.epoch, 3);
    let _ = state.interface_tts_stop("cancel_run");
    let sig3 = stop_rx.borrow_and_update().clone().unwrap();
    assert_eq!(sig3.epoch, 3);
    assert_eq!(sig3.reason, "cancel_run");

    state.interface_out_unregister(&id);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
}

#[test]
fn tts_say_request_validation_and_parse_contract() {
    let state = bare_state();
    let pcm = |len: usize| TtsChunkInput {
        codec: TtsCodec::Pcm16,
        sample_rate: 16_000,
        timestamp_us: None,
        payload: vec![1u8; len],
    };

    // Request-level validation (state.interface_say).
    assert_eq!(state.interface_say(vec![], 0).unwrap_err().code(), "invalid_tts");
    let nine: Vec<TtsChunkInput> = (0..MAX_TTS_CHUNKS_PER_REQUEST + 1).map(|_| pcm(2)).collect();
    assert_eq!(state.interface_say(nine, 0).unwrap_err().code(), "invalid_tts");
    assert_eq!(
        state
            .interface_say(
                vec![TtsChunkInput {
                    codec: TtsCodec::Pcm16,
                    sample_rate: 16_000,
                    timestamp_us: None,
                    payload: vec![0u8; MAX_TTS_BYTES + 2],
                }],
                0
            )
            .unwrap_err()
            .code(),
        "tts_too_large"
    );
    assert_eq!(
        state
            .interface_say(
                vec![TtsChunkInput {
                    codec: TtsCodec::Pcm16,
                    sample_rate: 16_000,
                    timestamp_us: None,
                    payload: vec![0u8; 0],
                }],
                0
            )
            .unwrap_err()
            .code(),
        "invalid_tts"
    );
    assert_eq!(
        state
            .interface_say(
                vec![TtsChunkInput {
                    codec: TtsCodec::Pcm16,
                    sample_rate: 16_000,
                    timestamp_us: None,
                    payload: vec![0u8; 3],
                }],
                0
            )
            .unwrap_err()
            .code(),
        "invalid_tts"
    );
    for rate in [0u32, MIN_TTS_SAMPLE_RATE - 1, MAX_TTS_SAMPLE_RATE + 1, u32::MAX] {
        let e = state
            .interface_say(
                vec![TtsChunkInput {
                    codec: TtsCodec::Pcm16,
                    sample_rate: rate,
                    timestamp_us: None,
                    payload: vec![0u8; 2],
                }],
                0,
            )
            .unwrap_err();
        assert_eq!(e.code(), "invalid_sample_rate", "rate {rate}");
    }
    // >2 MiB total across otherwise-valid chunks.
    let big_chunks: Vec<TtsChunkInput> = (0..3)
        .map(|_| TtsChunkInput {
            codec: TtsCodec::Opus,
            sample_rate: 48_000,
            timestamp_us: None,
            payload: vec![0u8; 700_000],
        })
        .collect();
    assert_eq!(state.interface_say(big_chunks, 0).unwrap_err().code(), "tts_too_large");

    // Valid request with no connected phone: accepted and seq-assigned, live-only (no
    // enqueue attempted, so neither queued nor dropped counters move; existing contract).
    let out = state.interface_say(vec![pcm(2), pcm(4)], 42).unwrap();
    assert_eq!(out.phones, 0);
    assert_eq!(out.chunks, 2);
    assert_eq!(out.queued, 0);
    assert_eq!(out.dropped, 0);
    assert_eq!(out.seqs, vec![1, 2]);
    assert_eq!(out.epoch, 1);
    assert!(out.speaking);
    let status = state.interface_status();
    assert_eq!(status.tts.chunks_sent, 2);
    assert_eq!(status.tts.dropped, 0);
    assert_eq!(status.tts.last_seq, 2);
    assert!(status.tts.speaking);
    assert_eq!(status.tts.queued_bytes_total, 0);

    // parse_say_request: raw binary + query params.
    let mut q = HashMap::new();
    let raw_body = vec![1u8, 2, 3, 4];
    let chunks = parse_say_request(Some("application/octet-stream"), &q, &raw_body).unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].codec, TtsCodec::Pcm16);
    assert_eq!(chunks[0].sample_rate, 16_000);
    assert_eq!(chunks[0].timestamp_us, None);
    assert_eq!(chunks[0].payload, raw_body);

    q.insert("codec".into(), "opus".into());
    q.insert("sample_rate".into(), "48000".into());
    q.insert("timestamp_us".into(), "1234".into());
    let chunks = parse_say_request(Some("application/octet-stream"), &q, &[9, 8, 7]).unwrap();
    assert_eq!(chunks[0].codec, TtsCodec::Opus);
    assert_eq!(chunks[0].sample_rate, 48_000);
    assert_eq!(chunks[0].timestamp_us, Some(1234));
    assert_eq!(chunks[0].payload, vec![9, 8, 7]);
    for (spec, expected) in [
        ("pcm", TtsCodec::Pcm16),
        ("pcm16", TtsCodec::Pcm16),
        ("0", TtsCodec::Pcm16),
        ("opus", TtsCodec::Opus),
        ("1", TtsCodec::Opus),
    ] {
        let mut q2 = HashMap::new();
        q2.insert("codec".into(), spec.into());
        let c = parse_say_request(Some("application/octet-stream"), &q2, &[1, 2]).unwrap();
        assert_eq!(c[0].codec, expected, "codec spec {spec}");
    }
    for (query, body, expected) in [
        (vec![("codec", "bogus")], vec![1u8, 2], "invalid_tts"),
        (vec![("sample_rate", "abc")], vec![1, 2], "invalid_tts"),
        (vec![("sample_rate", "0")], vec![1, 2], "invalid_sample_rate"),
        (vec![("timestamp_us", "-5")], vec![1, 2], "invalid_tts"),
        (vec![], vec![1, 2, 3], "invalid_tts"),
    ] {
        let mut qq = HashMap::new();
        for (k, v) in query {
            qq.insert(k.to_string(), v.to_string());
        }
        let e = parse_say_request(Some("application/octet-stream"), &qq, &body).unwrap_err();
        assert_eq!(e.code(), expected, "query {qq:?} body len {}", body.len());
    }

    // Body-level errors.
    assert_eq!(parse_say_request(Some("application/json"), &HashMap::new(), &[]).unwrap_err().code(), "invalid_tts");
    let huge = vec![0u8; MAX_TTS_BODY_BYTES + 1];
    assert_eq!(
        parse_say_request(Some("application/octet-stream"), &HashMap::new(), &huge)
            .unwrap_err()
            .code(),
        "tts_too_large"
    );
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), b"{bad").unwrap_err().code(),
        "invalid_tts"
    );
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), b"{}").unwrap_err().code(),
        "invalid_tts"
    );
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), b"{\"audio_base64\":\"!!!\"}")
            .unwrap_err()
            .code(),
        "invalid_tts"
    );
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), b"{\"chunks\":[]}")
            .unwrap_err()
            .code(),
        "invalid_tts"
    );

    // JSON single chunk variants (content-type with charset, missing content-type body "{").
    let b64 = base64::engine::general_purpose::STANDARD.encode([10u8, 20, 30, 40]);
    let single = format!(
        "{{\"audio_base64\":\"{}\",\"codec\":\"PCM\",\"sample_rate\":8000,\"timestamp_us\":77}}",
        b64
    );
    let chunks = parse_say_request(Some("application/json; charset=utf-8"), &HashMap::new(), single.as_bytes()).unwrap();
    assert_eq!(chunks[0].codec, TtsCodec::Pcm16);
    assert_eq!(chunks[0].sample_rate, 8000);
    assert_eq!(chunks[0].timestamp_us, Some(77));
    assert_eq!(chunks[0].payload, vec![10, 20, 30, 40]);
    let chunks = parse_say_request(None, &HashMap::new(), single.as_bytes()).unwrap();
    assert_eq!(chunks[0].payload, vec![10, 20, 30, 40]);

    // JSON chunks array with top-level defaults and per-chunk overrides.
    let chunks_doc = json!({
        "codec": "pcm16",
        "sample_rate": 16000,
        "chunks": [
            {"audio_base64": b64},
            {"audio_base64": b64, "codec": 1, "sample_rate": 48000, "timestamp_us": 9}
        ]
    });
    let chunks = parse_say_request(Some("application/json"), &HashMap::new(), chunks_doc.to_string().as_bytes()).unwrap();
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].codec, TtsCodec::Pcm16);
    assert_eq!(chunks[0].sample_rate, 16_000);
    assert_eq!(chunks[1].codec, TtsCodec::Opus);
    assert_eq!(chunks[1].sample_rate, 48_000);
    assert_eq!(chunks[1].timestamp_us, Some(9));
    // 9 chunks refused.
    let nine_doc = json!({"chunks": vec![json!({"audio_base64": b64}); MAX_TTS_CHUNKS_PER_REQUEST + 1]});
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), nine_doc.to_string().as_bytes())
            .unwrap_err()
            .code(),
        "invalid_tts"
    );
    // Unknown codec name / numeric codec / bad sample rate / odd PCM in JSON.
    for (doc, expected) in [
        (json!({"audio_base64": b64, "codec": "mp3"}), "invalid_tts"),
        (json!({"audio_base64": b64, "codec": 2}), "unsupported_codec"),
        (json!({"audio_base64": b64, "sample_rate": 7999}), "invalid_sample_rate"),
        (json!({"audio_base64": b64, "payload": 0, "codec": "pcm16", "sample_rate": 48001}), "invalid_sample_rate"),
    ] {
        assert_eq!(
            parse_say_request(Some("application/json"), &HashMap::new(), doc.to_string().as_bytes())
                .unwrap_err()
                .code(),
            expected,
            "doc {doc}"
        );
    }
    let odd = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3]);
    let odd_doc = json!({"audio_base64": odd, "codec": "pcm16"});
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), odd_doc.to_string().as_bytes())
            .unwrap_err()
            .code(),
        "invalid_tts"
    );
    // Total JSON payload over 2 MiB refused as tts_too_large.
    let big_b64 = base64::engine::general_purpose::STANDARD.encode(vec![0u8; 800_000]);
    let big_doc = json!({"chunks": vec![json!({"audio_base64": big_b64, "codec":"opus"}); 3]});
    assert_eq!(
        parse_say_request(Some("application/json"), &HashMap::new(), big_doc.to_string().as_bytes())
            .unwrap_err()
            .code(),
        "tts_too_large"
    );
}

#[test]
fn tts_single_phone_property_budgets_epochs_and_stop_watch() {
    let state = bare_state();
    let id = state
        .registry_lock()
        .unwrap()
        .register("prop-tts", Role::Interface, "127.0.0.1:1", 1, Instant::now())
        .unwrap();
    let (mut rx, mut bytes_atomic) = state.interface_out_register(&id);
    let mut stop_rx = state.subscribe_tts_stop();

    // Reference model of the bounded per-phone TTS sink and epoch/stop rules.
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut queued_bytes: usize = 0;
    let mut epoch: u64 = 0;
    let mut started = false;
    let mut active = false;
    let mut next_seq: u32 = 1;
    let mut chunks_sent: u64 = 0;
    let mut dropped_total: u64 = 0;
    let mut state_seq: u64 = 0;
    let mut say_calls = 0u32;
    let mut stop_count = 0u32;
    let mut epochs_seen = HashSet::new();
    let sizes: [usize; 7] = [2, 16, 200, 2000, 8000, 32768, 131072];

    let mut rng = Lcg::new(0x5eed_7777);
    for step in 0..360u32 {
        match rng.below(100) {
            0..=54 => {
                // Valid say request (<=4 chunks, total payload <= 2 MiB).
                let count = 1 + rng.below(4) as usize;
                let chunks: Vec<TtsChunkInput> = (0..count)
                    .map(|j| TtsChunkInput {
                        codec: TtsCodec::Pcm16,
                        sample_rate: 16_000,
                        timestamp_us: Some((step as u64) * 10 + j as u64),
                        payload: vec![(step as u8).wrapping_add(j as u8); sizes[rng.below(sizes.len() as u32) as usize]],
                    })
                    .collect();
                assert!(chunks.iter().map(|c| c.payload.len()).sum::<usize>() <= MAX_TTS_TOTAL_PAYLOAD);
                let out = state.interface_say(chunks.clone(), step as u64).unwrap();
                if !active || !started {
                    epoch += 1;
                    if epoch == 0 {
                        epoch = 1;
                    }
                    started = true;
                }
                active = true;
                epochs_seen.insert(epoch);
                let mut expected_seqs = Vec::with_capacity(chunks.len());
                let mut q = 0usize;
                let mut d = 0usize;
                for c in &chunks {
                    let flen = SCV1_HEADER_LEN + c.payload.len();
                    expected_seqs.push(next_seq);
                    let next = next_seq.wrapping_add(1);
                    next_seq = if next == 0 { 1 } else { next };
                    chunks_sent += 1;
                    if queued_bytes.saturating_add(flen) > MAX_TTS_QUEUED_BYTES_TOTAL {
                        d += 1;
                        continue;
                    }
                    if queued_bytes.saturating_add(flen) > MAX_TTS_QUEUED_BYTES_PER_PHONE {
                        d += 1;
                        continue;
                    }
                    if queue.len() >= 64 {
                        d += 1;
                        continue;
                    }
                    queue.push_back(flen);
                    queued_bytes += flen;
                    q += 1;
                }
                dropped_total += d as u64;
                assert_eq!(out.chunks, chunks.len());
                assert_eq!(out.epoch, epoch, "step {step}");
                assert_eq!(out.seqs, expected_seqs, "step {step}");
                assert_eq!(out.phones, 1);
                assert_eq!(out.queued, q, "step {step}: queued");
                assert_eq!(out.dropped, d, "step {step}: dropped");
                assert!(out.speaking);
                say_calls += 1;
            }
            55..=69 => {
                // Stop through the reliable watch; queues and budgets are untouched.
                let reason = ["interrupt", "stopped", "cancel_run"][rng.below(3) as usize];
                let notified = state.interface_tts_stop(reason);
                assert_eq!(notified, 1, "step {step}");
                assert!(stop_rx.has_changed().unwrap());
                let sig = stop_rx.borrow_and_update().clone().expect("stop signal");
                assert_eq!(sig.epoch, epoch);
                assert_eq!(sig.reason, reason);
                active = false;
                started = false;
                stop_count += 1;
            }
            70..=81 => {
                // Publish a state snapshot; speaking:false stops an active/started speech once.
                state_seq += 1;
                let speaking = rng.below(2) == 0;
                let mut st = minimal_state(state_seq);
                st.tts.speaking = speaking;
                let out = state.publish_interface_state(st, step as u64).unwrap();
                assert!(!out.duplicate);
                let expected_stop = if !speaking {
                    let s = if active || started { Some(epoch) } else { None };
                    active = false;
                    started = false;
                    s
                } else {
                    active = true;
                    None
                };
                if let Some(e) = expected_stop {
                    assert!(stop_rx.has_changed().unwrap(), "step {step}");
                    let sig = stop_rx.borrow_and_update().clone().expect("state stop");
                    assert_eq!(sig.epoch, e);
                    assert_eq!(sig.reason, "state");
                    assert!(!stop_rx.has_changed().unwrap());
                    stop_count += 1;
                } else {
                    assert!(!stop_rx.has_changed().unwrap(), "step {step}");
                }
            }
            _ => {
                // Invalid say requests are refused before mutating seq/epoch/counters.
                let e = match rng.below(3) {
                    0 => state.interface_say(vec![], step as u64).unwrap_err(),
                    1 => state
                        .interface_say(
                            vec![TtsChunkInput {
                                codec: TtsCodec::Pcm16,
                                sample_rate: 16_000,
                                timestamp_us: None,
                                payload: vec![0u8; 3],
                            }],
                            step as u64,
                        )
                        .unwrap_err(),
                    _ => {
                        let nine: Vec<TtsChunkInput> = (0..MAX_TTS_CHUNKS_PER_REQUEST + 1)
                            .map(|_| TtsChunkInput {
                                codec: TtsCodec::Pcm16,
                                sample_rate: 16_000,
                                timestamp_us: None,
                                payload: vec![0u8; 2],
                            })
                            .collect();
                        state.interface_say(nine, step as u64).unwrap_err()
                    }
                };
                assert!(matches!(e.code(), "invalid_tts" | "tts_too_large"), "step {step}: {e:?}");
            }
        }

        // Occasionally unregister/re-register the same device (simulates disconnect cleanup).
        let reset = step % 67 == 66;
        if reset {
            state.interface_out_unregister(&id);
            assert_eq!(state.interface_phone_count(), 0);
            assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
            let (new_rx, new_bytes) = state.interface_out_register(&id);
            rx = new_rx;
            bytes_atomic = new_bytes;
            queue.clear();
            queued_bytes = 0;
            assert_eq!(bytes_atomic.load(Ordering::Acquire), 0);
        }
        // Without a server task draining the queue, the registered byte counter equals
        // the model's queued bytes (the server task decrements it while writing frames).
        assert_eq!(bytes_atomic.load(Ordering::Acquire), queued_bytes, "step {step}");
        let status = state.interface_status();
        let now_active = active || started;
        assert_eq!(status.tts.speaking, now_active, "step {step}");
        assert_eq!(status.tts.epoch, epoch, "step {step}");
        assert_eq!(status.tts.chunks_sent, chunks_sent, "step {step}");
        assert_eq!(status.tts.dropped, dropped_total, "step {step}");
        let expected_last_seq = if next_seq == 1 { 0 } else { next_seq - 1 };
        assert_eq!(status.tts.last_seq, expected_last_seq, "step {step}");
        assert!(status.tts.queued_bytes_total <= MAX_TTS_QUEUED_BYTES_TOTAL);
        let sum: usize = status.phones.iter().map(|p| p.tts_queued_bytes).sum();
        assert_eq!(sum, status.tts.queued_bytes_total, "step {step}");
        for p in &status.phones {
            assert!(p.tts_queued_bytes <= MAX_TTS_QUEUED_BYTES_PER_PHONE);
        }
    }
    assert!(say_calls > 50, "say calls {say_calls}");
    assert!(stop_count > 10, "stop count {stop_count}");
    assert!(epochs_seen.len() > 5, "epochs {epochs_seen:?}");
    assert!(dropped_total > 0, "budget/channel pressure should drop frames");
    // Final cleanup releases the queue accounting.
    state.interface_out_unregister(&id);
    assert_eq!(state.interface_phone_count(), 0);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
    let _ = rx;
}

// ---------------------------------------------------------------------------
// F. Snapshot atomicity and path confinement
// ---------------------------------------------------------------------------

#[test]
fn confine_join_refuses_traversal_reserved_control_and_absolute_names() {
    let dir = TestDir::new("confine");
    let out = OutDir::new(&dir.path.join("snapshots")).unwrap();
    let root = out.path().to_path_buf();

    // Valid single-component names stay directly under the canonical directory.
    for name in [
        "frame-00000001.jpg",
        "frame-00000002.png",
        "frame-00000003.rgb",
        ".frame-00000001.jpg.1234.0.tmp",
        "naïve-file_1.txt",
        "a.b",
    ] {
        let p = confine_join(&root, name).unwrap_or_else(|e| panic!("{name:?} should be accepted: {e}"));
        assert_eq!(p.parent(), Some(root.as_path()), "{name:?}");
        assert_eq!(p.file_name().unwrap().to_string_lossy(), name);
    }

    let long = "a".repeat(129);
    let long_ok = "a".repeat(128);
    assert!(confine_join(&root, &long_ok).is_ok());

    let mut bad_names: Vec<String> = vec![
        String::new(),
        ".".into(),
        "..".into(),
        "../x".into(),
        "a/../b".into(),
        "a..b".into(),
        "a/b".into(),
        "a\\b".into(),
        "\\absolute".into(),
        "C:foo".into(),
        "foo:bar".into(),
        "/etc/passwd".into(),
        "C:\\Windows\\win.ini".into(),
        " frame".into(),
        "frame ".into(),
        "frame.".into(),
        long,
    ];
    for reserved in [
        "CON", "con", "Con.jpg", "PRN.txt", "AUX", "NUL", "COM1", "COM9.gguf", "LPT1", "lpt9.anything",
    ] {
        bad_names.push(reserved.to_string());
    }
    for ch in (0u32..=31).chain([0x7f]) {
        bad_names.push(format!("bad{}name", char::from_u32(ch).unwrap()));
    }
    bad_names.push("nul\0name".into());
    for name in &bad_names {
        let e = confine_join(&root, name).unwrap_err();
        assert_eq!(e.code(), "unsafe_out_path", "name {name:?} -> {e:?}");
        assert_eq!(e.exit_code(), 1);
    }

    // Existing directory target and existing file target behavior.
    let sub = root.join("existing-dir");
    std::fs::create_dir(&sub).unwrap();
    assert_eq!(confine_join(&root, "existing-dir").unwrap_err().code(), "unsafe_out_path");
    std::fs::write(root.join("existing.txt"), b"x").unwrap();
    assert_eq!(confine_join(&root, "existing.txt").unwrap(), root.join("existing.txt"));

    // Existing symlink target is refused when the OS allows creating the fixture.
    #[cfg(windows)]
    let symlink_result = std::os::windows::fs::symlink_file(root.join("existing.txt"), root.join("link.txt"));
    #[cfg(not(windows))]
    let symlink_result = std::os::unix::fs::symlink(root.join("existing.txt"), root.join("link.txt"));
    match symlink_result {
        Ok(()) => {
            let e = confine_join(&root, "link.txt").unwrap_err();
            assert_eq!(e.code(), "unsafe_out_path");
            assert!(e.to_string().contains("symbolic link"), "{e}");
        }
        Err(e) => println!("SKIP symlink confinement fixture: OS refused symlink creation ({e})"),
    }

    // OutDir::new creates nested directories, canonicalizes, and refuses a file path.
    let nested = dir.path.join("a").join("b").join("out");
    let created = OutDir::new(&nested).unwrap();
    assert_eq!(created.path(), std::fs::canonicalize(&nested).unwrap());
    let file_path = dir.path.join("plain-file");
    std::fs::write(&file_path, b"x").unwrap();
    let e = OutDir::new(&file_path).unwrap_err();
    assert_eq!(e.code(), "io_error");
    assert!(e.to_string().contains("plain-file"), "{e}");
}

#[tokio::test]
async fn snapshot_atomic_write_roundtrip_replace_failure_and_temp_cleanup() {
    let dir = TestDir::new("atomic");
    let out = OutDir::new(&dir.path.join("out")).unwrap();
    let root = out.path().to_path_buf();

    fn names_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
    fn assert_no_temp_files(dir: &Path) {
        for name in names_in(dir) {
            assert!(
                name.starts_with("frame-") && !name.ends_with(".tmp"),
                "unexpected temp/partial file left behind: {name}"
            );
        }
    }

    // Write three formats; exact bytes, relay-generated names, no temp leftovers.
    let jpeg = vec![0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9];
    let png = vec![0x89, b'P', b'N', b'G', 4, 5, 6];
    let rgb = vec![7u8; 12];
    let p1 = out.write_snapshot_atomic(1, FrameFormat::Jpeg, &jpeg).await.unwrap();
    assert_eq!(p1, root.join("frame-00000001.jpg"));
    assert_eq!(std::fs::read(&p1).unwrap(), jpeg);
    let p2 = out.write_snapshot_atomic(2, FrameFormat::Png, &png).await.unwrap();
    assert_eq!(p2, root.join("frame-00000002.png"));
    assert_eq!(std::fs::read(&p2).unwrap(), png);
    let p3 = out.write_snapshot_atomic(3, FrameFormat::Rgb, &rgb).await.unwrap();
    assert_eq!(p3, root.join("frame-00000003.rgb"));
    assert_eq!(std::fs::read(&p3).unwrap(), rgb);
    assert_eq!(names_in(&root), vec!["frame-00000001.jpg", "frame-00000002.png", "frame-00000003.rgb"]);

    // Replacing an existing final file atomically swaps content and leaves no temp files.
    let replacement = vec![9u8, 8, 7, 6, 5];
    let p1b = out.write_snapshot_atomic(1, FrameFormat::Jpeg, &replacement).await.unwrap();
    assert_eq!(p1b, p1);
    assert_eq!(std::fs::read(&p1).unwrap(), replacement);
    assert_eq!(names_in(&root).len(), 3);
    assert_no_temp_files(&root);

    // Existing directory at the final target is refused without touching anything.
    let blocked = root.join("frame-00000005.jpg");
    std::fs::create_dir(&blocked).unwrap();
    let e = out.write_snapshot_atomic(5, FrameFormat::Jpeg, &jpeg).await.unwrap_err();
    assert_eq!(e.code(), "unsafe_out_path");
    assert!(blocked.is_dir());
    std::fs::remove_dir(&blocked).unwrap();
    assert_no_temp_files(&root);

    // Missing output directory: typed IO failure, no partial file; recreating dir recovers.
    std::fs::remove_dir_all(&root).unwrap();
    let e = out.write_snapshot_atomic(4, FrameFormat::Jpeg, &jpeg).await.unwrap_err();
    assert_eq!(e.code(), "io_error", "{e:?}");
    assert!(!root.exists());
    std::fs::create_dir_all(&root).unwrap();
    let p4 = out.write_snapshot_atomic(4, FrameFormat::Jpeg, &jpeg).await.unwrap();
    assert_eq!(p4, root.join("frame-00000004.jpg"));
    assert_eq!(std::fs::read(&p4).unwrap(), jpeg);
    assert_eq!(names_in(&root), vec!["frame-00000004.jpg"]);

    // atomic_write_in_dir rejects unsafe final names and removes nothing unexpectedly.
    let e = atomic_write_in_dir(&root, "../escape.txt", b"x").await.unwrap_err();
    assert_eq!(e.code(), "unsafe_out_path");
    assert!(!dir.path.join("escape.txt").exists());

    // Large payload atomic write is byte-exact and syncs without temp residue.
    let big: Vec<u8> = (0..256 * 1024).map(|i| (i % 251) as u8).collect();
    let p6 = out.write_snapshot_atomic(6, FrameFormat::Png, &big).await.unwrap();
    assert_eq!(p6, root.join("frame-00000006.png"));
    assert_eq!(std::fs::read(&p6).unwrap(), big);
    assert_eq!(names_in(&root), vec!["frame-00000004.jpg", "frame-00000006.png"]);
    assert_no_temp_files(&root);

    // snapshot_name always uses the 8-digit ingest sequence.
    assert_eq!(OutDir::snapshot_name(1, FrameFormat::Jpeg), "frame-00000001.jpg");
    assert_eq!(OutDir::snapshot_name(123456789, FrameFormat::Rgb), "frame-123456789.rgb");
    assert!(out.snapshot_path(7, FrameFormat::Png).unwrap().parent() == Some(root.as_path()));
}

// ---------------------------------------------------------------------------
// G. Auth / token / pairing / code lockout / redaction
// ---------------------------------------------------------------------------

#[test]
fn session_auth_tokens_codes_expiry_rotation_and_limiter_contract() {
    // Generated token/code shapes and entropy.
    let mut tokens = HashSet::new();
    for _ in 0..100 {
        let t = generate_token().unwrap();
        assert_eq!(t.len(), 32);
        assert!(t.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(tokens.insert(t));
        let c = generate_code().unwrap();
        assert_eq!(c.len(), 6);
        assert!(c.bytes().all(|b| b.is_ascii_digit()));
    }
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
    assert_eq!(percent_encode("a b/c?d=é"), "a%20b%2Fc%3Fd%3D%C3%A9");

    // Custom token validation.
    for bad in ["", "short", "has space", "slash/123", "colon:123", &"a".repeat(129)] {
        assert_eq!(validate_custom_token(bad).unwrap_err().exit_code(), 2, "token {bad:?}");
    }
    for good in ["12345678", &"a".repeat(128), "AZaz09_-"] {
        validate_custom_token(good).unwrap();
    }

    // Deterministic SessionAuth state machine.
    let base = Instant::now();
    let ttl = Duration::from_secs(10);
    let mut auth = SessionAuth::from_parts("tok-12345678", "123456", base + ttl, ttl);
    assert_eq!(auth.token(), "tok-12345678");
    assert_eq!(auth.code(), "123456");
    assert_eq!(auth.generation(), 0);
    assert!(!auth.is_revoked());
    assert!(!auth.code_used());
    auth.validate_token("tok-12345678", base).unwrap();
    assert_eq!(auth.validate_token("", base).unwrap_err(), RelayError::MissingToken);
    assert_eq!(auth.validate_token("wrong-token", base).unwrap_err(), RelayError::InvalidToken);
    assert_eq!(
        auth.validate_token("tok-12345678", base + ttl).unwrap_err(),
        RelayError::TokenExpired,
        "expiry is strict at the deadline"
    );
    assert_eq!(
        auth.validate_token("tok-12345678", base + ttl + Duration::from_secs(1)).unwrap_err(),
        RelayError::TokenExpired
    );

    // Code redemption is single-use; wrong/empty codes do not consume; expiry/revoke refuse.
    assert_eq!(auth.redeem_code("", base).unwrap_err(), RelayError::InvalidCode);
    assert_eq!(auth.redeem_code("654321", base).unwrap_err(), RelayError::InvalidCode);
    assert!(!auth.code_used());
    assert_eq!(auth.redeem_code("123456", base + ttl).unwrap_err(), RelayError::TokenExpired);
    assert!(!auth.code_used());
    assert_eq!(auth.redeem_code("123456", base).unwrap(), "tok-12345678");
    assert!(auth.code_used());
    assert_eq!(auth.redeem_code("123456", base).unwrap_err(), RelayError::CodeUsed);
    assert_eq!(auth.redeem_code("bad", base).unwrap_err(), RelayError::InvalidCode);

    // Revoke refuses token and code immediately, bumps generation.
    auth.revoke();
    assert!(auth.is_revoked());
    assert_eq!(auth.generation(), 1);
    assert_eq!(auth.validate_token("tok-12345678", base).unwrap_err(), RelayError::TokenRevoked);
    assert_eq!(auth.redeem_code("123456", base).unwrap_err(), RelayError::TokenRevoked);

    // Rotate issues a new 32-hex token + fresh code, resets usage/revocation, fresh expiry.
    let new_token = auth.rotate(base).unwrap();
    assert_eq!(new_token.len(), 32);
    assert_ne!(new_token, "tok-12345678");
    assert_eq!(auth.token(), new_token);
    assert_eq!(auth.code().len(), 6);
    assert_ne!(auth.code(), "123456"); // random; collision probability 1e-6 (fixed code) — still re-check below
    assert!(!auth.is_revoked());
    assert!(!auth.code_used());
    assert_eq!(auth.generation(), 2);
    assert!(auth.validate_token(&new_token, base).is_ok());
    assert_eq!(auth.validate_token("tok-12345678", base).unwrap_err(), RelayError::InvalidToken);
    assert!(auth.validate_token(&new_token, base + ttl).is_err(), "rotated expiry is pinned to rotate(now)+ttl");
    assert!(auth.validate_token(&new_token, base + ttl - Duration::from_millis(1)).is_ok());
    let new_code = auth.code().to_string();
    assert_eq!(auth.redeem_code(&new_code, base).unwrap(), new_token);
    assert!(auth.code_used());

    // with_token validates custom tokens and generates a code.
    assert!(SessionAuth::with_token("bad token", ttl).is_err());
    let wt = SessionAuth::with_token("fixed-token-98765", ttl).unwrap();
    assert_eq!(wt.token(), "fixed-token-98765");
    assert_eq!(wt.code().len(), 6);

    // Per-source code limiter: 4 wrong -> invalid, 5th -> 60 s lock for that source only.
    let mut limiter = CodeLimiter::new();
    let ip_a: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10));
    let ip_b: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 11));
    for attempt in 0..CODE_MAX_FAILURES - 1 {
        let e = limiter.record_failure(ip_a, base);
        assert_eq!(e, RelayError::InvalidCode, "attempt {attempt}");
    }
    assert!(limiter.check(ip_a, base).is_ok());
    let e = limiter.record_failure(ip_a, base);
    assert_eq!(
        e,
        RelayError::TooManyAttempts { retry_after_secs: CODE_LOCKOUT_SECS }
    );
    assert_eq!(e.http_status(), 429);
    assert!(limiter.locked_for(ip_a, base).unwrap() > Duration::from_secs(59));
    assert!(limiter.any_locked(base));
    let lock_until = base + Duration::from_secs(CODE_LOCKOUT_SECS);
    assert_eq!(
        limiter.check(ip_a, lock_until - Duration::from_millis(1)).unwrap_err(),
        RelayError::TooManyAttempts { retry_after_secs: 1 }
    );
    // Neighbour source is unaffected.
    assert!(limiter.check(ip_b, base).is_ok());
    assert!(limiter.record_failure(ip_b, base) == RelayError::InvalidCode);
    assert!(limiter.check(ip_b, base).is_ok());
    // At the deadline the source unlocks and its failure count resets to zero.
    assert!(limiter.check(ip_a, lock_until).is_ok());
    assert!(!limiter.any_locked(lock_until));
    assert!(limiter.locked_for(ip_a, lock_until).is_none());
    for _ in 0..CODE_MAX_FAILURES - 1 {
        assert_eq!(limiter.record_failure(ip_a, lock_until), RelayError::InvalidCode);
    }
    assert!(limiter.check(ip_a, lock_until).is_ok(), "failures reset after unlock");
    // Success clears a bucket entirely.
    limiter.record_success(ip_a);
    assert!(limiter.locked_for(ip_a, lock_until).is_none());
    // Bounded source table (oldest FIFO evicted) and idle prune.
    let mut limiter2 = CodeLimiter::new();
    for i in 0..(CODE_LIMITER_MAX_SOURCES + 40) as u32 {
        let ip = IpAddr::V4(Ipv4Addr::new(10, 0, (i / 256) as u8, (i % 256) as u8));
        assert_eq!(limiter2.record_failure(ip, base), RelayError::InvalidCode);
        assert!(limiter2.tracked_sources() <= CODE_LIMITER_MAX_SOURCES);
    }
    assert_eq!(limiter2.tracked_sources(), CODE_LIMITER_MAX_SOURCES);
    let later = base + Duration::from_secs(CODE_LIMITER_IDLE_SECS + 1);
    // Any check prunes idle unlocked buckets.
    let fresh_ip = IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1));
    assert!(limiter2.check(fresh_ip, later).is_ok());
    assert_eq!(limiter2.tracked_sources(), 0, "idle buckets pruned after {CODE_LIMITER_IDLE_SECS}s");
}

#[test]
fn relay_state_pairing_single_use_lockout_rotation_status_and_control_auth() {
    let state = bare_state();

    // status(true) exposes pairing secrets on loopback; status(false) hides them completely.
    let local = state.build_status(true);
    assert_eq!(local.pairing.token.as_deref(), Some(TEST_TOKEN));
    assert_eq!(local.pairing.code.as_deref(), Some(TEST_CODE));
    assert!(!local.pairing.code_used);
    assert!(local.urls.local.as_deref().unwrap().contains("token="));
    let redacted = state.build_status(false);
    assert!(redacted.pairing.token.is_none());
    assert!(redacted.pairing.code.is_none());
    assert!(redacted.urls.local.is_none());
    assert!(redacted.urls.lan.is_none());
    let redacted_json = serde_json::to_string(&redacted).unwrap();
    assert!(!redacted_json.contains(TEST_TOKEN));
    assert!(!redacted_json.contains(TEST_CODE));

    // Control auth: loopback is trusted; remote requires the valid session token by any of
    // the three carriers; wrong/empty/revoked tokens are typed refusals.
    let loopback: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let remote: SocketAddr = "192.168.1.77:50000".parse().unwrap();
    assert_eq!(
        authorize_control(&state, loopback, &HeaderMap::new(), None).unwrap(),
        ControlAuth::Loopback
    );
    let e = authorize_control(&state, remote, &HeaderMap::new(), None).unwrap_err();
    assert!(matches!(e, RelayError::Unauthorized(_)));
    assert_eq!(e.http_status(), 401);
    let e = authorize_control(&state, remote, &HeaderMap::new(), Some("  ")).unwrap_err();
    assert!(matches!(e, RelayError::Unauthorized(_)));

    let mut h = HeaderMap::new();
    h.insert("authorization", HeaderValue::from_str(&format!("Bearer {TEST_TOKEN}")).unwrap());
    assert_eq!(authorize_control(&state, remote, &h, None).unwrap(), ControlAuth::Token);
    h.insert("authorization", HeaderValue::from_str(&format!("bearer {TEST_TOKEN}")).unwrap());
    assert_eq!(authorize_control(&state, remote, &h, None).unwrap(), ControlAuth::Token);
    h.insert("authorization", HeaderValue::from_str(&format!("Bearer  {TEST_TOKEN}  ")).unwrap());
    assert_eq!(authorize_control(&state, remote, &h, None).unwrap(), ControlAuth::Token);
    h.insert("authorization", HeaderValue::from_static("Bearer "));
    let e = authorize_control(&state, remote, &h, None).unwrap_err();
    assert!(matches!(e, RelayError::Unauthorized(_)), "empty bearer falls through to none");
    h.insert("x-scarpa-token", HeaderValue::from_str(TEST_TOKEN).unwrap());
    assert_eq!(authorize_control(&state, remote, &h, None).unwrap(), ControlAuth::Token);
    h.insert("authorization", HeaderValue::from_static("Bearer wrong-token"));
    assert_eq!(
        authorize_control(&state, remote, &h, None).unwrap_err(),
        RelayError::InvalidToken
    );
    assert_eq!(
        authorize_control(&state, remote, &HeaderMap::new(), Some(TEST_TOKEN)).unwrap(),
        ControlAuth::Token
    );
    assert_eq!(
        authorize_control(&state, remote, &HeaderMap::new(), Some("wrong")).unwrap_err(),
        RelayError::InvalidToken
    );

    // Per-source lockout: locking source A never blocks source B; success consumes code.
    let ip_a = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
    let ip_b = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 21));
    let ip_c = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 22));
    for attempt in 0..CODE_MAX_FAILURES {
        let e = state.exchange_code_from(ip_a, "000000").unwrap_err();
        if attempt + 1 < CODE_MAX_FAILURES {
            assert_eq!(e, RelayError::InvalidCode);
        } else {
            assert!(matches!(e, RelayError::TooManyAttempts { .. }), "{e:?}");
        }
    }
    let e = state.exchange_code_from(ip_a, TEST_CODE).unwrap_err();
    assert!(
        matches!(e, RelayError::TooManyAttempts { retry_after_secs } if (1..=CODE_LOCKOUT_SECS).contains(&retry_after_secs)),
        "locked source must be refused: {e:?}"
    );
    assert!(!state.build_status(true).pairing.code_used, "locked attempt must not consume code");
    let st = state.build_status(false);
    assert!(st.pairing.code_locked, "any locked source is reported");
    assert!(!st.pairing.code_used);

    // Neighbour redeems successfully and consumes the single-use code.
    let token = state.exchange_code_from(ip_b, TEST_CODE).unwrap();
    assert_eq!(token, TEST_TOKEN);
    assert!(state.build_status(true).pairing.code_used);
    assert_eq!(state.exchange_code_from(ip_c, TEST_CODE).unwrap_err(), RelayError::CodeUsed);
    assert!(state.validate_token(TEST_TOKEN).is_ok());

    // Rotation issues a fresh token+code and resets code_used; old token stops working.
    let old_code = TEST_CODE.to_string();
    let rotated = state.rotate_token().unwrap();
    assert_eq!(rotated.len(), 32);
    assert_ne!(rotated, TEST_TOKEN);
    assert_eq!(state.validate_token(TEST_TOKEN).unwrap_err(), RelayError::InvalidToken);
    state.validate_token(&rotated).unwrap();
    let status = state.build_status(true);
    assert!(!status.pairing.code_used);
    assert_eq!(status.pairing.generation, 1);
    let new_code = status.pairing.code.clone().unwrap();
    assert_ne!(new_code, old_code);
    // Source A is still locked (lockout buckets persist across rotation until expiry).
    let e = state.exchange_code_from(ip_a, &new_code).unwrap_err();
    assert!(
        matches!(e, RelayError::TooManyAttempts { retry_after_secs } if (1..=CODE_LOCKOUT_SECS).contains(&retry_after_secs)),
        "source A must stay locked after rotation: {e:?}"
    );
    // Source B (cleared on success) can redeem the fresh code once.
    assert_eq!(state.exchange_code_from(ip_b, &new_code).unwrap(), rotated);
    assert_eq!(state.exchange_code_from(ip_b, &new_code).unwrap_err(), RelayError::CodeUsed);

    // Revocation invalidates token and code; remote control auth reports TokenRevoked;
    // rotation after revoke unrevokes.
    state.revoke_token().unwrap();
    assert_eq!(state.validate_token(&rotated).unwrap_err(), RelayError::TokenRevoked);
    let mut h2 = HeaderMap::new();
    h2.insert("authorization", HeaderValue::from_str(&format!("Bearer {rotated}")).unwrap());
    assert_eq!(
        authorize_control(&state, remote, &h2, None).unwrap_err(),
        RelayError::TokenRevoked
    );
    assert_eq!(
        authorize_control(&state, loopback, &h2, None).unwrap(),
        ControlAuth::Loopback,
        "loopback control trust is unchanged by revocation"
    );
    assert_eq!(state.build_status(true).pairing.generation, 2, "revoke bumps generation");
    let rotated2 = state.rotate_token().unwrap();
    assert_ne!(rotated2, rotated);
    state.validate_token(&rotated2).unwrap();
    assert_eq!(state.build_status(true).pairing.generation, 3);
}

// ---------------------------------------------------------------------------
// H. --no-tls policy, TLS fingerprint and QR URL contract
// ---------------------------------------------------------------------------

#[test]
fn no_tls_non_loopback_bind_is_refused_without_explicit_override() {
    // Library-level policy matrix.
    let mut cfg = ServerConfig::default();
    cfg.no_tls = true;
    cfg.bind = "0.0.0.0".parse().unwrap();
    let e = cfg.validate().unwrap_err();
    assert_eq!(e.exit_code(), 2);
    assert!(e.to_string().contains("--no-tls"), "{e}");
    assert_eq!(e.code(), "usage");

    for bad in ["192.168.1.50", "10.0.0.1", "::"] {
        let mut c = ServerConfig::default();
        c.no_tls = true;
        c.bind = bad.parse().unwrap();
        let e = c.validate().unwrap_err();
        assert_eq!(e.exit_code(), 2, "bind {bad}: {e:?}");
    }
    for loopback in ["127.0.0.1", "::1"] {
        let mut c = ServerConfig::default();
        c.no_tls = true;
        c.bind = loopback.parse().unwrap();
        c.validate().unwrap_or_else(|e| panic!("loopback {loopback} should be allowed: {e}"));
    }
    // Explicit override permits plaintext LAN; TLS default permits LAN/unspecified.
    let mut override_cfg = ServerConfig::default();
    override_cfg.no_tls = true;
    override_cfg.bind = "0.0.0.0".parse().unwrap();
    override_cfg.allow_insecure_lan = true;
    override_cfg.validate().unwrap();
    let tls_lan = ServerConfig::default();
    tls_lan.validate().unwrap();

    // Real CLI: non-loopback plaintext bind is usage error 2 with typed stderr.
    let exe = env!("CARGO_BIN_EXE_scarpa-relay");
    for args in [
        vec!["serve", "--no-tls", "--bind", "0.0.0.0", "--port", "0"],
        vec!["serve", "--no-tls", "--bind", "192.168.1.50", "--port", "0"],
        vec!["serve", "--no-tls", "--bind", "::", "--port", "0"],
    ] {
        let out = std::process::Command::new(exe)
            .args(&args)
            .output()
            .expect("run scarpa-relay");
        assert_eq!(out.status.code(), Some(2), "args {args:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.starts_with("scarpa-relay for usage: "),
            "args {args:?} stderr {stderr:?}"
        );
        assert!(stderr.contains("--no-tls"), "args {args:?} stderr {stderr:?}");
        assert!(out.stdout.is_empty(), "usage errors write no stdout");
    }
}

#[tokio::test]
async fn tls_identity_fingerprint_and_qr_payload_contract() {
    let sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let id1 = TlsIdentity::generate(&sans).unwrap();
    let fp = id1.fingerprint_hex().to_string();
    assert_eq!(fp.len(), 64);
    assert!(fp.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));

    // Independent SHA-256 of the certificate DER must equal the exposed fingerprint.
    let digest = Sha256::digest(id1.cert_der());
    let expected: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(fp, expected);
    assert_eq!(fp, cert_fingerprint_hex(id1.cert_der()));
    let colon = id1.fingerprint_colon();
    assert_eq!(colon, colon_fingerprint(&fp));
    assert_eq!(colon.split(':').count(), 32);
    assert!(colon.split(':').all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())));
    assert_eq!(id1.cert_der().first().copied(), Some(0x30), "DER certificate starts with SEQUENCE");
    assert!(id1.server_config().is_ok());

    // Fresh session identity: different certificate/fingerprint; Debug does not leak key.
    let id2 = TlsIdentity::generate(&sans).unwrap();
    assert_ne!(id1.fingerprint_hex(), id2.fingerprint_hex());
    assert_ne!(id1.cert_der(), id2.cert_der());
    let debug = format!("{:?}", id1);
    assert!(debug.contains("fingerprint"));
    assert!(debug.contains("cert_bytes"));
    assert!(!debug.to_lowercase().contains("private"));
    assert!(!debug.to_lowercase().contains("key"));

    // QR payload URL: pairing URL + &fp=<64 hex>, lowercased; invalid fingerprints dropped.
    let url = pairing_url("https", "192.168.1.23", 47653, "0123456789abcdef0123456789abcdef");
    assert_eq!(url, "https://192.168.1.23:47653/join?token=0123456789abcdef0123456789abcdef");
    let qr_url = qr_payload_url(&url, Some(&fp));
    assert_eq!(qr_url, format!("{url}&fp={fp}"));
    let upper = fp.to_ascii_uppercase();
    assert_eq!(qr_payload_url(&url, Some(&upper)), format!("{url}&fp={fp}"));
    assert_eq!(qr_payload_url(&url, None), url);
    for bad in ["", "abc", &"g".repeat(64), &"a".repeat(63), &"a".repeat(65)] {
        assert_eq!(qr_payload_url(&url, Some(bad)), url, "bad fp {bad:?}");
    }
    // IPv6 hosts are bracketed once; token is percent-encoded.
    assert_eq!(
        pairing_url("https", "::1", 47653, "abc"),
        "https://[::1]:47653/join?token=abc"
    );
    assert_eq!(
        pairing_url("http", "[::1]", 80, "a b"),
        "http://[::1]:80/join?token=a%20b"
    );

    // QR rendering accepts the fingerprint payload deterministically.
    let ascii1 = qr::render_ascii(&qr_url).unwrap();
    let ascii2 = qr::render_ascii(&qr_url).unwrap();
    assert_eq!(ascii1, ascii2);
    assert!(ascii1.lines().count() > 10);
    let svg = qr::render_svg(&qr_url).unwrap();
    assert!(svg.contains("<svg") && svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg, qr::render_svg(&qr_url).unwrap());

    // A live TLS relay server exposes the same fingerprint in its bound info/status and
    // the QR payload derived from them matches the URL + fingerprint contract.
    let dir = TestDir::new("tls-bind");
    let mut cfg = test_config();
    cfg.no_tls = false;
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    cfg.out = None;
    let _ = &dir;
    let server = RelayServer::start(cfg).await.expect("start TLS server");
    let bound = server.state().bound().expect("bound info");
    assert!(bound.tls);
    assert_eq!(bound.bind, "127.0.0.1".parse::<IpAddr>().unwrap());
    assert!(bound.port > 0);
    let server_fp = bound.fingerprint_hex.clone().expect("TLS fingerprint");
    assert_eq!(server_fp.len(), 64);
    assert!(server_fp.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    let status = server.state().build_status(true);
    assert!(status.tls);
    let local_url = status.urls.local.clone().expect("local url");
    assert!(local_url.starts_with(&format!("https://127.0.0.1:{}/join?token={}", bound.port, TEST_TOKEN)), "{local_url}");
    let derived_qr = qr_payload_url(&local_url, Some(&server_fp));
    assert!(derived_qr.ends_with(&format!("&fp={server_fp}")));
    assert!(qr::render_svg(&derived_qr).is_ok());
    stop_server(server).await;
}

// ---------------------------------------------------------------------------
// I. Loopback server integration (no TLS, port 0)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loopback_interface_auth_state_broadcast_intents_and_disconnect_cleanup() {
    let server = start_server(test_config()).await;
    let addr = server.addr();
    assert_ne!(addr.port(), 0);

    // Unauthorized / malformed handshakes are refused with typed HTTP JSON.
    for (path, status, code) in [
        ("/ws/phone?token=definitely-wrong&device=x", 401u16, "invalid_token"),
        ("/ws/phone?device=x", 401, "missing_token"),
        ("/ws?token=definitely-wrong&device=x&role=camera", 401, "invalid_token"),
        ("/ws/phone?token=test-token-0123456789&device=x&role=camera", 400, "invalid_role"),
        ("/ws/phone?token=test-token-0123456789&device=bad%2Fname", 400, "invalid_device_name"),
    ] {
        let err = ws_connect(addr, path).await.err().unwrap_or_else(|| panic!("{path} should be refused"));
        let (got_status, json) = ws_refusal(err);
        assert_eq!(got_status, status, "{path}: {json}");
        assert_eq!(json["ok"], false, "{path}");
        assert_eq!(json["error"], code, "{path}: {json}");
        assert_eq!(json["code"], code, "{path}: {json}");
    }
    // /api/pair malformed body is a typed 400.
    let r = http_post_json(addr, "/api/pair", "{bad").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["code"], "bad_request");

    // Phone joins via /ws/phone; interface status starts empty.
    let mut p1 = open_phone(addr, "phone-a").await;
    let st = http_get(addr, "/api/interface/status").await;
    assert_eq!(st.status, 200);
    let sj = st.json();
    assert_eq!(sj["schema"], "scarpa.relay.interface-status/1");
    assert_eq!(sj["connected_phones"], 1);
    assert_eq!(sj["state_published"], false);
    assert_eq!(sj["last_state_seq"], 0);
    assert_eq!(sj["last_intent_seq"], 0);
    assert_eq!(sj["queued_events"], 0);
    assert_eq!(sj["tts"]["speaking"], false);
    assert!(sj.get("token").is_none() && sj.get("pairing").is_none());
    assert!(!st.text().contains(TEST_TOKEN));
    assert!(!st.text().contains("\"code\""));

    // Publish state seq 1 via HTTP -> broadcast; phone receives {type:"state"}.
    let mut s1 = minimal_state(1);
    s1.plan = PlanState {
        name: "Hana House".into(),
        sheets: vec!["A101".into()],
        active_space: "Living".into(),
    };
    s1.agent = AgentState {
        id: "scarpa-agent".into(),
        name: "Scarpa Agent".into(),
        status: AgentStatus::Proposing,
    };
    s1.proposals = vec![make_proposal("p-1", ProposalState::Pending), make_proposal("p-2", ProposalState::Pending)];
    s1.transcript = vec![TranscriptEntry {
        id: "t1".into(),
        role: TranscriptRole::Agent,
        text: "Ready.".into(),
        at_seq: 1,
    }];
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&s1).unwrap()).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let pj = r.json();
    assert_eq!(pj["ok"], true);
    assert_eq!(pj["seq"], 1);
    assert_eq!(pj["duplicate"], false);
    assert_eq!(pj["broadcast"], 1);
    let be = ws_recv_type(&mut p1, "state").await;
    assert_eq!(be["schema"], PHONE_SCHEMA);
    assert_eq!(be["seq"], 1);
    assert_eq!(be["plan"]["name"], "Hana House");
    assert_eq!(be["agent"]["status"], "proposing");
    assert_eq!(be["proposals"][0]["id"], "p-1");

    // Identical duplicate is idempotent (no rebroadcast); equal-different and older are 409.
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&s1).unwrap()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["duplicate"], true);
    assert_eq!(r.json()["broadcast"], 0);
    assert!(ws_try_recv(&mut p1, Duration::from_millis(120)).await.is_none(), "duplicate must not rebroadcast");
    let mut s1_diff = s1.clone();
    s1_diff.agent.status = AgentStatus::Idle;
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&s1_diff).unwrap()).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.json()["code"], "stale_seq");
    assert_eq!(r.json()["got_seq"], 1);
    assert_eq!(r.json()["last_state_seq"], 1);
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&minimal_state(0)).unwrap()).await;
    assert_eq!(r.status, 409);

    // Invalid states: schema / enums -> 400 invalid_state; over 256 KiB -> 413.
    let mut bad = minimal_state(2);
    bad.schema = "scarpa.phone/0".into();
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&bad).unwrap()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["code"], "invalid_state");
    let bad_enum = json!({"schema":"scarpa.phone/1","seq":2,"agent":{"status":"dancing"}});
    let r = http_post_json(addr, "/api/interface/state", &bad_enum.to_string()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["code"], "invalid_state");
    let pad = "a".repeat(MAX_STATE_BODY_BYTES);
    let huge = json!({"schema":"scarpa.phone/1","seq":2,"plan":{"name":pad}}).to_string();
    assert!(huge.len() > MAX_STATE_BODY_BYTES);
    let r = http_post_json(addr, "/api/interface/state", &huge).await;
    assert_eq!(r.status, 413);
    assert_eq!(r.json()["code"], "state_too_large");
    // Beyond the route body layer limit still 413 (no server crash).
    let huge2 = format!("{{\"schema\":\"scarpa.phone/1\",\"seq\":2,\"pad\":\"{}\"}}", "a".repeat(MAX_STATE_BODY_BYTES + 3000));
    let r = http_post_json(addr, "/api/interface/state", &huge2).await;
    assert_eq!(r.status, 413);
    // Unknown forward-compatible field accepted; keep p-1/p-2 pending so the next
    // snapshot can produce an ordered proposal_update for p-1 pending -> accepted.
    let mut extra = minimal_state(2);
    extra.agent.status = AgentStatus::Idle;
    extra.proposals = s1.proposals.clone();
    let mut extra_json: Value = serde_json::to_value(&extra).unwrap();
    extra_json["future_field"] = json!({"nested": true});
    let r = http_post_json(addr, "/api/interface/state", &extra_json.to_string()).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["seq"], 2);
    let st2 = ws_recv_type(&mut p1, "state").await;
    assert_eq!(st2["seq"], 2);

    // Publish seq 3 with p-1 accepted -> state then proposal_update p-1 in wire order.
    let mut s3 = extra.clone();
    s3.seq = 3;
    s3.proposals = vec![make_proposal("p-1", ProposalState::Accepted), make_proposal("p-2", ProposalState::Pending)];
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&s3).unwrap()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["proposal_updates"], 1);
    let first = ws_recv_json(&mut p1).await;
    assert_eq!(first["type"], "state", "state snapshot must precede its proposal_update");
    assert_eq!(first["seq"], 3);
    let second = ws_recv_json(&mut p1).await;
    assert_eq!(second["type"], "proposal_update");
    assert_eq!(second["id"], "p-1");
    assert_eq!(second["state"], "accepted");
    assert_eq!(second["seq"], 3);

    // A second phone joining on /ws?...&role=interface receives the latest state seq 3.
    let mut p2 = ws_connect(addr, &format!("/ws?token={TEST_TOKEN}&device=phone-b&role=interface"))
        .await
        .expect("p2 connect");
    assert_eq!(ws_recv_type(&mut p2, "negotiate").await["protocol"], 1);
    assert_eq!(ws_recv_type(&mut p2, "status").await["role"], "interface");
    let initial = ws_recv_type(&mut p2, "state").await;
    assert_eq!(initial["seq"], 3, "late joiner gets the latest snapshot");

    // Intents: queued once, monotonic seq, events after/limit; ping answered directly.
    let prompt = json!({"type":"prompt","text":"hi","context":{"selection":"e1"}});
    ws_send_json(&mut p1, &prompt).await;
    let ack = ws_recv_type(&mut p1, "ack").await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "prompt");
    assert_eq!(ack["seq"], 1);
    ws_send_json(&mut p1, &json!({"type":"ping"})).await;
    let pong = ws_recv_type(&mut p1, "pong").await;
    assert_eq!(pong["type"], "pong");
    assert_eq!(pong["last_state_seq"], 3);
    assert_eq!(pong["last_intent_seq"], 1);
    assert!(pong["at_ms"].is_u64());

    let ev = http_get(addr, "/api/interface/events?after=0").await;
    assert_eq!(ev.status, 200);
    let evj = ev.json();
    assert_eq!(evj.as_array().unwrap().len(), 1);
    assert_eq!(evj[0]["seq"], 1);
    assert_eq!(evj[0]["type"], "prompt");
    assert_eq!(evj[0]["text"], "hi");
    assert_eq!(evj[0]["device"], "phone-a");
    assert_eq!(evj[0]["context"]["selection"], "e1");
    assert!(evj[0]["device_id"].is_string() && evj[0]["at_ms"].is_u64());
    assert!(http_get(addr, "/api/interface/events?after=1").await.json().as_array().unwrap().is_empty());
    assert!(http_get(addr, "/api/interface/events?after=999999").await.json().as_array().unwrap().is_empty());
    assert_eq!(http_get(addr, "/api/interface/events?after=0&limit=1").await.json().as_array().unwrap().len(), 1);
    for bad_q in ["after=-1", "after=abc", "limit=0", "limit=257", "limit=abc"] {
        let r = http_get(addr, &format!("/api/interface/events?{bad_q}")).await;
        assert_eq!(r.status, 400, "{bad_q}");
        assert_eq!(r.json()["code"], "bad_request", "{bad_q}");
    }

    // Bad intents / malformed / oversized control text are typed and keep the socket alive.
    for (text, expected_code) in [
        ("not json".to_string(), "bad_control"),
        (json!({"type":"prompt","text":"   "}).to_string(), "bad_intent"),
        (json!({"type":"tab","name":"settings"}).to_string(), "bad_intent"),
        (json!({"type":"proposal_accept","id":"p\u{0007}"}).to_string(), "bad_intent"),
        (json!({"type":"unknown"}).to_string(), "bad_control"),
        (format!("{{\"type\":\"prompt\",\"text\":\"{}\"}}", "x".repeat(MAX_CONTROL_TEXT_BYTES)), "bad_control"),
    ] {
        ws_send_text(&mut p1, &text).await;
        let err = loop {
            let v = ws_recv_json(&mut p1).await;
            if v["type"] == "error" {
                break v;
            }
        };
        assert_eq!(err["code"], expected_code, "text {text:?}");
        assert!(err["message"].as_str().is_some_and(|m| !m.is_empty()));
    }
    ws_send_json(&mut p1, &json!({"type":"ping"})).await;
    assert_eq!(ws_recv_type(&mut p1, "pong").await["last_intent_seq"], 1, "bad input not queued");
    assert_eq!(http_get(addr, "/api/interface/events?after=0").await.json().as_array().unwrap().len(), 1);

    // Proposal idempotency across two phones + desktop decision from published state.
    // p-1 is already accepted in state seq 3 -> refused locally.
    ws_send_json(&mut p2, &json!({"type":"proposal_accept","id":"p-1"})).await;
    let ack = ws_recv_json(&mut p2).await;
    assert_eq!(ack["type"], "ack");
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");
    assert_eq!(ack["id"], "p-1");
    // First phone decision for p-2 wins; duplicate from p1 is refused and not queued.
    ws_send_json(&mut p2, &json!({"type":"proposal_accept","id":"p-2"})).await;
    let ack = ws_recv_json(&mut p2).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["seq"], 2);
    assert_eq!(ack["id"], "p-2");
    ws_send_json(&mut p1, &json!({"type":"proposal_reject","id":"p-2"})).await;
    let ack = ws_recv_json(&mut p1).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");
    let evj = http_get(addr, "/api/interface/events?after=0").await.json();
    assert_eq!(evj.as_array().unwrap().len(), 2);
    assert_eq!(evj[1]["type"], "proposal_accept");
    assert_eq!(evj[1]["id"], "p-2");
    let sj = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(sj["connected_phones"], 2);
    assert_eq!(sj["last_state_seq"], 3);
    assert_eq!(sj["last_intent_seq"], 2);
    assert_eq!(sj["queued_events"], 2);
    assert_eq!(sj["duplicates_rejected"], 2);
    assert_eq!(sj["tts"]["speaking"], false);

    // Disconnect cleanup: both phones close, status returns to zero; then graceful shutdown.
    let _ = p1.send(Message::Close(None)).await;
    let _ = p2.send(Message::Close(None)).await;
    drop(p1);
    drop(p2);
    wait_until("interface phones to disconnect", || async {
        let r = http_get(addr, "/api/interface/status").await;
        r.status == 200 && r.json()["connected_phones"] == 0
    })
    .await;
    let status = http_get(addr, "/api/status").await.json();
    assert_eq!(status["connected_devices"], 0);
    assert_eq!(status["sensing"], false);
    stop_server(server).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loopback_binary_limits_snapshot_atomic_failure_and_role_isolation() {
    let dir = TestDir::new("server-out");
    let out_path = dir.path.join("out");
    let mut cfg = test_config();
    cfg.out = Some(out_path.clone());
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    let server = start_server(cfg).await;
    let addr = server.addr();
    let canonical_out = std::fs::canonicalize(&out_path).unwrap();

    // Camera device joins with the fixed token.
    let mut cam = ws_connect(addr, &format!("/ws?token={TEST_TOKEN}&device=cam&role=camera"))
        .await
        .expect("camera ws connect");
    let neg = ws_recv_type(&mut cam, "negotiate").await;
    assert_eq!(neg["max_frame_bytes"], MAX_FRAME_BYTES as u64);
    assert_eq!(neg["max_audio_bytes"], MAX_AUDIO_BYTES as u64);
    let st = ws_recv_type(&mut cam, "status").await;
    assert_eq!(st["role"], "camera");

    let jpeg = vec![0xFFu8, 0xD8, 0xAA, 0xBB, 0xCC, 0xFF, 0xD9];
    let png = vec![0x89u8, b'P', b'N', b'G', 1, 2, 3, 4];
    let rgb = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]; // 2x2x3
    let frame_msg = |seq: u32, w: u16, h: u16, format: FrameFormat, payload: &[u8]| {
        encode_frame(
            FrameHeader {
                seq,
                timestamp_us: 1_700_000_000_000_000 + seq as u64 * 33_333,
                width: w,
                height: h,
                format,
                payload_len: payload.len() as u32,
            },
            payload,
        )
        .unwrap()
    };

    // Frame 1 (JPEG): accepted, saved atomically, ack reports saved:true and ingest_seq.
    ws_send_binary(&mut cam, frame_msg(1, 8, 8, FrameFormat::Jpeg, &jpeg)).await;
    let ack = ws_recv_ack(&mut cam, "frame", 1).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["saved"], true);
    assert_eq!(ack["ingest_seq"], 1);
    let f1 = canonical_out.join("frame-00000001.jpg");
    assert_eq!(std::fs::read(&f1).unwrap(), jpeg);
    tokio::time::sleep(Duration::from_millis(40)).await;

    // Frame 2 (PNG) and frame 3 (RGB) over the real socket.
    ws_send_binary(&mut cam, frame_msg(2, 4, 4, FrameFormat::Png, &png)).await;
    let ack = ws_recv_ack(&mut cam, "frame", 2).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["saved"], true);
    assert_eq!(ack["ingest_seq"], 2);
    assert_eq!(std::fs::read(canonical_out.join("frame-00000002.png")).unwrap(), png);
    tokio::time::sleep(Duration::from_millis(40)).await;
    ws_send_binary(&mut cam, frame_msg(3, 2, 2, FrameFormat::Rgb, &rgb)).await;
    let ack = ws_recv_ack(&mut cam, "frame", 3).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["saved"], true);
    assert_eq!(ack["ingest_seq"], 3);
    assert_eq!(std::fs::read(canonical_out.join("frame-00000003.rgb")).unwrap(), rgb);

    // Status + control API reflect exactly the saved frames / payloads.
    let status = http_get(addr, "/api/status").await.json();
    assert_eq!(status["frames"]["total_accepted"], 3);
    assert_eq!(status["frames"]["snapshots_saved"], 3);
    assert_eq!(status["frames"]["ring_count"], 3);
    let latest = &status["frames"]["latest"];
    assert_eq!(latest["ingest_seq"], 3);
    assert_eq!(latest["format"], "rgb");
    assert_eq!(latest["width"], 2);
    assert_eq!(latest["height"], 2);
    assert_eq!(latest["payload_len"], 12);
    assert_eq!(latest["device_id"], "dev-1");
    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, jpeg, "/api/frame/latest returns the latest JPEG frame");
    assert_eq!(r.header("x-scarpa-format"), Some("jpeg"));
    assert_eq!(r.header("content-type"), Some("image/jpeg"));
    // Snapshot JSON reports sha256 of the latest payload (RGB here) and saved path.
    let snap = http_post_json(addr, "/api/snapshot", "").await;
    assert_eq!(snap.status, 200);
    let sn = snap.json();
    assert_eq!(sn["schema"], "scarpa.relay.snapshot/1");
    assert_eq!(sn["snapshot"]["format"], "rgb");
    assert_eq!(sn["snapshot"]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(std::fs::read(sn["path"].as_str().unwrap()).unwrap(), rgb);

    // Interface role: refuses SCF1 frames, accepts SCA1 audio, malformed binary typed + survives.
    let mut phone = open_phone(addr, "phone-bin").await;
    ws_send_binary(&mut phone, frame_msg(1, 8, 8, FrameFormat::Jpeg, &jpeg)).await;
    let err = ws_recv_type(&mut phone, "error").await;
    assert_eq!(err["code"], "role_not_allowed");

    let audio = |seq: u32, codec: AudioCodec, payload: &[u8]| {
        encode_audio(
            AudioHeader {
                seq,
                timestamp_us: 123,
                codec,
                payload_len: payload.len() as u32,
            },
            payload,
        )
        .unwrap()
    };
    ws_send_binary(&mut phone, audio(1, AudioCodec::Pcm16Mono16k, &vec![0u8; 64])).await;
    let ack = ws_recv_ack(&mut phone, "audio", 1).await;
    assert_eq!(ack["accepted"], true);
    ws_send_binary(&mut phone, audio(2, AudioCodec::WebmOpus, &[1u8, 2, 3])).await;
    assert_eq!(ws_recv_ack(&mut phone, "audio", 2).await["accepted"], true);

    for (bytes, expected_code) in [
        (vec![1u8, 2, 3], "truncated"),
        (b"XXXX".to_vec(), "bad_magic"),
        (vec![b'S', b'C', b'F', b'1', 0, 0], "truncated"),
        (raw_frame_header(9, 8, 8, 3, 0, 1), "unsupported_format"),
        (raw_frame_header(9, 8, 8, 0, 1, 1), "reserved_non_zero"),
        (raw_frame_header(9, 0, 8, 0, 0, 1), "zero_dimension"),
        (raw_frame_header(9, 8, 8, 0, 0, (MAX_FRAME_BYTES + 1) as u32), "payload_too_large"),
        (raw_frame_header(9, 8, 8, 0, 0, 4), "length_mismatch"),
        (raw_audio_header(9, 0, 1), "pcm_length_mismatch"),
        (raw_audio_header(9, 0, 2), "length_mismatch"),
    ] {
        ws_send_binary(&mut phone, bytes).await;
        let err = ws_recv_type(&mut phone, "error").await;
        assert_eq!(err["code"], expected_code, "binary rejection");
    }
    // Socket still works after all malformed frames.
    ws_send_json(&mut phone, &json!({"type":"ping"})).await;
    assert_eq!(ws_recv_type(&mut phone, "pong").await["type"], "pong");
    ws_send_binary(&mut phone, audio(3, AudioCodec::Pcm16Mono16k, &vec![1u8; 2])).await;
    assert_eq!(ws_recv_ack(&mut phone, "audio", 3).await["accepted"], true);

    let st = http_get(addr, "/api/status").await.json();
    assert_eq!(st["frames"]["audio_chunks"], 3);
    assert_eq!(st["frames"]["audio_bytes"], 64 + 3 + 2);
    // 1 role refusal + 8 malformed frame-magic messages = 9 rejected frames; the two
    // malformed SCA1 messages are counted as rejected audio chunks.
    assert_eq!(st["frames"]["total_rejected"], 9);
    assert_eq!(st["frames"]["audio_rejected"], 2);
    assert_eq!(st["frames"]["total_accepted"], 3, "audio/frames refused for interface not accepted");

    // Snapshot write failure: remove the out dir, next camera frame is rejected typed,
    // acked accepted:false/saved:false, nothing partial left, and the next frame recovers.
    std::fs::remove_dir_all(&canonical_out).unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let fail_payload = vec![0xDEu8, 0xAD, 0xBE, 0xEF, 0xFF, 0xD9];
    ws_send_binary(&mut cam, frame_msg(4, 8, 8, FrameFormat::Jpeg, &fail_payload)).await;
    let mut saw_error = false;
    let ack = loop {
        let v = if saw_error { ws_recv_json(&mut cam).await } else { ws_recv_json(&mut cam).await };
        if v["type"] == "error" {
            assert_eq!(v["code"], "snapshot_write_failed");
            saw_error = true;
            continue;
        }
        if v["type"] == "ack" && v["kind"] == "frame" && v["seq"] == 4 {
            break v;
        }
    };
    assert!(saw_error, "snapshot failure must send a typed error first");
    assert_eq!(ack["accepted"], false);
    assert_eq!(ack["reason"], "snapshot_write_failed");
    assert_eq!(ack["saved"], false);
    assert!(!canonical_out.exists(), "failed write must not leave a directory/file behind");
    let st = http_get(addr, "/api/status").await.json();
    assert_eq!(st["frames"]["total_accepted"], 3, "failed snapshot frame not accepted");
    assert_eq!(st["frames"]["snapshot_write_errors"], 1);
    assert_eq!(st["frames"]["latest"]["ingest_seq"], 3, "ring latest unchanged by failed frame");

    // Recreate out dir; next accepted frame consumes ingest seq 5 and is the only file.
    std::fs::create_dir_all(&canonical_out).unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let rec_payload = vec![0xFF, 0xD8, 0x11, 0x22, 0x33, 0xFF, 0xD9];
    ws_send_binary(&mut cam, frame_msg(5, 8, 8, FrameFormat::Jpeg, &rec_payload)).await;
    let ack = ws_recv_ack(&mut cam, "frame", 5).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["saved"], true);
    assert_eq!(ack["ingest_seq"], 5);
    let entries: Vec<String> = std::fs::read_dir(&canonical_out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["frame-00000005.jpg"]);
    assert_eq!(std::fs::read(canonical_out.join("frame-00000005.jpg")).unwrap(), rec_payload);

    // Disconnect cleanup and graceful shutdown.
    let _ = cam.send(Message::Close(None)).await;
    let _ = phone.send(Message::Close(None)).await;
    drop(cam);
    drop(phone);
    wait_until("all devices to disconnect", || async {
        let r = http_get(addr, "/api/status").await;
        r.status == 200 && r.json()["connected_devices"] == 0
    })
    .await;
    stop_server(server).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_pairing_single_use_rotation_lockout_and_token_revoke_contract() {
    // ---- Server A: single-use code, rotate, revoke, secret redaction ----
    let server = start_server(test_config()).await;
    let addr = server.addr();

    let st = http_get(addr, "/api/status").await;
    assert_eq!(st.status, 200);
    let sj = st.json();
    assert_eq!(sj["schema"], "scarpa.relay/1");
    assert_eq!(sj["pairing"]["token"], TEST_TOKEN);
    let code = sj["pairing"]["code"].as_str().expect("code on loopback").to_string();
    assert_eq!(code.len(), 6);
    assert_eq!(sj["pairing"]["code_used"], false);
    assert_eq!(sj["pairing"]["code_locked"], false);
    assert_eq!(sj["pairing"]["revoked"], false);
    assert_eq!(sj["tls"], false);
    let local_url = sj["urls"]["local"].as_str().unwrap();
    assert_eq!(local_url, format!("http://127.0.0.1:{}/join?token={TEST_TOKEN}", addr.port()));

    // Wrong token via WS is 401 invalid_token; wrong code via WS is 401 invalid_code.
    let wrong_code = if code == "000000" { "000001" } else { "000000" };
    let err = ws_connect(addr, "/ws/phone?token=nope&device=x").await.err().unwrap();
    let (status, json) = ws_refusal(err);
    assert_eq!((status, json["code"].as_str()), (401, Some("invalid_token")));
    let err = ws_connect(addr, &format!("/ws/phone?code={wrong_code}&device=x")).await.err().unwrap();
    let (status, json) = ws_refusal(err);
    assert_eq!((status, json["code"].as_str()), (401, Some("invalid_code")));

    // Correct code exchange succeeds once; reuse answers 401 code_used (HTTP + WS).
    let r = http_post_json(addr, "/api/pair", &json!({"code": code}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["ok"], true);
    assert_eq!(r.json()["token"], TEST_TOKEN);
    let r = http_post_json(addr, "/api/pair", &json!({"code": code}).to_string()).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["code"], "code_used");
    let err = ws_connect(addr, &format!("/ws/phone?code={code}&device=x")).await.err().unwrap();
    let (status, json) = ws_refusal(err);
    assert_eq!((status, json["code"].as_str()), (401, Some("code_used")));
    assert_eq!(http_get(addr, "/api/status").await.json()["pairing"]["code_used"], true);

    // Rotate: old token stops working, new token+code issued and fresh code is single-use.
    let old_token = TEST_TOKEN.to_string();
    let r = http_req(addr, "POST", "/api/token/rotate", &[], &[]).await;
    assert_eq!(r.status, 200);
    let rot = r.json();
    assert_eq!(rot["ok"], true);
    let token2 = rot["token"].as_str().expect("rotated token").to_string();
    assert_eq!(token2.len(), 32);
    assert_ne!(token2, old_token);
    let err = ws_connect(addr, &format!("/ws/phone?token={old_token}&device=x")).await.err().unwrap();
    let (status, json) = ws_refusal(err);
    assert_eq!((status, json["code"].as_str()), (401, Some("invalid_token")));
    let status2 = http_get(addr, "/api/status").await.json();
    let code2 = status2["pairing"]["code"].as_str().unwrap().to_string();
    assert_ne!(code2, code);
    assert_eq!(status2["pairing"]["code_used"], false);
    let r = http_post_json(addr, "/api/pair", &json!({"code": code2}).to_string()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["token"], token2);
    let r = http_post_json(addr, "/api/pair", &json!({"code": code2}).to_string()).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.json()["code"], "code_used");

    // Connect a phone with the rotated token; then revoke token: error + close 1008.
    let mut phone = open_phone_with_token(addr, &token2, "revoke-phone").await;
    let r = http_req(addr, "POST", "/api/revoke", &[], &[]).await;
    assert_eq!(r.status, 200);
    let revoked = r.json();
    assert_eq!(revoked["revoked"], "token");
    assert_eq!(revoked["disconnected"], 1);
    let err = ws_recv_type(&mut phone, "error").await;
    assert_eq!(err["code"], "token_revoked");
    match ws_recv(&mut phone).await {
        Message::Close(Some(frame)) => {
            assert_eq!(u16::from(frame.code), 1008);
            assert_eq!(frame.reason.as_str(), "token_revoked");
        }
        other => panic!("expected close 1008 after token_revoked, got {other:?}"),
    }
    // New WS with revoked token is 403 token_revoked; /api/pair with unspent code is 403 too.
    let err = ws_connect(addr, &format!("/ws/phone?token={token2}&device=x")).await.err().unwrap();
    let (status, json) = ws_refusal(err);
    assert_eq!((status, json["code"].as_str()), (403, Some("token_revoked")));
    let r = http_req(addr, "POST", "/api/token/rotate", &[], &[]).await;
    assert_eq!(r.status, 200);
    let token3 = r.json()["token"].as_str().unwrap().to_string();
    assert_ne!(token3, token2);
    let mut phone3 = open_phone_with_token(addr, &token3, "after-rotate").await;
    let _ = phone3.send(Message::Close(None)).await;
    drop(phone3);
    drop(phone);
    stop_server(server).await;

    // ---- Server B: five wrong codes lock only this source for 60 s; token URL still works ----
    let server = start_server(test_config()).await;
    let addr = server.addr();
    let code = http_get(addr, "/api/status").await.json()["pairing"]["code"]
        .as_str()
        .unwrap()
        .to_string();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for attempt in 1..=CODE_MAX_FAILURES {
        let r = http_post_json(addr, "/api/pair", &json!({"code": wrong}).to_string()).await;
        if attempt < CODE_MAX_FAILURES {
            assert_eq!(r.status, 401, "attempt {attempt}");
            assert_eq!(r.json()["code"], "invalid_code");
        } else {
            assert_eq!(r.status, 429, "5th wrong attempt starts the lockout");
            assert_eq!(r.json()["code"], "too_many_attempts");
        }
    }
    // Correct code from the locked source is refused 429 (and not consumed).
    let r = http_post_json(addr, "/api/pair", &json!({"code": code}).to_string()).await;
    assert_eq!(r.status, 429);
    assert_eq!(r.json()["code"], "too_many_attempts");
    let s = http_get(addr, "/api/status").await.json();
    assert_eq!(s["pairing"]["code_locked"], true);
    assert_eq!(s["pairing"]["code_used"], false);
    // Token URL remains valid despite the code lockout.
    let mut phone = open_phone(addr, "lockout-token-phone").await;
    let _ = phone.send(Message::Close(None)).await;
    drop(phone);
    // Rotate: fresh code, but the locked loopback source bucket persists across rotation.
    let r = http_req(addr, "POST", "/api/token/rotate", &[], &[]).await;
    assert_eq!(r.status, 200);
    let token4 = r.json()["token"].as_str().unwrap().to_string();
    let code4 = http_get(addr, "/api/status").await.json()["pairing"]["code"]
        .as_str()
        .unwrap()
        .to_string();
    let r = http_post_json(addr, "/api/pair", &json!({"code": code4}).to_string()).await;
    assert_eq!(r.status, 429, "source lockout persists until its 60 s expiry");
    let mut phone4 = open_phone_with_token(addr, &token4, "post-rotate-phone").await;
    let _ = phone4.send(Message::Close(None)).await;
    drop(phone4);
    stop_server(server).await;
}

async fn open_phone_with_token(addr: SocketAddr, token: &str, device: &str) -> Ws {
    let mut ws = ws_connect(addr, &format!("/ws/phone?token={token}&device={device}"))
        .await
        .expect("phone ws connect");
    assert_eq!(ws_recv_type(&mut ws, "negotiate").await["protocol"], 1);
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["role"], "interface");
    assert_eq!(st["paired"], true);
    ws
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_stop_and_interrupt_are_ordered_under_real_socket_backpressure() {
    let server = start_server(test_config()).await;
    let addr = server.addr();
    let mut phone = open_phone(addr, "tts-phone").await;

    // Fill the phone's bounded audio queue/budget while the client is not reading.
    let chunk_payload = vec![0x55u8; 32_768];
    let b64 = base64::engine::general_purpose::STANDARD.encode(&chunk_payload);
    let mut total_chunks = 0u64;
    let mut total_dropped = 0u64;
    let mut epoch = 0u64;
    let mut last_seq = 0u32;
    let mut saw_drop = false;
    for req in 0..48u64 {
        let chunks: Vec<Value> = (0..MAX_TTS_CHUNKS_PER_REQUEST)
            .map(|j| {
                json!({
                    "audio_base64": b64,
                    "codec": "pcm16",
                    "sample_rate": 16000,
                    "timestamp_us": req * 10 + j as u64
                })
            })
            .collect();
        let body = json!({"chunks": chunks}).to_string();
        let r = http_post(addr, "/api/interface/say", Some("application/json"), body.as_bytes()).await;
        assert_eq!(r.status, 200, "req {req}: {}", r.text());
        let j = r.json();
        assert_eq!(j["ok"], true);
        assert_eq!(j["chunks"], MAX_TTS_CHUNKS_PER_REQUEST);
        assert_eq!(j["phones"], 1);
        assert_eq!(j["seqs"].as_array().unwrap().len(), MAX_TTS_CHUNKS_PER_REQUEST);
        let queued = j["queued"].as_u64().unwrap();
        let dropped = j["dropped"].as_u64().unwrap();
        assert_eq!(queued + dropped, MAX_TTS_CHUNKS_PER_REQUEST as u64);
        if req == 0 {
            epoch = j["epoch"].as_u64().unwrap();
            assert_eq!(epoch, 1);
        } else {
            assert_eq!(j["epoch"], epoch, "active speech keeps epoch");
        }
        total_chunks += MAX_TTS_CHUNKS_PER_REQUEST as u64;
        total_dropped += dropped;
        last_seq = j["seqs"].as_array().unwrap().last().unwrap().as_u64().unwrap() as u32;
        if dropped > 0 {
            saw_drop = true;
            break;
        }
    }
    assert!(saw_drop, "phone queue must fill while the socket is not drained");
    assert!(total_dropped > 0);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], true);
    assert_eq!(st["tts"]["epoch"], epoch);
    assert_eq!(st["tts"]["chunks_sent"], total_chunks);
    assert_eq!(st["tts"]["last_seq"], last_seq);

    // DELETE stop returns promptly even while the phone task is blocked on a full socket.
    let start = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(2), http_delete(addr, "/api/interface/say"))
        .await
        .expect("DELETE /say must not block on socket backpressure");
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(r.status, 200, "{}", r.text());
    let stop_resp = r.json();
    assert_eq!(stop_resp["ok"], true);
    assert_eq!(stop_resp["stopped"], true);
    assert_eq!(stop_resp["phones"], 1);
    assert_eq!(stop_resp["speaking"], false);

    // Drain the phone: in-flight frames may precede tts_stop, but no old-epoch binary
    // (seq <= last_seq) may follow tts_stop, and the task discards queued old-epoch audio.
    let mut saw_stop = None;
    let mut post_stop_binary = 0usize;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && saw_stop.is_none() {
        match ws_try_recv(&mut phone, Duration::from_millis(200)).await {
            Some(Message::Binary(_)) => continue,
            Some(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == "tts_stop" {
                    assert_eq!(v["reason"], "stopped");
                    assert_eq!(v["epoch"], epoch);
                    saw_stop = Some(v);
                }
            }
            Some(Message::Ping(_)) | Some(Message::Pong(_)) | Some(Message::Frame(_)) => {}
            Some(Message::Close(c)) => panic!("closed while draining TTS: {c:?}"),
            None => {}
        }
    }
    assert!(saw_stop.is_some(), "tts_stop must be delivered under socket backpressure");
    // After tts_stop, allow draining any residual frames for a short bounded window.
    let post_deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < post_deadline {
        match ws_try_recv(&mut phone, Duration::from_millis(50)).await {
            Some(Message::Binary(b)) => {
                let d = decode_scv1(&b).expect("server binary is valid SCV1");
                if d.header.seq <= last_seq {
                    post_stop_binary += 1;
                }
            }
            Some(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                assert_ne!(v["type"], "tts_begin", "no new epoch before a new say");
            }
            Some(Message::Ping(_)) | Some(Message::Pong(_)) | Some(Message::Frame(_)) => {}
            Some(Message::Close(c)) => panic!("closed after stop: {c:?}"),
            None => break,
        }
    }
    assert_eq!(post_stop_binary, 0, "queued old-epoch SCV1 frames must not follow tts_stop");

    // Task drains/skips the stopped queue, releasing all budget to zero.
    wait_until("stopped TTS queue bytes to drain to zero", || async {
        let r = http_get(addr, "/api/interface/status").await;
        r.status == 200
            && r.json()["tts"]["queued_bytes_total"] == 0
            && r.json()["tts"]["speaking"] == false
    })
    .await;
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["epoch"], epoch);
    assert_eq!(st["tts"]["last_seq"], last_seq);
    assert!(st["tts"]["dropped"].as_u64().unwrap() >= total_dropped);
    assert_eq!(st["tts"]["queued_bytes_total"], 0);
    assert_eq!(st["phones"][0]["tts_queued_bytes"], 0);

    // New speech after stop: new epoch, tts_begin precedes SCV1, seq continues.
    let tiny_b64 = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3, 4]);
    let r = http_post_json(
        addr,
        "/api/interface/say",
        &json!({"audio_base64": tiny_b64, "codec": "pcm16", "sample_rate": 16000}).to_string(),
    )
    .await;
    assert_eq!(r.status, 200);
    let say2 = r.json();
    let epoch2 = say2["epoch"].as_u64().unwrap();
    assert_eq!(epoch2, epoch + 1);
    assert_eq!(say2["seqs"], json!([last_seq + 1]));
    assert_eq!(say2["queued"], 1);
    assert_eq!(say2["dropped"], 0);
    let first = ws_recv_json(&mut phone).await;
    assert_eq!(first["type"], "tts_begin");
    assert_eq!(first["epoch"], epoch2);
    match ws_recv(&mut phone).await {
        Message::Binary(b) => {
            let d = decode_scv1(&b).unwrap();
            assert_eq!(d.header.seq, last_seq + 1);
            assert_eq!(d.payload, vec![1u8, 2, 3, 4]);
        }
        other => panic!("expected SCV1 after tts_begin, got {other:?}"),
    }

    // Phone interrupt intent: ack queued and tts_stop reason "interrupt" for epoch2.
    ws_send_json(&mut phone, &json!({"type":"interrupt"})).await;
    let mut got_ack = false;
    let mut got_stop = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !(got_ack && got_stop) {
        match ws_try_recv(&mut phone, Duration::from_millis(200)).await {
            Some(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                match v["type"].as_str() {
                    Some("ack") if v["kind"] == "interrupt" => {
                        assert_eq!(v["ok"], true);
                        got_ack = true;
                    }
                    Some("tts_stop") => {
                        assert_eq!(v["reason"], "interrupt");
                        assert_eq!(v["epoch"], epoch2);
                        got_stop = true;
                    }
                    _ => {}
                }
            }
            Some(Message::Binary(_)) => {}
            Some(_) => {}
            None => {}
        }
    }
    assert!(got_ack && got_stop, "interrupt ack={got_ack} stop={got_stop}");
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], false);

    // cancel_run also stops TTS and queues the intent.
    let r = http_post_json(
        addr,
        "/api/interface/say",
        &json!({"audio_base64": tiny_b64, "codec": "pcm16", "sample_rate": 16000}).to_string(),
    )
    .await;
    let epoch3 = r.json()["epoch"].as_u64().unwrap();
    assert_eq!(epoch3, epoch2 + 1);
    // Drain the tts_begin + binary from this say first.
    let _ = ws_recv_type(&mut phone, "tts_begin").await;
    match ws_recv(&mut phone).await {
        Message::Binary(_) => {}
        other => panic!("expected SCV1, got {other:?}"),
    }
    ws_send_json(&mut phone, &json!({"type":"cancel_run"})).await;
    let mut got_stop3 = false;
    let mut got_ack3 = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !(got_stop3 && got_ack3) {
        match ws_try_recv(&mut phone, Duration::from_millis(200)).await {
            Some(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                match v["type"].as_str() {
                    Some("tts_stop") => {
                        assert_eq!(v["reason"], "cancel_run");
                        assert_eq!(v["epoch"], epoch3);
                        got_stop3 = true;
                    }
                    Some("ack") if v["kind"] == "cancel_run" => {
                        assert_eq!(v["ok"], true);
                        got_ack3 = true;
                    }
                    _ => {}
                }
            }
            Some(Message::Binary(_)) => {}
            Some(_) => {}
            None => {}
        }
    }
    assert!(got_ack3 && got_stop3, "cancel_run ack={got_ack3} stop={got_stop3}");

    // State publish with tts.speaking=false stops active speech with reason "state";
    // a stale speaking:false snapshot does not stop it.
    let r = http_post_json(
        addr,
        "/api/interface/say",
        &json!({"audio_base64": tiny_b64, "codec": "pcm16", "sample_rate": 16000}).to_string(),
    )
    .await;
    let epoch4 = r.json()["epoch"].as_u64().unwrap();
    assert_eq!(epoch4, epoch3 + 1);
    let _ = ws_recv_type(&mut phone, "tts_begin").await;
    match ws_recv(&mut phone).await {
        Message::Binary(_) => {}
        other => panic!("expected SCV1, got {other:?}"),
    }
    let mut truthful = minimal_state(1);
    truthful.tts.speaking = true;
    assert_eq!(
        http_post_json(addr, "/api/interface/state", &serde_json::to_string(&truthful).unwrap()).await.status,
        200
    );
    let stale = json!({"schema":"scarpa.phone/1","seq":0,"tts":{"speaking":false,"seq":0}});
    let r = http_post_json(addr, "/api/interface/state", &stale.to_string()).await;
    assert_eq!(r.status, 409);
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], true);
    let mut stop_state = minimal_state(2);
    stop_state.tts.speaking = false;
    let r = http_post_json(addr, "/api/interface/state", &serde_json::to_string(&stop_state).unwrap()).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let stop_msg = loop {
        let v = ws_recv_json(&mut phone).await;
        if v["type"] == "tts_stop" {
            break v;
        }
    };
    assert_eq!(stop_msg["reason"], "state");
    assert_eq!(stop_msg["epoch"], epoch4);
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], false);

    let _ = phone.send(Message::Close(None)).await;
    drop(phone);
    wait_until("TTS phone disconnect", || async {
        let r = http_get(addr, "/api/interface/status").await;
        r.status == 200 && r.json()["connected_phones"] == 0
    })
    .await;
    stop_server(server).await;
}

// ---------------------------------------------------------------------------
// J. Independent no-outbound / no-cloud invariant scan
// ---------------------------------------------------------------------------

#[test]
fn independent_source_invariant_no_outbound_clients_or_public_endpoints() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).unwrap();
    let runtime_deps = manifest.split("[dev-dependencies]").next().unwrap();
    for dep in [
        "reqwest", "ureq", "surf", "curl", "isahc", "hyper-rustls", "openssl", "native-tls",
        "webpki-roots", "trust-dns", "hickory",
    ] {
        assert!(
            !runtime_deps.contains(&format!("{dep} ")) && !runtime_deps.contains(&format!("{dep}=")),
            "runtime dependency section must not contain outbound client crate {dep}"
        );
    }
    let mut sources: Vec<(String, String)> = Vec::new();
    for entry in std::fs::read_dir(crate_dir.join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            sources.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
    assert!(sources.len() >= 12, "expected all relay modules, found {}", sources.len());
    for (name, text) in &sources {
        for forbidden in [
            "reqwest::",
            "ureq::",
            "hyper::Client",
            "hyper_util::client",
            "surf::",
            "curl::",
            "std::process::Command",
            "TcpStream::connect(",
            "tokio::net::UdpSocket::bind",
        ] {
            assert!(!text.contains(forbidden), "{name} contains forbidden {forbidden:?}");
        }
        if text.contains("TcpStream::connect_timeout") {
            assert_eq!(name, "client.rs", "only the loopback status client may dial out");
            assert!(text.contains("loopback_socket"));
        }
        if text.contains("UdpSocket") {
            assert_eq!(name, "net.rs", "only the LAN route probe may open a UDP socket");
            assert!(!text.contains(".send(") && !text.contains(".send_to("), "UDP probe must send zero packets");
            assert!(text.contains("192.0.2.1:9"));
        }
        for host in [
            "8.8.8.8", "1.1.1.1", "google.com", "cloudflare", "amazonaws", "github.com",
            "huggingface.co", "crates.io",
        ] {
            assert!(!text.contains(host), "{name} mentions external host {host}");
        }
        assert!(
            !text.contains("http://") && !text.contains("https://"),
            "{name} contains an absolute URL literal"
        );
    }

    // The embedded phone page equals the asset and has no external resource or storage use.
    let page_asset = std::fs::read_to_string(crate_dir.join("assets").join("index.html")).unwrap();
    assert_eq!(page_asset, scarpa_relay::page::PAGE_HTML);
    for forbidden in [
        "http://", "https://", "//cdn", "googleapis", "unpkg", "jsdelivr", "cdnjs",
        "analytics", "telemetry", "XMLHttpRequest", "sendBeacon", "<script src", "<link ",
        "@import", "url(", "eval(", "document.cookie", "localStorage", "sessionStorage",
        "importScripts", "indexedDB",
    ] {
        assert!(!page_asset.contains(forbidden), "page contains forbidden {forbidden:?}");
    }
    assert_eq!(page_asset.matches("fetch(").count(), 1, "page has only the same-origin pairing fetch");
    assert!(page_asset.contains("fetch('/api/pair'"));
    for entry in std::fs::read_dir(&crate_dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.ends_with(".js"), "unexpected JS file {name} (page must stay inline)");
        assert_ne!(name, "package.json");
        assert!(!name.starts_with("node_modules"));
    }

    // The status client refuses every non-loopback host before any socket is created.
    for host in ["192.168.1.23", "10.0.0.5", "example.com", "8.8.8.8", "0.0.0.0", "::"] {
        assert!(
            scarpa_relay::client::loopback_socket(host, 47653).is_err(),
            "status client must refuse non-loopback host {host}"
        );
    }
    assert!(scarpa_relay::client::loopback_socket("127.0.0.1", 47653).is_ok());
    assert!(scarpa_relay::client::loopback_socket("::1", 47653).is_ok());
}
