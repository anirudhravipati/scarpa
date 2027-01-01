//! TLS tests: ephemeral certificate + fingerprint, HTTPS boot, WSS join + frame ingest,
//! HTTPS status client, loopback-only status guard.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use futures_util::SinkExt;
use scarpa_relay::client::{loopback_socket, query_status};
use scarpa_relay::error::RelayError;
use scarpa_relay::server::{sha256_hex, RelayServer};
use scarpa_relay::state::ServerConfig;
use scarpa_relay::tls::{cert_fingerprint_hex, colon_fingerprint, TlsIdentity};
use tokio_tungstenite::{connect_async_tls_with_config, Connector};

fn tls_test_config() -> ServerConfig {
    let mut c = ServerConfig::default();
    c.bind = "127.0.0.1".parse().unwrap();
    c.port = 0;
    c.no_tls = false;
    c.token = scarpa_relay::state::TokenSpec::Fixed(TEST_TOKEN.to_string());
    c
}

#[test]
fn ephemeral_identity_has_a_stable_sha256_fingerprint() {
    let sans = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "192.168.1.23".to_string(),
    ];
    let id1 = TlsIdentity::generate(&sans).unwrap();
    assert!(id1.cert_der().len() > 200);
    assert!(id1.cert_der()[0] == 0x30, "DER certificate must start with a SEQUENCE tag");
    assert_eq!(id1.fingerprint_hex().len(), 64);
    assert!(id1
        .fingerprint_hex()
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    // Fingerprint is exactly SHA-256(cert DER).
    assert_eq!(id1.fingerprint_hex(), sha256_hex(id1.cert_der()));
    assert_eq!(id1.fingerprint_hex(), cert_fingerprint_hex(id1.cert_der()));
    // Stable for the lifetime of the identity object.
    assert_eq!(id1.fingerprint_hex(), id1.fingerprint_hex());
    let colon = id1.fingerprint_colon();
    assert_eq!(colon.len(), 64 + 31);
    assert_eq!(colon.replace(':', ""), id1.fingerprint_hex());
    assert_eq!(colon_fingerprint("ab01cd"), "ab:01:cd");
    // A new session gets a fresh key + certificate: fingerprints differ.
    let id2 = TlsIdentity::generate(&sans).unwrap();
    assert_ne!(id1.fingerprint_hex(), id2.fingerprint_hex());
    assert_ne!(id1.cert_der(), id2.cert_der());
    // rustls server config builds.
    let cfg = id1.server_config().unwrap();
    assert!(Arc::strong_count(&cfg.cert_resolver) >= 1);
    // Debug never prints private key material.
    let dbg = format!("{id1:?}");
    assert!(dbg.contains("TlsIdentity"));
    assert!(dbg.contains(id1.fingerprint_hex()));
    assert!(!dbg.contains("key"));
}

#[test]
fn status_client_is_loopback_only() {
    assert_eq!(
        loopback_socket("127.0.0.1", 47653).unwrap().to_string(),
        "127.0.0.1:47653"
    );
    assert_eq!(
        loopback_socket("localhost", 1234).unwrap().to_string(),
        "127.0.0.1:1234"
    );
    assert_eq!(loopback_socket("::1", 1234).unwrap().to_string(), "[::1]:1234");
    assert_eq!(loopback_socket("[::1]", 1234).unwrap().to_string(), "[::1]:1234");
    for host in ["192.168.1.23", "10.0.0.5", "example.com", "0.0.0.0", "::", "8.8.8.8"] {
        let err = loopback_socket(host, 47653).unwrap_err();
        assert!(matches!(err, RelayError::Usage(_)), "{host}: {err:?}");
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("loopback"));
        // The same guard rejects before any socket is opened.
        let err = query_status(host, 47653, None).unwrap_err();
        assert!(matches!(err, RelayError::Usage(_)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn https_server_boots_serves_status_over_tls_and_status_client_auto_detects_it() {
    let server = RelayServer::start(tls_test_config()).await.expect("TLS server starts");
    let addr = server.addr();
    let st = server.state().build_status(true);
    assert!(st.tls);
    assert_eq!(st.config.scheme, "https");
    let fp = server
        .state()
        .bound()
        .unwrap()
        .fingerprint_hex
        .expect("fingerprint recorded");
    assert_eq!(fp.len(), 64);

    let local_url = st.urls.local.clone().unwrap();
    assert_eq!(
        local_url,
        format!("https://127.0.0.1:{}/join?token={}", server.port(), TEST_TOKEN)
    );

    // Blocking status client: HTTPS first, loopback ephemeral-cert verifier.
    let port = server.port();
    let value = tokio::task::spawn_blocking(move || query_status("127.0.0.1", port, None))
        .await
        .unwrap()
        .expect("status over HTTPS");
    assert_eq!(value["schema"], "scarpa.relay/1");
    assert_eq!(value["tls"], true);
    assert_eq!(value["port"], port);
    assert_eq!(value["config"]["scheme"], "https");
    assert_eq!(value["pairing"]["token"], TEST_TOKEN);
    assert!(value["urls"]["local"].as_str().unwrap().starts_with("https://127.0.0.1:"));

    // A plain-HTTP request to the TLS port is not answered as HTTP (TLS listener only).
    let mut tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _ = tcp
        .write_all(b"GET /api/status HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await;
    let mut buf = [0u8; 64];
    let n = tokio::time::timeout(Duration::from_millis(300), tcp.read(&mut buf))
        .await
        .map(|r| r.unwrap_or(0))
        .unwrap_or(0);
    let text = String::from_utf8_lossy(&buf[..n]);
    assert!(!text.starts_with("HTTP/1.1 200"), "plain HTTP must not succeed on TLS port: {text:?}");

    drop(tcp);
    server.shutdown().await.unwrap();
    // Nothing left listening: the status client fails typed (exit 1).
    let err = tokio::task::spawn_blocking(move || query_status("127.0.0.1", port, None))
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert!(err.to_string().contains("cannot query relay"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_client_falls_back_to_plain_http_for_no_tls_servers() {
    let mut cfg = tls_test_config();
    cfg.no_tls = true;
    let server = RelayServer::start(cfg).await.unwrap();
    let port = server.port();
    let value = tokio::task::spawn_blocking(move || query_status("127.0.0.1", port, None))
        .await
        .unwrap()
        .expect("status over plain HTTP fallback");
    assert_eq!(value["tls"], false);
    assert_eq!(value["config"]["scheme"], "http");
    server.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wss_join_and_frame_ingest_work_over_tls() {
    let dir = TestDir::new("tls-ingest");
    let mut cfg = tls_test_config();
    cfg.out = Some(dir.path.clone());
    let server = RelayServer::start(cfg).await.unwrap();
    let port = server.port();

    let client_config = Arc::new(scarpa_relay::tls::loopback_client_config().unwrap());
    let url = format!(
        "wss://127.0.0.1:{port}/ws?token={TEST_TOKEN}&device=tls-phone&role=camera"
    );
    let (mut ws, _resp) =
        connect_async_tls_with_config(url, None, false, Some(Connector::Rustls(client_config)))
            .await
            .expect("wss handshake");

    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["fps"], 12);
    let st = ws_recv_type(&mut ws, "status").await;
    assert_eq!(st["paired"], true);
    assert_eq!(st["role"], "camera");

    let jpg = tiny_jpeg(0x5A);
    ws_send_binary(&mut ws, jpeg_frame(1, 640, 480, &jpg)).await;
    let ack = ws_recv_ack(&mut ws, "frame", 1).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(ack["ingest_seq"], 1);
    assert_eq!(std::fs::read(dir.path.join("frame-00000001.jpg")).unwrap(), jpg);

    let http = tokio::task::spawn_blocking(move || query_status("127.0.0.1", port, None))
        .await
        .unwrap()
        .expect("HTTPS status");
    assert_eq!(http["tls"], true);
    assert_eq!(http["connected_devices"], 1);
    assert_eq!(http["frames"]["total_accepted"], 1);
    assert_eq!(http["devices"][0]["name"], "tls-phone");

    // Unauthorized WSS handshake is refused typed over TLS too.
    let bad_url = format!("wss://127.0.0.1:{port}/ws?token=wrong&device=x&role=camera");
    let cfg2 = Arc::new(scarpa_relay::tls::loopback_client_config().unwrap());
    let err = connect_async_tls_with_config(bad_url, None, false, Some(Connector::Rustls(cfg2)))
        .await
        .unwrap_err();
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            assert_eq!(resp.status().as_u16(), 401);
        }
        other => panic!("expected HTTP refusal over TLS, got {other:?}"),
    }

    let _ = ws.send(tokio_tungstenite::tungstenite::Message::Close(None)).await;
    drop(ws);
    server.shutdown().await.unwrap();
}
