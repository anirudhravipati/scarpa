//! `scarpa-relay` command line interface.
//!
//! Exit codes: 0 success; 1 typed failure (`scarpa-relay for <path>: <reason>` on stderr);
//! 2 usage error (`scarpa-relay for usage: <reason>`).

use std::io::Write;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use scarpa_relay::client::query_status;
use scarpa_relay::error::RelayError;
use scarpa_relay::net::parse_bind;
use scarpa_relay::protocol::{
    DEFAULT_FPS, DEFAULT_MAX_DEVICES, DEFAULT_MAX_WIDTH, DEFAULT_PORT, MAX_FPS, MAX_FRAME_SIDE,
};
use scarpa_relay::qr;
use scarpa_relay::server::RelayServer;
use scarpa_relay::state::{ServerConfig, TokenSpec};
use scarpa_relay::token::DEFAULT_TOKEN_TTL_SECS;

const HELP: &str = "\
scarpa-relay — local WiFi device relay for the Scarpa paper loop (HTTPS + WebSocket, no cloud)

USAGE:
  scarpa-relay serve [options]
  scarpa-relay status [--port N] [--host 127.0.0.1] [--token TOKEN]
  scarpa-relay --version
  scarpa-relay --help

SERVE OPTIONS:
  --port N          TCP port to listen on (default 47653; 0 = OS-assigned, printed at start)
  --bind IP         IP address literal to bind (default 0.0.0.0, all LAN interfaces)
  --out DIR         save accepted frames as DIR/frame-<8-digit ingest seq>.<jpg|png|rgb>
  --fps N           negotiated target frames per second, 1..30 (default 12; hard cap 30)
  --max-width N     maximum frame side in pixels, 64..4096 (default 1280)
  --token auto|T    random session token (default) or a fixed 8..128 char [A-Za-z0-9_-] token
  --qr              print the pairing URL as a terminal ASCII QR code
  --qr-out FILE     also write the pairing URL QR as an SVG file
  --no-tls          DEV/LOCALHOST ONLY: serve plain HTTP; requires a loopback --bind (127.0.0.1/::1)
  --allow-insecure-lan
                    explicit override allowing --no-tls on a non-loopback bind (plaintext token/audio
                    on the LAN; browsers refuse camera/mic over plain HTTP there)
  --once            exit after the first connected device disconnects (tests)
  --max-devices N   maximum simultaneously connected devices, 1..64 (default 8)
  --token-ttl SECS  session token + pairing-code lifetime in seconds (default 1800)
  --help            print this help

STATUS OPTIONS:
  --port N          relay port (default 47653)
  --host H          127.0.0.1 (default), ::1 or localhost — loopback only
  --token TOKEN     send Authorization: Bearer TOKEN (loopback control does not require it)
  --json            (default) print the /api/status JSON document

PAIRING:
  Open the printed URL (or scan the QR) on a phone on the same WiFi and accept the local
  self-signed certificate once after comparing its SHA-256 fingerprint (printed as
  `cert sha256:<64 hex>`; the QR payload also carries `&fp=<64 hex>` and the page shows it).
  Without the token URL, enter the 6-digit pairing code on the phone page (single use;
  five wrong tries lock that source IP for 60 s). The token and code rotate every server
  session and expire after --token-ttl seconds.

PROTOCOL (v0, all integers little-endian):
  WS /ws?token=...&device=<name>&role=camera|mic|view  (or &code=123456)
  Frame  SCF1 | seq u32 | timestamp_us u64 | width u16 | height u16 | format u8
         (0=JPEG,1=PNG,2=RGB) | reserved u8 | payload_len u32 | image bytes
  Audio  SCA1 | seq u32 | timestamp_us u64 | codec u8 (0=PCM16 mono 16k,1=WebM/Opus) |
         payload_len u32 | audio bytes
  Control JSON: hello / status / negotiate / ack / error / stop
  Caps: max side 4096 px, 8 MiB/frame, 30 fps, 1 MiB/audio chunk, max devices.

PHONE INTERFACE (scarpa.phone/1, docs/paper-loop/phone-interface.md):
  WS /ws/phone?token=...&device=<name>   (same pairing as /ws; role=interface)
    Desktop -> phone JSON: state (type=state, schema=scarpa.phone/1, seq, plan, agent,
      transcript, proposals, register, errors, camera, tts), proposal_update, ack, error,
      pong, tts_stop {reason, epoch}, tts_begin {epoch}; binary SCV1 TTS frames. State,
      proposal_update and tts_stop/tts_begin travel outside the bounded TTS audio queue.
    Phone -> desktop JSON intents (queued): prompt, voice_start, voice_stop, interrupt,
      cancel_run, proposal_accept, proposal_reject, proposal_edit, tab, camera_start,
      camera_stop, ping (answered directly with pong). Proposal actions are idempotent
      per proposal id: duplicates get ack ok=false reason=already_decided.
    TTS    SCV1 | seq u32 | timestamp_us u64 | codec u8 (0=PCM16,1=Opus) |
           sample_rate u32 | payload_len u32 | audio bytes
  Control API (loopback or token, same trust model as /api/status):
    POST   /api/interface/state          publish scarpa.phone/1 snapshot (seq must increase;
                                         identical duplicate is idempotent; stale -> 409)
    GET    /api/interface/events?after=N queued phone intents/events with seq > N (JSON array)
    POST   /api/interface/say            forward TTS chunks as SCV1 (JSON base64 or raw audio
                                         with ?codec=pcm16|opus&sample_rate=16000)
    DELETE /api/interface/say            stop TTS on every phone (tts_stop)
    GET    /api/interface/status         connected phones, seqs, queue, TTS counters

EXIT CODES:
  0  success
  1  typed failure: stderr `scarpa-relay for <path|addr>: <reason>`
  2  usage error:    stderr `scarpa-relay for usage: <reason>`
";

fn usage_fail(msg: &str) -> i32 {
    eprintln!("scarpa-relay for usage: {msg}");
    2
}

fn print_error(err: &RelayError, default_context: &str) -> i32 {
    let context = match err {
        RelayError::Io { context, .. } => context.as_str(),
        RelayError::Usage(_) => "usage",
        _ => default_context,
    };
    eprintln!("{}", err.cli_line(context));
    err.exit_code()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return usage_fail("missing command (expected serve, status or --help)");
    }
    match args[0].as_str() {
        "--help" | "-h" | "help" => {
            print!("{HELP}");
            0
        }
        "--version" | "-V" | "version" => {
            println!("scarpa-relay {} ({})", scarpa_relay::VERSION, scarpa_relay::TARGET);
            0
        }
        "serve" => match parse_serve(&args[1..]) {
            Ok(Some(opts)) => run_serve_blocking(opts),
            Ok(None) => {
                print!("{HELP}");
                0
            }
            Err(e) => print_error(&e, "relay"),
        },
        "status" => match parse_status(&args[1..]) {
            Ok(Some(status)) => run_status(status),
            Ok(None) => {
                print!("{HELP}");
                0
            }
            Err(e) => print_error(&e, "relay"),
        },
        other => usage_fail(&format!(
            "unknown command {other:?} (expected serve, status or --help)"
        )),
    }
}

struct ServeOptions {
    config: ServerConfig,
    qr: bool,
    qr_out: Option<PathBuf>,
}

struct StatusOptions {
    host: String,
    port: u16,
    token: Option<String>,
}

fn parse_serve(args: &[String]) -> Result<Option<ServeOptions>, RelayError> {
    let mut config = ServerConfig::default();
    let mut qr_ascii = false;
    let mut qr_out: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let mut value = || -> Result<String, RelayError> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| RelayError::usage(format!("{flag} needs a value")))
        };
        match flag {
            "--help" | "-h" => return Ok(None),
            "--qr" => qr_ascii = true,
            "--no-tls" => config.no_tls = true,
            "--allow-insecure-lan" => config.allow_insecure_lan = true,
            "--once" => config.once = true,
            "--port" => {
                let v = value()?;
                config.port = v
                    .parse::<u16>()
                    .map_err(|_| RelayError::usage(format!("--port expects 0..=65535, got {v:?}")))?;
            }
            "--bind" => {
                let v = value()?;
                config.bind = parse_bind(&v).map_err(|_| {
                    RelayError::usage(format!("--bind expects an IP address literal, got {v:?}"))
                })?;
            }
            "--out" => {
                let v = value()?;
                if v.is_empty() {
                    return Err(RelayError::usage("--out needs a non-empty directory path"));
                }
                config.out = Some(PathBuf::from(v));
            }
            "--fps" => {
                let v = value()?;
                let n = v
                    .parse::<u32>()
                    .map_err(|_| RelayError::usage(format!("--fps expects 1..={MAX_FPS}, got {v:?}")))?;
                config.fps = n;
            }
            "--max-width" => {
                let v = value()?;
                let n = v.parse::<u32>().map_err(|_| {
                    RelayError::usage(format!("--max-width expects 64..={MAX_FRAME_SIDE}, got {v:?}"))
                })?;
                config.max_width = n;
            }
            "--token" => {
                let v = value()?;
                config.token = TokenSpec::parse(&v)?;
            }
            "--max-devices" => {
                let v = value()?;
                let n = v.parse::<usize>().map_err(|_| {
                    RelayError::usage(format!("--max-devices expects 1..=64, got {v:?}"))
                })?;
                config.max_devices = n;
            }
            "--token-ttl" => {
                let v = value()?;
                let secs = v.parse::<u64>().map_err(|_| {
                    RelayError::usage(format!("--token-ttl expects seconds >= 1, got {v:?}"))
                })?;
                if secs == 0 {
                    return Err(RelayError::usage("--token-ttl must be at least 1 second"));
                }
                config.token_ttl = Duration::from_secs(secs);
            }
            "--qr-out" => {
                let v = value()?;
                if v.is_empty() {
                    return Err(RelayError::usage("--qr-out needs a non-empty file path"));
                }
                qr_out = Some(PathBuf::from(v));
            }
            other => {
                return Err(RelayError::usage(format!(
                    "unknown serve option {other:?} (try --help)"
                )))
            }
        }
        i += 1;
    }
    config.validate()?;
    let _ = (DEFAULT_FPS, DEFAULT_MAX_WIDTH, DEFAULT_PORT, DEFAULT_MAX_DEVICES);
    Ok(Some(ServeOptions {
        config,
        qr: qr_ascii,
        qr_out,
    }))
}

fn parse_status(args: &[String]) -> Result<Option<StatusOptions>, RelayError> {
    let mut host = "127.0.0.1".to_string();
    let mut port = DEFAULT_PORT;
    let mut token: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let mut value = || -> Result<String, RelayError> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| RelayError::usage(format!("{flag} needs a value")))
        };
        match flag {
            "--help" | "-h" => return Ok(None),
            "--json" => {}
            "--port" => {
                let v = value()?;
                port = v
                    .parse::<u16>()
                    .map_err(|_| RelayError::usage(format!("--port expects 0..=65535, got {v:?}")))?;
            }
            "--host" => {
                host = value()?;
            }
            "--token" => {
                token = Some(value()?);
            }
            other => {
                return Err(RelayError::usage(format!(
                    "unknown status option {other:?} (try --help)"
                )))
            }
        }
        i += 1;
    }
    Ok(Some(StatusOptions { host, port, token }))
}

fn run_status(opts: StatusOptions) -> i32 {
    // Validate the host is loopback before touching the network.
    if let Err(e) = scarpa_relay::client::loopback_socket(&opts.host, opts.port) {
        return print_error(&e, "relay");
    }
    match query_status(&opts.host, opts.port, opts.token.as_deref()) {
        Ok(value) => {
            let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
            println!("{text}");
            let _ = std::io::stdout().flush();
            0
        }
        Err(e) => print_error(&e, "relay"),
    }
}

fn format_fingerprint(hex: &str) -> String {
    scarpa_relay::tls::colon_fingerprint(hex)
}

fn run_serve_blocking(opts: ServeOptions) -> i32 {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("scarpa-relay for relay: cannot start async runtime: {e}");
            return 1;
        }
    };
    rt.block_on(async move { run_serve(opts).await })
}

async fn run_serve(opts: ServeOptions) -> i32 {
    let config = opts.config;
    let no_tls = config.no_tls;
    let once = config.once;
    let server = match RelayServer::start(config).await {
        Ok(s) => s,
        Err(e) => return print_error(&e, "relay"),
    };
    let state = server.state().clone();
    let started = std::time::Instant::now();
    let status = state.build_status(true);
    let token = status.pairing.token.clone().unwrap_or_default();
    let code = status.pairing.code.clone().unwrap_or_default();
    let local_url = status.urls.local.clone().unwrap_or_default();
    let lan_url = status.urls.lan.clone();
    let bound = state.bound();
    let bound_text = match &bound {
        Some(b) => {
            let bind_ip = match b.bind {
                IpAddr::V4(v4) => format!("{v4}:{}", b.port),
                IpAddr::V6(v6) => format!("[{v6}]:{}", b.port),
            };
            if b.tls {
                format!("{bind_ip} (TLS on, ephemeral self-signed certificate)")
            } else {
                format!("{bind_ip} (TLS OFF, plain HTTP)")
            }
        }
        None => "unknown".to_string(),
    };

    println!("scarpa-relay {} — local WiFi device relay (LAN only, no cloud)", scarpa_relay::VERSION);
    println!("bind        {bound_text}");
    println!("local url   {local_url}");
    if let Some(lan) = &lan_url {
        println!("lan url     {lan}");
    } else if bound.as_ref().is_some_and(|b| b.lan_ip.is_none() && !b.bind.is_loopback()) {
        println!("lan url     (no LAN IPv4 detected; use the local URL or a phone hotspot)");
    }
    println!("token       {token}");
    println!(
        "code        {code}  (6-digit pairing code; expires in {} s; {} wrong tries lock it for {} s)",
        status.pairing.expires_in_ms.div_ceil(1000),
        scarpa_relay::token::CODE_MAX_FAILURES,
        scarpa_relay::token::CODE_LOCKOUT_SECS
    );
    if let Some(b) = &bound {
        if let Some(fp) = &b.fingerprint_hex {
            println!("cert        sha256:{fp}");
            println!("            {}", format_fingerprint(fp));
        }
    }
    if no_tls {
        let non_loopback = bound.as_ref().is_some_and(|b| !b.bind.is_loopback());
        if non_loopback {
            println!("WARNING     TLS is OFF on a non-loopback bind (--allow-insecure-lan): plaintext token and audio cross the LAN. Use HTTPS for real phones.");
        } else {
            println!("WARNING     TLS is OFF (--no-tls): dev/localhost only. Browsers refuse camera/mic on plain HTTP over a LAN; use HTTPS for real phones.");
        }
    }
    println!(
        "config      fps {} (cap {}), max side {} px, max devices {}, {}",
        status.config.fps,
        status.config.fps_cap,
        status.config.max_width,
        status.config.max_devices,
        match status.frames.latest.is_some() {
            true => "frames present",
            false => "ring empty",
        }
    );
    if let Some(dir) = state.out_dir() {
        println!("out         {} (snapshots frame-<seq>.<ext>; nothing else is written)", dir.path().display());
    } else {
        println!("out         none (frames stay in memory only; pass --out DIR to save snapshots)");
    }
    println!("sensing     OFF — waiting for devices");

    let base_qr_url = lan_url.clone().unwrap_or_else(|| local_url.clone());
    let fingerprint = bound.as_ref().and_then(|b| b.fingerprint_hex.as_deref());
    // With TLS the QR payload carries `&fp=<64 hex>` (same SHA-256 of the DER cert as the
    // printed `cert sha256:<hex>` line); the /join page reads it and shows it for comparison.
    let qr_url = scarpa_relay::token::qr_payload_url(&base_qr_url, fingerprint);
    if opts.qr {
        match qr::render_ascii(&qr_url) {
            Ok(art) => {
                println!("scan to join {qr_url}");
                println!("{art}");
            }
            Err(e) => {
                let code = print_error(&e, "qr");
                server.request_shutdown();
                let _ = server.wait().await;
                return code;
            }
        }
    }
    if let Some(path) = &opts.qr_out {
        let result = qr::render_svg(&qr_url).and_then(|svg| {
            std::fs::write(path, svg).map_err(|e| RelayError::Io {
                context: path.display().to_string(),
                reason: format!("cannot write QR SVG: {e}"),
            })
        });
        match result {
            Ok(()) => println!("qr svg      {}", path.display()),
            Err(e) => {
                let code = print_error(&e, &path.display().to_string());
                server.request_shutdown();
                let _ = server.wait().await;
                return code;
            }
        }
    }
    let _ = std::io::stdout().flush();

    // Live event log: device joins/leaves, sensing ON, throttled frame summaries, errors.
    let mut events = state.subscribe_events();
    let log_task = tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) => {
                    println!(
                        "[{:7.2}s] {:<18} {}",
                        started.elapsed().as_secs_f64(),
                        ev.kind,
                        ev.message
                    );
                    let _ = std::io::stdout().flush();
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Ctrl+C requests graceful shutdown (closes device sockets, stops accepting).
    let sig_state = state.clone();
    let sig_task = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            eprintln!("scarpa-relay: Ctrl+C — shutting down gracefully");
            sig_state.request_shutdown();
        }
    });

    let result = server.wait().await;
    // Let the log task flush the final disconnect/shutdown events.
    tokio::time::sleep(Duration::from_millis(30)).await;
    log_task.abort();
    sig_task.abort();
    let _ = once;
    match result {
        Ok(()) => {
            println!("relay stopped.");
            let _ = std::io::stdout().flush();
            0
        }
        Err(e) => print_error(&e, "relay"),
    }
}

// Silence unused-import lints for constants referenced only in HELP text.
#[allow(dead_code)]
const _HELP_CONSTANTS: (u64, u64) = (DEFAULT_TOKEN_TTL_SECS, DEFAULT_MAX_WIDTH as u64);
