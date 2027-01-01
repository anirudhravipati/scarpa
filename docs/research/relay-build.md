# scarpa-relay — build report (local WiFi device relay)

Date: 2027-01-01. Host: Windows, worktree on C:, cargo target dir on C:
(`scripts/env.ps1`), cargo/rustc 1.101.0. Crate: `loop/relay` (`scarpa-relay`, lib
`scarpa_relay` + bin `scarpa-relay`). Normative contract:
[docs/paper-loop/relay.md](../paper-loop/relay.md). User-facing guide:
[loop/relay/README.md](../../loop/relay/README.md).

## Outcome

A bounded but real, local-only relay is implemented: HTTPS/WSS server with an ephemeral
self-signed certificate, embedded phone page, token + 6-digit code pairing, device
registry with visible sensing status, strict `SCF1`/`SCA1` frame/audio ingest into a
bounded ring with optional snapshot files, a loopback-or-token HTTP control API, ASCII/SVG
QR, and a `status` client. No cloud, no accounts, no outbound network calls. 79 tests pass
(debug, ~5.6 s). Loopback TLS (HTTPS + WSS) works and is tested.

Not yet proven: a real phone on WiFi, a real mobile browser accepting the certificate and
capturing camera/mic, and sustained WiFi throughput. mDNS is deferred. See
[Deferred and not verified](#deferred-and-not-verified).

## Dependencies (pinned in `loop/relay/Cargo.toml` + `Cargo.lock`)

| crate | version | role |
|---|---|---|
| `axum` (feature `ws`) | `=0.8.9` | HTTP router + WebSocket upgrade (uses `tokio-tungstenite 0.29.0` / `tungstenite 0.29.0`) |
| `tokio` | `=1.55.1` | async runtime (`rt-multi-thread`, `macros`, `net`, `sync`, `time`, `signal`, `io-util`, `fs`) |
| `rustls` (ring provider, no default features) | `=0.23.46` | TLS 1.2/1.3 server + loopback status client |
| `tokio-rustls` (ring) | `=0.26.6` | async TLS acceptor for the custom axum listener |
| `rcgen` (ring, pem) | `=0.14.12` | ephemeral ECDSA P-256 self-signed certificate |
| `qrcode` (std, svg; no image/png feature) | `=0.15.0` | ASCII (Dense1x2) and SVG QR |
| `sha2` | `=0.10.9` | certificate fingerprint and snapshot sha256 |
| `getrandom` | `=0.3.4` | OS CSPRNG for token (16 bytes) and code |
| `serde` / `serde_json` | `=1.0.230` / `=1.0.157` | JSON control + status |
| dev: `tokio-tungstenite` (`connect`, `rustls-tls-webpki-roots`) | `=0.29.0` | WS/WSS test client (features unify with axum's) |
| dev: `futures-util` | `=0.3.34` | `SinkExt`/`StreamExt` in tests and the probe example |

Fetched online at first build: `rcgen 0.14.12`, `qrcode 0.15.0`, `webpki-roots` (test
feature), `tokio-tungstenite 0.29.0` and their transitive crates. Already cached: `axum
0.8.9`, `tokio 1.55.1`, `rustls 0.23.46`, `tokio-rustls 0.26.6`, `ring 0.17.14`, `sha2
0.10.9`, `serde`/`serde_json`, `getrandom`. No OpenCV, no Python, no npm, no JS build, no
HTTP client crate in runtime dependencies. `Cargo.lock` is committed.

## Architecture and decisions

```
loop/relay/src/
  protocol.rs  SCF1 (26 B) / SCA1 (21 B) headers, strict allocation-free decode, caps,
               ClientControl / ServerControl JSON, error codes
  token.rs     SessionAuth: 128-bit hex token, 6-digit code (rejection sampled),
               constant-time compare, Instant expiry, revoke, rotate, code lockout
  tls.rs       TlsIdentity (rcgen) → cert DER, key DER, SHA-256 fingerprint, rustls config;
               loopback-only status client config
  net.rs       parse_bind (IP literals), detect_lan_ipv4 (UDP connect route probe to
               TEST-NET-1, zero packets), advertised/loopback host, certificate SANs
  qr.rs        ASCII + SVG QR
  ring.rs      FrameRing: capacity (frames) + byte cap, oldest-first eviction, stats
  registry.rs  DeviceRegistry: roles, name validation, per-device stats, fps over a 2 s
               window, streaming = accepted frame/audio within 5 s
  files.rs     OutDir, snapshot naming frame-<8 digits>.<ext>, confine_join
  state.rs     ServerConfig + shared RelayState, auth/revoke/rotate, bounded event log,
               StatusReport (scarpa.relay/1)
  server.rs    axum router, control API, WS device loop + ingest, TLS listener adapter,
               RelayServer lifecycle
  client.rs    loopback-only blocking status client (HTTPS first, HTTP fallback)
  page.rs      include_str!("../assets/index.html")
  main.rs      CLI serve/status, startup output, live event log, Ctrl-C
```

Design choices worth recording:

- **HTTPS without `axum-server`.** axum 0.8 `serve::Listener` is implemented by a
  `TlsListener` backed by a background accept task: each accepted TCP connection performs
  the rustls handshake in its own task with a 5 s timeout (failed handshakes dropped), and
  ready streams go through a bounded channel to `axum::serve` with
  `into_make_service_with_connect_info::<PeerAddr>()` (a local `PeerAddr` newtype
  implements `Connected` for both listeners). A slow or plain-HTTP probe on the TLS port
  never stalls the accept loop; on shutdown the accept task observes the shutdown watch
  and drops the listening socket.
- **TLS identity** is ECDSA P-256 self-signed via rcgen/ring, SANs `localhost`,
  `127.0.0.1`, `::1`, the bound IP and detected LAN IPv4. The SHA-256 fingerprint of DER
  cert bytes is printed (`cert sha256:<hex>` + colon form); nothing is persisted. The
  `status` client has a loopback-only verifier that accepts the local ephemeral
  certificate (it refuses non-loopback hosts before any socket call); it tries HTTPS,
  then plain HTTP only when the TLS exchange failed (not when TCP connect failed).
- **Isolation model.** axum's WebSocket defaults are overridden to
  `max_message_size = max_frame_size = 8 MiB + 64 KiB` (`MAX_WS_MESSAGE_BYTES`): 8 MiB is
  the frame payload cap, 26 bytes the header, 64 KiB slack so an oversized *declared*
  header inside the slack is refused typed by our decoder and the socket survives; a
  message above the ceiling is closed by tungstenite (bounded memory). Binary decode never
  allocates and validates lengths before use; a malformed message answers `error` and
  keeps the connection open.
- **Frame ingestion order.** Authenticate (handshake) → role allows frames → count decoded
  → negotiated side cap (`--max-width` caps the longer side; 720×1280 portrait allowed,
  1920×1080 refused) → fps cap (33.33 ms min interval at 30 fps) → allocate global ingest
  seq → write snapshot file (if `--out`) → push `Arc<[u8]>` frame to ring → update registry
  → send `ack` → optional throttled `status`/log event. Snapshots are written before the
  ack, so an ack for an accepted frame means the file exists when `--out` is set and the
  write succeeded.
- **Control API auth.** Loopback peers are trusted and see pairing secrets in
  `/api/status`; every other peer must present the session token (`Authorization: Bearer`,
  `X-Scarpa-Token`, `?token=`). Remote token-authenticated status hides token, code and
  URLs. `authorize_control` is tested directly with synthetic loopback/remote peers,
  wrong/valid/revoked/expired tokens.
- **Pairing.** Token = 16 CSPRNG bytes → 32 hex chars; code = uniform 6 digits. Token and
  code share one `Instant` expiry (`--token-ttl`, default 1800 s). Code exchange via
  `POST /api/pair` or `WS ?code=`; five wrong attempts lock the code for 60 s. Rotation
  (`POST /api/token/rotate`) issues new token+code+fresh expiry; revocation
  (`POST /api/revoke`) revokes the token and closes all WS with error `token_revoked` +
  close 1008, or closes one device (`{"device_id":...}`) with `device_revoked`.
- **Snapshots / path confinement.** Names are relay-generated only:
  `frame-<8-digit global ingest_seq>.<jpg|png|rgb>` inside a created + canonicalized
  `--out` dir. `confine_join` also refuses separators, `:`, `..`, control chars, trailing
  dot/space, Windows reserved names, absolute paths, existing symlinks and directories.
  Audio chunks are never persisted. Without `--out` nothing is written to disk.
- **Phone page.** One static 22 KB `assets/index.html` (no npm, no external URLs/fonts/
  scripts). Parses `token`/`code`/`device`/`role` query params, exchanges a 6-digit code via
  same-origin `POST /api/pair`, requests `getUserMedia` only when Start is pressed
  (rear camera preferred, optional mic for camera role), draws video to a canvas and sends
  JPEG every interval (`SCF1`), records mic via MediaRecorder (`audio/webm;codecs=opus`,
  codec 1) with a WebAudio PCM16 16 kHz fallback (codec 0), skips frames while
  `ws.bufferedAmount > 1 MiB`, updates stats from acks/status, shows a red `● SENSING`
  indicator and live local preview, and stops tracks/recorders/socket on Stop or page hide.
  Node `--check` (v26.13.1) parses the extracted script cleanly (16 846 bytes of JS).
- **Events.** Bounded in-memory log (200 entries, last 100 in status) + broadcast to the
  CLI log task; per-frame log spam is avoided (first frame/audio, first drop, once-per-
  second `frames` summary, rejections, joins/leaves, revocations, snapshot failures).
- **LAN discovery.** UDP `connect("192.0.2.1:9")` route lookup; zero packets sent. Host
  observation: on this machine it returned `192.168.1.15` and the CLI printed
  `lan url https://192.168.1.15:<port>/join?token=...`.

## Protocol summary (full tables in `loop/relay/README.md`)

- Frame: `SCF1` | `seq u32` | `timestamp_us u64` | `width u16` | `height u16` | `format u8`
  (0 JPEG, 1 PNG, 2 RGB) | `reserved u8` (0) | `payload_len u32` | bytes — 26-byte header.
- Audio: `SCA1` | `seq u32` | `timestamp_us u64` | `codec u8` (0 PCM16 mono 16 k, 1 WebM)
  | `payload_len u32` | bytes — 21-byte header.
- Caps: 4096 px side, `--max-width` 1280 default (caps longer side), 8 MiB/frame, 1 MiB/
  audio chunk, 30 fps hard cap, `--fps` 12 default target, 8 devices default (max 64),
  ring 8 frames / 64 MiB, control text 16 KiB, WS message 8 MiB + 64 KiB.
- WS `GET /ws?token=...|code=...&device=<name>&role=camera|mic|view`; JSON `hello`,
  `status`, `negotiate`, `ack`, `error`, `stop`; typed error codes and HTTP statuses are
  tabulated in the README and implemented in `RelayError::code` / `http_status`.
- HTTP: `GET /`, `/join`, `GET /api/status`, `POST /api/snapshot` (+`?raw=1`),
  `GET /api/frame/latest`, `POST /api/revoke`, `POST /api/token/rotate`, `POST /api/pair`.

## Build and test results (measured 2027-01-01)

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test                # 79 passed, 0 failed, 0 warnings
cargo build --release     # cold (after fetch) 33.4 s wall; binary in $env:CARGO_TARGET_DIR\release\scarpa-relay.exe
cargo build --release --example frame_probe   # ~7.6 s incremental
```

| test target | tests | time (debug) | coverage |
|---|---:|---:|---|
| `tests/protocol_tests.rs` | 15 | 0.01 s | exact header byte layout, roundtrips, truncated header/payload, bad magic, declared-oversize (no allocation), reserved, format/codec, zero/oversize dimensions, RGB length, PCM odd length, empty payload, length mismatch, decode dispatch, 96-length deterministic fuzz + every-byte mutation (no panics), control parse/serialize |
| `tests/token_tests.rs` | 11 | 0.00 s | token 32 hex / 128-bit entropy (200 distinct), code 6 digits, exact-match accept/reject, expiry at deadline, revoke, rotate (old invalid, new works, fresh expiry, unrevoke), code exchange, 5-failure 60 s lockout + unlock, custom-token validation, pairing URL/IPv6/percent-encoding, HTTP status mapping |
| `tests/ring_tests.rs` | 8 | 0.00 s | ring count/byte eviction, single oversize refused, latest per device/format, registry max devices + disconnect history, admission stats/fps window, audio stats/streaming window, name/role validation |
| `tests/files_tests.rs` | 6 | 0.01 s | `confine_join` accepts/refuses (traversal, separators, `:`, NUL, control, trailing dot/space, reserved names, length), canonical `--out`, snapshot names, file-as-out error, `..` canonicalization, symlink/dir target refusal (symlink branch runs when the OS allows creating the fixture) |
| `tests/http_tests.rs` | 10 | 0.23 s | embedded page at `/` + `/join` (features, no external resources), `/api/status` shape/defaults/secrets, 404s before frames, `/api/pair` success/bad request/lockout/429, unknown device selectors, method/route errors, control-auth rule (loopback, remote bearer/header/query, wrong/revoked/expired), remote status hides secrets, rotation, token TTL expiry |
| `tests/ws_tests.rs` | 14 | 0.27 s | valid join + negotiate/status + hello/status/stop + disconnect, JPEG+PNG frames ingested/saved/ringed/served (snapshot JSON, raw, latest JPEG), audio WebM+PCM, role refusals (mic/view), invalid token/missing/role/device/code refusals, expired token, malformed/oversized/overflowing binary + bad control text (socket survives), transport-oversize closes only that socket, fps-cap drops/acks/counts, ring eviction, max devices + slot reuse, token revoke, per-device revoke, `--once`, graceful shutdown `server_shutdown` + close frame |
| `tests/tls_tests.rs` | 5 | 2.05 s | identity/fingerprint = SHA-256(cert DER), colon form, fresh cert per identity, rustls config, loopback-only status guard, HTTPS boot + status over TLS (HTTPS client auto-detect), plain HTTP refused on TLS port, HTTP fallback for `--no-tls`, **WSS join + frame ingest + snapshot + status over TLS**, unauthorized WSS refusal |
| `tests/cli_tests.rs` | 4 | 3.00 s | `--help`/`serve --help`/`status --help` exit 0; 22 usage cases exit 2 with `scarpa-relay for usage:`; occupied-port bind failure exit 1 naming `127.0.0.1:<port>`; `--out` file error naming path; unreachable status exit 1 naming `127.0.0.1:<port>`; real process `serve --no-tls --once --port 0 --qr --qr-out --out --token-ttl...`: startup lines, ASCII QR, SVG file, `status` subprocess JSON, WS frame + snapshot file, event log lines, exit 0; real TLS process with auto token + fingerprint + HTTPS `status` + WSS join → exit 0 |
| `tests/invariant_tests.rs` | 6 | 0.06 s | default config limits + validation, bind IP literal/SAN helpers, no-outbound source scan (no HTTP clients, only loopback `TcpStream::connect_timeout`, UDP probe only in `net.rs` with no send, no absolute URL literals, no public hosts; runtime deps clean), page no-external-resources scan + only one same-origin fetch + no JS files/npm, QR deterministic + oversize typed error, protocol constants |
| **total** | **79** | **~5.6 s** | 0 failed, 0 ignored |

Additional checks: `node --check` on the page script passed (Node v26.13.1). No clippy run
was recorded. Release build and example compiled without warnings.

## Measured memory and frame stats

Method: release binary (`scarpa-relay serve --bind 127.0.0.1 --port 0 --no-tls --token
probe-token-0123456789 --out <temp>`), release `frame_probe` example (`--width 1280
--height 720 --interval-ms 40 --payload-bytes N`, synthetic JPEG-like payload, one frame
in flight at a time, ack awaited), server memory read with PowerShell `Get-Process`
(`WorkingSet64`, `PrivateMemorySize64`, `PeakWorkingSet64`) before/after the run, final
state read with `scarpa-relay status --port <P>`. Payload bytes are random-ish, so these
are throughput/latency figures, not camera encoder measurements. Ring default: 8 frames /
64 MiB; `--out` saved every accepted frame (60 + 24 files).

| scenario | offered | accepted / dropped | ack latency ms (min / avg / p95 / max) | ring after | snapshots on disk | server WS idle → after (peak) | private idle → after |
|---|---|---|---:|---|---:|---|---|
| 60 frames × 120 000 B, 40 ms after each ack | 21.0 fps over 2.86 s | 60 / 0 | 1.07 / 1.89 / 2.83 / 3.26 | 8 frames, 960 000 B | 60 files, 7 200 000 B | 6.44 → 8.25 MB (8.65 MB) | 1.85 → 3.05 MB |
| 24 frames × 1 000 000 B, 40 ms after each ack | 19.0 fps over 1.26 s | 24 / 0 | 2.28 / 7.45 / 18.82 / 19.10 | 8 frames, 8 000 000 B | 24 files, 24 000 000 B | 6.45 → 14.94 MB (16.85 MB) | 1.86 → 9.80 MB |

Relay status after scenario 1 reported the device `fps: 21.0`, `resolution: "1280x720"`,
`frames_accepted: 60`, `bytes_received: 7200000`, `format: "jpeg"`, `dropped_frames: 0`,
`last_frame_age_ms` 79 ms (measured after the probe closed its socket), and
`frames.total_accepted: 60`, `ring_count: 8`, `ring_bytes: 960000`, `snapshots_saved: 60`.
Scenario 2: `fps: 18.9`, `frames 24/24`, ring 8 000 000 B. An earlier probe version paced
from a fixed schedule and suffered catch-up bursts that the server correctly dropped via
the 30 fps cap (48 accepted / 42 dropped, `fps_cap`); the probe now sleeps the interval
after each ack. This is useful evidence that fps-cap enforcement and drop accounting work
under real timing jitter.

Memory bounds (by construction): ring payload ≤ 8 MiB × 8 = 64 MiB (default caps); one
in-flight WS message ≤ 8 MiB + 64 KiB per connection, with up to `--max-devices` (8)
concurrent connections; accepted frames are copied once into `Arc<[u8]>` for the ring (a
transient second copy of one frame); audio chunks are counted and dropped, not retained;
event log ≤ 200 entries; status `/api/snapshot` clones one frame payload. `--out` disk use
is unbounded and opt-in. Idle release footprint measured ≈6.4 MB working set / ≈1.85 MB
private on this host.

Windows note: TCP connect to a closed loopback port takes ≈2 s here (SYN retry), so the
`status` client's unreachable-server error and post-shutdown checks surface after about
two seconds; the client now skips the HTTP retry when the HTTPS TCP connect itself failed.

## Security review checklist

| item | evidence |
|---|---|
| token randomness | `getrandom` 16 bytes → 32 hex; 200 generated tokens distinct in tests; constant-time compare; custom tokens validated 8–128 `[A-Za-z0-9_-]` |
| code brute force | 6 digits, 5 wrong → 60 s lockout (`TooManyAttempts`), tested via auth and HTTP `/api/pair` |
| invalid/expired/revoked tokens | typed refusals tested in token, HTTP, WS (`401 invalid_token/expired`, `403 token_revoked`), WSS 401 |
| unknown devices | control API selector `404 unknown_device`; frames only accepted from the connection's own registered device; names strictly validated and never used in paths |
| max devices | 503 at handshake + authoritative register check; slot freed on disconnect; tested |
| binary bounds | header/payload/format/codec/dimension/RGB/PCM checks, declared-oversize without allocation, fuzz/mutation no-panic; WS message ceiling tested |
| fps/size caps | 30 fps min interval drop w/ `fps_cap` ack + counters; `--max-width` side cap; 8 MiB frame; 1 MiB audio; tested |
| ring/memory caps | 8 frames + 64 MiB payload cap, eviction/refusal accounting; bounded events; tested |
| path confinement (`--out`) | relay-generated names only, canonical dir, `confine_join` refusals (traversal/separators/`:`/reserved/symlink/dir), tested |
| no persistence without `--out` | ingestion writes only inside `if let Some(out)`; audio never written; tests assert exact file list in out dir |
| no cloud / outbound | runtime deps contain no HTTP client; source scan test; UDP route probe sends no packets; `status` refuses non-loopback hosts before any socket; page scan test |
| TLS | ephemeral key/cert, SHA-256 fingerprint printed and tested against cert DER; TLS listener handshake timeout and non-blocking accept; HTTPS + WSS tested |
| revocation | token revoke closes all WS (`token_revoked` + close), refuses new joins; per-device revoke closes one; rotation invalidates old token/code for new joins; tested |

Known limits from the review: loopback control API is unauthenticated by design (any local
process can read `/api/status` secrets or revoke); token in URL/QR is visible to whoever
sees the screen/log; no per-IP connection/ingest rate limit beyond fps cap and device
slots; `--out` disk growth is unbounded (operator opt-in); frame payload bytes are not
decoded/validated as images; same-user TOCTOU on a symlink inside `--out` between check
and write; a revoke racing the microsecond window between device registration and cancel
channel install can miss that fresh connection; already-open WS connections are not cut
when the join token merely expires (revoke does cut them).

## Deferred and not verified

- **Real phone on WiFi**: not run. No evidence here about phone browser certificate
  acceptance, camera/mic permission prompts, rear-camera selection, real JPEG encode
  sizes/rates, MediaRecorder/PCM audio behavior, or sustained WiFi latency/throughput.
  Loopback tests are not a substitute; the device-lab run is still required.
- **Real browser execution of the page**: only static content tests + Node syntax check;
  no browser automation or real-device manual run was performed.
- **mDNS** (`_scarpa._tcp.local`): deferred, no crate added. QR/manual URL is the primary
  path; multicast-blocked networks work through the URL.
- **QR PNG**: ASCII (`--qr`) and SVG (`--qr-out`) only.
- **Native phone app, WebRTC transport, feedback overlay / server→device feedback
  messages, audio decode/transcription, multi-camera fusion, QR in the gpui UI**.
- **Ctrl+C** handler exists but automated shutdown tests use `--once`, library
  `request_shutdown`, and WS close assertions instead of sending a console control event.
- **TLS interop with real browser TLS stacks** not exercised; rustls↔rustls HTTPS/WSS is.
- **IPv6 LAN advertisement / multiple interfaces**: only default-route IPv4 is detected
  and advertised.

North-star: consulted — measured `fps` (0.0 with fewer than two accepted samples),
`connected` vs `streaming` vs `sensing`, strict `camera|mic|view` roles with `view`
declared a placeholder, and the explicit "not verified on a real phone" boundaries keep
outputs from claiming more than was measured (what an output claims; capability
boundaries; a default that could overstate knowledge).
