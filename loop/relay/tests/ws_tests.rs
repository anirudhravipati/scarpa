//! WebSocket integration tests on localhost (`--no-tls`, port 0): pairing, ingest,
//! audio, snapshots, caps, revocations, `--once` and graceful shutdown.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::*;
use futures_util::{SinkExt, StreamExt};
use scarpa_relay::protocol::{AudioCodec, FrameFormat, FRAME_HEADER_LEN, MAX_WS_MESSAGE_BYTES};
use scarpa_relay::server::RelayServer;
use scarpa_relay::state::ServerConfig;
use tokio_tungstenite::tungstenite::Message;

async fn start_with(f: impl FnOnce(&mut ServerConfig)) -> RelayServer {
    let mut cfg = test_config();
    f(&mut cfg);
    RelayServer::start(cfg).await.expect("start server")
}

fn refusal(err: tokio_tungstenite::tungstenite::Error) -> (u16, serde_json::Value) {
    use tokio_tungstenite::tungstenite::Error;
    match err {
        Error::Http(resp) => {
            let resp = *resp;
            let status = resp.status().as_u16();
            let body = resp.body().clone().unwrap_or_default();
            let json: serde_json::Value = serde_json::from_slice(&body)
                .unwrap_or_else(|_| panic!("non-JSON refusal body: {:?}", String::from_utf8_lossy(&body)));
            (status, json)
        }
        other => panic!("expected HTTP refusal, got {other:?}"),
    }
}

async fn open(addr: SocketAddr, query: &str) -> Ws {
    let mut ws = ws_url(addr, query).await.expect("ws connect");
    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["protocol"], 1);
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["paired"], true);
    ws
}

async fn send_frame(ws: &mut Ws, seq: u32, w: u16, h: u16, payload: &[u8]) -> serde_json::Value {
    ws_send_binary(ws, jpeg_frame(seq, w, h, payload)).await;
    ws_recv_ack(ws, "frame", seq).await
}

async fn send_audio(ws: &mut Ws, seq: u32, codec: AudioCodec, payload: &[u8]) -> serde_json::Value {
    ws_send_binary(ws, audio_msg(seq, codec, payload)).await;
    ws_recv_ack(ws, "audio", seq).await
}

fn raw_frame_header(seq: u32, w: u16, h: u16, format: u8, reserved: u8, len: u32) -> Vec<u8> {
    let mut b = vec![0u8; FRAME_HEADER_LEN];
    b[0..4].copy_from_slice(b"SCF1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&1_700_000_000_000_000u64.to_le_bytes());
    b[16..18].copy_from_slice(&w.to_le_bytes());
    b[18..20].copy_from_slice(&h.to_le_bytes());
    b[20] = format;
    b[21] = reserved;
    b[22..26].copy_from_slice(&len.to_le_bytes());
    b
}

fn raw_audio_header(seq: u32, codec: u8, len: u32) -> Vec<u8> {
    let mut b = vec![0u8; 21];
    b[0..4].copy_from_slice(b"SCA1");
    b[4..8].copy_from_slice(&seq.to_le_bytes());
    b[8..16].copy_from_slice(&1_700_000_000_000_000u64.to_le_bytes());
    b[16] = codec;
    b[17..21].copy_from_slice(&len.to_le_bytes());
    b
}

async fn close(ws: &mut Ws) {
    let _ = ws.send(Message::Close(None)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn valid_join_receives_negotiate_status_and_registers_the_device() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    let mut ws = ws_url(addr, &format!("token={TEST_TOKEN}&device=Pixel%209&role=camera"))
        .await
        .expect("valid token joins");
    let neg = ws_recv_json(&mut ws).await;
    assert_eq!(neg["type"], "negotiate");
    assert_eq!(neg["protocol"], 1);
    assert_eq!(neg["fps"], 12);
    assert_eq!(neg["fps_cap"], 30);
    assert_eq!(neg["max_width"], 1280);
    assert_eq!(neg["max_side"], 4096);
    assert_eq!(neg["max_frame_bytes"], 8 * 1024 * 1024);
    assert_eq!(neg["max_audio_bytes"], 1024 * 1024);
    assert_eq!(neg["max_devices"], 8);
    assert_eq!(neg["ring_frames"], 8);

    let st = ws_recv_json(&mut ws).await;
    assert_eq!(st["type"], "status");
    assert_eq!(st["paired"], true);
    assert_eq!(st["device_id"], "dev-1");
    assert_eq!(st["role"], "camera");
    assert_eq!(st["receiving"], false);
    assert_eq!(st["streaming"], false);
    assert_eq!(st["sensing"], false);
    assert_eq!(st["frames_accepted"], 0);
    assert_eq!(st["dropped_frames"], 0);
    assert_eq!(st["audio_chunks"], 0);

    // Registry visible through /api/status.
    let http = status_json(addr).await;
    assert_eq!(http["connected_devices"], 1);
    assert_eq!(http["sensing"], false);
    let dev = &http["devices"][0];
    assert_eq!(dev["id"], "dev-1");
    assert_eq!(dev["name"], "Pixel 9");
    assert_eq!(dev["role"], "camera");
    assert_eq!(dev["connected"], true);
    assert_eq!(dev["streaming"], false);
    assert_eq!(dev["fps"], 0.0);
    assert!(dev["width"].is_null());
    assert!(dev["last_frame_ms"].is_null());
    assert_eq!(dev["dropped_frames"], 0);
    assert!(dev["remote"].as_str().unwrap().starts_with("127.0.0.1:"));

    // hello -> negotiate + status; status request -> status.
    ws_send_text(&mut ws, r#"{"type":"hello","protocol":1,"device":"Pixel 9","role":"camera","width":1280,"height":720,"fps":12}"#).await;
    assert_eq!(ws_recv_type(&mut ws, "negotiate").await["type"], "negotiate");
    assert_eq!(ws_recv_type(&mut ws, "status").await["device_id"], "dev-1");
    ws_send_text(&mut ws, r#"{"type":"status"}"#).await;
    let st2 = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st2["paired"], true);

    // Client-initiated stop closes the socket cleanly.
    ws_send_text(&mut ws, r#"{"type":"stop"}"#).await;
    let msg = ws_recv(&mut ws).await;
    assert!(matches!(msg, Message::Close(_)), "expected close, got {msg:?}");
    drop(ws);
    let after = wait_device(addr, "dev-1", "disconnect after stop", |d| d["connected"] == false).await;
    assert_eq!(after["connected_devices"], 0);
    assert_eq!(after["sensing"], false);
    assert!(after["devices"][0]["disconnected_at_ms"].is_number());
    assert!(after["devices"][0]["connected_for_ms"].is_u64());
    let kinds: Vec<&str> = after["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"device_connected"));
    assert!(kinds.contains(&"device_disconnected"));

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn camera_frames_are_ingested_saved_in_ring_and_served_by_the_control_api() {
    let dir = TestDir::new("ingest");
    let out_path = dir.path.clone();
    let server = start_with(|c| c.out = Some(out_path.clone())).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;
    ws_send_text(&mut ws, r#"{"type":"hello","protocol":1,"device":"phone","role":"camera"}"#).await;
    let _ = ws_recv_type(&mut ws, "negotiate").await;
    let _ = ws_recv_type(&mut ws, "status").await;

    // Frame 1: JPEG 640x480.
    let jpg1 = tiny_jpeg(0xA1);
    let ack = send_frame(&mut ws, 1, 640, 480, &jpg1).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 1);
    assert_eq!(ack["saved"], true, "with --out, accepted:true ack confirms atomic persist");
    assert!(ack.get("reason").is_none());

    let st = wait_device(addr, "dev-1", "first frame", |d| d["frames_accepted"] == 1).await;
    assert_eq!(st["sensing"], true);
    assert_eq!(st["sensing_devices"], 1);
    let dev = &st["devices"][0];
    assert_eq!(dev["streaming"], true);
    assert_eq!(dev["frames_received"], 1);
    assert_eq!(dev["frames_accepted"], 1);
    assert_eq!(dev["dropped_frames"], 0);
    assert_eq!(dev["frames_rejected"], 0);
    assert_eq!(dev["width"], 640);
    assert_eq!(dev["height"], 480);
    assert_eq!(dev["resolution"], "640x480");
    assert_eq!(dev["format"], "jpeg");
    assert_eq!(dev["bytes_received"], jpg1.len());
    assert!(dev["last_frame_ms"].as_u64().unwrap() > 1_600_000_000_000);
    assert!(dev["last_frame_age_ms"].is_number());
    assert_eq!(dev["fps"], 0.0, "one sample cannot measure a rate");

    let frames = &st["frames"];
    assert_eq!(frames["total_received"], 1);
    assert_eq!(frames["total_accepted"], 1);
    assert_eq!(frames["total_dropped"], 0);
    assert_eq!(frames["total_rejected"], 0);
    assert_eq!(frames["snapshots_saved"], 1);
    assert_eq!(frames["ring_count"], 1);
    assert_eq!(frames["ring_pushed"], 1);
    assert_eq!(frames["ring_evicted"], 0);
    assert_eq!(frames["latest"]["ingest_seq"], 1);
    assert_eq!(frames["latest"]["device_id"], "dev-1");
    assert_eq!(frames["latest"]["seq"], 1);
    assert_eq!(frames["latest"]["width"], 640);
    assert_eq!(frames["latest"]["height"], 480);
    assert_eq!(frames["latest"]["format"], "jpeg");
    assert_eq!(frames["latest"]["payload_len"], jpg1.len());
    let saved = frames["latest"]["saved_path"].as_str().unwrap().to_string();
    assert!(saved.ends_with("frame-00000001.jpg"), "saved path: {saved}");
    assert!(saved.starts_with(&std::fs::canonicalize(&out_path).unwrap().display().to_string()));

    // Snapshot file written with exactly the frame payload.
    let file1 = dir.path.join("frame-00000001.jpg");
    assert_eq!(std::fs::read(&file1).unwrap(), jpg1);
    // Only the snapshot file exists in the out directory.
    let entries: Vec<String> = std::fs::read_dir(&dir.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["frame-00000001.jpg".to_string()]);

    // POST /api/snapshot -> JSON metadata + path + sha256.
    let r = http_request(addr, "POST", "/api/snapshot", &[], b"").await;
    assert_eq!(r.status, 200, "{}", r.text());
    let snap = r.json();
    assert_eq!(snap["ok"], true);
    assert_eq!(snap["schema"], "scarpa.relay.snapshot/1");
    assert_eq!(snap["path"], saved);
    assert_eq!(snap["snapshot"]["ingest_seq"], 1);
    assert_eq!(snap["snapshot"]["device_id"], "dev-1");
    assert_eq!(snap["snapshot"]["seq"], 1);
    assert_eq!(snap["snapshot"]["width"], 640);
    assert_eq!(snap["snapshot"]["height"], 480);
    assert_eq!(snap["snapshot"]["format"], "jpeg");
    assert_eq!(snap["snapshot"]["content_type"], "image/jpeg");
    assert_eq!(snap["snapshot"]["payload_len"], jpg1.len());
    assert_eq!(snap["snapshot"]["sha256"], scarpa_relay::server::sha256_hex(&jpg1));
    assert_eq!(snap["snapshot"]["saved_path"], saved);

    // POST /api/snapshot?raw=1 -> raw bytes with identifying headers.
    let r = http_request(addr, "POST", "/api/snapshot?raw=1", &[], b"").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, jpg1);
    assert_eq!(r.header("content-type"), Some("image/jpeg"));
    assert_eq!(r.header("x-scarpa-device"), Some("dev-1"));
    assert_eq!(r.header("x-scarpa-seq"), Some("1"));
    assert_eq!(r.header("x-scarpa-width"), Some("640"));
    assert_eq!(r.header("x-scarpa-height"), Some("480"));

    // GET /api/frame/latest -> latest JPEG bytes.
    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, jpg1);
    assert_eq!(r.header("content-type"), Some("image/jpeg"));
    assert_eq!(r.header("cache-control"), Some("no-store"));

    // Device selector: dev-1 has a frame, unknown device is refused typed.
    let r = http_post_json(addr, "/api/snapshot", r#"{"device":"dev-1"}"#).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["snapshot"]["device_id"], "dev-1");
    let r = http_post_json(addr, "/api/snapshot", r#"{"device":"dev-2"}"#).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.json()["error"], "unknown_device");

    // Frame 2: PNG 320x200, spaced past the 30 fps cap.
    tokio::time::sleep(Duration::from_millis(45)).await;
    let png2 = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9, 8, 7, 6, 5];
    ws_send_binary(
        &mut ws,
        scarpa_relay::protocol::encode_frame(
            scarpa_relay::protocol::FrameHeader {
                seq: 2,
                timestamp_us: 2,
                width: 320,
                height: 200,
                format: FrameFormat::Png,
                payload_len: png2.len() as u32,
            },
            &png2,
        )
        .unwrap(),
    )
    .await;
    let ack = ws_recv_ack(&mut ws, "frame", 2).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 2);
    assert_eq!(std::fs::read(dir.path.join("frame-00000002.png")).unwrap(), png2);

    // Latest overall is now PNG #2; /api/frame/latest still returns the latest JPEG (#1).
    let r = http_request(addr, "POST", "/api/snapshot", &[], b"").await;
    let snap2 = r.json();
    assert_eq!(snap2["snapshot"]["ingest_seq"], 2);
    assert_eq!(snap2["snapshot"]["format"], "png");
    assert_eq!(snap2["snapshot"]["content_type"], "image/png");
    assert_eq!(snap2["path"].as_str().unwrap(), std::fs::canonicalize(dir.path.join("frame-00000002.png")).unwrap().display().to_string());
    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, jpg1, "latest JPEG skips the newer PNG");
    let r = http_request(addr, "POST", "/api/snapshot?raw=1", &[], b"").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, png2);
    assert_eq!(r.header("content-type"), Some("image/png"));

    // Frame 3: JPEG again, spaced. Now the latest JPEG is #3.
    tokio::time::sleep(Duration::from_millis(45)).await;
    let jpg3 = tiny_jpeg(0xC3);
    let ack = send_frame(&mut ws, 3, 800, 600, &jpg3).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 3);
    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.body, jpg3);
    assert_eq!(r.header("x-scarpa-seq"), Some("3"));
    assert_eq!(std::fs::read(dir.path.join("frame-00000003.jpg")).unwrap(), jpg3);

    // Stats after three accepted frames.
    let st = wait_device(addr, "dev-1", "three frames", |d| d["frames_accepted"] == 3).await;
    let dev = &st["devices"][0];
    assert_eq!(dev["frames_received"], 3);
    assert_eq!(dev["dropped_frames"], 0);
    assert_eq!(dev["frames_rejected"], 0);
    assert!(dev["fps"].as_f64().unwrap() > 1.0, "measured fps: {}", dev["fps"]);
    assert_eq!(st["frames"]["ring_count"], 3);
    assert_eq!(st["frames"]["snapshots_saved"], 3);
    assert_eq!(st["frames"]["total_bytes_accepted"], (jpg1.len() + png2.len() + jpg3.len()) as u64);
    assert!(st["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "sensing_on" && e["message"].as_str().unwrap().contains("640x480")));

    close(&mut ws).await;
    drop(ws);
    let after = wait_device(addr, "dev-1", "disconnect", |d| d["connected"] == false).await;
    assert_eq!(after["devices"][0]["frames_accepted"], 3);
    assert_eq!(after["sensing"], false);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn audio_from_camera_and_mic_is_ingested_and_view_role_cannot_send_media() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    // Camera role may also send audio (camera + microphone).
    let mut cam = open(addr, &format!("token={TEST_TOKEN}&device=cam&role=camera")).await;
    let webm = vec![0x1A, 0x45, 0xDF, 0xA3, 1, 2, 3, 4, 5];
    let ack = send_audio(&mut cam, 1, AudioCodec::WebmOpus, &webm).await;
    assert_eq!(ack["accepted"], true);
    let pcm = vec![0u8; 320];
    let ack = send_audio(&mut cam, 2, AudioCodec::Pcm16Mono16k, &pcm).await;
    assert_eq!(ack["accepted"], true);
    let st = wait_device(addr, "dev-1", "camera audio", |d| d["audio_chunks"] == 2).await;
    let dev = &st["devices"][0];
    assert_eq!(dev["audio_bytes"], (webm.len() + pcm.len()) as u64);
    assert_eq!(dev["last_audio_codec"], "pcm16");
    assert!(dev["last_audio_ms"].is_number());
    assert_eq!(dev["streaming"], true);
    assert_eq!(st["sensing"], true);
    assert_eq!(st["frames"]["audio_chunks"], 2);
    assert_eq!(st["frames"]["audio_bytes"], (webm.len() + pcm.len()) as u64);
    assert!(st["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "audio_on" && e["message"].as_str().unwrap().contains("webm")));

    // Mic role: audio allowed, frames refused typed.
    let mut mic = open(addr, &format!("token={TEST_TOKEN}&device=mic&role=mic")).await;
    let ack = send_audio(&mut mic, 1, AudioCodec::Pcm16Mono16k, &[0u8; 64]).await;
    assert_eq!(ack["accepted"], true);
    ws_send_binary(&mut mic, jpeg_frame(1, 320, 240, &tiny_jpeg(1))).await;
    let err = ws_recv_type(&mut mic, "error").await;
    assert_eq!(err["code"], "role_not_allowed");
    assert!(err["message"].as_str().unwrap().contains("mic"));
    // Connection survives the refusal.
    let ack = send_audio(&mut mic, 2, AudioCodec::Pcm16Mono16k, &[1u8; 64]).await;
    assert_eq!(ack["accepted"], true);
    let st = wait_device(addr, "dev-2", "mic stats", |d| d["audio_chunks"] == 2).await;
    let mic_dev = &st["devices"][1];
    assert_eq!(mic_dev["frames_rejected"], 1);
    assert_eq!(mic_dev["frames_accepted"], 0);
    assert_eq!(mic_dev["role"], "mic");
    assert_eq!(st["sensing_devices"], 2);

    // View role: neither frames nor audio allowed.
    let mut view = open(addr, &format!("token={TEST_TOKEN}&device=viewer&role=view")).await;
    ws_send_binary(&mut view, audio_msg(1, AudioCodec::WebmOpus, &[1, 2, 3])).await;
    let err = ws_recv_type(&mut view, "error").await;
    assert_eq!(err["code"], "role_not_allowed");
    ws_send_binary(&mut view, jpeg_frame(1, 320, 240, &tiny_jpeg(2))).await;
    let err = ws_recv_type(&mut view, "error").await;
    assert_eq!(err["code"], "role_not_allowed");
    let st = wait_device(addr, "dev-3", "view stats", |d| d["frames_rejected"] == 1).await;
    let view_dev = &st["devices"][2];
    assert_eq!(view_dev["role"], "view");
    assert_eq!(view_dev["streaming"], false);
    assert_eq!(view_dev["audio_rejected"], 1);
    assert_eq!(st["sensing_devices"], 2);

    close(&mut cam).await;
    close(&mut mic).await;
    close(&mut view).await;
    drop((cam, mic, view));
    let after = wait_device(addr, "dev-1", "camera disconnect", |d| d["connected"] == false).await;
    assert!(after["connected_devices"].as_u64().unwrap() <= 2);
    for _ in 0..80 {
        if status_json(addr).await["connected_devices"] == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let final_st = status_json(addr).await;
    assert_eq!(final_st["connected_devices"], 0);
    assert_eq!(final_st["sensing"], false);
    assert_eq!(final_st["sensing_devices"], 0);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_credentials_roles_and_names_are_refused_at_handshake() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();

    let (status, body) = refusal(ws_url(addr, &format!("token=wrong-token&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"], "invalid_token");

    let (status, body) = refusal(ws_url(addr, "device=p&role=camera").await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "missing_token");

    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=p&role=screen")).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_role");

    // The role is required; the device name is optional and defaults to "phone".
    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=p")).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_role");
    let mut unnamed = open(addr, &format!("token={TEST_TOKEN}&role=camera")).await;
    let st = status_json(addr).await;
    assert_eq!(st["devices"][0]["name"], "phone");
    assert_eq!(st["devices"][0]["role"], "camera");
    close(&mut unnamed).await;
    drop(unnamed);
    wait_device(addr, "dev-1", "default-name device disconnect", |d| d["connected"] == false).await;

    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=bad%2Fname&role=camera")).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_device_name");

    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device={}&role=camera", "x".repeat(49))).await.unwrap_err());
    assert_eq!(status, 400);
    assert_eq!(body["error"], "invalid_device_name");

    // Code path at the handshake: wrong code refused typed, correct code joins.
    let st = status_json(addr).await;
    let code = st["pairing"]["code"].as_str().unwrap().to_string();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    let (status, body) = refusal(ws_url(addr, &format!("code={wrong}&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_code");
    assert_eq!(status_json(addr).await["connected_devices"], 0);

    let mut ws = open(addr, &format!("code={code}&device=code-phone&role=mic")).await;
    let st = status_json(addr).await;
    let last = st["devices"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "mic");
    assert_eq!(last["name"], "code-phone");
    let id = last["id"].as_str().unwrap().to_string();
    close(&mut ws).await;
    drop(ws);
    wait_device(addr, &id, "code device disconnect", |d| d["connected"] == false).await;

    // Token takes precedence over code when both are supplied and wrong.
    let (status, body) = refusal(ws_url(addr, &format!("token=wrong&code={code}&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "invalid_token");

    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn expired_token_is_refused_at_handshake() {
    let server = start_with(|c| c.token_ttl = Duration::from_millis(120)).await;
    let addr = server.addr();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 401);
    assert_eq!(body["error"], "token_expired");
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn malformed_oversized_and_overflowing_messages_are_refused_typed_without_killing_the_socket() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;

    // Wrong magic.
    ws_send_binary(&mut ws, b"XXXX-not-a-relay-message".to_vec()).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "bad_magic");

    // Truncated frame header.
    ws_send_binary(&mut ws, b"SCF1short".to_vec()).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "truncated");

    // Declared payload above the 8 MiB cap (header only: no big allocation).
    let mut oversize = raw_frame_header(1, 640, 480, 0, 0, (8 * 1024 * 1024 + 1) as u32);
    oversize.extend_from_slice(&[0u8; 16]);
    ws_send_binary(&mut ws, oversize).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "payload_too_large");
    assert!(err["message"].as_str().unwrap().contains("8388608"));

    // Declared length mismatch (truncated payload).
    let mut short = raw_frame_header(2, 640, 480, 0, 0, 100);
    short.extend_from_slice(&[0u8; 10]);
    ws_send_binary(&mut ws, short).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "length_mismatch");

    // Unsupported format.
    let mut bad_format = raw_frame_header(3, 640, 480, 7, 0, 4);
    bad_format.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, bad_format).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "unsupported_format");

    // Reserved byte non-zero.
    let mut reserved = raw_frame_header(4, 640, 480, 0, 1, 4);
    reserved.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, reserved).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "reserved_non_zero");

    // Zero dimension.
    let mut zero = raw_frame_header(5, 0, 480, 0, 0, 4);
    zero.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, zero).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "zero_dimension");

    // Above the 4096 protocol side cap.
    let mut huge = raw_frame_header(6, 4097, 480, 0, 0, 4);
    huge.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, huge).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "dimension_too_large");

    // Above the negotiated --max-width side cap (1920 > default 1280), within protocol cap.
    let mut too_wide = raw_frame_header(7, 1920, 1080, 0, 0, 4);
    too_wide.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, too_wide).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "dimension_too_large");
    assert!(err["message"].as_str().unwrap().contains("1280"));

    // Malformed audio message (bad codec) is counted as rejected audio.
    let mut bad_audio = raw_audio_header(1, 9, 4);
    bad_audio.extend_from_slice(&[0u8; 4]);
    ws_send_binary(&mut ws, bad_audio).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "unsupported_codec");

    // Malformed control text and unknown control type.
    ws_send_text(&mut ws, "not json at all").await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "bad_control");
    ws_send_text(&mut ws, r#"{"type":"negotiate","fps":999}"#).await;
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "bad_control");

    // Nothing above was ingested; the socket is still alive and accepts a valid frame.
    let st = wait_device(addr, "dev-1", "rejections counted", |d| d["frames_rejected"] == 9).await;
    assert_eq!(st["devices"][0]["audio_rejected"], 1);
    assert_eq!(st["devices"][0]["frames_accepted"], 0);
    assert_eq!(st["frames"]["total_rejected"], 9);
    assert_eq!(st["frames"]["audio_rejected"], 1);
    assert_eq!(st["frames"]["total_accepted"], 0);
    assert_eq!(st["frames"]["ring_count"], 0);

    let ack = send_frame(&mut ws, 1, 640, 480, &tiny_jpeg(7)).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 1);
    let st = wait_device(addr, "dev-1", "valid frame after refusals", |d| d["frames_accepted"] == 1).await;
    assert_eq!(st["sensing"], true);
    close(&mut ws).await;
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transport_level_oversize_message_closes_only_that_connection() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut big = open(addr, &format!("token={TEST_TOKEN}&device=big&role=camera")).await;
    // One byte above the WebSocket message ceiling (8 MiB frame + 64 KiB slack): the
    // transport refuses it before our decoder without unbounded buffering.
    let payload = vec![0u8; MAX_WS_MESSAGE_BYTES + 1];
    let _ = big.send(Message::Binary(payload.into())).await;
    let mut closed = false;
    for _ in 0..6 {
        match tokio::time::timeout(Duration::from_secs(5), big.next()).await {
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                closed = true;
                break;
            }
            Ok(Some(Ok(_))) => continue,
            Err(_) => break,
        }
    }
    assert!(closed, "server should close the oversized connection");
    drop(big);
    wait_device(addr, "dev-1", "oversize connection unregistered", |d| d["connected"] == false).await;

    // The server is still healthy and admits a normal device afterwards.
    let mut ok = open(addr, &format!("token={TEST_TOKEN}&device=ok&role=camera")).await;
    let ack = send_frame(&mut ok, 1, 320, 240, &tiny_jpeg(1)).await;
    assert_eq!(ack["accepted"], true);
    close(&mut ok).await;
    drop(ok);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fps_cap_drops_excess_frames_with_typed_ack_and_keeps_counting() {
    let server = start_with(|c| {
        c.fps = 5;
        c.fps_cap = 5;
    })
    .await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=cam&role=camera")).await;

    // Frame 1 accepted.
    let ack = send_frame(&mut ws, 1, 320, 240, &tiny_jpeg(1)).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 1);
    // Frames 2 and 3 are sent immediately: both over the 5 fps (200 ms) cap.
    ws_send_binary(&mut ws, jpeg_frame(2, 320, 240, &tiny_jpeg(2))).await;
    let ack2 = ws_recv_ack(&mut ws, "frame", 2).await;
    assert_eq!(ack2["accepted"], false);
    assert_eq!(ack2["reason"], "fps_cap");
    assert!(ack2.get("ingest_seq").is_none());
    ws_send_binary(&mut ws, jpeg_frame(3, 320, 240, &tiny_jpeg(3))).await;
    let ack3 = ws_recv_ack(&mut ws, "frame", 3).await;
    assert_eq!(ack3["accepted"], false);
    assert_eq!(ack3["reason"], "fps_cap");

    let st = wait_device(addr, "dev-1", "drops counted", |d| d["dropped_frames"] == 2).await;
    let dev = &st["devices"][0];
    assert_eq!(dev["frames_received"], 3);
    assert_eq!(dev["frames_accepted"], 1);
    assert_eq!(dev["dropped_frames"], 2);
    assert_eq!(dev["frames_rejected"], 0);
    assert_eq!(st["frames"]["total_dropped"], 2);
    assert_eq!(st["frames"]["total_accepted"], 1);
    assert_eq!(st["frames"]["ring_count"], 1);
    let drops = st["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "frame_dropped")
        .count();
    assert_eq!(drops, 1, "only the first drop is logged, further drops are counted");

    // After 230 ms (> 200 ms) the next frame is accepted.
    tokio::time::sleep(Duration::from_millis(230)).await;
    let ack4 = send_frame(&mut ws, 4, 320, 240, &tiny_jpeg(4)).await;
    assert_eq!(ack4["accepted"], true);
    assert_eq!(ack4["ingest_seq"], 2);
    close(&mut ws).await;
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ring_evicts_oldest_frames_when_full() {
    let server = start_with(|c| c.ring_frames = 2).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=cam&role=camera")).await;
    for seq in 1..=3u32 {
        if seq > 1 {
            tokio::time::sleep(Duration::from_millis(45)).await;
        }
        let ack = send_frame(&mut ws, seq, 320, 240, &tiny_jpeg(seq as u8)).await;
        assert_eq!(ack["accepted"], true);
        assert_eq!(ack["ingest_seq"], seq as u64);
    }
    let st = wait_device(addr, "dev-1", "three frames", |d| d["frames_accepted"] == 3).await;
    let f = &st["frames"];
    assert_eq!(f["ring_count"], 2);
    assert_eq!(f["ring_capacity"], 2);
    assert_eq!(f["ring_pushed"], 3);
    assert_eq!(f["ring_evicted"], 1);
    assert_eq!(f["ring_refused"], 0);
    assert_eq!(f["latest"]["ingest_seq"], 3);
    assert_eq!(st["devices"][0]["dropped_frames"], 0, "ring eviction is not a device drop");
    close(&mut ws).await;
    drop(ws);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn max_devices_refuses_extra_devices_and_disconnect_frees_a_slot() {
    let server = start_with(|c| c.max_devices = 1).await;
    let addr = server.addr();
    let mut first = open(addr, &format!("token={TEST_TOKEN}&device=one&role=camera")).await;
    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=two&role=camera")).await.unwrap_err());
    assert_eq!(status, 503);
    assert_eq!(body["error"], "max_devices");
    assert!(body["message"].as_str().unwrap().contains("1 connected"));

    close(&mut first).await;
    drop(first);
    wait_device(addr, "dev-1", "first disconnect", |d| d["connected"] == false).await;

    let mut second = open(addr, &format!("token={TEST_TOKEN}&device=two&role=mic")).await;
    let st = status_json(addr).await;
    assert_eq!(st["connected_devices"], 1);
    assert_eq!(st["devices"][1]["id"], "dev-2");
    assert_eq!(st["devices"][1]["name"], "two");
    close(&mut second).await;
    drop(second);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn token_revoke_disconnects_devices_and_refuses_new_joins() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;

    let r = http_post_json(addr, "/api/revoke", "{}").await;
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!(j["ok"], true);
    assert_eq!(j["revoked"], "token");
    assert_eq!(j["disconnected"], 1);
    assert_eq!(j["devices"][0], "dev-1");

    // The connected device receives a typed error and a close frame.
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "token_revoked");
    let mut closed = false;
    for _ in 0..4 {
        match ws_recv(&mut ws).await {
            Message::Close(_) => {
                closed = true;
                break;
            }
            _ => continue,
        }
    }
    assert!(closed, "expected close frame after token revocation");
    drop(ws);

    // New joins with the revoked token or code are refused typed.
    let (status, body) = refusal(ws_url(addr, &format!("token={TEST_TOKEN}&device=p&role=camera")).await.unwrap_err());
    assert_eq!(status, 403);
    assert_eq!(body["error"], "token_revoked");
    let (status, body) = refusal(ws_url(addr, "code=123456&device=p&role=camera").await.unwrap_err());
    assert_eq!(status, 403);
    assert_eq!(body["error"], "token_revoked");

    let st = wait_device(addr, "dev-1", "revoked device disconnected", |d| d["connected"] == false).await;
    assert_eq!(st["pairing"]["revoked"], true);
    assert_eq!(st["connected_devices"], 0);
    assert_eq!(st["sensing"], false);
    let events = st["events"].as_array().unwrap();
    assert!(events.iter().any(|e| e["kind"] == "token_revoked"));

    // Loopback control API still works after revocation (desktop stays in control).
    assert_eq!(http_get(addr, "/api/status").await.status, 200);
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn per_device_revoke_disconnects_one_device_and_keeps_the_token() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut a = open(addr, &format!("token={TEST_TOKEN}&device=a&role=camera")).await;
    let mut b = open(addr, &format!("token={TEST_TOKEN}&device=b&role=mic")).await;

    let r = http_post_json(addr, "/api/revoke", r#"{"device_id":"dev-1"}"#).await;
    assert_eq!(r.status, 200);
    let j = r.json();
    assert_eq!(j["revoked"], "device");
    assert_eq!(j["device_id"], "dev-1");
    assert_eq!(j["disconnected"], 1);

    let err = ws_recv_type(&mut a, "error").await;
    assert_eq!(err["code"], "device_revoked");
    drop(a);
    wait_device(addr, "dev-1", "dev-1 disconnected", |d| d["connected"] == false).await;

    // dev-2 is unaffected and the token still admits a new device.
    let ack = send_audio(&mut b, 1, AudioCodec::WebmOpus, &[1, 2, 3, 4]).await;
    assert_eq!(ack["accepted"], true);
    let mut c = open(addr, &format!("token={TEST_TOKEN}&device=c&role=view")).await;
    let st = status_json(addr).await;
    assert_eq!(st["connected_devices"], 2);
    assert_eq!(st["pairing"]["revoked"], false);

    // Revoking an already disconnected device is a no-op success.
    let r = http_post_json(addr, "/api/revoke", r#"{"device_id":"dev-1"}"#).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json()["disconnected"], 0);
    // Bad revoke body is a typed 400 (and does not revoke the token).
    let r = http_post_json(addr, "/api/revoke", "{oops").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["error"], "bad_request");
    assert_eq!(status_json(addr).await["pairing"]["revoked"], false);

    close(&mut b).await;
    close(&mut c).await;
    drop((b, c));
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn once_exits_after_the_first_device_disconnects() {
    let server = start_with(|c| c.once = true).await;
    let addr = server.addr();
    assert!(!server.state().is_shutdown());
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;
    let ack = send_frame(&mut ws, 1, 320, 240, &tiny_jpeg(1)).await;
    assert_eq!(ack["accepted"], true);
    close(&mut ws).await;
    drop(ws);
    let res = tokio::time::timeout(Duration::from_secs(5), server.wait())
        .await
        .expect("--once server should exit after first device disconnects");
    assert!(res.is_ok(), "server wait error: {res:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn graceful_shutdown_notifies_and_closes_connected_devices() {
    let server = start_with(|_| {}).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;
    let state = server.state().clone();
    let trigger = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        state.request_shutdown();
    });
    let wait = tokio::spawn(async move { server.wait().await });

    // The device sees a typed server_shutdown error then a close frame.
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "server_shutdown");
    let mut closed = false;
    for _ in 0..4 {
        match ws_recv(&mut ws).await {
            Message::Close(_) => {
                closed = true;
                break;
            }
            _ => continue,
        }
    }
    assert!(closed, "expected close frame on server shutdown");
    trigger.await.unwrap();
    let res = tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("server shutdown timeout")
        .unwrap();
    assert!(res.is_ok(), "shutdown error: {res:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn snapshot_persist_failure_rejects_frame_without_partial_files_and_recovers() {
    let dir = TestDir::new("atomic-ingest");
    let out_path = dir.path.join("frames");
    let server = start_with(|c| c.out = Some(out_path.clone())).await;
    let addr = server.addr();
    let mut ws = open(addr, &format!("token={TEST_TOKEN}&device=phone&role=camera")).await;

    // Make the output directory unavailable: the temp file cannot be created.
    std::fs::remove_dir_all(&out_path).unwrap();
    let jpg1 = tiny_jpeg(0x11);
    ws_send_binary(&mut ws, jpeg_frame(1, 320, 240, &jpg1)).await;
    // Typed error first, then a non-accepted ack that makes no false save claim.
    let err = ws_recv_type(&mut ws, "error").await;
    assert_eq!(err["code"], "snapshot_write_failed");
    let ack = ws_recv_ack(&mut ws, "frame", 1).await;
    assert_eq!(ack["accepted"], false, "{ack}");
    assert_eq!(ack["reason"], "snapshot_write_failed");
    assert_eq!(ack["saved"], false);
    assert!(ack.get("ingest_seq").is_none());
    assert!(!out_path.exists(), "failed persist must not create a partial frame file or directory");

    let st = status_json(addr).await;
    assert_eq!(st["frames"]["total_accepted"], 0);
    assert_eq!(st["frames"]["total_rejected"], 1);
    assert_eq!(st["frames"]["snapshots_saved"], 0);
    assert_eq!(st["frames"]["snapshot_write_errors"], 1);
    assert_eq!(st["frames"]["ring_count"], 0);
    assert!(st["frames"]["latest"].is_null());
    assert_eq!(st["devices"][0]["frames_accepted"], 0);
    assert_eq!(st["devices"][0]["frames_rejected"], 1);

    // Restore the directory: the next frame persists atomically and is accepted with
    // saved:true. The failed frame consumed ingest sequence 1, so this one is #2.
    std::fs::create_dir_all(&out_path).unwrap();
    let jpg2 = tiny_jpeg(0x22);
    ws_send_binary(&mut ws, jpeg_frame(2, 320, 240, &jpg2)).await;
    let ack = ws_recv_ack(&mut ws, "frame", 2).await;
    assert_eq!(ack["accepted"], true, "{ack}");
    assert_eq!(ack["ingest_seq"], 2);
    assert_eq!(ack["saved"], true);
    assert_eq!(std::fs::read(out_path.join("frame-00000002.jpg")).unwrap(), jpg2);
    let entries: Vec<String> = std::fs::read_dir(&out_path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["frame-00000002.jpg".to_string()], "no temp or partial files remain");

    let st = wait_device(addr, "dev-1", "recovered frame", |d| d["frames_accepted"] == 1).await;
    assert_eq!(st["frames"]["total_accepted"], 1);
    assert_eq!(st["frames"]["total_rejected"], 1);
    assert_eq!(st["frames"]["snapshots_saved"], 1);
    assert_eq!(st["frames"]["snapshot_write_errors"], 1);
    assert_eq!(st["frames"]["ring_count"], 1);
    assert_eq!(st["frames"]["latest"]["ingest_seq"], 2);
    assert!(st["frames"]["latest"]["saved_path"].as_str().unwrap().ends_with("frame-00000002.jpg"));
    let r = http_get(addr, "/api/frame/latest").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.body, jpg2);

    close(&mut ws).await;
    drop(ws);
    server.shutdown().await.unwrap();
}
