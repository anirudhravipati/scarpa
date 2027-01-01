//! CLI tests: usage/exit codes, typed stderr, `serve --once` end-to-end, `status`,
//! QR output, TLS startup.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use futures_util::SinkExt;
use scarpa_relay::state::{ServerConfig, TokenSpec};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_tungstenite::{connect_async_tls_with_config, Connector};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_scarpa-relay")
}

fn run_cli(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(bin())
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run scarpa-relay");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

struct CliServe {
    child: Option<Child>,
    rx: UnboundedReceiver<String>,
    stderr: Option<std::thread::JoinHandle<String>>,
    transcript: Vec<String>,
}

impl Drop for CliServe {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl CliServe {
    fn spawn(args: &[&str]) -> Self {
        let mut child = Command::new(bin())
            .arg("serve")
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn scarpa-relay serve");
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let stderr_handle = std::thread::spawn(move || {
            let mut s = String::new();
            let mut r = stderr;
            let _ = r.read_to_string(&mut s);
            s
        });
        Self {
            child: Some(child),
            rx,
            stderr: Some(stderr_handle),
            transcript: Vec::new(),
        }
    }

    async fn next_line(&mut self, timeout_ms: u64) -> Option<String> {
        match tokio::time::timeout(Duration::from_millis(timeout_ms), self.rx.recv()).await {
            Ok(Some(line)) => {
                self.transcript.push(line.clone());
                Some(line)
            }
            _ => None,
        }
    }

    async fn read_until<F: Fn(&str) -> bool>(&mut self, what: &str, pred: F) -> String {
        for _ in 0..200 {
            match self.next_line(5000).await {
                Some(line) => {
                    if pred(&line) {
                        return line;
                    }
                }
                None => break,
            }
        }
        panic!("timed out waiting for {what}; transcript:\n{}", self.transcript.join("\n"));
    }

    async fn wait_exit(&mut self, timeout_ms: u64) -> (i32, String, Vec<String>) {
        let mut child = self.child.take().expect("child already reaped");
        let status = tokio::time::timeout(
            Duration::from_millis(timeout_ms),
            tokio::task::spawn_blocking(move || child.wait()),
        )
        .await
        .unwrap_or_else(|_| panic!("serve did not exit within {timeout_ms} ms; transcript:\n{}", self.transcript.join("\n")))
        .unwrap()
        .unwrap();
        let code = status.code().unwrap_or(-1);
        let stderr = self
            .stderr
            .take()
            .map(|h| h.join().unwrap_or_default())
            .unwrap_or_default();
        let mut all = std::mem::take(&mut self.transcript);
        while let Ok(Some(line)) = tokio::time::timeout(Duration::from_millis(300), self.rx.recv()).await {
            all.push(line);
        }
        (code, stderr, all)
    }
}

fn parse_url_port(url: &str) -> u16 {
    let rest = url.split("://").nth(1).expect("scheme");
    let host_port = rest.split('/').next().expect("authority");
    host_port.rsplit(':').next().expect("port").parse().expect("numeric port")
}

#[test]
fn help_is_exit_0_and_usage_errors_are_exit_2_with_typed_stderr() {
    let (code, out, err) = run_cli(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("USAGE:"));
    assert!(out.contains("scarpa-relay serve"));
    assert!(out.contains("scarpa-relay status"));
    assert!(out.contains("SCF1") && out.contains("SCA1"));
    assert!(err.is_empty());

    for sub in [&["serve", "--help"][..], &["status", "--help"][..]] {
        let (code, out, _) = run_cli(sub);
        assert_eq!(code, 0, "{sub:?}");
        assert!(out.contains("USAGE:"));
    }

    let cases: &[(&[&str], &str)] = &[
        (&[], "missing command"),
        (&["frobnicate"], "unknown command"),
        (&["serve", "--bogus"], "unknown serve option"),
        (&["serve", "--port"], "needs a value"),
        (&["serve", "--port", "nope"], "--port"),
        (&["serve", "--port", "70000"], "--port"),
        (&["serve", "--bind", "not-an-ip"], "--bind"),
        (&["serve", "--fps", "0"], "--fps"),
        (&["serve", "--fps", "31"], "--fps"),
        (&["serve", "--max-width", "63"], "--max-width"),
        (&["serve", "--max-width", "5000"], "--max-width"),
        (&["serve", "--max-devices", "0"], "--max-devices"),
        (&["serve", "--max-devices", "65"], "--max-devices"),
        (&["serve", "--token", "short"], "--token"),
        (&["serve", "--token", "bad token with spaces"], "--token"),
        (&["serve", "--token-ttl", "0"], "--token-ttl"),
        (&["serve", "--token-ttl", "abc"], "--token-ttl"),
        (&["serve", "extra-positional"], "unknown serve option"),
        (&["status", "--bogus"], "unknown status option"),
        (&["status", "--port", "abc"], "--port"),
        (&["status", "--host", "192.168.1.23", "--port", "47653"], "loopback"),
        (&["status", "--host", "example.com"], "loopback"),
    ];
    for (args, needle) in cases {
        let (code, _out, err) = run_cli(args);
        assert_eq!(code, 2, "args {args:?} stderr: {err}");
        assert!(
            err.starts_with("scarpa-relay for usage: "),
            "args {args:?} stderr: {err}"
        );
        assert!(err.contains(needle), "args {args:?} stderr {err:?} missing {needle:?}");
    }
}

#[test]
fn bind_failure_out_file_and_unreachable_status_are_typed_exit_1() {
    // Occupied port -> typed bind failure.
    let blocker = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = blocker.local_addr().unwrap().port();
    let (code, out, err) = run_cli(&[
        "serve",
        "--bind",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--no-tls",
        "--token",
        TEST_TOKEN,
    ]);
    assert_eq!(code, 1, "stdout: {out} stderr: {err}");
    assert!(out.is_empty());
    assert!(
        err.starts_with(&format!("scarpa-relay for 127.0.0.1:{port}: cannot bind:")),
        "stderr: {err}"
    );
    drop(blocker);

    // --out pointing at an existing file -> typed failure naming the path.
    let dir = TestDir::new("cli-out-file");
    let file = dir.path.join("out-is-a-file.txt");
    std::fs::write(&file, b"x").unwrap();
    let (code, out, err) = run_cli(&[
        "serve",
        "--bind",
        "127.0.0.1",
        "--port",
        "0",
        "--no-tls",
        "--token",
        TEST_TOKEN,
        "--out",
        file.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "stdout: {out} stderr: {err}");
    let expected_prefix = format!("scarpa-relay for {}:", file.display());
    assert!(err.starts_with(&expected_prefix), "stderr: {err}");
    assert!(err.contains("cannot create output directory"), "stderr: {err}");

    // status against a closed loopback port -> typed exit 1.
    let free_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let (code, out, err) = run_cli(&["status", "--port", &free_port.to_string()]);
    assert_eq!(code, 1, "stdout: {out} stderr: {err}");
    assert!(out.is_empty());
    assert!(
        err.starts_with(&format!("scarpa-relay for 127.0.0.1:{free_port}: ")),
        "stderr: {err}"
    );
    assert!(err.contains("cannot query relay"), "stderr: {err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serve_no_tls_once_prints_pairing_qr_serves_status_and_exits_after_disconnect() {
    let dir = TestDir::new("cli-serve");
    let out_dir = dir.path.join("frames");
    let qr_path = dir.path.join("pairing.svg");
    let mut serve = CliServe::spawn(&[
        "--bind",
        "127.0.0.1",
        "--port",
        "0",
        "--no-tls",
        "--once",
        "--out",
        out_dir.to_str().unwrap(),
        "--token",
        TEST_TOKEN,
        "--token-ttl",
        "300",
        "--fps",
        "10",
        "--max-width",
        "960",
        "--max-devices",
        "3",
        "--qr",
        "--qr-out",
        qr_path.to_str().unwrap(),
    ]);

    let expected_banner = format!("scarpa-relay {} — local WiFi device relay", scarpa_relay::VERSION);
    let header = serve
        .read_until("banner", |l| l.starts_with(&expected_banner))
        .await;
    assert!(header.contains("local WiFi device relay"));
    serve.read_until("TLS-off bind", |l| l.contains("(TLS OFF, plain HTTP)")).await;
    let local = serve.read_until("local url", |l| l.starts_with("local url ")).await;
    assert_eq!(
        local,
        format!("local url   http://127.0.0.1:PORT/join?token={TEST_TOKEN}")
            .replace("PORT", &parse_url_port(&local).to_string())
    );
    let port = parse_url_port(&local);
    assert_ne!(port, 0);
    serve.read_until("token", |l| l == format!("token       {TEST_TOKEN}")).await;
    let code_line = serve.read_until("code", |l| l.starts_with("code        ")).await;
    let code = code_line.split_whitespace().nth(1).unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.bytes().all(|b| b.is_ascii_digit()));
    assert!(code_line.contains("expires in 300 s"));
    serve.read_until("warning", |l| l.starts_with("WARNING") && l.contains("TLS is OFF")).await;
    serve.read_until("out dir", |l| l.starts_with("out         ") && l.contains("frame-<seq>")).await;
    serve.read_until("sensing off", |l| l.starts_with("sensing     OFF")).await;
    serve.read_until("scan url", |l| l.starts_with("scan to join http://127.0.0.1:")).await;
    // The ASCII QR block uses half-block characters.
    let mut saw_qr = false;
    for _ in 0..80 {
        let line = serve.next_line(3000).await.expect("QR line");
        if line.contains('█') || line.contains('▀') || line.contains('▄') {
            saw_qr = true;
            break;
        }
    }
    assert!(saw_qr, "no ASCII QR art in transcript: {:?}", serve.transcript);
    serve.read_until("qr svg line", |l| l.starts_with("qr svg      ")).await;
    let svg = std::fs::read_to_string(&qr_path).expect("qr svg file written");
    assert!(svg.contains("<svg") && svg.contains("</svg>") && svg.contains("path"));
    assert!(svg.len() > 500);

    // `scarpa-relay status --port N --token ...` against the running server.
    let port_s = port.to_string();
    let (status_code, status_out, status_err) = tokio::task::spawn_blocking(move || {
        run_cli(&["status", "--port", &port_s, "--token", TEST_TOKEN])
    })
    .await
    .unwrap();
    assert_eq!(status_code, 0, "stderr: {status_err}");
    let st: serde_json::Value = serde_json::from_str(&status_out).expect("status JSON");
    assert_eq!(st["schema"], "scarpa.relay/1");
    assert_eq!(st["tls"], false);
    assert_eq!(st["port"], port);
    assert_eq!(st["config"]["fps"], 10);
    assert_eq!(st["config"]["max_width"], 960);
    assert_eq!(st["config"]["max_devices"], 3);
    assert_eq!(st["pairing"]["token"], TEST_TOKEN);
    assert_eq!(st["pairing"]["code"], code);
    assert_eq!(st["connected_devices"], 0);

    // Connect a camera device, send one frame, then disconnect -> --once exits.
    let mut ws = ws_url(serve_port(port), &format!("token={TEST_TOKEN}&device=cli-phone&role=camera"))
        .await
        .expect("ws connect");
    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["fps"], 10);
    assert_eq!(neg["max_width"], 960);
    assert_eq!(neg["max_devices"], 3);
    let _ = ws_recv_type(&mut ws, "status").await;
    let jpg = tiny_jpeg(0x77);
    ws_send_binary(&mut ws, jpeg_frame(1, 320, 240, &jpg)).await;
    let ack = ws_recv_ack(&mut ws, "frame", 1).await;
    assert_eq!(ack["accepted"], true);
    assert_eq!(std::fs::read(out_dir.join("frame-00000001.jpg")).unwrap(), jpg);
    let _ = ws.send(tokio_tungstenite::tungstenite::Message::Close(None)).await;
    drop(ws);

    let (code_exit, stderr, all) = serve.wait_exit(8000).await;
    assert_eq!(code_exit, 0, "stderr: {stderr}\ntranscript:\n{}", all.join("\n"));
    let text = all.join("\n");
    assert!(text.contains("device_connected"), "missing connect log:\n{text}");
    assert!(text.contains("sensing_on"), "missing sensing log:\n{text}");
    assert!(text.contains("device_disconnected"), "missing disconnect log:\n{text}");
    assert!(text.contains("relay stopped."), "missing stop line:\n{text}");
    assert!(text.contains("cli-phone"));

    // Server is gone: status now exits 1 typed.
    let port_s = port.to_string();
    let (code_after, _out_after, err_after) =
        tokio::task::spawn_blocking(move || run_cli(&["status", "--port", &port_s])).await.unwrap();
    assert_eq!(code_after, 1);
    assert!(err_after.starts_with(&format!("scarpa-relay for 127.0.0.1:{port}: ")));
}

fn serve_port(port: u16) -> std::net::SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

#[test]
fn no_tls_non_loopback_bind_is_refused_unless_allow_insecure_lan() {
    for bind in ["0.0.0.0", "192.168.1.50", "::"] {
        let (code, out, err) = run_cli(&[
            "serve", "--no-tls", "--bind", bind, "--port", "0", "--token", TEST_TOKEN,
        ]);
        assert_eq!(code, 2, "bind {bind}: stdout {out} stderr {err}");
        assert!(out.is_empty());
        assert!(err.starts_with("scarpa-relay for usage: "), "bind {bind}: {err}");
        assert!(err.contains("--no-tls is dev/localhost only"), "bind {bind}: {err}");
        assert!(err.contains("--allow-insecure-lan"), "bind {bind}: {err}");
    }
    // Library validation: loopback is allowed, a LAN bind needs the explicit override.
    let base = || {
        let mut c = ServerConfig::default();
        c.no_tls = true;
        c.token = TokenSpec::Fixed(TEST_TOKEN.to_string());
        c
    };
    let mut loopback = base();
    loopback.bind = "127.0.0.1".parse().unwrap();
    assert!(loopback.validate().is_ok());
    let mut v6_loopback = base();
    v6_loopback.bind = "::1".parse().unwrap();
    assert!(v6_loopback.validate().is_ok());
    let mut wildcard = base();
    wildcard.bind = "0.0.0.0".parse().unwrap();
    let err = wildcard.validate().unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert!(err.to_string().contains("--no-tls is dev/localhost only"));
    let mut lan = base();
    lan.bind = "192.168.1.50".parse().unwrap();
    assert!(lan.validate().is_err());
    lan.allow_insecure_lan = true;
    assert!(lan.validate().is_ok());
    // Default TLS config with 0.0.0.0 remains valid.
    let tls_default = ServerConfig::default();
    assert!(tls_default.validate().is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serve_tls_with_auto_token_prints_fingerprint_and_serves_https_status_and_wss() {
    let dir = TestDir::new("cli-tls-qr");
    let qr_path = dir.path.join("pairing.svg");
    let mut args = vec!["--bind", "127.0.0.1", "--port", "0", "--once", "--qr", "--qr-out"];
    let qr_path_s = qr_path.to_string_lossy().into_owned();
    args.push(&qr_path_s);
    let mut serve = CliServe::spawn(&args);
    let expected_banner = format!("scarpa-relay {} — local WiFi device relay", scarpa_relay::VERSION);
    serve
        .read_until("banner", |l| l.starts_with(&expected_banner))
        .await;
    serve.read_until("TLS bind", |l| l.contains("(TLS on, ephemeral self-signed certificate)")).await;
    let local = serve.read_until("local url", |l| l.starts_with("local url ")).await;
    assert!(local.starts_with("local url   https://127.0.0.1:"), "{local}");
    let port = parse_url_port(&local);
    let token = local
        .split("token=")
        .nth(1)
        .expect("token in URL")
        .to_string();
    assert_eq!(token.len(), 32);
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    serve.read_until("token line", |l| l == format!("token       {token}")).await;
    let code_line = serve.read_until("code line", |l| l.starts_with("code        ")).await;
    assert_eq!(code_line.split_whitespace().nth(1).unwrap().len(), 6);
    let cert_line = serve.read_until("cert sha256", |l| l.starts_with("cert        sha256:")).await;
    let fp_hex = cert_line.trim_start_matches("cert        sha256:").to_string();
    assert_eq!(fp_hex.len(), 64);
    assert!(fp_hex.bytes().all(|b| b.is_ascii_hexdigit()));
    let colon_line = serve.read_until("colon fingerprint", |l| l.trim().contains(':')).await;
    assert_eq!(colon_line.trim().replace(':', ""), fp_hex);
    serve.read_until("sensing off", |l| l.starts_with("sensing     OFF")).await;

    // QR payload = pairing URL + `&fp=<cert sha256 hex>`; the QR SVG encodes the same URL.
    // Printed local/lan URLs keep the shorter token-only form.
    let scan_line = serve.read_until("scan to join", |l| l.starts_with("scan to join ")).await;
    let scan_url = scan_line.trim_start_matches("scan to join ");
    assert_eq!(
        scan_url,
        format!("https://127.0.0.1:{port}/join?token={token}&fp={fp_hex}"),
        "QR/scan URL must carry the certificate fingerprint"
    );
    assert!(!local.contains("&fp="), "printed local url keeps the short form: {local}");
    serve.read_until("qr svg line", |l| l.starts_with("qr svg      ")).await;
    let svg = std::fs::read_to_string(&qr_path).expect("QR SVG written");
    assert!(svg.contains("<svg") && svg.contains("</svg>"));

    // status auto-detects TLS and prints the JSON (loopback, no token flag needed).
    let port_s = port.to_string();
    let (status_code, status_out, status_err) =
        tokio::task::spawn_blocking(move || run_cli(&["status", "--port", &port_s]))
            .await
            .unwrap();
    assert_eq!(status_code, 0, "stderr: {status_err}");
    let st: serde_json::Value = serde_json::from_str(&status_out).expect("status JSON");
    assert_eq!(st["tls"], true);
    assert_eq!(st["config"]["scheme"], "https");
    assert_eq!(st["pairing"]["token"], token);
    assert_eq!(st["port"], port);
    assert_eq!(st["config"]["fps"], 12);
    assert_eq!(st["config"]["max_width"], 1280);

    // WSS join with the loopback ephemeral-cert verifier, then disconnect -> --once exits.
    let cfg = Arc::new(scarpa_relay::tls::loopback_client_config().unwrap());
    let url = format!("wss://127.0.0.1:{port}/ws?token={token}&device=tls-cli&role=camera");
    let (mut ws, _) = connect_async_tls_with_config(url, None, false, Some(Connector::Rustls(cfg)))
        .await
        .expect("wss connect");
    let neg = ws_recv_type(&mut ws, "negotiate").await;
    assert_eq!(neg["fps"], 12);
    let _ = ws_recv_type(&mut ws, "status").await;
    let _ = ws.send(tokio_tungstenite::tungstenite::Message::Close(None)).await;
    drop(ws);
    let (exit_code, stderr, all) = serve.wait_exit(8000).await;
    assert_eq!(exit_code, 0, "stderr: {stderr}\ntranscript:\n{}", all.join("\n"));
    assert!(all.iter().any(|l| l.contains("device_connected")));
    assert!(all.iter().any(|l| l.contains("tls-cli")));
    assert!(all.iter().any(|l| l.contains("relay stopped.")));
}
