//! Phase 1 relay bridge tests: SCV1 frames, scarpa.phone/1 state validation and
//! broadcast, intent queue + after-seq, proposal idempotency, TTS forwarding/stopping,
//! interface auth/roles, and no-phone/backpressure bounds.

mod common;

use std::time::Duration;

use axum::http::HeaderMap;
use base64::Engine as _;
use common::*;
use futures_util::{SinkExt, StreamExt};
use scarpa_relay::error::RelayError;
use scarpa_relay::interface::{
    Decision, InterfaceBridge, InterfaceOut, InterfaceState, TtsChunkInput,
    MAX_DECIDED_PROPOSALS, MAX_STATE_BODY_BYTES, MAX_TTS_QUEUED_BYTES_PER_PHONE,
    MAX_TTS_QUEUED_BYTES_TOTAL, MAX_TTS_TOTAL_PAYLOAD,
};
use scarpa_relay::protocol::{
    decode_scv1, encode_scv1, AudioCodec, Scv1Header, TtsCodec, MAX_TTS_BYTES, SCV1_HEADER_LEN,
};
use scarpa_relay::registry::Role;
use scarpa_relay::server::{authorize_control, ControlAuth, RelayServer};
use scarpa_relay::state::{RelayState, ServerConfig, TokenSpec};
use scarpa_relay::token::SessionAuth;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

async fn start_with(f: impl FnOnce(&mut ServerConfig)) -> RelayServer {
    let mut cfg = test_config();
    f(&mut cfg);
    RelayServer::start(cfg).await.expect("start server")
}

fn state_at(seq: u64, status: &str) -> Value {
    json!({
        "schema": "scarpa.phone/1",
        "seq": seq,
        "plan": {"name": "Hana House", "sheets": ["A101 General arrangement"], "active_space": "Living room"},
        "agent": {"id": "scarpa-agent", "name": "Scarpa Agent", "status": status},
        "transcript": [
            {"id": "t1", "role": "system", "text": "Ready.", "at_seq": 1},
            {"id": "t2", "role": "user", "text": "What's selected?", "at_seq": 2}
        ],
        "proposals": [
            {"id": "p-1", "agent": "Scarpa Agent", "summary": "Extend partition", "affected_ids": ["w-1"], "register_delta": "DERIVED +1", "state": "pending", "created_seq": 3}
        ],
        "register": {"facts": ["a"], "derived": ["b"], "estimates": [], "proposed": ["c"], "not_claimed": ["d"]},
        "errors": {"error": 0, "warn": 1, "info": 2},
        "camera": {"sensing": false, "calibration": "known", "device": "phone-back", "last_frame_ms": null},
        "tts": {"speaking": false, "seq": 0}
    })
}

async fn open_phone(addr: std::net::SocketAddr, device: &str) -> Ws {
    let mut ws = ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device={device}"))
        .await
        .expect("phone ws connect");
    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["type"], "negotiate");
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["role"], "interface");
    assert_eq!(st["paired"], true);
    ws
}

async fn publish(addr: std::net::SocketAddr, state: &Value) -> HttpResponse {
    http_post_json(addr, "/api/interface/state", &state.to_string()).await
}

async fn recv_intent_ack(ws: &mut Ws) -> Value {
    loop {
        let v = ws_recv_json(ws).await;
        if v["type"] == "ack" && v.get("ok").is_some() {
            return v;
        }
    }
}

async fn send_intent(ws: &mut Ws, intent: Value) -> Value {
    ws_send_text(ws, &intent.to_string()).await;
    recv_intent_ack(ws).await
}

async fn recv_scv1(ws: &mut Ws) -> Vec<u8> {
    loop {
        match ws_recv(ws).await {
            Message::Binary(b) => return b.to_vec(),
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                assert_ne!(v["type"], "error", "unexpected error while waiting for SCV1: {v}");
                continue;
            }
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            Message::Close(c) => panic!("closed while waiting for SCV1: {c:?}"),
        }
    }
}

async fn recv_json_of_type(ws: &mut Ws, ty: &str) -> Value {
    ws_recv_type(ws, ty).await
}

/// Receive one binary frame and decode it strictly as `SCV1`, returning owned copies.
async fn recv_scv1_decoded(ws: &mut Ws) -> (Scv1Header, Vec<u8>) {
    let frame = recv_scv1(ws).await;
    let d = decode_scv1(&frame).unwrap();
    (d.header, d.payload.to_vec())
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn pcm_pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|i| seed.wrapping_add((i * 7) as u8)).collect()
}

fn refusal(err: tokio_tungstenite::tungstenite::Error) -> (u16, Value) {
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            let resp = *resp;
            let status = resp.status().as_u16();
            let body = resp.body().clone().unwrap_or_default();
            let json: Value = serde_json::from_slice(&body)
                .unwrap_or_else(|_| panic!("non-JSON refusal: {:?}", String::from_utf8_lossy(&body)));
            (status, json)
        }
        other => panic!("expected HTTP refusal, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// SCV1 protocol bounds
// ---------------------------------------------------------------------------

#[test]
fn scv1_header_layout_is_exact_and_roundtrips() {
    let payload = pcm_pattern(320, 3);
    let header = Scv1Header {
        seq: 0x0102_0304,
        timestamp_us: 0x0102_0304_0506_0708,
        codec: TtsCodec::Pcm16,
        sample_rate: 16000,
        payload_len: 320,
    };
    let msg = encode_scv1(header, &payload).unwrap();
    assert_eq!(msg.len(), SCV1_HEADER_LEN + 320);
    assert_eq!(SCV1_HEADER_LEN, 25);
    assert_eq!(&msg[0..4], b"SCV1");
    assert_eq!(&msg[4..8], &[0x04, 0x03, 0x02, 0x01]);
    assert_eq!(&msg[8..16], &[0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01]);
    assert_eq!(msg[16], 0); // PCM16
    assert_eq!(&msg[17..21], &16000u32.to_le_bytes());
    assert_eq!(&msg[21..25], &320u32.to_le_bytes());
    assert_eq!(&msg[25..], &payload[..]);
    let d = decode_scv1(&msg).unwrap();
    assert_eq!(d.header, header);
    assert_eq!(d.payload, &payload[..]);

    let opus = encode_scv1(
        Scv1Header {
            seq: 9,
            timestamp_us: 5,
            codec: TtsCodec::Opus,
            sample_rate: 48000,
            payload_len: 3,
        },
        &[1, 2, 3],
    )
    .unwrap();
    assert_eq!(opus[16], 1);
    assert_eq!(decode_scv1(&opus).unwrap().header.codec, TtsCodec::Opus);
    assert_eq!(TtsCodec::Opus.name(), "opus");
    assert_eq!(TtsCodec::Pcm16.name(), "pcm16");
}

#[test]
fn scv1_decode_refuses_bad_frames_typed_and_never_panics() {
    let good = encode_scv1(
        Scv1Header {
            seq: 1,
            timestamp_us: 2,
            codec: TtsCodec::Pcm16,
            sample_rate: 16000,
            payload_len: 4,
        },
        &[1, 2, 3, 4],
    )
    .unwrap();
    for n in [0usize, 1, 4, 24] {
        let err = decode_scv1(&good[..n]).unwrap_err();
        assert_eq!(err.code(), "truncated", "len {n}: {err}");
        assert!(matches!(err, RelayError::Truncated { need: 25, got } if got == n));
    }
    let mut bad_magic = good.clone();
    bad_magic[0] = b'X';
    assert_eq!(decode_scv1(&bad_magic).unwrap_err().code(), "bad_magic");

    let mut bad_codec = good.clone();
    bad_codec[16] = 2;
    assert_eq!(decode_scv1(&bad_codec).unwrap_err(), RelayError::UnsupportedCodec(2));

    for bad_rate in [0u32, 7999, 48001] {
        let mut b = good.clone();
        b[17..21].copy_from_slice(&bad_rate.to_le_bytes());
        let err = decode_scv1(&b).unwrap_err();
        assert_eq!(err.code(), "invalid_sample_rate");
        assert_eq!(err.http_status(), 400);
    }
    for ok_rate in [8000u32, 16000, 48000] {
        let m = encode_scv1(
            Scv1Header {
                seq: 1,
                timestamp_us: 0,
                codec: TtsCodec::Pcm16,
                sample_rate: ok_rate,
                payload_len: 2,
            },
            &[0, 0],
        )
        .unwrap();
        assert!(decode_scv1(&m).is_ok());
    }

    // Truncated payload / trailing bytes.
    let err = decode_scv1(&good[..good.len() - 1]).unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 4,
            actual: 3
        }
    );
    let mut extra = good.clone();
    extra.push(9);
    assert_eq!(
        decode_scv1(&extra).unwrap_err(),
        RelayError::LengthMismatch {
            declared: 4,
            actual: 5
        }
    );

    // Declared oversize (header only): refused before any allocation.
    let mut over = vec![0u8; SCV1_HEADER_LEN];
    over[0..4].copy_from_slice(b"SCV1");
    over[16] = 0;
    over[17..21].copy_from_slice(&16000u32.to_le_bytes());
    over[21..25].copy_from_slice(&(MAX_TTS_BYTES as u32 + 1).to_le_bytes());
    let err = decode_scv1(&over).unwrap_err();
    assert!(matches!(
        err,
        RelayError::PayloadTooLarge {
            kind: "tts",
            len,
            cap
        } if len == MAX_TTS_BYTES + 1 && cap == MAX_TTS_BYTES
    ));

    // Zero payload / odd PCM16 payload.
    let mut zero = vec![0u8; SCV1_HEADER_LEN];
    zero[0..4].copy_from_slice(b"SCV1");
    zero[17..21].copy_from_slice(&16000u32.to_le_bytes());
    assert_eq!(decode_scv1(&zero).unwrap_err(), RelayError::EmptyPayload("tts"));

    let odd = encode_scv1(
        Scv1Header {
            seq: 1,
            timestamp_us: 0,
            codec: TtsCodec::Opus,
            sample_rate: 48000,
            payload_len: 3,
        },
        &[1, 2, 3],
    )
    .unwrap();
    assert!(decode_scv1(&odd).is_ok());
    let mut pcm_odd = odd.clone();
    pcm_odd[16] = 0;
    assert_eq!(decode_scv1(&pcm_odd).unwrap_err(), RelayError::PcmLengthMismatch(3));

    // Encode validation.
    let err = encode_scv1(
        Scv1Header {
            seq: 1,
            timestamp_us: 0,
            codec: TtsCodec::Pcm16,
            sample_rate: 16000,
            payload_len: 3,
        },
        &[1, 2],
    )
    .unwrap_err();
    assert_eq!(
        err,
        RelayError::LengthMismatch {
            declared: 3,
            actual: 2
        }
    );
    let huge = vec![0u8; MAX_TTS_BYTES + 2];
    let err = encode_scv1(
        Scv1Header {
            seq: 1,
            timestamp_us: 0,
            codec: TtsCodec::Pcm16,
            sample_rate: 16000,
            payload_len: huge.len() as u32,
        },
        &huge,
    )
    .unwrap_err();
    assert_eq!(err.code(), "payload_too_large");
    let err = encode_scv1(
        Scv1Header {
            seq: 1,
            timestamp_us: 0,
            codec: TtsCodec::Pcm16,
            sample_rate: 100,
            payload_len: 2,
        },
        &[1, 2],
    )
    .unwrap_err();
    assert_eq!(err, RelayError::InvalidSampleRate(100));

    // Deterministic fuzz + every-byte mutation: no panics.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as u8
    };
    for len in 0..=64usize {
        for _ in 0..6 {
            let bytes: Vec<u8> = (0..len).map(|_| next()).collect();
            let _ = decode_scv1(&bytes);
        }
    }
    let valid = encode_scv1(
        Scv1Header {
            seq: 5,
            timestamp_us: 6,
            codec: TtsCodec::Pcm16,
            sample_rate: 16000,
            payload_len: 4,
        },
        &[1, 2, 3, 4],
    )
    .unwrap();
    for i in 0..valid.len() {
        for delta in [1u8, 0x80, 0xff] {
            let mut m = valid.clone();
            m[i] = m[i].wrapping_add(delta);
            let _ = decode_scv1(&m);
        }
    }
}

#[test]
fn decided_map_is_bounded_and_first_decision_wins() {
    let mut bridge = InterfaceBridge::new();
    assert!(bridge.record_decision("p-0", Decision::PhoneAccept));
    assert!(!bridge.record_decision("p-0", Decision::PhoneReject));
    for i in 1..MAX_DECIDED_PROPOSALS {
        assert!(bridge.record_decision(&format!("p-{i}"), Decision::PhoneAccept));
    }
    assert_eq!(bridge.decided.len(), MAX_DECIDED_PROPOSALS);
    assert!(!bridge.record_decision("p-0", Decision::PhoneAccept));
    // One more distinct id evicts the oldest (p-0), which can then be recorded again.
    assert!(bridge.record_decision("p-new", Decision::PhoneEdit));
    assert_eq!(bridge.decided.len(), MAX_DECIDED_PROPOSALS);
    assert!(!bridge.decided.contains_key("p-0"));
    assert!(bridge.record_decision("p-0", Decision::PhoneAccept));
}

// ---------------------------------------------------------------------------
// State validation, stale seq, duplicate
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn state_publish_accepts_valid_snapshots_and_refuses_invalid_or_oversize() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    // Minimal snapshot: defaults fill plan/agent/transcript/proposals/register/errors/
    // camera (calibration unclaimed)/tts.
    let r = publish(addr, &json!({"schema": "scarpa.phone/1", "seq": 1})).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["ok"], true);
    assert_eq!(j["seq"], 1);
    assert_eq!(j["duplicate"], false);
    assert_eq!(j["broadcast"], 0);
    assert_eq!(j["last_state_seq"], 1);

    let r = publish(addr, &state_at(2, "thinking")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["seq"], 2);

    let invalid: Vec<(Value, &str)> = vec![
        (json!({"schema": "scarpa.phone/2", "seq": 3}), "schema"),
        (json!({"schema": "scarpa.phone/1"}), "seq"),
        (json!({"schema": "scarpa.phone/1", "seq": 3, "agent": {"status": "sleeping"}}), "status"),
        (json!({"schema": "scarpa.phone/1", "seq": 3, "transcript": [{"id": "t", "role": "robot", "text": "x"}]}), "role"),
        (json!({"schema": "scarpa.phone/1", "seq": 3, "camera": {"calibration": "maybe"}}), "calibration"),
        (json!({"schema": "scarpa.phone/1", "seq": 3, "proposals": [{"id": "p", "state": "maybe"}]}), "proposal state"),
    ];
    for (bad, what) in invalid {
        let r = publish(addr, &bad).await;
        assert_eq!(r.status, 400, "{what}: {}", r.text());
        let j = r.json();
        assert_eq!(j["error"], "invalid_state", "{what}: {j}");
        assert_eq!(j["ok"], false);
    }
    // Malformed JSON.
    let r = http_post_json(addr, "/api/interface/state", "{nope").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_state");

    // Bounds.
    let long_text = "x".repeat(2001);
    let many_ids: Vec<String> = (0..33).map(|i| format!("e-{i}")).collect();
    let long_item = "r".repeat(201);
    let cases: Vec<(&str, Value)> = vec![
        ("transcript entries", json!({"schema": "scarpa.phone/1", "seq": 9, "transcript": (0..101).map(|i| json!({"id": format!("t{i}"), "role": "user", "text": "x"})).collect::<Vec<_>>()})),
        ("transcript text", json!({"schema": "scarpa.phone/1", "seq": 9, "transcript": [{"id": "t", "role": "user", "text": long_text}]})),
        ("transcript empty id", json!({"schema": "scarpa.phone/1", "seq": 9, "transcript": [{"id": "", "role": "user", "text": "x"}]})),
        ("proposal count", json!({"schema": "scarpa.phone/1", "seq": 9, "proposals": (0..41).map(|i| json!({"id": format!("p{i}"), "state": "pending"})).collect::<Vec<_>>()})),
        ("proposal duplicate", json!({"schema": "scarpa.phone/1", "seq": 9, "proposals": [{"id": "p", "state": "pending"}, {"id": "p", "state": "accepted"}]})),
        ("proposal summary", json!({"schema": "scarpa.phone/1", "seq": 9, "proposals": [{"id": "p", "state": "pending", "summary": "s".repeat(501)}]})),
        ("proposal affected ids", json!({"schema": "scarpa.phone/1", "seq": 9, "proposals": [{"id": "p", "state": "pending", "affected_ids": many_ids}]})),
        ("proposal delta", json!({"schema": "scarpa.phone/1", "seq": 9, "proposals": [{"id": "p", "state": "pending", "register_delta": "d".repeat(301)}]})),
        ("register facts", json!({"schema": "scarpa.phone/1", "seq": 9, "register": {"facts": (0..33).map(|i| format!("f{i}")).collect::<Vec<_>>()}})),
        ("register item", json!({"schema": "scarpa.phone/1", "seq": 9, "register": {"not_claimed": [long_item]}})),
        ("plan sheets", json!({"schema": "scarpa.phone/1", "seq": 9, "plan": {"sheets": (0..33).map(|i| format!("s{i}")).collect::<Vec<_>>()}})),
        ("plan name", json!({"schema": "scarpa.phone/1", "seq": 9, "plan": {"name": "n".repeat(121)}})),
        ("error count", json!({"schema": "scarpa.phone/1", "seq": 9, "errors": {"error": 1_000_001}})),
        ("camera device", json!({"schema": "scarpa.phone/1", "seq": 9, "camera": {"device": "d".repeat(81)}})),
    ];
    for (what, bad) in cases {
        let r = publish(addr, &bad).await;
        assert_eq!(r.status, 400, "{what}: {}", r.text());
        let j = r.json();
        assert_eq!(j["error"], "invalid_state", "{what}: {j}");
        assert!(j["message"].as_str().unwrap().contains("invalid scarpa.phone/1 state"), "{what}: {j}");
    }
    // None of the refusals changed the accepted state.
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["last_state_seq"], 2);
    assert_eq!(st["state_published"], true);

    // Oversize body: above our 256 KiB cap and below the axum body layer limit so the
    // typed state_too_large error is returned.
    let big = vec![b' '; MAX_STATE_BODY_BYTES + 512];
    let r = http_request(addr, "POST", "/api/interface/state", &[("Content-Type", "application/json")], &big).await;
    assert_eq!(r.status, 413, "{}", r.text());
    let j = r.json();
    assert_eq!(j["error"], "state_too_large");
    assert_eq!(j["ok"], false);

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn state_published_before_any_phone_connects_is_delivered_on_join() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    // No phone is connected yet: the snapshot must still be stored as latest.
    let r = publish(addr, &state_at(3, "thinking")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["broadcast"], 0);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["last_state_seq"], 3);
    assert_eq!(st["state_published"], true);
    assert_eq!(st["connected_phones"], 0);

    // A phone that joins later receives negotiate, status, then the latest state.
    let mut late = open_phone(addr, "late-phone").await;
    let state = recv_json_of_type(&mut late, "state").await;
    assert_eq!(state["schema"], "scarpa.phone/1");
    assert_eq!(state["seq"], 3);
    assert_eq!(state["agent"]["status"], "thinking");
    assert_eq!(state["plan"]["name"], "Hana House");

    // A later state update reaches the connected phone.
    let r = publish(addr, &state_at(4, "idle")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["broadcast"], 1);
    let next = recv_json_of_type(&mut late, "state").await;
    assert_eq!(next["seq"], 4);
    drop(late);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_and_duplicate_state_seq_rules_are_typed() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    assert_eq!(publish(addr, &state_at(2, "idle")).await.status, 200);

    // Older seq -> 409 stale_seq naming both seqs.
    let r = publish(addr, &state_at(1, "idle")).await;
    assert_eq!(r.status, 409);
    let j = r.json();
    assert_eq!(j["ok"], false);
    assert_eq!(j["error"], "stale_seq");
    assert_eq!(j["got_seq"], 1);
    assert_eq!(j["last_state_seq"], 2);

    // Identical retransmit of the last seq -> idempotent duplicate, not rebroadcast.
    let r = publish(addr, &state_at(2, "idle")).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["duplicate"], true);
    assert_eq!(j["broadcast"], 0);
    assert_eq!(j["seq"], 2);

    // Same seq with different content -> 409.
    let r = publish(addr, &state_at(2, "thinking")).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.json()["error"], "stale_seq");
    assert_eq!(r.json()["got_seq"], 2);
    assert_eq!(r.json()["last_state_seq"], 2);

    // Next seq accepted; status reflects last_state_seq.
    let r = publish(addr, &state_at(3, "thinking")).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["seq"], 3);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["last_state_seq"], 3);
    assert_eq!(st["state_published"], true);
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Broadcast to multiple phones + proposal_update
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn state_broadcasts_to_multiple_phones_new_phone_gets_latest_and_proposal_update() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;
    let mut b = open_phone(addr, "phone-b").await;

    let r = publish(addr, &state_at(1, "proposing")).await;
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["broadcast"], 2, "both connected phones are counted");

    for ws in [&mut a, &mut b] {
        let st = recv_json_of_type(ws, "state").await;
        assert_eq!(st["schema"], "scarpa.phone/1");
        assert_eq!(st["seq"], 1);
        assert_eq!(st["agent"]["status"], "proposing");
        assert_eq!(st["plan"]["name"], "Hana House");
        assert_eq!(st["transcript"].as_array().unwrap().len(), 2);
        assert_eq!(st["proposals"][0]["id"], "p-1");
        assert_eq!(st["proposals"][0]["state"], "pending");
        assert_eq!(st["register"]["facts"][0], "a");
        assert_eq!(st["errors"]["warn"], 1);
        assert_eq!(st["camera"]["calibration"], "known");
        assert_eq!(st["tts"]["speaking"], false);
    }

    // A phone connecting after publish receives the latest snapshot immediately.
    let mut c = ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=phone-c"))
        .await
        .expect("phone c connect");
    let _ = ws_recv_type(&mut c, "negotiate").await;
    let _ = ws_recv_type(&mut c, "status").await;
    let st = recv_json_of_type(&mut c, "state").await;
    assert_eq!(st["seq"], 1);
    assert_eq!(st["schema"], "scarpa.phone/1");

    // Publish seq 2 with proposal p-1 accepted and transcript extended: all three get the
    // full state; proposal_update is delivered for the changed proposal.
    let mut s2 = state_at(2, "idle");
    s2["proposals"][0]["state"] = json!("accepted");
    s2["transcript"].as_array_mut().unwrap().push(json!({"id": "t3", "role": "agent", "text": "Accepted.", "at_seq": 2}));
    let r = publish(addr, &s2).await;
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["broadcast"], 3);
    assert_eq!(j["proposal_updates"], 1);

    for ws in [&mut a, &mut b, &mut c] {
        let mut saw_state = None;
        let mut saw_update = None;
        for _ in 0..8 {
            let v = ws_recv_json(ws).await;
            match v["type"].as_str() {
                Some("state") => saw_state = Some(v),
                Some("proposal_update") => saw_update = Some(v),
                _ => {}
            }
            if saw_state.is_some() && saw_update.is_some() {
                break;
            }
        }
        let st = saw_state.expect("state seq 2");
        assert_eq!(st["seq"], 2);
        assert_eq!(st["proposals"][0]["state"], "accepted");
        assert_eq!(st["transcript"].as_array().unwrap().len(), 3);
        let up = saw_update.expect("proposal_update");
        assert_eq!(up["id"], "p-1");
        assert_eq!(up["state"], "accepted");
        assert_eq!(up["seq"], 2);
    }

    // An identical duplicate is not rebroadcast: no state arrives within 150 ms.
    let r = publish(addr, &s2).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["duplicate"], true);
    match tokio::time::timeout(Duration::from_millis(150), a.next()).await {
        Err(_) => {}
        other => panic!("duplicate publish should not broadcast, got {other:?}"),
    }

    // `role=interface` on the existing /ws path is equivalent.
    let mut via_ws = ws_url(addr, &format!("token={TEST_TOKEN}&device=via-ws&role=interface"))
        .await
        .expect("role=interface on /ws");
    let neg = ws_recv_type(&mut via_ws, "negotiate").await;
    assert_eq!(neg["type"], "negotiate");
    let st = ws_recv_type(&mut via_ws, "status").await;
    assert_eq!(st["role"], "interface");
    let latest = recv_json_of_type(&mut via_ws, "state").await;
    assert_eq!(latest["seq"], 2);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["connected_phones"], 4);
    assert_eq!(st["phones"].as_array().unwrap().len(), 4);

    drop((a, b, c, via_ws));
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Auth / roles / limits
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_handshake_requires_valid_token_and_interface_role() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    let (status, body) = refusal(ws_path(addr, "/ws/phone?token=wrong&device=p").await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_token");

    let (status, body) = refusal(ws_path(addr, "/ws/phone?device=p").await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "missing_token");

    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_role");

    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=bad%2Fname")).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_device_name");

    // Pairing-code path works the same as on /ws.
    let st = status_json(addr).await;
    let code = st["pairing"]["code"].as_str().unwrap().to_string();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?code={wrong}&device=p")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_code");
    let mut ws = ws_path(addr, &format!("/ws/phone?code={code}&device=code-phone"))
        .await
        .expect("code join");
    let _ = ws_recv_type(&mut ws, "negotiate").await;
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["role"], "interface");
    drop(ws);
    for _ in 0..80 {
        if http_get(addr, "/api/interface/status").await.json()["connected_phones"] == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // Token revoke closes interface phones and refuses new joins.
    let mut phone = open_phone(addr, "phone-r").await;
    let r = http_post_json(addr, "/api/revoke", "{}").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["disconnected"], 1);
    let err = ws_recv_type(&mut phone, "error").await;
    assert_eq!(err["code"], "token_revoked");
    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=p")).await.unwrap_err());
    assert_eq!(status, 403);
    assert_eq!(body["error"], "token_revoked");

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_expired_token_and_max_devices_are_refused() {
    let server = start_with(|c| c.token_ttl = Duration::from_millis(120)).await;
    let addr = server.addr();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=p")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "token_expired");
    server.shutdown().await.unwrap();

    let server = start_with(|c| c.max_devices = 1).await;
    let addr = server.addr();
    let _first = open_phone(addr, "one").await;
    let (status, body) = refusal(ws_path(addr, &format!("/ws/phone?token={TEST_TOKEN}&device=two")).await.unwrap_err());
    assert_eq!(status, 503);
    assert_eq!(body["error"], "max_devices");
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Intents queue, after-seq, validation, ping
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intents_are_queued_once_with_monotonic_seq_and_after_filter() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;

    let script: Vec<(Value, &str, u64)> = vec![
        (json!({"type": "prompt", "text": "What's selected?", "context": {"selection": "e-104"}}), "prompt", 1),
        (json!({"type": "voice_start"}), "voice_start", 2),
        (json!({"type": "voice_stop"}), "voice_stop", 3),
        (json!({"type": "interrupt"}), "interrupt", 4),
        (json!({"type": "cancel_run"}), "cancel_run", 5),
        (json!({"type": "tab", "name": "review"}), "tab", 6),
        (json!({"type": "camera_start"}), "camera_start", 7),
        (json!({"type": "camera_stop"}), "camera_stop", 8),
    ];
    for (intent, kind, seq) in &script {
        let ack = send_intent(&mut a, intent.clone()).await;
        assert_eq!(ack["ok"], true, "{kind}: {ack}");
        assert_eq!(ack["kind"], *kind);
        assert_eq!(ack["seq"], *seq);
    }

    let r = http_get(addr, "/api/interface/events?after=0").await;
    assert_eq!(r.status, 200);
    let events = r.json();
    let arr = events.as_array().unwrap();
    assert_eq!(arr.len(), 8);
    for (i, ev) in arr.iter().enumerate() {
        assert_eq!(ev["seq"], (i + 1) as u64);
        assert_eq!(ev["device_id"], "dev-1");
        assert_eq!(ev["device"], "phone-a");
        assert!(ev["at_ms"].as_u64().unwrap() > 0);
    }
    assert_eq!(arr[0]["type"], "prompt");
    assert_eq!(arr[0]["text"], "What's selected?");
    assert_eq!(arr[0]["context"]["selection"], "e-104");
    assert_eq!(arr[1]["type"], "voice_start");
    assert_eq!(arr[3]["type"], "interrupt");
    assert_eq!(arr[4]["type"], "cancel_run");
    assert_eq!(arr[5]["type"], "tab");
    assert_eq!(arr[5]["name"], "review");
    assert_eq!(arr[6]["type"], "camera_start");
    assert_eq!(arr[7]["type"], "camera_stop");
    // Optional fields are omitted, not null.
    assert!(arr[1].get("text").is_none());
    assert!(arr[0].get("id").is_none());

    // after= filters strictly greater; limit caps.
    let after3 = http_get(addr, "/api/interface/events?after=3").await.json();
    let seqs: Vec<u64> = after3.as_array().unwrap().iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, vec![4, 5, 6, 7, 8]);
    assert_eq!(http_get(addr, "/api/interface/events?after=8").await.json(), json!([]));
    let lim2 = http_get(addr, "/api/interface/events?after=0&limit=2").await.json();
    assert_eq!(lim2.as_array().unwrap().len(), 2);
    assert_eq!(lim2[0]["seq"], 1);
    assert_eq!(lim2[1]["seq"], 2);
    // Reading does not consume events.
    assert_eq!(http_get(addr, "/api/interface/events?after=0").await.json().as_array().unwrap().len(), 8);

    for bad in ["/api/interface/events?after=abc", "/api/interface/events?after=-1", "/api/interface/events?limit=0", "/api/interface/events?limit=257", "/api/interface/events?limit=x"] {
        let r = http_get(addr, bad).await;
        assert_eq!(r.status, 400, "{bad}");
        assert_eq!(r.json()["error"], "bad_request");
    }

    // A second phone's intent records its own device id/name.
    let mut b = open_phone(addr, "phone-b").await;
    let ack = send_intent(&mut b, json!({"type": "prompt", "text": "Summarise the plan"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["seq"], 9);
    let ev9 = http_get(addr, "/api/interface/events?after=8").await.json();
    let arr = ev9.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["device_id"], "dev-2");
    assert_eq!(arr[0]["device"], "phone-b");
    assert_eq!(arr[0]["text"], "Summarise the plan");

    // ping is answered with pong directly and is NOT queued.
    ws_send_text(&mut a, r#"{"type":"ping"}"#).await;
    let pong = loop {
        let v = ws_recv_json(&mut a).await;
        if v["type"] == "pong" {
            break v;
        }
    };
    assert_eq!(pong["last_intent_seq"], 9);
    assert_eq!(pong["last_state_seq"], 0);
    assert!(pong["at_ms"].as_u64().unwrap() > 0);
    assert_eq!(http_get(addr, "/api/interface/events?after=0").await.json().as_array().unwrap().len(), 9);

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["schema"], "scarpa.relay.interface-status/1");
    assert_eq!(st["last_intent_seq"], 9);
    assert_eq!(st["queued_events"], 9);
    assert_eq!(st["oldest_event_seq"], 1);
    assert_eq!(st["connected_phones"], 2);
    assert_eq!(st["phones"][0]["name"], "phone-a");

    drop((a, b));
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_intents_and_bad_text_are_refused_typed_and_socket_survives() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;

    let bad_intents: Vec<(&str, Value, &str)> = vec![
        ("empty prompt", json!({"type": "prompt", "text": ""}), "prompt text is empty"),
        ("blank prompt", json!({"type": "prompt", "text": "   \n\t"}), "prompt text is empty"),
        ("long prompt", json!({"type": "prompt", "text": "x".repeat(4001)}), "exceeds 4000"),
        ("missing prompt text", json!({"type": "prompt"}), "bad phone intent"),
        ("prompt context too long", json!({"type": "prompt", "text": "hi", "context": {"selection": "s".repeat(161)}}), "exceeds 160"),
        ("unknown tab", json!({"type": "tab", "name": "admin"}), "unknown tab"),
        ("missing tab name", json!({"type": "tab"}), "bad phone intent"),
        ("accept without id", json!({"type": "proposal_accept"}), "bad phone intent"),
        ("accept empty id", json!({"type": "proposal_accept", "id": ""}), "proposal id must be"),
        ("accept long id", json!({"type": "proposal_accept", "id": "p".repeat(129)}), "proposal id must be"),
        ("reject control id", json!({"type": "proposal_reject", "id": "p\u{0001}"}), "control character"),
        ("edit long text", json!({"type": "proposal_edit", "id": "p-1", "text": "e".repeat(4001)}), "exceeds 4000"),
        ("prompt wrong field type", json!({"type": "prompt", "text": 42}), "bad phone intent"),
    ];
    for (what, intent, needle) in bad_intents {
        ws_send_text(&mut ws, &intent.to_string()).await;
        let err = recv_json_of_type(&mut ws, "error").await;
        assert_eq!(err["code"], "bad_intent", "{what}: {err}");
        assert!(err["message"].as_str().unwrap().contains(needle), "{what}: {err}");
    }
    // Malformed / unknown / oversized text controls.
    for (text, code) in [
        ("not json".to_string(), "bad_control"),
        ("[1,2,3]".to_string(), "bad_control"),
        (r#"{"type":"does_not_exist"}"#.to_string(), "bad_control"),
        (r#"{"text":"missing type"}"#.to_string(), "bad_control"),
        (format!(r#"{{"type":"prompt","text":"{}"}}"#, "a".repeat(17_000)), "bad_control"),
    ] {
        ws_send_text(&mut ws, &text).await;
        let err = recv_json_of_type(&mut ws, "error").await;
        assert_eq!(err["code"], code);
    }

    // Nothing above was queued.
    assert_eq!(http_get(addr, "/api/interface/events?after=0").await.json(), json!([]));
    // The socket is still alive: ping/pong and a valid intent work.
    ws_send_text(&mut ws, r#"{"type":"ping"}"#).await;
    let pong = loop {
        let v = ws_recv_json(&mut ws).await;
        if v["type"] == "pong" {
            break v;
        }
    };
    assert_eq!(pong["last_intent_seq"], 0);
    let ack = send_intent(&mut ws, json!({"type": "prompt", "text": "Still here"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["seq"], 1);
    let events = http_get(addr, "/api/interface/events?after=0").await.json();
    assert_eq!(events.as_array().unwrap().len(), 1);
    assert_eq!(events[0]["text"], "Still here");

    // Extra unknown fields on an intent are tolerated.
    let ack = send_intent(&mut ws, json!({"type": "tab", "name": "camera", "extra": true})).await;
    assert_eq!(ack["ok"], true);

    // Existing device control messages still work on the interface socket.
    ws_send_text(&mut ws, r#"{"type":"status"}"#).await;
    let st = recv_json_of_type(&mut ws, "status").await;
    assert_eq!(st["role"], "interface");

    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn intent_queue_is_bounded_to_256_with_oldest_evicted() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "burst").await;
    for i in 1..=260u32 {
        let ack = send_intent(&mut ws, json!({"type": "prompt", "text": format!("message {i}")})).await;
        assert_eq!(ack["ok"], true);
        assert_eq!(ack["seq"], i as u64);
    }
    let events = http_get(addr, "/api/interface/events?after=0").await.json();
    let arr = events.as_array().unwrap();
    assert_eq!(arr.len(), 256);
    assert_eq!(arr[0]["seq"], 5);
    assert_eq!(arr[0]["text"], "message 5");
    assert_eq!(arr[255]["seq"], 260);

    let after4 = http_get(addr, "/api/interface/events?after=4").await.json();
    assert_eq!(after4.as_array().unwrap().len(), 256);
    assert_eq!(after4[0]["seq"], 5);
    let after5 = http_get(addr, "/api/interface/events?after=5").await.json();
    assert_eq!(after5.as_array().unwrap().len(), 255);
    assert_eq!(after5[0]["seq"], 6);
    assert_eq!(http_get(addr, "/api/interface/events?after=260").await.json(), json!([]));

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["last_intent_seq"], 260);
    assert_eq!(st["queued_events"], 256);
    assert_eq!(st["oldest_event_seq"], 5);
    drop(ws);
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Proposal idempotency
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proposal_actions_queue_once_and_duplicates_get_already_decided() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;
    let mut b = open_phone(addr, "phone-b").await;

    // First accept wins.
    let ack = send_intent(&mut a, json!({"type": "proposal_accept", "id": "p-1"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "proposal_accept");
    assert_eq!(ack["id"], "p-1");
    assert_eq!(ack["seq"], 1);
    // Second phone duplicate gets already_decided and is not queued.
    for (kind, intent) in [
        ("proposal_accept", json!({"type": "proposal_accept", "id": "p-1"})),
        ("proposal_reject", json!({"type": "proposal_reject", "id": "p-1"})),
        ("proposal_edit", json!({"type": "proposal_edit", "id": "p-1", "text": "change it"})),
    ] {
        let ack = send_intent(&mut b, intent).await;
        assert_eq!(ack["ok"], false, "{kind}: {ack}");
        assert_eq!(ack["reason"], "already_decided");
        assert_eq!(ack["kind"], kind);
        assert_eq!(ack["id"], "p-1");
        assert!(ack.get("seq").is_none());
    }
    let events = http_get(addr, "/api/interface/events?after=0").await.json();
    let arr = events.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["type"], "proposal_accept");
    assert_eq!(arr[0]["id"], "p-1");
    assert_eq!(arr[0]["device"], "phone-a");

    // Edit with text is a proposal action too; first edit wins, then accept is refused.
    let ack = send_intent(&mut a, json!({"type": "proposal_edit", "id": "p-2", "text": "Make the wall 200 mm"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "proposal_edit");
    assert_eq!(ack["seq"], 2);
    let ack = send_intent(&mut b, json!({"type": "proposal_accept", "id": "p-2"})).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");
    // Edit without text is allowed.
    let ack = send_intent(&mut a, json!({"type": "proposal_edit", "id": "p-3"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["seq"], 3);

    let events = http_get(addr, "/api/interface/events?after=1").await.json();
    let arr = events.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["type"], "proposal_edit");
    assert_eq!(arr[0]["id"], "p-2");
    assert_eq!(arr[0]["text"], "Make the wall 200 mm");
    assert_eq!(arr[0]["device"], "phone-a");
    assert_eq!(arr[1]["type"], "proposal_edit");
    assert_eq!(arr[1]["id"], "p-3");
    assert!(arr[1].get("text").is_none());

    // A proposal the desktop already decided (state accepted/rejected) is refused to
    // phones without queuing anything.
    let s1 = json!({
        "schema": "scarpa.phone/1",
        "seq": 1,
        "proposals": [
            {"id": "p-10", "state": "accepted"},
            {"id": "p-11", "state": "rejected"},
            {"id": "p-12", "state": "pending"}
        ]
    });
    assert_eq!(publish(addr, &s1).await.status, 200);
    let ack = send_intent(&mut a, json!({"type": "proposal_accept", "id": "p-10"})).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");
    let ack = send_intent(&mut b, json!({"type": "proposal_reject", "id": "p-11"})).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");
    let ack = send_intent(&mut a, json!({"type": "proposal_edit", "id": "p-10", "text": "x"})).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");

    // Pending proposal p-12: first accept queues; a later state that still lists p-12 as
    // pending does not clear the relay's decision record.
    let ack = send_intent(&mut a, json!({"type": "proposal_accept", "id": "p-12"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["seq"], 4);
    let mut s2 = s1.clone();
    s2["seq"] = json!(2);
    s2["agent"] = json!({"id": "a", "name": "Agent", "status": "thinking"});
    assert_eq!(publish(addr, &s2).await.status, 200);
    let ack = send_intent(&mut b, json!({"type": "proposal_accept", "id": "p-12"})).await;
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["reason"], "already_decided");

    let events = http_get(addr, "/api/interface/events?after=0").await.json();
    assert_eq!(events.as_array().unwrap().len(), 4);
    assert_eq!(events[3]["type"], "proposal_accept");
    assert_eq!(events[3]["id"], "p-12");
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["last_intent_seq"], 4);
    assert_eq!(st["decided_proposals"], 6, "p-1, p-2, p-3, p-10, p-11, p-12");
    assert_eq!(st["duplicates_rejected"], 8);

    drop((a, b));
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// TTS: /api/interface/say, SCV1 forwarding, stop, interrupt, caps
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn say_forwards_scv1_frames_json_and_binary_to_every_phone() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;
    let mut b = open_phone(addr, "phone-b").await;

    // 1) JSON single PCM16 chunk.
    let pcm1 = pcm_pattern(3200, 1);
    let r = http_post_json(
        addr,
        "/api/interface/say",
        &json!({"audio_base64": b64(&pcm1), "codec": "pcm16", "sample_rate": 16000}).to_string(),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["ok"], true);
    assert_eq!(j["chunks"], 1);
    assert_eq!(j["seqs"], json!([1]));
    assert_eq!(j["phones"], 2);
    assert_eq!(j["queued"], 2);
    assert_eq!(j["dropped"], 0);
    assert_eq!(j["speaking"], true);

    for ws in [&mut a, &mut b] {
        let frame = recv_scv1(ws).await;
        let d = decode_scv1(&frame).unwrap();
        assert_eq!(d.header.seq, 1);
        assert_eq!(d.header.codec, TtsCodec::Pcm16);
        assert_eq!(d.header.sample_rate, 16000);
        assert_eq!(d.header.payload_len, 3200);
        assert_eq!(d.payload, &pcm1[..]);
        assert!(d.header.timestamp_us > 0);
    }

    // 2) JSON chunks array (two chunks, codec/sample_rate fallback from top level).
    let pcm2 = pcm_pattern(1600, 2);
    let pcm3 = pcm_pattern(800, 3);
    let r = http_post_json(
        addr,
        "/api/interface/say",
        &json!({
            "codec": "pcm16",
            "sample_rate": 16000,
            "chunks": [
                {"audio_base64": b64(&pcm2)},
                {"audio_base64": b64(&pcm3), "sample_rate": 8000}
            ]
        })
        .to_string(),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["seqs"], json!([2, 3]));
    assert_eq!(j["chunks"], 2);
    assert_eq!(j["queued"], 4);
    for ws in [&mut a, &mut b] {
        let (h2, p2) = recv_scv1_decoded(ws).await;
        assert_eq!(h2.seq, 2);
        assert_eq!(h2.sample_rate, 16000);
        assert_eq!(p2, pcm2);
        let (h3, p3) = recv_scv1_decoded(ws).await;
        assert_eq!(h3.seq, 3);
        assert_eq!(h3.sample_rate, 8000);
        assert_eq!(p3, pcm3);
    }

    // 3) Raw binary PCM16 with query parameters.
    let raw = pcm_pattern(640, 4);
    let r = http_request(
        addr,
        "POST",
        "/api/interface/say?codec=pcm16&sample_rate=16000",
        &[("Content-Type", "audio/L16")],
        &raw,
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["seqs"], json!([4]));
    assert_eq!(j["queued"], 2);
    for ws in [&mut a, &mut b] {
        let (h, p) = recv_scv1_decoded(ws).await;
        assert_eq!(h.seq, 4);
        assert_eq!(h.codec, TtsCodec::Pcm16);
        assert_eq!(p, raw);
    }

    // 4) Raw binary Opus (codec 1, sample rate 48000, arbitrary payload length).
    let opus = vec![0x4F, 0x70, 0x75, 0x73, 0x01];
    let r = http_request(addr, "POST", "/api/interface/say?codec=opus&sample_rate=48000&timestamp_us=123456", &[], &opus).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["seqs"], json!([5]));
    for ws in [&mut a, &mut b] {
        let (h, p) = recv_scv1_decoded(ws).await;
        assert_eq!(h.seq, 5);
        assert_eq!(h.codec, TtsCodec::Opus);
        assert_eq!(h.sample_rate, 48000);
        assert_eq!(h.timestamp_us, 123456);
        assert_eq!(p, opus);
    }

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], true);
    assert_eq!(st["tts"]["last_seq"], 5);
    assert_eq!(st["tts"]["chunks_sent"], 5);
    assert_eq!(st["tts"]["dropped"], 0);

    // DELETE stops TTS on every phone.
    let r = http_request(addr, "DELETE", "/api/interface/say", &[], &[]).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["ok"], true);
    assert_eq!(j["stopped"], true);
    assert_eq!(j["phones"], 2);
    for ws in [&mut a, &mut b] {
        let stop = prior_non_binary_until(ws, "tts_stop").await;
        assert_eq!(stop["reason"], "stopped");
    }
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], false);

    drop((a, b));
    server.shutdown().await.unwrap();
}

/// Collect a state snapshot with `seq` and a `tts_stop` message in either order.
async fn recv_state_and_tts_stop(ws: &mut Ws, seq: u64) -> Value {
    let mut state = None;
    let mut stop = None;
    for _ in 0..10 {
        match ws_recv(ws).await {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).expect("json");
                match v["type"].as_str() {
                    Some("state") if v["seq"] == seq => state = Some(v),
                    Some("tts_stop") => stop = Some(v),
                    _ => {}
                }
            }
            Message::Binary(_) => continue,
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            Message::Close(c) => panic!("closed while waiting for state + tts_stop: {c:?}"),
        }
        if state.is_some() && stop.is_some() {
            break;
        }
    }
    assert!(state.is_some(), "missing state seq {seq}");
    stop.expect("missing tts_stop")
}

/// Read JSON text messages (skipping binary) until a message of `ty` arrives.
async fn prior_non_binary_until(ws: &mut Ws, ty: &str) -> Value {
    loop {
        match ws_recv(ws).await {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).expect("json");
                if v["type"] == ty {
                    return v;
                }
            }
            Message::Binary(_) => continue,
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            Message::Close(c) => panic!("closed while waiting for {ty}: {c:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn say_refuses_bad_requests_and_caps_without_forwarding() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;

    // Empty body.
    let r = http_request(addr, "POST", "/api/interface/say", &[("Content-Type", "application/json")], &[]).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");

    // Malformed JSON / missing base64 / bad base64.
    for body in ["{not json", r#"{"codec":"pcm16"}"#, r#"{"audio_base64":"!!!not-base64!!!"}"#, r#"{"audio_base64":""}"#] {
        let r = http_post_json(addr, "/api/interface/say", body).await;
        assert_eq!(r.status, 400, "{body}: {}", r.text());
        let j = r.json();
        assert_eq!(j["error"], "invalid_tts", "{body}: {j}");
    }

    // PCM16 odd length.
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&[1, 2, 3]), "codec": "pcm16"}).to_string()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");
    assert!(r.json()["message"].as_str().unwrap().contains("even byte length"));

    // Unknown codec name / numeric codec.
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&[0, 0]), "codec": "mp3"}).to_string()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&[0, 0]), "codec": 2}).to_string()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "unsupported_codec");

    // Sample rate out of range.
    for rate in [0u32, 1000, 7999, 48001, 192000] {
        let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&[0, 0]), "sample_rate": rate}).to_string()).await;
        assert_eq!(r.status, 400, "rate {rate}");
        assert_eq!(r.json()["error"], "invalid_sample_rate");
    }
    let r = http_request(addr, "POST", "/api/interface/say?sample_rate=abc", &[], &[0u8, 0]).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");

    // Too many chunks.
    let tiny = b64(&[0, 0]);
    let chunks: Vec<Value> = (0..9).map(|_| json!({"audio_base64": tiny})).collect();
    let r = http_post_json(addr, "/api/interface/say", &json!({"chunks": chunks}).to_string()).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");
    // Empty chunks array.
    let r = http_post_json(addr, "/api/interface/say", r#"{"chunks":[]}"#).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_tts");

    // Binary above the 1 MiB chunk cap (below the 4 MiB body layer limit).
    let big = vec![0u8; MAX_TTS_BYTES + 1];
    let r = http_request(addr, "POST", "/api/interface/say?codec=pcm16&sample_rate=16000", &[], &big).await;
    assert_eq!(r.status, 413, "{}", r.text());
    let j = r.json();
    assert_eq!(j["error"], "tts_too_large");
    assert!(j["message"].as_str().unwrap().contains("1048576"));

    // Total payload above 2 MiB across chunks: three 900 KiB chunks via JSON base64.
    let payload = vec![0u8; 900 * 1024];
    let encoded = b64(&payload);
    let chunks: Vec<Value> = (0..3).map(|_| json!({"audio_base64": encoded})).collect();
    let body = json!({"chunks": chunks}).to_string();
    assert!(body.len() < 4 * 1024 * 1024, "test body should stay under the layer limit: {}", body.len());
    let r = http_request(addr, "POST", "/api/interface/say", &[("Content-Type", "application/json")], body.as_bytes()).await;
    assert_eq!(r.status, 413, "{}", r.text());
    let j = r.json();
    assert_eq!(j["error"], "tts_too_large");
    assert!(j["message"].as_str().unwrap().contains(&MAX_TTS_TOTAL_PAYLOAD.to_string()));

    // Not a single failed request was forwarded or consumed a SCV1 seq.
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["chunks_sent"], 0);
    assert_eq!(st["tts"]["last_seq"], 0);
    assert_eq!(st["tts"]["speaking"], false);

    // A valid chunk after the refusals starts at seq 1 and is the first binary message.
    let ok = pcm_pattern(64, 9);
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&ok)}).to_string()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["seqs"], json!([1]));
    let (h, p) = recv_scv1_decoded(&mut a).await;
    assert_eq!(h.seq, 1);
    assert_eq!(p, ok);

    drop(a);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_stops_on_state_false_interrupt_and_works_with_no_phones() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open_phone(addr, "phone-a").await;
    let mut b = open_phone(addr, "phone-b").await;

    // First state published while TTS is active and says speaking=false -> tts_stop.
    let pcm = pcm_pattern(320, 5);
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&pcm)}).to_string()).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["seqs"], json!([1]));
    for ws in [&mut a, &mut b] {
        let (h, _) = recv_scv1_decoded(ws).await;
        assert_eq!(h.seq, 1);
    }
    let s1 = state_at(1, "idle"); // tts.speaking = false
    assert_eq!(publish(addr, &s1).await.status, 200);
    for ws in [&mut a, &mut b] {
        let stop = recv_state_and_tts_stop(ws, 1).await;
        assert_eq!(stop["reason"], "state");
    }
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], false);

    // State speaking=true marks TTS active; say forwards; state speaking=false stops.
    let mut s2 = state_at(2, "speaking");
    s2["tts"]["speaking"] = json!(true);
    assert_eq!(publish(addr, &s2).await.status, 200);
    for ws in [&mut a, &mut b] {
        let st = prior_non_binary_until(ws, "state").await;
        assert_eq!(st["seq"], 2);
        assert_eq!(st["tts"]["speaking"], true);
    }
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], true);

    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&pcm)}).to_string()).await;
    assert_eq!(r.json()["seqs"], json!([2]));
    for ws in [&mut a, &mut b] {
        let (h, _) = recv_scv1_decoded(ws).await;
        assert_eq!(h.seq, 2);
    }
    let s3 = state_at(3, "idle");
    assert_eq!(publish(addr, &s3).await.status, 200);
    for ws in [&mut a, &mut b] {
        let stop = recv_state_and_tts_stop(ws, 3).await;
        assert_eq!(stop["reason"], "state");
    }
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], false);

    // Interrupt intent from phone A stops TTS on every phone, is queued once and acked.
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&pcm)}).to_string()).await;
    assert_eq!(r.json()["seqs"], json!([3]));
    for ws in [&mut a, &mut b] {
        let (h, _) = recv_scv1_decoded(ws).await;
        assert_eq!(h.seq, 3);
    }
    ws_send_text(&mut a, r#"{"type":"interrupt"}"#).await;
    let mut ack = None;
    let mut stop = None;
    for _ in 0..6 {
        let v = ws_recv_json(&mut a).await;
        match v["type"].as_str() {
            Some("ack") if v.get("ok").is_some() => ack = Some(v),
            Some("tts_stop") => stop = Some(v),
            _ => {}
        }
        if ack.is_some() && stop.is_some() {
            break;
        }
    }
    let ack = ack.expect("interrupt ack");
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "interrupt");
    assert_eq!(stop.expect("tts_stop")["reason"], "interrupt");
    let b_stop = prior_non_binary_until(&mut b, "tts_stop").await;
    assert_eq!(b_stop["reason"], "interrupt");
    let events = http_get(addr, "/api/interface/events?after=0").await.json();
    assert_eq!(events.as_array().unwrap().len(), 1);
    assert_eq!(events[0]["type"], "interrupt");
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["tts"]["speaking"], false);

    // No phones connected: say is accepted, counted, dropped (live only, never queued).
    drop((a, b));
    for _ in 0..80 {
        if http_get(addr, "/api/interface/status").await.json()["connected_phones"] == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&pcm)}).to_string()).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["chunks"], 1);
    assert_eq!(j["seqs"], json!([4]));
    assert_eq!(j["phones"], 0);
    assert_eq!(j["queued"], 0);
    assert_eq!(j["dropped"], 0);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], true);
    assert_eq!(st["tts"]["last_seq"], 4);
    // No phone returns later and receives stale audio: a newly connected phone gets the
    // latest state (if any) but no queued TTS frame.
    let mut late = open_phone(addr, "late-phone").await;
    let st = recv_json_of_type(&mut late, "state").await;
    assert_eq!(st["seq"], 3);
    match tokio::time::timeout(Duration::from_millis(150), late.next()).await {
        Err(_) => {}
        other => panic!("no TTS should be delivered to a phone that joined later, got {other:?}"),
    }
    let r = http_request(addr, "DELETE", "/api/interface/say", &[], &[]).await;
    assert_eq!(r.json()["phones"], 1);
    drop(late);
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Audio + role on interface socket; /api/interface/status details
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_phone_can_stream_mic_audio_but_not_camera_frames() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;

    // Interface role streams push-to-talk audio as SCA1 (WebM codec 1 and PCM16 codec 0).
    ws_send_binary(&mut ws, audio_msg(1, AudioCodec::WebmOpus, &[1, 2, 3, 4, 5])).await;
    let ack = ws_recv_ack(&mut ws, "audio", 1).await;
    assert_eq!(ack["accepted"], true);
    ws_send_binary(&mut ws, audio_msg(2, AudioCodec::Pcm16Mono16k, &[0u8; 320])).await;
    let ack = ws_recv_ack(&mut ws, "audio", 2).await;
    assert_eq!(ack["accepted"], true);

    // Camera frames are refused on the interface role.
    ws_send_binary(&mut ws, jpeg_frame(1, 320, 240, &tiny_jpeg(1))).await;
    let err = recv_json_of_type(&mut ws, "error").await;
    assert_eq!(err["code"], "role_not_allowed");

    // Audio is not a phone intent: queue stays empty.
    assert_eq!(http_get(addr, "/api/interface/events?after=0").await.json(), json!([]));

    let st = wait_device(addr, "dev-1", "interface audio counted", |d| d["audio_chunks"] == 2).await;
    let dev = &st["devices"][0];
    assert_eq!(dev["role"], "interface");
    assert_eq!(dev["audio_chunks"], 2);
    assert_eq!(dev["audio_bytes"], 325);
    assert_eq!(dev["frames_rejected"], 1);
    assert_eq!(dev["streaming"], true);
    let ist = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(ist["connected_phones"], 1);
    assert_eq!(ist["phones"][0]["device_id"], "dev-1");
    assert_eq!(ist["phones"][0]["name"], "phone-a");
    assert_eq!(ist["phones"][0]["audio_chunks"], 2);
    assert_eq!(ist["phones"][0]["audio_bytes"], 325);
    assert_eq!(ist["phones"][0]["streaming"], true);
    assert!(ist["phones"][0]["remote"].as_str().unwrap().starts_with("127.0.0.1:"));

    // Disconnect: phone status drops it, last_state_seq / queue remain.
    let _ = ws.send(Message::Close(None)).await;
    drop(ws);
    for _ in 0..80 {
        let ist = http_get(addr, "/api/interface/status").await.json();
        if ist["connected_phones"] == 0 {
            assert_eq!(ist["phones"].as_array().unwrap().len(), 0);
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(http_get(addr, "/api/interface/status").await.json()["connected_phones"], 0);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn once_exits_after_interface_phone_disconnects() {
    let server = start_with(|c| c.once = true).await;
    let addr = server.addr();
    let ws = open_phone(addr, "phone-a").await;
    drop(ws);
    let res = tokio::time::timeout(Duration::from_secs(5), server.wait())
        .await
        .expect("--once server should exit after interface phone disconnects");
    assert!(res.is_ok(), "wait error: {res:?}");
}

#[test]
fn interface_state_accepts_typed_minimal_json() {
    let parsed: InterfaceState = serde_json::from_str(r#"{"schema":"scarpa.phone/1","seq":1}"#).unwrap();
    parsed.validate().unwrap();
    assert_eq!(parsed.agent.status.as_str(), "idle");
    assert_eq!(parsed.camera.calibration, scarpa_relay::interface::Calibration::Unclaimed);
    let bad = serde_json::from_str::<InterfaceState>(r#"{"schema":"scarpa.phone/1","seq":"one"}"#);
    assert!(bad.is_err());
}

// ---------------------------------------------------------------------------
// Review 008b fixes: TTS stop/interrupt reliability, budgets, ordering, ids
// ---------------------------------------------------------------------------

fn bare_state() -> RelayState {
    let mut cfg = ServerConfig::default();
    cfg.bind = "127.0.0.1".parse().unwrap();
    cfg.no_tls = true;
    cfg.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    let now = std::time::Instant::now();
    RelayState::new(
        cfg,
        SessionAuth::from_parts(TEST_TOKEN, "042917", now + Duration::from_secs(300), Duration::from_secs(300)),
        None,
    )
    .unwrap()
}

fn pcm_chunk(len: usize, seed: u8) -> TtsChunkInput {
    TtsChunkInput {
        codec: TtsCodec::Pcm16,
        sample_rate: 16000,
        timestamp_us: None,
        payload: pcm_pattern(len, seed),
    }
}

fn register_fake_phone(state: &RelayState, name: &str) -> String {
    let id = state
        .registry_lock()
        .unwrap()
        .register(name, Role::Interface, "127.0.0.1:1", 1, std::time::Instant::now())
        .unwrap();
    id
}

#[test]
fn tts_stop_watch_survives_a_full_audio_queue_and_budget_caps_queued_bytes() {
    let state = bare_state();
    let dev = register_fake_phone(&state, "phone-1");
    assert_eq!(dev, "dev-1");
    let mut stop_rx = state.subscribe_tts_stop();
    // Sink with no consumer: the 64-slot audio queue fills deterministically.
    let (mut rx, queued_bytes) = state.interface_out_register(&dev);
    let mut first_epoch = 0u64;
    let mut last_seq = 0u32;
    for i in 0..70u8 {
        let out = state.interface_say(vec![pcm_chunk(2, i)], 1_000_000).unwrap();
        if i == 0 {
            first_epoch = out.epoch;
            assert_eq!(out.epoch, 1);
        }
        assert_eq!(out.epoch, first_epoch, "active speech keeps one epoch");
        last_seq = *out.seqs.last().unwrap();
        assert_eq!(out.phones, 1);
    }
    assert_eq!(last_seq, 70);
    let st = state.interface_status();
    assert_eq!(st.tts.speaking, true);
    assert_eq!(st.tts.epoch, 1);
    assert_eq!(st.tts.chunks_sent, 70);
    // Channel capacity 64: 64 queued, 6 dropped (control messages do not use this queue).
    assert_eq!(st.tts.dropped, 6);
    assert_eq!(st.phones[0].tts_queued_bytes, 64 * (SCV1_HEADER_LEN + 2));
    assert_eq!(st.tts.queued_bytes_total, 64 * (SCV1_HEADER_LEN + 2));
    assert_eq!(queued_bytes.load(std::sync::atomic::Ordering::Acquire), 64 * (SCV1_HEADER_LEN + 2));

    // Stop is delivered through the watch even though the audio queue is completely full.
    assert!(!stop_rx.has_changed().unwrap());
    assert_eq!(state.interface_tts_stop("interrupt"), 1);
    assert!(stop_rx.has_changed().unwrap());
    let signal = stop_rx.borrow_and_update().clone().expect("tts_stop signal");
    assert_eq!(signal.epoch, 1);
    assert_eq!(signal.reason, "interrupt");
    let st = state.interface_status();
    assert_eq!(st.tts.speaking, false);
    assert_eq!(st.tts.epoch, 1);
    // Every frame already in the audio queue is tagged with the stopped epoch (the task
    // discards frames with epoch <= stopped_epoch and never writes them after tts_stop).
    let mut seen = 0usize;
    while let Ok(item) = rx.try_recv() {
        match item {
            InterfaceOut::Tts { epoch, .. } => {
                assert_eq!(epoch, 1);
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 64);
    assert_eq!(queued_bytes.load(std::sync::atomic::Ordering::Acquire), 64 * (SCV1_HEADER_LEN + 2), "task would subtract on drain");

    // New speech after a stop starts a new epoch and new sequence numbers continue.
    let out = state.interface_say(vec![pcm_chunk(2, 9)], 2_000_000).unwrap();
    assert_eq!(out.epoch, 2);
    assert_eq!(out.seqs, vec![71]);
    let st = state.interface_status();
    assert_eq!(st.tts.speaking, true);
    assert_eq!(st.tts.epoch, 2);
    // Unregistering a vanished phone releases its queued-byte budget.
    state.interface_out_unregister(&dev);
    let st = state.interface_status();
    assert_eq!(st.tts.queued_bytes_total, 0);
    let _ = rx;
}

#[test]
fn tts_byte_budgets_are_enforced_per_phone_and_globally_with_drop_accounting() {
    // Each request: 8 chunks x 40 000 bytes = 320 000 bytes (< 1 MiB/chunk, < 2 MiB/request).
    let chunk_len = 40_000usize;
    let frame_len = SCV1_HEADER_LEN + chunk_len;

    // Phase A - per-phone budget binds with a single slow phone (64 frames attempted).
    let state = bare_state();
    let id = register_fake_phone(&state, "phone-1");
    let (rx_a, _q) = state.interface_out_register(&id);
    for _ in 0..8 {
        let chunks: Vec<TtsChunkInput> = (0..8).map(|j| pcm_chunk(chunk_len, j)).collect();
        let out = state.interface_say(chunks, 1_000).unwrap();
        assert_eq!(out.chunks, 8);
        assert_eq!(out.epoch, 1);
        assert_eq!(out.phones, 1);
        assert_eq!(out.queued + out.dropped, 8);
    }
    let per_phone_cap_frames = MAX_TTS_QUEUED_BYTES_PER_PHONE / frame_len;
    assert_eq!(per_phone_cap_frames, 52);
    let st = state.interface_status();
    assert_eq!(st.phones[0].tts_queued_bytes, per_phone_cap_frames * frame_len);
    assert_eq!(st.tts.queued_bytes_total, per_phone_cap_frames * frame_len);
    assert_eq!(st.tts.dropped, (64 - per_phone_cap_frames) as u64);
    assert_eq!(st.tts.chunks_sent, 64);
    // Unregistering releases the queued-byte budget back to zero.
    drop(rx_a);
    state.interface_out_unregister(&id);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);

    // Phase B - aggregate budget binds across 5 slow phones (320 frame enqueues attempted).
    let state = bare_state();
    let mut rxs = Vec::new();
    let mut ids = Vec::new();
    for i in 1..=5 {
        let id = register_fake_phone(&state, &format!("phone-{i}"));
        let (rx, _queued) = state.interface_out_register(&id);
        ids.push(id);
        rxs.push(rx);
    }
    let mut queued_total = 0usize;
    let mut dropped_total = 0usize;
    for _ in 0..8 {
        let chunks: Vec<TtsChunkInput> = (0..8).map(|j| pcm_chunk(chunk_len, j)).collect();
        let out = state.interface_say(chunks, 1_000).unwrap();
        assert_eq!(out.chunks, 8);
        assert_eq!(out.epoch, 1);
        assert_eq!(out.phones, 5);
        assert_eq!(out.queued + out.dropped, 40);
        queued_total += out.queued;
        dropped_total += out.dropped;
    }
    let st = state.interface_status();
    let global_cap_frames = MAX_TTS_QUEUED_BYTES_TOTAL / frame_len;
    assert_eq!(global_cap_frames, 209);
    assert_eq!(queued_total, global_cap_frames);
    assert_eq!(dropped_total, 320 - global_cap_frames);
    assert_eq!(st.tts.queued_bytes_total, global_cap_frames * frame_len);
    assert!(st.tts.queued_bytes_total <= MAX_TTS_QUEUED_BYTES_TOTAL);
    assert_eq!(st.tts.dropped, dropped_total as u64);
    assert_eq!(st.tts.chunks_sent, 64);
    let sum_phones: usize = st.phones.iter().map(|p| p.tts_queued_bytes).sum();
    assert_eq!(sum_phones, st.tts.queued_bytes_total);
    for p in &st.phones {
        assert!(p.tts_queued_bytes <= MAX_TTS_QUEUED_BYTES_PER_PHONE);
        // 209 frames spread over 5 phones: 41 or 42 frames each, none at the per-phone cap.
        let frames = p.tts_queued_bytes / frame_len;
        assert_eq!(p.tts_queued_bytes % frame_len, 0);
        assert!(frames == 41 || frames == 42, "{} frames", frames);
    }
    // Unregistering one phone frees exactly its queued bytes from the aggregate counter.
    let removed = st.phones[0].tts_queued_bytes;
    state.interface_out_unregister(&ids[0]);
    let st2 = state.interface_status();
    assert_eq!(st2.tts.queued_bytes_total, st.tts.queued_bytes_total - removed);
    assert_eq!(st2.phones[0].tts_queued_bytes, 0);
    // Unregistering the rest releases their budgets too.
    drop(rxs);
    for id in &ids[1..] {
        state.interface_out_unregister(id);
    }
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
}

#[test]
fn tts_budget_accounting_survives_concurrent_unregister_and_say_stress() {
    // Review 009b P2-3: concurrent interface_say holding cloned sinks while the phone
    // unregisters must never leak queued bytes, double-subtract, or underflow/corrupt the
    // per-phone or aggregate counters.
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::Arc as Shared;

    let state = Shared::new(bare_state());
    let id = register_fake_phone(&state, "race-phone");
    let (rx, _counter) = state.interface_out_register(&id);
    // Keep retired receivers alive: a stale cloned sink's try_send can then succeed
    // after unregister (the exact window that used to leak aggregate budget).
    let mut retired_rx = vec![rx];
    let stop = Shared::new(AtomicBool::new(false));
    let calls = Shared::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    for w in 0..4usize {
        let state = state.clone();
        let stop = stop.clone();
        let calls = calls.clone();
        workers.push(std::thread::spawn(move || {
            let mut n = 0usize;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) && n < 5000 {
                let _ = state.interface_say(
                    vec![pcm_chunk(2 + 2 * (w % 4), (n + w) as u8)],
                    1_000 + n as u64,
                );
                calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                n += 1;
            }
            n
        }));
    }

    // Churn the same device registration while the say workers hammer the bridge.
    let mut cycles = 0usize;
    while cycles < 300
        || (calls.load(std::sync::atomic::Ordering::Relaxed) < 3000 && cycles < 5000)
    {
        state.interface_out_unregister(&id);
        let (new_rx, _new_counter) = state.interface_out_register(&id);
        retired_rx.push(new_rx);
        cycles += 1;
        std::thread::yield_now();
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut total_calls = 0usize;
    for w in workers {
        total_calls += w.join().expect("say worker");
    }
    assert!(total_calls >= 300, "say workers ran {total_calls} calls");

    // Final unregister releases the active sink (retired sinks were released when
    // unregistered); no aggregate bytes may remain.
    state.interface_out_unregister(&id);
    let st = state.interface_status();
    assert_eq!(st.tts.queued_bytes_total, 0, "leaked aggregate tts bytes after stress");
    let sum: usize = st.phones.iter().map(|p| p.tts_queued_bytes).sum();
    assert_eq!(sum, 0, "leaked per-phone tts bytes after stress: {:?}", st.phones);

    // Draining retired channels must not change accounting (their bytes were already
    // released by unregister; a stale release is a no-op, never a double subtract).
    for rx in &mut retired_rx {
        while rx.try_recv().is_ok() {}
    }
    drop(retired_rx);
    assert_eq!(state.interface_status().tts.queued_bytes_total, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tts_stop_is_delivered_under_real_socket_backpressure_and_no_frame_follows_it() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "slow-phone").await;
    // Do not read from `ws`: the server task blocks on socket writes, the per-phone
    // audio queue/budget fills and further TTS frames are dropped.
    let big = vec![0u8; 1024 * 1024];
    let mut dropped_any = 0u64;
    for _ in 0..12 {
        let r = http_request(addr, "POST", "/api/interface/say?codec=pcm16&sample_rate=16000", &[], &big).await;
        assert_eq!(r.status, 200, "{}", r.text());
        let j = r.json();
        assert_eq!(j["ok"], true);
        assert_eq!(j["phones"], 1);
        dropped_any += j["dropped"].as_u64().unwrap();
    }
    // The 1 MiB chunks exceed the 2 MiB per-phone queue budget quickly.
    assert!(dropped_any > 0, "expected backpressure drops, status={}", http_get(addr, "/api/interface/status").await.json()["tts"]);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert!(st["tts"]["queued_bytes_total"].as_u64().unwrap() <= MAX_TTS_QUEUED_BYTES_PER_PHONE as u64);
    assert_eq!(st["tts"]["speaking"], true);

    // Stop while the phone is not reading: HTTP stop returns immediately (watch, not queue).
    let r = http_request(addr, "DELETE", "/api/interface/say", &[], &[]).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["stopped"], true);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], false);

    // Now the phone starts reading. It drains whatever was already in flight, then must
    // receive tts_stop; after tts_stop no further SCV1 frame may arrive.
    let mut saw_stop = false;
    let mut binaries_before_stop = 0usize;
    for _ in 0..200 {
        match ws_recv(&mut ws).await {
            Message::Binary(_) => {
                assert!(!saw_stop, "a TTS frame arrived after tts_stop");
                binaries_before_stop += 1;
            }
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == "tts_stop" {
                    assert_eq!(v["reason"], "stopped");
                    assert_eq!(v["epoch"], 1);
                    saw_stop = true;
                    break;
                }
            }
            other => panic!("unexpected ws message while draining: {other:?}"),
        }
    }
    assert!(saw_stop, "tts_stop was not delivered under backpressure (read {binaries_before_stop} frames)");
    // No stale queued frame may follow the stop: wait for the next message to be a new
    // tts_begin after a new say, not a leftover SCV1.
    let small = pcm_pattern(320, 3);
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&small)}).to_string()).await;
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["epoch"], 2);
    assert_eq!(j["seqs"], json!([13]));
    let mut saw_begin = false;
    let mut saw_binary = false;
    for _ in 0..10 {
        match ws_recv(&mut ws).await {
            Message::Binary(b) => {
                assert!(saw_begin, "SCV1 arrived before the new tts_begin");
                let d = decode_scv1(&b).unwrap();
                assert_eq!(d.header.seq, 13);
                assert_eq!(d.payload, &small[..]);
                saw_binary = true;
                break;
            }
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["type"] == "tts_begin" {
                    assert_eq!(v["epoch"], 2);
                    saw_begin = true;
                } else if v["type"] == "tts_stop" {
                    panic!("unexpected stop before new speech");
                }
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
    assert!(saw_begin && saw_binary);
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_run_also_stops_tts_and_is_queued() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;
    let pcm = pcm_pattern(64, 1);
    let r = http_post_json(addr, "/api/interface/say", &json!({"audio_base64": b64(&pcm)}).to_string()).await;
    assert_eq!(r.status, 200);
    // New speech: tts_begin then binary.
    let begin = recv_json_of_type(&mut ws, "tts_begin").await;
    assert_eq!(begin["epoch"], 1);
    let _ = recv_scv1(&mut ws).await;
    ws_send_text(&mut ws, r#"{"type":"cancel_run"}"#).await;
    let mut ack = None;
    let mut stop = None;
    for _ in 0..8 {
        let v = ws_recv_json(&mut ws).await;
        match v["type"].as_str() {
            Some("ack") if v.get("ok").is_some() => ack = Some(v),
            Some("tts_stop") => stop = Some(v),
            _ => {}
        }
        if ack.is_some() && stop.is_some() {
            break;
        }
    }
    assert_eq!(ack.expect("ack")["kind"], "cancel_run");
    let stop = stop.expect("tts_stop");
    assert_eq!(stop["reason"], "cancel_run");
    assert_eq!(stop["epoch"], 1);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["tts"]["speaking"], false);
    let ev = http_get(addr, "/api/interface/events?after=0").await.json();
    assert_eq!(ev[0]["type"], "cancel_run");
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn proposal_update_follows_its_state_snapshot_in_wire_order() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;
    assert_eq!(publish(addr, &state_at(1, "proposing")).await.status, 200);
    let first = recv_json_of_type(&mut ws, "state").await;
    assert_eq!(first["seq"], 1);

    let mut s2 = state_at(2, "idle");
    s2["proposals"][0]["state"] = json!("accepted");
    assert_eq!(publish(addr, &s2).await.status, 200);
    // Wire order: state(seq 2) must arrive before proposal_update(seq 2). The page also
    // ignores updates whose seq is not the currently applied snapshot seq (defence in depth).
    let mut order = Vec::new();
    for _ in 0..4 {
        match ws_recv(&mut ws).await {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                match v["type"].as_str() {
                    Some("state") => {
                        order.push("state");
                        assert_eq!(v["seq"], 2);
                        assert_eq!(v["proposals"][0]["state"], "accepted");
                    }
                    Some("proposal_update") => {
                        order.push("proposal_update");
                        assert_eq!(v["seq"], 2);
                        assert_eq!(v["id"], "p-1");
                        assert_eq!(v["state"], "accepted");
                        break;
                    }
                    _ => {}
                }
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
    assert_eq!(order, vec!["state", "proposal_update"]);

    // A later state without proposal change sends only the state.
    assert_eq!(publish(addr, &state_at(3, "thinking")).await.status, 200);
    let s3 = recv_json_of_type(&mut ws, "state").await;
    assert_eq!(s3["seq"], 3);
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn state_proposal_ids_with_control_characters_are_refused() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut bad = state_at(1, "idle");
    bad["proposals"][0]["id"] = json!("p-1\u{0001}");
    let r = publish(addr, &bad).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "invalid_state");
    // Prototype-key ids are ordinary strings for the relay (the page stores acks in a Map).
    let mut ok = state_at(1, "idle");
    ok["proposals"][0]["id"] = json!("__proto__");
    assert_eq!(publish(addr, &ok).await.status, 200);
    server.shutdown().await.unwrap();
}

// ---------------------------------------------------------------------------
// Phase 2 relay addition: push-to-talk utterance delivery (/api/interface/audio)
// ---------------------------------------------------------------------------

use scarpa_relay::interface::{
    MAX_AUDIO_RING_BYTES, MAX_AUDIO_UTTERANCES, MAX_UTTERANCE_BYTES, MAX_UTTERANCE_DURATION_MS,
    MAX_UTTERANCE_PCM_BYTES, PHONE_AUDIO_SCHEMA,
};

#[test]
fn audio_utterance_framing_created_seq_and_empty_drop() {
    let state = bare_state();
    state.interface_audio_voice_start("dev-1", "phone-a", 7);
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &pcm_pattern(320, 1));
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &pcm_pattern(640, 2));
    let u = state.interface_audio_voice_stop("dev-1").expect("finalized");
    assert_eq!(u.id, 1);
    assert_eq!(u.device, "phone-a");
    assert_eq!(u.codec, 0);
    assert_eq!(u.sample_rate, 16_000);
    assert_eq!(u.duration_ms, 30);
    assert_eq!(u.created_seq, 7);
    let mut expected = pcm_pattern(320, 1);
    expected.extend_from_slice(&pcm_pattern(640, 2));
    assert_eq!(u.pcm16, expected);

    // An open utterance with no audio chunks is dropped (counted), consuming no id.
    state.interface_audio_voice_start("dev-1", "phone-a", 9);
    assert!(state.interface_audio_voice_stop("dev-1").is_none());
    assert_eq!(state.interface_status().audio.dropped_empty, 1);
    // voice_stop without voice_start is a no-op (not counted as a drop).
    assert!(state.interface_audio_voice_stop("dev-1").is_none());
    assert_eq!(state.interface_status().audio.dropped, 1);

    state.interface_audio_voice_start("dev-1", "phone-a", 10);
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &pcm_pattern(2, 3));
    let u2 = state.interface_audio_voice_stop("dev-1").expect("finalized");
    assert_eq!(u2.id, 2);
    assert_eq!(u2.duration_ms, 0); // 2 bytes = 0 ms (floor)
    assert_eq!(u2.created_seq, 10);
}

#[test]
fn audio_utterance_caps_60s_and_2mib_with_overflow_counted() {
    let state = bare_state();
    state.interface_audio_voice_start("dev-1", "phone-a", 1);
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &vec![1u8; 1_000_000]);
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &vec![2u8; 1_000_000]);
    state.interface_audio_chunk("dev-1", AudioCodec::Pcm16Mono16k, &vec![3u8; 200_000]);
    let u = state.interface_audio_voice_stop("dev-1").expect("finalized");
    assert_eq!(MAX_UTTERANCE_PCM_BYTES, 60 * 16_000 * 2);
    assert_eq!(MAX_UTTERANCE_BYTES, 2 * 1024 * 1024);
    assert_eq!(u.pcm16.len(), MAX_UTTERANCE_PCM_BYTES);
    assert!(u.pcm16.len() <= MAX_UTTERANCE_BYTES);
    assert_eq!(u.duration_ms, MAX_UTTERANCE_DURATION_MS);
    assert_eq!(u.pcm16[0], 1);
    assert_eq!(u.pcm16[999_999], 1);
    assert_eq!(u.pcm16[1_000_000], 2);
    assert_eq!(u.pcm16[1_919_999], 2);
    let audio = state.interface_status().audio;
    assert_eq!(audio.dropped_overflow, 2);
    assert_eq!(audio.overflow_bytes, 280_000);
    assert_eq!(audio.dropped, 2);
    assert_eq!(audio.retained_bytes, MAX_UTTERANCE_PCM_BYTES);
}

#[test]
fn audio_ring_evicts_oldest_and_after_limit_latest_are_non_consuming() {
    let state = bare_state();
    for seq in 1..=10u64 {
        state.interface_audio_voice_start("dev-1", "phone-a", seq);
        state.interface_audio_chunk(
            "dev-1",
            AudioCodec::Pcm16Mono16k,
            &pcm_pattern(320, seq as u8),
        );
        state.interface_audio_voice_stop("dev-1").expect("finalized");
    }
    let st = state.interface_status().audio;
    assert_eq!(st.utterances, MAX_AUDIO_UTTERANCES);
    assert_eq!(st.finalized, 10);
    assert_eq!(st.dropped, 2);
    assert_eq!(st.evicted, 2);
    assert_eq!(st.retained_bytes, 8 * 320);
    assert_eq!(st.last_id, 10);
    assert_eq!(st.next_id, 11);
    assert_eq!(st.max_bytes, MAX_AUDIO_RING_BYTES);
    let all = state.interface_audio_after(0, 256);
    assert_eq!(all.schema, PHONE_AUDIO_SCHEMA);
    assert_eq!(
        all.utterances.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![3, 4, 5, 6, 7, 8, 9, 10]
    );
    assert_eq!(all.dropped, 2);
    assert_eq!(all.next_after, 10);
    let again = state.interface_audio_after(0, 256);
    assert_eq!(all, again, "query is non-consuming");

    let page1 = state.interface_audio_after(2, 2);
    assert_eq!(
        page1.utterances.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![3, 4]
    );
    assert_eq!(page1.next_after, 4);
    assert_eq!(
        page1.utterances[0].pcm16_base64,
        base64::engine::general_purpose::STANDARD.encode(pcm_pattern(320, 3))
    );
    let page2 = state.interface_audio_after(page1.next_after, 2);
    assert_eq!(
        page2.utterances.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![5, 6]
    );
    assert_eq!(page2.next_after, 6);

    let empty = state.interface_audio_after(10, 8);
    assert!(empty.utterances.is_empty());
    assert_eq!(empty.next_after, 10);
    let latest = state.interface_audio_latest();
    assert_eq!(latest.utterances.len(), 1);
    assert_eq!(latest.utterances[0].id, 10);
    assert_eq!(latest.next_after, 10);
    assert_eq!(latest.dropped, 2);
}

#[test]
fn audio_control_auth_requires_loopback_or_session_token() {
    let state = bare_state();
    let remote: std::net::SocketAddr = "192.168.1.20:5555".parse().unwrap();
    let loopback: std::net::SocketAddr = "127.0.0.1:5555".parse().unwrap();
    let empty = HeaderMap::new();
    assert_eq!(
        authorize_control(&state, loopback, &empty, None),
        Ok(ControlAuth::Loopback)
    );
    assert!(matches!(
        authorize_control(&state, remote, &empty, None),
        Err(RelayError::Unauthorized(_))
    ));
    assert_eq!(
        authorize_control(&state, remote, &empty, Some(TEST_TOKEN)),
        Ok(ControlAuth::Token)
    );
    let mut h = HeaderMap::new();
    h.insert("authorization", format!("Bearer {TEST_TOKEN}").parse().unwrap());
    assert_eq!(
        authorize_control(&state, remote, &h, None),
        Ok(ControlAuth::Token)
    );
    assert!(matches!(
        authorize_control(&state, remote, &empty, Some("wrong-token")),
        Err(RelayError::InvalidToken)
    ));
}

#[test]
fn phone_page_ptt_prefers_pcm16_codec0_16khz() {
    let html = scarpa_relay::page::PAGE_HTML;
    assert!(
        html.contains("if (!startVoicePcm(stream) && !startVoiceRecorder(stream))"),
        "PCM16 (codec 0) must be attempted before the WebM/Opus fallback"
    );
    assert!(html.contains("sendVoiceChunk(0, pcm.buffer)"));
    assert!(html.contains("sampleRate: 16000"));
    assert!(html.contains("var ratio = ctx.sampleRate > 0 ? ctx.sampleRate / 16000 : 1;"));
    // The codec 0 chunk header comment and the 16 kHz PCM16 downsample stay in place.
    assert!(html.contains("0 = PCM16 mono 16k, 1 = WebM/Opus chunk"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_audio_api_frames_utterances_after_limit_latest_and_status() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;

    let ack = send_intent(&mut ws, json!({"type":"voice_start"})).await;
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["kind"], "voice_start");
    let voice_start_seq = ack["seq"].as_u64().unwrap();
    let p1 = pcm_pattern(320, 1);
    let p2 = pcm_pattern(640, 2);
    ws_send_binary(&mut ws, audio_msg(1, AudioCodec::Pcm16Mono16k, &p1)).await;
    let a = ws_recv_ack(&mut ws, "audio", 1).await;
    assert_eq!(a["accepted"], true);
    ws_send_binary(&mut ws, audio_msg(2, AudioCodec::Pcm16Mono16k, &p2)).await;
    let a = ws_recv_ack(&mut ws, "audio", 2).await;
    assert_eq!(a["accepted"], true);
    let ack = send_intent(&mut ws, json!({"type":"voice_stop"})).await;
    assert_eq!(ack["ok"], true);

    let r = http_get(addr, "/api/interface/audio?after=0&limit=10").await;
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["schema"], "scarpa.phone.audio/1");
    assert_eq!(j["dropped"], 0);
    assert_eq!(j["next_after"], 1);
    let utts = j["utterances"].as_array().unwrap();
    assert_eq!(utts.len(), 1);
    let u = &utts[0];
    assert_eq!(u["id"], 1);
    assert_eq!(u["device"], "phone-a");
    assert_eq!(u["codec"], 0);
    assert_eq!(u["sample_rate"], 16000);
    assert_eq!(u["duration_ms"], 30);
    assert!(u.get("created_seq").is_none());
    let pcm = base64::engine::general_purpose::STANDARD
        .decode(u["pcm16_base64"].as_str().unwrap())
        .unwrap();
    let mut expected = p1.clone();
    expected.extend_from_slice(&p2);
    assert_eq!(pcm, expected);

    // Non-consuming repeat; after the last id yields an empty page echoing after.
    assert_eq!(
        http_get(addr, "/api/interface/audio?after=0&limit=10").await.json(),
        j
    );
    let after1 = http_get(addr, "/api/interface/audio?after=1&limit=10").await.json();
    assert_eq!(after1["utterances"], json!([]));
    assert_eq!(after1["next_after"], 1);

    // Second utterance: 2 s of PCM16.
    let ack = send_intent(&mut ws, json!({"type":"voice_start"})).await;
    assert!(ack["seq"].as_u64().unwrap() > voice_start_seq);
    let p3 = pcm_pattern(64_000, 7);
    ws_send_binary(&mut ws, audio_msg(3, AudioCodec::Pcm16Mono16k, &p3)).await;
    let _ = ws_recv_ack(&mut ws, "audio", 3).await;
    let _ = send_intent(&mut ws, json!({"type":"voice_stop"})).await;

    let page1 = http_get(addr, "/api/interface/audio?after=0&limit=1").await.json();
    assert_eq!(page1["utterances"].as_array().unwrap().len(), 1);
    assert_eq!(page1["utterances"][0]["id"], 1);
    assert_eq!(page1["next_after"], 1);
    let page2 = http_get(
        addr,
        &format!(
            "/api/interface/audio?after={}&limit=1",
            page1["next_after"]
        ),
    )
    .await
    .json();
    assert_eq!(page2["utterances"][0]["id"], 2);
    assert_eq!(page2["utterances"][0]["duration_ms"], 2000);
    assert_eq!(page2["next_after"], 2);

    let latest = http_get(addr, "/api/interface/audio/latest").await.json();
    assert_eq!(latest["schema"], "scarpa.phone.audio/1");
    assert_eq!(latest["utterances"].as_array().unwrap().len(), 1);
    assert_eq!(latest["utterances"][0]["id"], 2);
    assert_eq!(latest["utterances"][0]["duration_ms"], 2000);

    // Bad query parameters are typed 400s.
    for path in [
        "/api/interface/audio?after=abc",
        "/api/interface/audio?after=-1",
        "/api/interface/audio?limit=0",
        "/api/interface/audio?limit=999",
        "/api/interface/audio?limit=x",
    ] {
        let r = http_get(addr, path).await;
        assert_eq!(r.status, 400, "{path}");
        assert_eq!(r.json()["error"], "bad_request");
    }

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["audio"]["utterances"], 2);
    assert_eq!(st["audio"]["finalized"], 2);
    assert_eq!(st["audio"]["retained_bytes"], 960 + 64_000);
    assert_eq!(st["audio"]["active_partials"], 0);
    assert_eq!(st["audio"]["dropped"], 0);
    assert_eq!(st["audio"]["max_utterances"], 8);
    assert_eq!(st["audio"]["max_bytes"], 16 * 1024 * 1024);
    assert_eq!(st["audio"]["max_utterance_duration_ms"], 60_000);
    assert_eq!(st["audio"]["max_utterance_bytes"], 2 * 1024 * 1024);

    // voice_start / voice_stop intents are still queued for the desktop.
    let ev = http_get(addr, "/api/interface/events?after=0").await.json();
    let kinds: Vec<&str> = ev
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        vec!["voice_start", "voice_stop", "voice_start", "voice_stop"]
    );
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_audio_codec1_reported_unsupported_and_audio_without_start_dropped() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open_phone(addr, "phone-a").await;

    // Audio without an open voice_start: transport ACK accepts the SCA1 chunk, but the
    // utterance queue ignores and counts it.
    ws_send_binary(&mut ws, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(64, 1))).await;
    let ack = ws_recv_ack(&mut ws, "audio", 1).await;
    assert_eq!(ack["accepted"], true);
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["audio"]["dropped"], 1);
    assert_eq!(st["audio"]["dropped_no_start"], 1);
    assert_eq!(st["audio"]["utterances"], 0);

    // Codec 1 (WebM/Opus): retained as metadata only, reported unsupported, never decoded.
    let _ = send_intent(&mut ws, json!({"type":"voice_start"})).await;
    ws_send_binary(&mut ws, audio_msg(2, AudioCodec::WebmOpus, &[1, 2, 3, 4, 5])).await;
    let _ = ws_recv_ack(&mut ws, "audio", 2).await;
    ws_send_binary(&mut ws, audio_msg(3, AudioCodec::WebmOpus, &[6, 7, 8])).await;
    let _ = ws_recv_ack(&mut ws, "audio", 3).await;
    // Mixing codec 0 into a codec 1 utterance is dropped and counted.
    ws_send_binary(&mut ws, audio_msg(4, AudioCodec::Pcm16Mono16k, &[0u8; 64])).await;
    let _ = ws_recv_ack(&mut ws, "audio", 4).await;
    let _ = send_intent(&mut ws, json!({"type":"voice_stop"})).await;

    let j = http_get(addr, "/api/interface/audio?after=0").await.json();
    let utts = j["utterances"].as_array().unwrap();
    assert_eq!(utts.len(), 1);
    assert_eq!(utts[0]["id"], 1);
    assert_eq!(utts[0]["device"], "phone-a");
    assert_eq!(utts[0]["codec"], 1);
    assert_eq!(utts[0]["sample_rate"], 0);
    assert_eq!(utts[0]["duration_ms"], 0);
    assert_eq!(utts[0]["pcm16_base64"], "");
    assert_eq!(j["dropped"], 2);

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["audio"]["utterances"], 1);
    assert_eq!(st["audio"]["codec1_utterances"], 1);
    assert_eq!(st["audio"]["unsupported_codec_chunks"], 2);
    assert_eq!(st["audio"]["dropped_codec_mismatch"], 1);
    assert_eq!(st["audio"]["dropped_no_start"], 1);
    assert_eq!(st["audio"]["retained_bytes"], 0);
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_disconnect_and_audio_error_discard_partial_counted() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    // Abrupt disconnect with an open utterance: partial discarded and counted.
    let mut ws = open_phone(addr, "phone-a").await;
    let _ = send_intent(&mut ws, json!({"type":"voice_start"})).await;
    ws_send_binary(&mut ws, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(320, 1))).await;
    let _ = ws_recv_ack(&mut ws, "audio", 1).await;
    drop(ws);
    let mut saw = false;
    for _ in 0..80 {
        let st = http_get(addr, "/api/interface/status").await.json();
        if st["audio"]["partial_discarded"] == 1 && st["connected_phones"] == 0 {
            assert_eq!(st["audio"]["dropped"], 1);
            assert_eq!(st["audio"]["utterances"], 0);
            saw = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(saw, "disconnect should discard the open partial utterance");
    let j = http_get(addr, "/api/interface/audio?after=0").await.json();
    assert_eq!(j["utterances"], json!([]));
    assert_eq!(j["dropped"], 1);

    // Malformed SCA1 mid-utterance: protocol error discards the partial (counted).
    let mut ws2 = open_phone(addr, "phone-b").await;
    let _ = send_intent(&mut ws2, json!({"type":"voice_start"})).await;
    ws_send_binary(&mut ws2, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(320, 2))).await;
    let _ = ws_recv_ack(&mut ws2, "audio", 1).await;
    ws_send_binary(&mut ws2, b"SCA1short".to_vec()).await;
    let err = recv_json_of_type(&mut ws2, "error").await;
    assert_eq!(err["type"], "error");
    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["audio"]["partial_discarded"], 2);
    assert_eq!(st["audio"]["dropped"], 2);
    assert_eq!(st["audio"]["active_partials"], 0);
    assert_eq!(st["audio"]["utterances"], 0);
    // The socket survives the malformed chunk; a fresh utterance still works.
    let _ = send_intent(&mut ws2, json!({"type":"voice_start"})).await;
    ws_send_binary(&mut ws2, audio_msg(2, AudioCodec::Pcm16Mono16k, &pcm_pattern(160, 3))).await;
    let _ = ws_recv_ack(&mut ws2, "audio", 2).await;
    let _ = send_intent(&mut ws2, json!({"type":"voice_stop"})).await;
    let j = http_get(addr, "/api/interface/audio?after=0").await.json();
    assert_eq!(j["utterances"].as_array().unwrap().len(), 1);
    assert_eq!(j["utterances"][0]["duration_ms"], 5);
    drop(ws2);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn audio_utterance_queue_is_interface_role_only() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    // Camera role audio keeps its existing transport ingest but never enters the
    // utterance queue; a voice_start text is not accepted on a non-interface socket.
    let mut cam = ws_path(
        addr,
        &format!("/ws?token={TEST_TOKEN}&device=cam-1&role=camera"),
    )
    .await
    .expect("camera ws");
    let _ = ws_recv_type(&mut cam, "negotiate").await;
    let _ = ws_recv_type(&mut cam, "status").await;
    ws_send_binary(&mut cam, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(320, 1))).await;
    let ack = ws_recv_ack(&mut cam, "audio", 1).await;
    assert_eq!(ack["accepted"], true);
    ws_send_text(&mut cam, &json!({"type":"voice_start"}).to_string()).await;
    let err = recv_json_of_type(&mut cam, "error").await;
    assert_eq!(err["type"], "error");

    // Mic role audio is accepted by the transport, never queued as an utterance.
    let mut mic = ws_path(
        addr,
        &format!("/ws?token={TEST_TOKEN}&device=mic-1&role=mic"),
    )
    .await
    .expect("mic ws");
    let _ = ws_recv_type(&mut mic, "negotiate").await;
    let _ = ws_recv_type(&mut mic, "status").await;
    ws_send_binary(&mut mic, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(64, 2))).await;
    let ack = ws_recv_ack(&mut mic, "audio", 1).await;
    assert_eq!(ack["accepted"], true);

    // View role audio is refused typed (role_not_allowed), as before.
    let mut view = ws_path(
        addr,
        &format!("/ws?token={TEST_TOKEN}&device=view-1&role=view"),
    )
    .await
    .expect("view ws");
    let _ = ws_recv_type(&mut view, "negotiate").await;
    let _ = ws_recv_type(&mut view, "status").await;
    ws_send_binary(&mut view, audio_msg(1, AudioCodec::Pcm16Mono16k, &pcm_pattern(64, 3))).await;
    let err = recv_json_of_type(&mut view, "error").await;
    assert_eq!(err["code"], "role_not_allowed");

    let st = http_get(addr, "/api/interface/status").await.json();
    assert_eq!(st["audio"]["utterances"], 0);
    assert_eq!(st["audio"]["finalized"], 0);
    assert_eq!(st["audio"]["dropped"], 0);
    assert_eq!(st["audio"]["active_partials"], 0);
    assert_eq!(
        http_get(addr, "/api/interface/audio?after=0").await.json()["utterances"],
        json!([])
    );
    assert_eq!(
        http_get(addr, "/api/interface/audio/latest").await.json()["utterances"],
        json!([])
    );
    drop(cam);
    drop(mic);
    drop(view);
    server.shutdown().await.unwrap();
}
