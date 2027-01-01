//! No-cloud / LAN-only invariants, QR rendering and default-configuration checks.

use std::fs;
use std::path::PathBuf;

use scarpa_relay::net::*;
use scarpa_relay::protocol::*;
use scarpa_relay::qr;
use scarpa_relay::state::{ServerConfig, TokenSpec};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn src_files() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate_dir().join("src")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            out.push((name, fs::read_to_string(&p).unwrap()));
        }
    }
    assert!(out.len() >= 10, "expected all relay modules, found {}", out.len());
    out
}

#[test]
fn default_server_config_is_lan_https_with_the_documented_limits() {
    let c = ServerConfig::default();
    assert!(c.bind.is_unspecified());
    assert_eq!(c.bind.to_string(), "0.0.0.0");
    assert_eq!(c.port, 47653);
    assert!(!c.no_tls);
    assert_eq!(c.fps, 12);
    assert_eq!(c.fps_cap, 30);
    assert_eq!(c.max_width, 1280);
    assert_eq!(c.max_devices, 8);
    assert_eq!(c.ring_frames, 8);
    assert_eq!(c.ring_max_bytes, 64 * 1024 * 1024);
    assert_eq!(c.token, TokenSpec::Auto);
    assert!(!c.once);
    assert_eq!(c.token_ttl.as_secs(), 1800);
    assert!(c.out.is_none());
    assert!(!c.allow_insecure_lan);
    c.validate().unwrap();
    assert_eq!(c.scheme(), "https");

    // Config validation refuses out-of-range values as usage errors (exit 2).
    let bad: Vec<Box<dyn Fn(&mut ServerConfig)>> = vec![
        Box::new(|c| c.fps = 0),
        Box::new(|c| c.fps = 31),
        Box::new(|c| c.fps_cap = 0),
        Box::new(|c| c.fps_cap = 31),
        Box::new(|c| c.max_width = 63),
        Box::new(|c| c.max_width = 4097),
        Box::new(|c| c.max_devices = 0),
        Box::new(|c| c.max_devices = 65),
        Box::new(|c| c.ring_frames = 0),
        Box::new(|c| c.ring_frames = 65),
        Box::new(|c| c.ring_max_bytes = 1024),
        Box::new(|c| c.token_ttl = std::time::Duration::ZERO),
        Box::new(|c| c.token = TokenSpec::Fixed("bad token".into())),
        // --no-tls is refused on the default 0.0.0.0 bind and on a LAN IP without the
        // explicit allow_insecure_lan override.
        Box::new(|c| c.no_tls = true),
        Box::new(|c| {
            c.no_tls = true;
            c.bind = "192.168.1.50".parse().unwrap();
        }),
    ];
    for mutate in bad {
        let mut c = ServerConfig::default();
        mutate(&mut c);
        let err = c.validate().unwrap_err();
        assert_eq!(err.exit_code(), 2, "{err:?}");
    }
}

#[test]
fn bind_accepts_only_ip_literals_and_lan_helpers_are_local() {
    assert_eq!(parse_bind("0.0.0.0").unwrap().to_string(), "0.0.0.0");
    assert_eq!(parse_bind("127.0.0.1").unwrap().to_string(), "127.0.0.1");
    assert_eq!(parse_bind("192.168.1.23").unwrap().to_string(), "192.168.1.23");
    assert_eq!(parse_bind("::1").unwrap().to_string(), "::1");
    assert_eq!(parse_bind("::").unwrap().to_string(), "::");
    for bad in ["localhost", "example.com", "0.0.0.0:47653", "192.168.1", "", "http://192.168.1.2"] {
        let err = parse_bind(bad).unwrap_err();
        assert!(matches!(err, scarpa_relay::RelayError::Usage(_)), "{bad}: {err:?}");
    }
    assert!(is_loopback("127.0.0.1".parse().unwrap()));
    assert!(is_loopback("::1".parse().unwrap()));
    assert!(!is_loopback("192.168.1.23".parse().unwrap()));

    // Advertised host: unspecified bind uses the detected LAN IPv4 or falls back to loopback.
    let lan: Option<std::net::Ipv4Addr> = Some("192.168.1.23".parse().unwrap());
    assert_eq!(advertised_host("0.0.0.0".parse().unwrap(), lan), "192.168.1.23");
    assert_eq!(advertised_host("0.0.0.0".parse().unwrap(), None), "127.0.0.1");
    assert_eq!(advertised_host("10.0.0.5".parse().unwrap(), lan), "10.0.0.5");
    assert_eq!(loopback_host("0.0.0.0".parse().unwrap()), "127.0.0.1");
    assert_eq!(loopback_host("::".parse().unwrap()), "::1");
    let sans = cert_sans("0.0.0.0".parse().unwrap(), lan);
    assert!(sans.contains(&"localhost".to_string()));
    assert!(sans.contains(&"127.0.0.1".to_string()));
    assert!(sans.contains(&"192.168.1.23".to_string()));
    assert!(!sans.contains(&"0.0.0.0".to_string()), "wildcard must not be a certificate SAN");
    let sans_loop = cert_sans("127.0.0.1".parse().unwrap(), None);
    assert!(sans_loop.contains(&"127.0.0.1".to_string()));
    assert!(sans_loop.contains(&"::1".to_string()));
}

#[test]
fn no_outbound_network_calls_or_cloud_clients_in_the_crate() {
    let files = src_files();
    let manifest = fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    for forbidden_dep in ["reqwest", "ureq", "surf", "curl", "isahc", "hyper-rustls", "openssl", "native-tls", "webpki-roots"] {
        // dev-dependencies: tokio-tungstenite enables rustls-tls-webpki-roots only in tests.
        let dep_section = manifest.split("[dev-dependencies]").next().unwrap();
        assert!(
            !dep_section.contains(forbidden_dep),
            "runtime dependency on {forbidden_dep} would allow non-loopback clients"
        );
    }
    for (name, text) in &files {
        for forbidden in [
            "reqwest::",
            "ureq::",
            "hyper::Client",
            "hyper_util::client",
            "surf::",
            "curl::",
            "std::process::Command",
            "TcpStream::connect(",
        ] {
            assert!(!text.contains(forbidden), "{name} contains forbidden {forbidden:?}");
        }
        // The only TCP client connects through loopback_socket in client.rs.
        if text.contains("TcpStream::connect_timeout") {
            assert_eq!(name, "client.rs", "only the loopback status client may dial out");
            assert!(text.contains("loopback_socket"));
        }
        // Only the LAN-IP route probe uses a UDP socket, and it sends no packets.
        if text.contains("UdpSocket") {
            assert_eq!(name, "net.rs");
            assert!(!text.contains(".send(") && !text.contains(".send_to("));
            assert!(text.contains("192.0.2.1:9"), "route probe must use TEST-NET-1 (no real host)");
            assert!(text.contains("connect("));
        }
        // No hard-coded public internet endpoints anywhere in runtime sources.
        for host in ["8.8.8.8", "1.1.1.1", "google.com", "cloudflare", "amazonaws", "github.com", "crates.io"] {
            assert!(!text.contains(host), "{name} mentions external host {host}");
        }
        assert!(!text.contains("http://") && !text.contains("https://"), "{name} contains an absolute URL literal");
    }
    // The status client refuses every non-loopback host before opening a socket.
    for host in ["192.168.1.23", "10.0.0.5", "example.com", "8.8.8.8", "0.0.0.0"] {
        assert!(scarpa_relay::client::loopback_socket(host, 47653).is_err());
    }
    assert!(scarpa_relay::client::loopback_socket("127.0.0.1", 47653).is_ok());
}

#[test]
fn embedded_phone_page_has_no_external_resources_or_cloud_endpoints() {
    let page = fs::read_to_string(crate_dir().join("assets").join("index.html")).unwrap();
    assert_eq!(page, scarpa_relay::page::PAGE_HTML);
    for forbidden in [
        "http://",
        "https://",
        "//cdn",
        "googleapis",
        "unpkg",
        "jsdelivr",
        "cdnjs",
        "analytics",
        "telemetry",
        "XMLHttpRequest",
        "WebSocket('ws",
        "WebSocket(\"ws",
        "sendBeacon",
        "<script src",
        "<link ",
        "@import",
        "url(",
        "eval(",
        "document.cookie",
        "localStorage",
        "sessionStorage",
    ] {
        assert!(!page.contains(forbidden), "page contains forbidden {forbidden:?}");
    }
    // The only network calls are same-origin: /api/pair fetch and WebSockets built from
    // location.host with same-origin paths (wsUrl helper).
    let fetch_count = page.matches("fetch(").count();
    assert_eq!(fetch_count, 1, "page should have exactly one same-origin fetch");
    assert!(page.contains("fetch('/api/pair'"));
    assert!(page.contains("function wsUrl(pathAndQuery) { return wsProto() + '//' + location.host + pathAndQuery; }"));
    assert!(page.contains("wsUrl('/ws/phone?token='"));
    assert!(page.contains("wsUrl('/ws?token='"));
    // The demo bootstrap runs through the same render path without touching the network.
    assert!(page.contains("function startDemo()"));
    assert!(page.contains("qs.get('demo') === 'state'"));
    // The browser page is the only JS in the crate (no .js files, no npm).
    for entry in fs::read_dir(crate_dir()).unwrap() {
        let p = entry.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(!name.ends_with(".js"), "unexpected JS file {name}");
        assert!(!name.starts_with("node_modules"), "no npm in the relay crate");
        assert_ne!(name, "package.json");
    }
}

#[test]
fn qr_rendering_is_deterministic_and_bounded() {
    let url = "https://192.168.1.23:47653/join?token=0123456789abcdef0123456789abcdef";
    let a1 = qr::render_ascii(url).unwrap();
    let a2 = qr::render_ascii(url).unwrap();
    assert_eq!(a1, a2);
    assert!(a1.contains('█') || a1.contains('▀') || a1.contains('▄'));
    assert!(a1.lines().count() > 10);
    let svg1 = qr::render_svg(url).unwrap();
    let svg2 = qr::render_svg(url).unwrap();
    assert_eq!(svg1, svg2);
    assert!(svg1.contains("<svg") && svg1.trim_end().ends_with("</svg>"));
    assert!(svg1.len() > 500);
    // Different URLs render different codes.
    let other = qr::render_svg("https://192.168.1.24:47653/join?token=0123456789abcdef0123456789abcdef").unwrap();
    assert_ne!(svg1, other);
    // Oversized input is a typed error, never a panic.
    let huge = "x".repeat(10_000);
    assert!(qr::render_ascii(&huge).is_err());
    assert!(qr::render_svg(&huge).is_err());
}

#[test]
fn protocol_limits_are_the_documented_ones() {
    assert_eq!(MAX_FRAME_SIDE, 4096);
    assert_eq!(MAX_FRAME_BYTES, 8 * 1024 * 1024);
    assert_eq!(MAX_AUDIO_BYTES, 1024 * 1024);
    assert_eq!(MAX_FPS, 30);
    assert_eq!(DEFAULT_FPS, 12);
    assert_eq!(DEFAULT_MAX_WIDTH, 1280);
    assert_eq!(DEFAULT_MAX_DEVICES, 8);
    assert_eq!(DEFAULT_PORT, 47653);
    // The WebSocket message ceiling leaves 64 KiB of slack above the largest frame so
    // declared-oversize headers are refused typed instead of by the transport.
    assert_eq!(MAX_WS_MESSAGE_BYTES, MAX_FRAME_BYTES + 64 * 1024);
    assert!(MAX_WS_MESSAGE_BYTES > MAX_FRAME_BYTES + FRAME_HEADER_LEN);
}
