# Device relay — phone camera / microphone / screen over local WiFi

Local-first, no cloud, no accounts. A Rust service (`loop/relay`, crate `scarpa-relay`) on the
desktop pairs phones or other devices on the same WiFi (LocalSend-style trust: discovery, QR /
short code, per-session encrypted link) and streams the phone's camera and microphone into the
paper sensor pipeline. Later devices can also act as a feedback screen. The desktop does the
sensing; devices are interchangeable relays and the **paper is the world frame**.

## Topology and roles

```
 PHONE (browser page first; native app later)             DESKTOP  scarpa-relay (Rust)
 camera/mic ── WebSocket/TLS frames+audio ──▶  frame ingest → ring buffer / snapshots → scarpa-sense
 display    ◀── control/feedback/state ──────  device registry, pairing, status, QR
```

- Roles: `camera` (paper view), `microphone` (voice), `view` (future feedback overlay). One
  phone may provide camera+mic; multiple devices may join; the desktop lists devices, their
  role, streaming state, fps, resolution, last-frame time, and a visible sensing indicator.
- Phone connects *out* to the desktop on the LAN; desktop is server and source of truth.
- Same-subnet WiFi works; if multicast/peer isolation blocks discovery, the QR/manual URL works,
  and a phone hotspot is the fallback (both devices join it).

## Pairing and trust

- Desktop generates a per-session random token and a short 6-digit pairing code; prints/prints
  QR (ASCII/PNG/SVG; URL `https://<lan-ip>:<port>/join?token=...` — never internet-exposed,
  bound to LAN interfaces).
- Optional mDNS announce (`_scarpa._tcp.local`) with manual URL fallback when the network hides
  multicast. The QR path is primary.
- HTTPS with an ephemeral self-signed certificate (fingerprint shown in QR/log); browser users
  accept the local certificate once (needed for `getUserMedia`). WebSocket upgrade requires the
  valid session token; unknown/invalid tokens rejected typed; token rotates per session; a
  device can be disconnected/revoked from the desktop.
- Local only: no telemetry, no cloud, no upload. Phone page shows a live "sensing" indicator
  while camera/mic are on; permissions requested only when joining with a role.

## Protocol (v0)

- `GET /` — small self-contained HTML/JS page embedded in the binary (the only JS in the
  product, a phone client only): role picker (camera / microphone / view), `getUserMedia` with
  rear camera preferred, resolution/fps selector, live local preview, join status, stop button.
- `WS /ws?token=...&device=<name>&role=camera|mic|view`
  - Binary frame message: little-endian header `magic "SCF1" (4) | seq u32 | timestamp_us u64 |
    width u16 | height u16 | format u8 (0=JPEG,1=PNG,2=raw RGB) | reserved u8 | payload_len
    u32` then image bytes. Frames are JPEG by default from a canvas at the negotiated size/fps
    (default 1280x720 @ 12 fps, capped: max 4096 px side, 8 MiB/frame, 30 fps, max devices).
  - Audio message (role mic or with camera): header `"SCA1" | seq u32 | timestamp_us u64 |
    codec u8 (0=PCM16 mono 16k, 1=WebM/Opus chunk) | payload_len u32` + bytes.
  - JSON control messages (text): hello/status/negotiate/ack/error; desktop → device status
    (paired, receiving, fps, dropped), future feedback/state.
- Desktop ingest: bounded frame ring buffer (latest N frames or time window), per-device stats,
  dropped-frame/backpressure accounting; optional `--out DIR` saves snapshot frames
  (`frame-<ts>.jpg`) for tests; a small HTTP/WS control API (`GET /api/status`,
  `POST /api/snapshot`) so the UI/agent can query devices and pull the latest frame. Paper
  detection/homography/sensor pipeline consumes frames later (sensor service).
- CLI: `scarpa-relay serve [--port 47653] [--bind 0.0.0.0] [--out DIR] [--fps 12]
  [--max-width 1280] [--token auto|TOKEN] [--qr] [--no-tls]` (prints URL, token, QR, device and
  frame stats; Ctrl+C graceful; `--once` exits after first device disconnects for tests).
  `scarpa-relay status --port ...` queries a running server. `--no-tls` only for localhost
  tests/dev (browsers need HTTPS for camera on LAN).

## Packaging / dependencies

- Rust crate `scarpa-relay` (lib + bin) using cached crates where possible (`axum` 0.8 /
  `tungstenite` 0.28 / tokio); TLS via `rustls`/`rcgen` (fetched online if not cached); small QR
  generator crate or self-contained QR SVG encoder if dependency is heavy; no OpenCV, no
  Python, no cloud.
- Embedded phone HTML/JS is a static asset in the crate (kept deliberately minimal; no npm
  build). A native phone app is a later option on the same protocol.

## Tests (independent pod)

- Token/pairing: valid token joins, wrong/expired/revoked rejected; code/QR URL formatting;
  bind/host validation; single-use/rotation; max devices.
- Protocol: frame/audio header encode/decode bounds (oversize payload, bad magic, truncation
  refused typed, never panic); ring buffer/drops; fps/size caps; device stats; JSON control.
- Integration over localhost without a phone: start server with `--no-tls` (test port 0), fetch
  `/` page content, connect WebSocket with token, send valid/invalid frames + audio, assert
  ingest/snapshot files and `/api/status`; unauthorized handshake refused; graceful shutdown.
- TLS: certificate generated + fingerprint stable for session; `--no-tls` documented dev-only.
- No-cloud invariant: only loopback/LAN bindings; no outbound network calls in crate.
- Security review: path confinement for `--out`, frame size/memory caps, token randomness,
  no camera/mic data persisted unless `--out` requested, device revocation.

## Open/deferred

Native phone app; WebRTC (lower latency/bandwidth) vs current WebSocket JPEG v0; mDNS crate;
phone screen feedback overlay; audio transcription integration; multiple-camera fusion/paper
atlas; QR display inside the gpui UI (CLI/SVG first); TLS trust UX beyond browser warning;
real-phone test lab run (must be done; loopback tests are not a phone on WiFi).
