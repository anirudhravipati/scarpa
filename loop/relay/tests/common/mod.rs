#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use scarpa_relay::protocol::{
    encode_audio, encode_frame, AudioCodec, AudioHeader, FrameFormat, FrameHeader,
};
use scarpa_relay::state::{ServerConfig, TokenSpec};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub const TEST_TOKEN: &str = "test-token-0123456789";

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub struct TestDir {
    pub path: PathBuf,
}

impl TestDir {
    pub fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "scarpa-relay-test-{}-{}-{}",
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

pub fn test_config() -> ServerConfig {
    let mut c = ServerConfig::default();
    c.bind = "127.0.0.1".parse().unwrap();
    c.port = 0;
    c.no_tls = true;
    c.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
    c
}

pub fn tiny_jpeg(seed: u8) -> Vec<u8> {
    let mut v = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00,
        0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
    ];
    v.extend(std::iter::repeat(seed).take(32));
    v.extend_from_slice(&[0xFF, 0xD9]);
    v
}

pub fn jpeg_frame(seq: u32, w: u16, h: u16, payload: &[u8]) -> Vec<u8> {
    encode_frame(
        FrameHeader {
            seq,
            timestamp_us: 1_700_000_000_000_000 + seq as u64 * 83_333,
            width: w,
            height: h,
            format: FrameFormat::Jpeg,
            payload_len: payload.len() as u32,
        },
        payload,
    )
    .unwrap()
}

pub fn audio_msg(seq: u32, codec: AudioCodec, payload: &[u8]) -> Vec<u8> {
    encode_audio(
        AudioHeader {
            seq,
            timestamp_us: 1_700_000_000_000_000 + seq as u64,
            codec,
            payload_len: payload.len() as u32,
        },
        payload,
    )
    .unwrap()
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("non-JSON body ({e}): {}", self.text()))
    }
}

/// Minimal async HTTP/1.1 client for loopback tests (Connection: close).
pub async fn http_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
    stream.flush().await.unwrap();
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let mut expected_total: Option<usize> = None;
    loop {
        match stream.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if expected_total.is_none() {
                    if let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&raw[..split]);
                        let content_length = head
                            .split("\r\n")
                            .skip(1)
                            .filter_map(|line| line.split_once(':'))
                            .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, v)| v.trim().parse::<usize>().ok());
                        if let Some(cl) = content_length {
                            expected_total = Some(split + 4 + cl);
                        }
                    }
                }
                if let Some(total) = expected_total {
                    if raw.len() >= total {
                        raw.truncate(total);
                        break;
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) && raw.windows(4).any(|w| w == b"\r\n\r\n") =>
            {
                // macOS/BSD reset a loopback connection when the server closes with unread
                // request bytes (e.g. 405 before reading a POST body). If the response headers
                // arrived and Content-Length (if any) is satisfied, treat it as EOF.
                if let Some(total) = expected_total {
                    assert!(
                        raw.len() >= total,
                        "connection reset before full response body ({} of {} bytes)",
                        raw.len(),
                        total
                    );
                    raw.truncate(total);
                }
                break;
            }
            Err(e) => panic!("read response: {e}"),
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP response terminator");
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .expect("status code");
    let mut parsed_headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            parsed_headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let body = raw[split + 4..].to_vec();
    HttpResponse {
        status,
        headers: parsed_headers,
        body,
    }
}

pub async fn http_get(addr: SocketAddr, path: &str) -> HttpResponse {
    http_request(addr, "GET", path, &[], &[]).await
}

pub async fn http_post_json(addr: SocketAddr, path: &str, json_body: &str) -> HttpResponse {
    http_request(
        addr,
        "POST",
        path,
        &[("Content-Type", "application/json")],
        json_body.as_bytes(),
    )
    .await
}

pub async fn ws_url(addr: SocketAddr, query: &str) -> Result<Ws, tokio_tungstenite::tungstenite::Error> {
    let url = format!("ws://{addr}/ws?{query}");
    tokio_tungstenite::connect_async(url)
        .await
        .map(|(ws, _)| ws)
}

/// Connect to an arbitrary WebSocket path + query on the test server.
pub async fn ws_path(addr: SocketAddr, path_and_query: &str) -> Result<Ws, tokio_tungstenite::tungstenite::Error> {
    let url = format!("ws://{addr}{path_and_query}");
    tokio_tungstenite::connect_async(url)
        .await
        .map(|(ws, _)| ws)
}

pub async fn ws_send_text(ws: &mut Ws, text: &str) {
    ws.send(Message::Text(text.to_string().into()))
        .await
        .expect("send text");
}

pub async fn ws_send_binary(ws: &mut Ws, bytes: Vec<u8>) {
    ws.send(Message::Binary(bytes.into()))
        .await
        .expect("send binary");
}

pub async fn ws_recv(ws: &mut Ws) -> Message {
    match tokio::time::timeout(Duration::from_secs(3), ws.next()).await {
        Ok(Some(Ok(m))) => m,
        Ok(Some(Err(e))) => panic!("ws error: {e}"),
        Ok(None) => panic!("ws closed unexpectedly"),
        Err(_) => panic!("timeout waiting for ws message"),
    }
}

/// Next JSON text control message (skips pings/pongs/binary).
pub async fn ws_recv_json(ws: &mut Ws) -> serde_json::Value {
    loop {
        match ws_recv(ws).await {
            Message::Text(t) => {
                return serde_json::from_str(&t).expect("server control JSON");
            }
            Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            Message::Close(c) => panic!("ws closed while waiting for JSON: {c:?}"),
        }
    }
}

/// Wait for the next JSON control message of the given `type` (skipping other types).
pub async fn ws_recv_type(ws: &mut Ws, ty: &str) -> serde_json::Value {
    loop {
        let v = ws_recv_json(ws).await;
        if v.get("type").and_then(|t| t.as_str()) == Some(ty) {
            return v;
        }
    }
}

/// Wait for the next `ack` for a given kind/seq.
pub async fn ws_recv_ack(ws: &mut Ws, kind: &str, seq: u32) -> serde_json::Value {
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

pub async fn status_json(addr: SocketAddr) -> serde_json::Value {
    let r = http_get(addr, "/api/status").await;
    assert_eq!(r.status, 200, "status body: {}", r.text());
    r.json()
}

/// Poll /api/status until a device with `id` satisfies `pred`.
pub async fn wait_device<F>(addr: SocketAddr, id: &str, what: &str, mut pred: F) -> serde_json::Value
where
    F: FnMut(&serde_json::Value) -> bool,
{
    for _ in 0..120 {
        let st = status_json(addr).await;
        let dev = st
            .get("devices")
            .and_then(|d| d.as_array())
            .and_then(|arr| arr.iter().find(|d| d.get("id").and_then(|i| i.as_str()) == Some(id)));
        if let Some(d) = dev {
            if pred(d) {
                return st;
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let last = status_json(addr).await;
    panic!("timed out waiting for {what}; last status: {last}");
}
