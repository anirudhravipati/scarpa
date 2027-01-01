//! Loopback load probe for `scarpa-relay` (manual measurement helper, not used by tests).
//!
//! Connects a camera-role WebSocket to a running relay on 127.0.0.1 and sends synthetic
//! JPEG-like frames at a fixed interval, measuring ack round-trip latency and reporting
//! the relay's own final status message.
//!
//! Usage:
//!   cargo run --release --example frame_probe -- --port <P> --token <TOKEN>
//!       [--frames 60] [--interval-ms 40] [--width 1280] [--height 720] [--payload-bytes 120000]

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use scarpa_relay::protocol::{encode_frame, FrameFormat, FrameHeader};
use tokio_tungstenite::tungstenite::Message;

struct Args {
    port: u16,
    token: String,
    frames: u32,
    interval_ms: u64,
    width: u16,
    height: u16,
    payload_bytes: usize,
}

fn parse_args() -> Result<Args, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut args = Args {
        port: 0,
        token: String::new(),
        frames: 60,
        interval_ms: 40,
        width: 1280,
        height: 720,
        payload_bytes: 120_000,
    };
    let mut i = 0;
    while i < argv.len() {
        let flag = argv[i].as_str();
        let val = || argv.get(i + 1).cloned().ok_or_else(|| format!("{flag} needs a value"));
        match flag {
            "--port" => args.port = val()?.parse().map_err(|_| "--port expects a number".to_string())?,
            "--token" => args.token = val()?,
            "--frames" => args.frames = val()?.parse().map_err(|_| "--frames expects a number".to_string())?,
            "--interval-ms" => args.interval_ms = val()?.parse().map_err(|_| "--interval-ms expects a number".to_string())?,
            "--width" => args.width = val()?.parse().map_err(|_| "--width expects a number".to_string())?,
            "--height" => args.height = val()?.parse().map_err(|_| "--height expects a number".to_string())?,
            "--payload-bytes" => args.payload_bytes = val()?.parse().map_err(|_| "--payload-bytes expects a number".to_string())?,
            "--help" | "-h" => {
                println!("frame_probe --port P --token T [--frames N] [--interval-ms MS] [--width W] [--height H] [--payload-bytes B]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown option {other:?}")),
        }
        i += 2;
    }
    if args.port == 0 || args.token.is_empty() {
        return Err("--port and --token are required".to_string());
    }
    Ok(args)
}

fn synthetic_jpeg(len: usize, seed: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(len.max(24));
    v.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00]);
    let mut x: u32 = (seed as u32) * 31 + 7;
    while v.len() + 2 < len.max(24) {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        v.push((x >> 16) as u8);
    }
    v.extend_from_slice(&[0xFF, 0xD9]);
    v
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("frame_probe: {e}");
            std::process::exit(2);
        }
    };
    let url = format!(
        "ws://127.0.0.1:{}/ws?token={}&device=probe&role=camera",
        args.port, args.token
    );
    let (mut ws, _) = match tokio_tungstenite::connect_async(url).await {
        Ok(pair) => pair,
        Err(e) => {
            eprintln!("frame_probe: connect failed: {e}");
            std::process::exit(1);
        }
    };
    // Initial negotiate + status.
    for _ in 0..2 {
        let _ = tokio::time::timeout(Duration::from_secs(3), ws.next()).await;
    }
    let mut accepted = 0u32;
    let mut dropped = 0u32;
    let mut latencies = Vec::new();
    let payload = synthetic_jpeg(args.payload_bytes, 1);
    let start = Instant::now();
    for seq in 1..=args.frames {
        let msg = encode_frame(
            FrameHeader {
                seq,
                timestamp_us: seq as u64 * 83_333,
                width: args.width,
                height: args.height,
                format: FrameFormat::Jpeg,
                payload_len: payload.len() as u32,
            },
            &payload,
        )
        .expect("encode frame");
        let t0 = Instant::now();
        ws.send(Message::Binary(msg.into())).await.expect("send");
        // Wait for the matching ack.
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("ack timeout")
                .expect("socket closed")
                .expect("ws error");
            if let Message::Text(text) = msg {
                let v: serde_json::Value = serde_json::from_str(&text).expect("json");
                if v.get("type").and_then(|t| t.as_str()) == Some("ack")
                    && v.get("seq").and_then(|s| s.as_u64()) == Some(seq as u64)
                {
                    latencies.push(t0.elapsed().as_secs_f64() * 1000.0);
                    if v.get("accepted").and_then(|a| a.as_bool()) == Some(true) {
                        accepted += 1;
                    } else {
                        dropped += 1;
                    }
                    break;
                }
            }
        }
        // Pace from the acknowledged frame: sleep the full interval after each ack so a
        // late wake-up never causes a catch-up burst against the relay's fps cap.
        if args.interval_ms > 0 {
            tokio::time::sleep(Duration::from_millis(args.interval_ms)).await;
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = latencies.iter().sum::<f64>() / latencies.len().max(1) as f64;
    let p95 = latencies[((latencies.len().saturating_sub(1)) as f64 * 0.95) as usize];
    let max = *latencies.last().unwrap_or(&0.0);
    let min = *latencies.first().unwrap_or(&0.0);

    // Ask the relay for its own final status message for this device.
    let _ = ws
        .send(Message::Text(r#"{"type":"status"}"#.to_string().into()))
        .await;
    let mut final_status = String::new();
    for _ in 0..8 {
        let msg = tokio::time::timeout(Duration::from_secs(3), ws.next()).await;
        if let Ok(Some(Ok(Message::Text(text)))) = msg {
            let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            if v.get("type").and_then(|t| t.as_str()) == Some("status") {
                final_status = text.to_string();
                break;
            }
        } else {
            break;
        }
    }
    let _ = ws.send(Message::Close(None)).await;
    let _ = ws.next().await;

    println!(
        "probe: sent {} frames of {} bytes at {} ms interval over {:.2} s ({:.1} fps offered)",
        args.frames,
        payload.len(),
        args.interval_ms,
        elapsed,
        args.frames as f64 / elapsed
    );
    println!("probe: accepted {accepted}, dropped {dropped}");
    println!(
        "probe: ack latency ms min {min:.2}, avg {avg:.2}, p95 {p95:.2}, max {max:.2}"
    );
    println!("probe: relay status message: {final_status}");
}
