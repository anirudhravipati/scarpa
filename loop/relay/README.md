# scarpa-relay

Local WiFi device relay for the Scarpa paper loop (`loop/relay`, crate `scarpa-relay`, lib
`scarpa_relay` + binary `scarpa-relay`). A LAN-only HTTPS + WebSocket server on the desktop
pairs phones (or other devices on the same WiFi) and serves two surfaces over the same
pairing token:

1. **Camera / microphone relay** (`relay.md`, v0): `role=camera|mic|view` devices stream
   JPEG/PNG/RGB frames (`SCF1`) and audio (`SCA1`) into a bounded in-memory frame ring with
   optional snapshot files.
2. **Phone interface** (`phone-interface.md`, Phase 1): the embedded phone page is the
   architect's handheld companion to the agent — four bottom tabs **Talk · Review · Camera ·
   View** — driven by `scarpa.phone/1` state snapshots published by the desktop, sending
   typed/voice intents (prompt, push-to-talk, proposal accept/reject/edit, interrupt, cancel
   run), and playing desktop TTS audio (`SCV1` binary frames).

The embedded phone page is the only JavaScript in the product: one static self-contained
`assets/index.html` with no npm build, no external assets and no cloud calls. The relay is a
**bus**: the desktop agent host/UI publishes state and consumes phone intents; the phone can
only **request** actions — it never executes an approval and cannot raise permissions.

Status: bounded v0 + interface Phase 1, the **Review 008b fix pass** (reliable TTS
stop/interrupt under backpressure with a page stop gate, atomic `--out` snapshots with
`accepted:true` only after persist, local capture teardown on socket loss / hide / page exit,
reliable ordered control delivery, QR certificate fingerprint, `--no-tls` loopback-only
policy, single-use pairing code with per-source lockout, TTS memory budgets and prototype-key
hardening), and the **Review 009b P2 follow-ups** (lock-protected TTS queued-byte accounting
with a concurrency stress test, hidden visibility now also stops local TTS playback, docs
reconciled with the 23-test independent pod). Tested on loopback and in headless Chrome/CDP
with fake media devices. **Not yet run against a real phone on WiFi**, and the desktop agent
host/UI wiring, ASR/TTS engines and View overlay are later phases — see
[Limitations and deferred](#limitations-and-deferred).
Normative contracts: [docs/paper-loop/relay.md](../../docs/paper-loop/relay.md),
[docs/paper-loop/phone-interface.md](../../docs/paper-loop/phone-interface.md). Build
reports: [docs/research/relay-build.md](../../docs/research/relay-build.md) (Phase 0) and
[docs/research/relay-phone-build.md](../../docs/research/relay-phone-build.md) (Phase 1 +
008b/009b fixes + portability follow-up).

## Supported platforms

| Target id | OS / runtime | Status |
|---|---|---|
| `windows-x64` | Windows 10/11 x64 | Supported |
| `macos-arm64` | macOS 15+ Apple Silicon (arm64) | Supported |
| `linux-x64` | x86-64, glibc >= 2.34 (Ubuntu 24.04+) | Supported |

The relay builds and tests on these host targets (no other targets claimed). It has **no
OpenSSL/native-tls dependency**: TLS is `rustls 0.23.46` with the `ring` crypto provider
(certificates from `rcgen`), the status client is loopback-only, and `windows-sys` is a
`cfg(windows)`-only dependency. Tests are cross-platform: executable paths use
`CARGO_BIN_EXE_scarpa-relay` (platform-aware `.exe` suffix on Windows), OS-specific test
code is gated with `cfg(windows)` / `cfg(unix)`, and no test outside `cfg(windows)` requires
PowerShell or `.cmd` scripts. The optional browser E2E/screenshot helpers are a plain
Node 22+ script (`CHROME_PATH` overrides browser lookup; Windows, macOS and Linux Chrome
paths are searched).

## Build and test

Any supported platform (from the repository root; `--offline` works with a warm cargo cache):

```sh
cd loop/relay
cargo test --offline              # 152 tests, 0 failed (debug; includes 23 independent-pod tests)
cargo build --release --offline   # binary: target/release/scarpa-relay (.exe on Windows)
```

Windows dev helper (optional; sets `CARGO_TARGET_DIR` and caches on `C:`):

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test --offline              # 152 tests, 0 failed
cargo build --release --offline   # binary: $env:CARGO_TARGET_DIR\release\scarpa-relay.exe
```

Exact versions are pinned in `Cargo.toml` and `Cargo.lock` (`axum 0.8.9`, `tokio 1.55.1`,
`rustls 0.23.46`, `tokio-rustls 0.26.6`, `rcgen 0.14.12`, `qrcode 0.15.0`, `sha2 0.10.9`,
`base64 0.22.1`, `getrandom 0.3.4`, `serde`/`serde_json`; Windows-only `windows-sys 0.61.2`
for `MoveFileExW`; test-only `tokio-tungstenite 0.29.0`, `futures-util 0.3.34`). Optional dev
scripts under `scripts/` use plain Node 22+ built-ins and Chrome/Edge (no npm packages).

## Run

```sh
scarpa-relay --version                     # scarpa-relay 0.1.0 (x86_64-pc-windows-msvc) style
scarpa-relay serve                         # HTTPS on 0.0.0.0:47653, prints URL/token/code/fingerprint
scarpa-relay serve --qr                    # also prints an ASCII QR (payload carries &fp=<cert sha256>)
scarpa-relay serve --qr-out pairing.svg    # also writes the pairing URL QR as an SVG file
scarpa-relay serve --out ./frames          # save accepted frames atomically as frames/frame-00000001.jpg ...
scarpa-relay serve --bind 127.0.0.1 --port 0 --no-tls --token test-token-0123456789
scarpa-relay status --port 47653           # pretty-printed /api/status JSON from the loopback relay
```

Typical startup output (TLS on, default bind):

```text
scarpa-relay 0.1.0 — local WiFi device relay (LAN only, no cloud)
bind        0.0.0.0:47653 (TLS on, ephemeral self-signed certificate)
local url   https://127.0.0.1:47653/join?token=<32 hex>
lan url     https://192.168.1.15:47653/join?token=<32 hex>
token       <32 hex>
code        614758  (6-digit pairing code; expires in 1800 s; 5 wrong tries lock it for 60 s)
cert        sha256:<64 hex>
            <colon-separated fingerprint>
config      fps 12 (cap 30), max side 1280 px, max devices 8, ring empty
out         none (frames stay in memory only; pass --out DIR to save snapshots)
sensing     OFF — waiting for devices
scan to join https://192.168.1.15:47653/join?token=<32 hex>&fp=<64 hex>   (with --qr)
```

The relay prints a live, bounded event log (`device_connected`, `device_disconnected`,
`sensing_on`, `audio_on`, throttled `frames`, `frame_dropped`, `frame_rejected`,
`audio_rejected`, `control_error`, `intent_rejected`, `token_revoked`, `device_revoked`,
`tts_dropped`, `tts_stopped`, `snapshot_write_failed`, …). The same events (last 100) are in
`/api/status`.

### Phone setup (same WiFi, no app install)

1. On the desktop run `scarpa-relay serve --qr`. Allow `scarpa-relay` on **private
   networks** only if Windows Firewall asks. The phone must be on the same WiFi subnet
   (guest networks / AP client isolation block phone → desktop traffic; fallback: a phone
   hotspot both devices join).
2. On the phone scan the QR or open the `lan url` in the browser (Chrome/Safari/etc.).
   `/join?token=...` (optionally `&fp=<64 hex>`) opens the interface directly. Opening `/`
   without a token shows the pairing view: paste the token **or** enter the 6-digit code
   (exchanged for the token via `POST /api/pair`, **single use**) and a device name.
3. Accept the self-signed certificate warning once after comparing its SHA-256 fingerprint
   with the `cert sha256:<hex>` line on the desktop. The QR payload carries the same
   fingerprint as `&fp=<64 lowercase hex>` and the page shows it (View tab "Session" box and
   the pairing view). The certificate is new every run; browsers need HTTPS for
   `getUserMedia` on a LAN address.
4. The page connects to `/ws/phone?token=...&device=...` as `role=interface`. The header
   pill shows **Live** (green), **Connecting…**, **Reconnecting… n**, **Pairing refused** or
   **Demo — synthetic**; tap it when not connected to retry or re-pair. While disconnected
   the last state stays visible and the banner is marked as stale; there is no offline
   cache across reloads.
5. **Talk**: the top banner shows the agent status (`Idle` · `Listening` · `Thinking` ·
   `Proposing` · `Speaking`) with a solid red Listening and solid primary Speaking banner;
   transcript bubbles are driven by `state.transcript`. **Hold** the big talk button to
   speak (release to stop) or **tap** it to toggle listening; while listening the phone
   sends `voice_start`, streams `SCA1` microphone audio on the interface socket (codec 0,
   PCM16 mono 16 kHz, downsampled in the page when the AudioContext rate differs) and sends
   `voice_stop` on stop. The relay finalizes a bounded in-memory utterance for the desktop
   (`GET /api/interface/audio`); audio is streamed only, never stored in the transcript or
   on disk, and the WebM/Opus recorder is only a fallback (reported unsupported by the
   bridge). Typed input + Send is the fallback; quick actions ("What's selected?",
   "Summarise the plan", "Explain last change") send prompts. **Interrupt** stops TTS
   playback and sends `interrupt`; **Cancel run** stops playback and sends `cancel_run`
   (the relay also stops TTS on every phone for both). Reply audio arrives as `SCV1` PCM16
   chunks inside a gated speech epoch (`tts_begin {epoch}` opens playback; `tts_stop
   {epoch, reason}`, `state.tts.speaking:false`, interrupt/cancel or disconnect close it
   immediately, silence WebAudio and discard queued/in-flight chunks until a newer epoch
   begins). Page hidden (`visibilitychange`), page exit, socket loss and fatal disconnect
   also close the gate and stop local playback. A tap anywhere unlocks sound if the browser
   suspended audio (`Play audio` button appears when queued). Opus TTS chunks are **not**
   decoded by the page — it shows an honest notice instead.
6. **Review**: register chip `FACTS · DERIVED · ESTIMATES · PROPOSED · not claimed` (counts
   from `state.register`), pending proposal cards (agent, summary, affected ids, register
   delta) with **Accept / Reject / Edit** (Edit opens Talk with a proposal-edit context
   chip and sends `proposal_edit {id, text}` on submit; without text it sends
   `proposal_edit {id}`), short "Recently decided" history, and the Error Inbox summary
   (counts by severity, expandable; full rows stay on the desktop). Cards are state-driven:
   tapping Accept only queues an intent and shows "Sent to the desktop — waiting for
   confirmation"; the card moves to history when the desktop publishes the decision. A
   duplicate action is refused by the relay with `already_decided`. `proposal_update` is
   applied only when its `seq` equals the currently applied state snapshot `seq` (stale
   updates are ignored; the full state is authoritative) and the acknowledgement map is a
   `Map`, so proposal ids like `__proto__` or `constructor` are safe (the relay also
   refuses control characters in state proposal ids).
7. **Camera**: the existing paper-sensor controls live here — live viewfinder, red
   **SENSING** / neutral **NOT SENSING** badge, calibration badge (`Calibration known` /
   `Calibration unclaimed` / `not reported` from `state.camera`), desktop sensing /
   device / last-frame age, resolution and fps selectors, "Also send microphone",
   Start sensing / Stop, local frame/byte/skipped/ack stats. Camera streaming opens a
   second WebSocket as `role=camera` (`/ws?token=...&device=<name> camera&role=camera`)
   with the same token, so it uses one extra device slot while streaming.
8. **View**: honest placeholder — the aligned plan/proposal ghost overlay on the camera
   feed is planned for Phase 4 (paper pose tracking); the tab explains this, draws a
   labelled geometry diagram and shows a small Session box (relay host, TLS/HTTP mode and
   the certificate fingerprint from the QR/URL when present).
9. **Capture cleanup**: any of — Stop, interface/camera socket close or error, fatal
   disconnect/revoke, `visibilitychange` to hidden, `pagehide`, `beforeunload` — stops
   every camera and microphone `MediaStream` track, stops MediaRecorder, disconnects and
   closes WebAudio PCM processors/AudioContexts, clears the camera frame timer, closes the
   camera socket and sends `voice_stop` best effort while the interface socket is still
   open. Hidden visibility, pagehide and beforeunload also close the TTS gate and silence
   local playback (queued audio discarded; no relay interrupt is sent for hide). Hidden
   visibility keeps the relay socket and last state. `pageshow` from bfcache reconnects
   cleanly; reconnect never reuses leaked tracks.
10. **Demo for screenshots / UI checks**: `/?demo=state` (optionally `&tab=talk|review|camera|view`
    and `&demo_status=idle|listening|thinking|proposing|speaking`) injects a synthetic sample
    state through the same `applyState` render path with no server, labelled **Demo —
    synthetic**; controls show "Demo state — nothing is sent to a desktop." and camera/voice
    capture stays off. `?debug=1` additionally exposes a test-only `window.__scarpaDebug`
    hook used by `scripts/phone_e2e.mjs`; normal pages never define it.
11. Theme follows `prefers-color-scheme`: Catppuccin light / Tokyonight dark tokens from
    `docs/DESIGN.md`; 44 px minimum targets (including the edit-context cancel button),
    safe-area insets, no hover-only controls, 150–180 ms state transitions, reduced-motion
    honoured. Mobile browsers throttle background tabs, so keep the page in front while
    sensing.

## CLI

```
scarpa-relay serve [--port N] [--bind IP] [--out DIR] [--fps N] [--max-width N]
                   [--token auto|TOKEN] [--qr] [--qr-out FILE.svg] [--no-tls]
                   [--allow-insecure-lan] [--once] [--max-devices N] [--token-ttl SECS]
scarpa-relay status [--port N] [--host 127.0.0.1] [--token TOKEN]
scarpa-relay --version
scarpa-relay --help
```

`--version` (also `-V` or `version`) prints `scarpa-relay <version> (<target-triple>)` and
exits 0. The version is read at build time from the repository-root `VERSION` file when
present, otherwise `0.1.0` (`build.rs` bakes `SCARPA_VERSION`/`SCARPA_TARGET`; the startup
banner and `/api/status` `version` field use the same value).

| Option | Default | Meaning |
|---|---|---|
| `--port N` | `47653` | TCP port; `0` binds an OS-assigned port and prints it (tests) |
| `--bind IP` | `0.0.0.0` | IP literal only (no hostnames): `0.0.0.0` = all LAN interfaces, or a specific LAN/loopback IP |
| `--out DIR` | off | create DIR and save each accepted camera frame atomically as `frame-<8-digit ingest seq>.<jpg\|png\|rgb>` (TTS audio is never written) |
| `--fps N` | `12` | negotiated target fps (1..30); the hard accepted-frame cap stays 30 (`config.fps_cap`) |
| `--max-width N` | `1280` | maximum camera frame side in pixels (64..4096) |
| `--token auto\|TOKEN` | `auto` | `auto` = random 128-bit token per run; fixed tokens must be 8–128 chars of `[A-Za-z0-9_-]` |
| `--qr` | off | print the pairing URL as a terminal ASCII QR; with TLS the payload includes `&fp=<64 lowercase hex SHA-256 of the DER cert>` |
| `--qr-out FILE.svg` | off | write the pairing QR (same payload) as an SVG file |
| `--no-tls` | off | **dev/localhost only**: plain HTTP; requires a loopback `--bind` (127.0.0.1 or ::1). A non-loopback bind is refused as usage error 2 |
| `--allow-insecure-lan` | off | explicit override permitting `--no-tls` on a non-loopback bind (plaintext token/audio on the LAN; prints a stronger warning; browsers refuse camera/mic over plain HTTP there) |
| `--once` | off | exit after the first connected device (including an interface phone) disconnects (test hook) |
| `--max-devices N` | `8` | maximum simultaneously connected devices/connections (1..64); interface + camera sockets each count |
| `--token-ttl SECS` | `1800` | session token + pairing code lifetime; after it, new joins are refused `token_expired` |

`status` is loopback-only (`127.0.0.1`, `::1` or `localhost`). It tries HTTPS first and
falls back to plain HTTP when the relay runs `--no-tls`, and prints the `/api/status` JSON
pretty-printed. Exit codes: `0` success; `1` typed failure `scarpa-relay for <path|addr>:
<reason>`; `2` usage error `scarpa-relay for usage: <reason>`. Ctrl+C requests graceful
shutdown; `--once`, `request_shutdown` and close-frame behaviour are covered by tests (Ctrl+C
itself is implemented with `tokio::signal::ctrl_c` but not automated-tested on Windows).

## Pairing and trust

- **Token**: 16 bytes from the OS CSPRNG (`getrandom`) → 32 lowercase hex chars (128 bits),
  regenerated every run, compared in constant time.
- **Code**: uniform random 6 digits. `POST /api/pair {"code":"123456"}` or `WS
  ...?code=123456` redeems it for the current token. The code is **single use**: a successful
  redemption consumes it (`code_used:true` in status; reuse answers `401 code_used`), and
  rotating (`POST /api/token/rotate`) or restarting issues a fresh unused code. Wrong-code
  rate limiting is **per source IP**: after 5 wrong attempts that source is locked for 60 s
  (`429 too_many_attempts`); other LAN clients are unaffected, so an attacker cannot keep
  the code globally locked for everyone. Buckets are bounded (256 sources, idle unlocked
  entries expire after 10 min). Residual: a client with many source IPs can still spend
  guesses, and the token URL works regardless of code lockout/usage.
- **Expiry**: token and code share one expiry (`--token-ttl`, default 1800 s); expired
  credentials are refused `token_expired`. Already-open WebSockets are not cut merely
  because the join credential expires (use revoke to cut them).
- **Rotation**: `POST /api/token/rotate` issues a new token + unused code and fresh expiry;
  the old token is refused for new joins, existing connections stay.
- **Revocation**: `POST /api/revoke` with `{}` revokes the session token and signals every
  connected device with `token_revoked` error + close 1008; new joins get `403
  token_revoked`. A body `{"device_id":"dev-1"}` disconnects only that device; the token
  stays valid.
- **TLS**: ephemeral ECDSA P-256 self-signed certificate (rcgen + ring) per server start,
  SANs `localhost`, `127.0.0.1`, `::1`, bound IP and detected LAN IPv4. Fingerprint format:
  lowercase hex SHA-256 of the DER certificate (64 chars), printed as `cert sha256:<hex>`
  plus colon-separated form, embedded in the QR payload as `&fp=<hex>`, and shown by the
  page from `?fp=`. Printed `local url` / `lan url` keep the short `token=` form. No trust
  store, no CA, no persistence to disk.
- **LAN address**: default-route IPv4 via UDP `connect` route lookup to TEST-NET-1
  `192.0.2.1:9` (zero packets sent); fallback is the local URL.

## Protocol — camera/microphone relay (v0)

All integers are little-endian. Binary messages are decoded strictly with bounds checks
and no allocation beyond the received message; a malformed message gets a typed `error`
reply and the connection stays open (oversized transport frames are closed by the transport).

### Frame header — `SCF1` (26 bytes) + image bytes

| offset | size | field | notes |
|---|---|---|---|
| 0 | 4 | magic | ASCII `SCF1` |
| 4 | 4 | `seq` u32 | sender sequence number |
| 8 | 8 | `timestamp_us` u64 | sender timestamp in microseconds |
| 16 | 2 | `width` u16 | 1..4096 and ≤ `--max-width` (longer side) |
| 18 | 2 | `height` u16 | same cap |
| 20 | 1 | `format` u8 | `0`=JPEG, `1`=PNG, `2`=raw RGB (`width*height*3` bytes exactly) |
| 21 | 1 | `reserved` u8 | must be `0` |
| 22 | 4 | `payload_len` u32 | 1..8 388 608; must equal the remaining message length |
| 26 | `payload_len` | image bytes | treated as opaque bytes |

### Audio header — `SCA1` (21 bytes) + audio bytes

| offset | size | field | notes |
|---|---|---|---|
| 0 | 4 | magic | ASCII `SCA1` |
| 4 | 4 | `seq` u32 | sender sequence number |
| 8 | 8 | `timestamp_us` u64 | sender timestamp in microseconds |
| 16 | 1 | `codec` u8 | `0`=PCM16 mono 16 kHz (even payload length), `1`=WebM/Opus chunk |
| 17 | 4 | `payload_len` u32 | 1..1 048 576; must equal the remaining message length |
| 21 | `payload_len` | audio bytes | counted in stats; never written to disk |

### WebSocket — `GET /ws?token=...&device=<name>&role=camera|mic|view|interface`

`code=<6 digits>` may replace `token` (single-use redemption, per-source lockout). `device`
is optional (default `phone`), 1–48 chars of ASCII letters, digits, space, `_`, `-`, `.`.
`camera` may send frames and audio; `mic` audio only; `view` neither; `interface` is the
phone interface role (audio only, frames refused `role_not_allowed`).

**Frame acks**: every frame gets `ack {kind:"frame", seq, accepted}`. With `--out`, an
accepted frame carries `saved:true` **only after** the snapshot was persisted atomically;
`ingest_seq` names the snapshot file. Dropped frames (`reason:"fps_cap"`) carry neither.

## Protocol — phone interface (`scarpa.phone/1`)

`WS /ws/phone?token=...&device=<name>` (or `/ws?...&role=interface`). On connect the relay
sends `negotiate`, `status`, then the latest `state` snapshot if one exists.

### Delivery model (reliable control outside the TTS audio queue)

Each interface connection has three independent outbound paths:

- **State + proposal updates** — one coalescing `watch` value (`state` text plus the
  `proposal_update` list derived from that publish). The task sends `state` first and then
  its `proposal_update`s in order; intermediate snapshots may coalesce, the latest snapshot
  is always authoritative. Never queued behind TTS audio and never dropped by a full phone
  queue.
- **TTS stop signal** — a coalescing `watch` (`{epoch, reason}`), updated by `DELETE
  /api/interface/say`, `state.tts.speaking:false`, `interrupt` and `cancel_run`. Interface
  tasks select with `biased` priority: cancel → stop watch → state watch → TTS audio queue
  → socket input. When a stop arrives the task sends `tts_stop` immediately, records the
  stopped epoch and **skips every queued TTS frame of that epoch** (they are never written
  after the stop). A later `say` starts a new epoch with `tts_begin`.
- **TTS audio queue** — bounded per-phone mpsc channel (64 slots) with **byte budgets**:
  ≤2 MiB queued TTS bytes per phone (`MAX_TTS_QUEUED_BYTES_PER_PHONE`) and ≤8 MiB across
  all phones (`MAX_TTS_QUEUED_BYTES_TOTAL`); a frame of up to 1 MiB fits. Frames refused by
  capacity, budget or closed phone are counted in `tts.dropped` (and logged via
  `tts_dropped` when a request drops any); budgets are reserved, released and unregistered
  under one accounting mutex (lock order `interface_tx → tts_budget`), so a concurrent
  unregister can never leak bytes or double-subtract a stale sink's frame; budgets are
  released as frames are dequeued, on a failed enqueue, or when the phone unregisters
  (remaining bytes returned once).

Phone-side **stop gate**: `S.tts.gateOpen` starts closed. `tts_begin {epoch}` opens it for
that epoch (stale `epoch <= closedEpoch` ignored); `tts_stop`, any state with
`tts.speaking:false` (even false→false), interrupt/cancel, disconnect, page hide
(`visibilitychange` hidden) and page exit close it immediately, `source.stop()` WebAudio,
clear the queue and queue bytes; `SCV1` frames arriving while closed are discarded and
counted (`lateIgnored`). The page queue is bounded to 32 chunks / 8 MiB decoded Float32
(oldest dropped, `dropped` counter).

### Desktop → phone messages

- `state` — full snapshot, idempotent to apply (older `seq` ignored):
  `{"type":"state", "schema":"scarpa.phone/1", "seq":u64, "plan":{"name","sheets":[…],
  "active_space"}, "agent":{"id","name","status":"idle|listening|thinking|proposing|speaking"},
  "transcript":[{"id","role":"user|agent|system","text","at_seq"}],
  "proposals":[{"id","agent","summary","affected_ids":[…],"register_delta",
  "state":"pending|accepted|rejected","created_seq"}],
  "register":{"facts":[…],"derived":[…],"estimates":[…],"proposed":[…],"not_claimed":[…]},
  "errors":{"error","warn","info"}, "camera":{"sensing","calibration":"known|unclaimed",
  "device","last_frame_ms"}, "tts":{"speaking","seq"}}`. Missing optional sections default;
  proposal ids must be 1..=128 chars without control characters.
- `proposal_update` — `{"type":"proposal_update","id","state","seq"}` sent right after its
  state snapshot for each changed proposal.
- `tts_begin` — `{"type":"tts_begin","epoch":u64}` sent before the first `SCV1` frame of a
  speech epoch (opens the page playback gate).
- `tts_stop` — `{"type":"tts_stop","reason":"stopped|state|interrupt|cancel_run|…","epoch":u64}`
  (closes the gate, silences and clears queued audio).
- `ack` — `{"type":"ack","ok":true,"kind":"prompt|voice_start|…|proposal_accept|…",
  "seq":<event seq>,"id"?:<proposal id>}` for a queued intent, or `{"type":"ack","ok":false,
  "kind","id","reason":"already_decided"}` for a duplicate proposal action. Audio frames
  also get `{"type":"ack","kind":"audio","seq":u32,"accepted":true}`.
- `error` — `{"type":"error","code","message"}`; fatal codes (`token_revoked`,
  `device_revoked`, `server_shutdown`) are followed by close frame 1008.
- `pong` — `{"type":"pong","at_ms","last_state_seq","last_intent_seq"}`.
- Binary **`SCV1`** TTS frame (25-byte header + audio bytes):

| offset | size | field | notes |
|---|---|---|---|
| 0 | 4 | magic | ASCII `SCV1` |
| 4 | 4 | `seq` u32 | relay-assigned, starts at 1, continues across requests |
| 8 | 8 | `timestamp_us` u64 | desktop-provided or relay receive time |
| 16 | 1 | `codec` u8 | `0`=PCM16 mono, `1`=Opus |
| 17 | 4 | `sample_rate` u32 | 8000..=48000 (PCM16 normally 16000) |
| 21 | 4 | `payload_len` u32 | 1..1 048 576; must equal the remaining bytes |
| 25 | `payload_len` | audio bytes | PCM16 must have even length |

The page decodes PCM16 into WebAudio buffers and plays them sequentially; Opus chunks are
not decoded by the page (honest notice).

### Phone → desktop intents (JSON text; validated, queued once)

| intent | fields | notes |
|---|---|---|
| `prompt` | `text` (1..4000 chars after trim), optional `context:{selection?,proposal_id?}` (≤160 chars) | queued |
| `voice_start` / `voice_stop` | — | queued (and drive the relay's utterance queue); `SCA1` audio frames on the interface socket carry the mic while active (codec 0 PCM16 16 kHz) |
| `interrupt` | — | relay clears TTS on every phone (`tts_stop reason:"interrupt"`), then queues intent |
| `cancel_run` | — | relay clears TTS (`tts_stop reason:"cancel_run"`), then queues intent |
| `proposal_accept` | `id` (1..128 chars, no control chars) | first proposal action per id wins; duplicate → `already_decided`, not queued |
| `proposal_reject` | `id` | same idempotency rule |
| `proposal_edit` | `id`, optional `text` (≤4000 chars; empty omitted) | same idempotency rule; edit counts as first decision |
| `tab` | `name` in `talk|review|camera|view` | queued |
| `camera_start` / `camera_stop` | — | queued (the page uses the camera-role socket on the Camera tab) |
| `ping` | — | answered directly with `pong`; not queued |

Unknown fields are ignored; invalid intents answer `bad_intent`, malformed/unknown/oversized
control text answers `bad_control`, socket stays open. Existing device controls `hello`,
`status`, `ack`, `error`, `stop` are still accepted. **Proposal idempotency**: the relay
records the first decision per proposal id (accept/reject/edit) in a 512-entry FIFO map;
duplicates get `already_decided`; states listing a proposal accepted/rejected record a
desktop decision so stale taps are refused locally. Pending snapshots never clear a
decision. The desktop remains the authority.

### Control API for the interface (loopback or token, same trust model as `/api/status`)

| route | behaviour |
|---|---|
| `POST /api/interface/state` | body = `scarpa.phone/1` snapshot (≤256 KiB). `seq` strictly increases: `seq > last` → 200 `{ok:true,seq,duplicate:false,broadcast,proposal_updates,last_state_seq}`; identical retransmit → 200 `{ok:true,duplicate:true,broadcast:0}`; older or equal-different → **409 `stale_seq`** (`got_seq`, `last_state_seq`). Invalid → 400 `invalid_state`; over cap → 413 `state_too_large`. latest kept for late joiners. |
| `GET /api/interface/events?after=<seq>&limit=<n>` | JSON array of events with `seq > after`, oldest first (`after=0`, `limit=256` default/max). Event: `{seq, at_ms, device_id, device, type, text?, context?, id?, name?}`. Non-consuming; 256-entry ring (oldest evicted; gaps show as seq jumps); invalid args → 400 `bad_request`. Immediate (poll; no long-poll). |
| `GET /api/interface/audio?after=<id>&limit=<n>` | non-consuming push-to-talk utterance queue (`after=0`, `limit=256` default/max): `{schema:"scarpa.phone.audio/1", utterances:[{id, device, codec, sample_rate, duration_ms, pcm16_base64}], dropped, next_after}`. Finalized utterances with `id > after`, oldest first, up to `limit`; `next_after` is the last returned id (or echoes `after` when empty). Codec 0 (PCM16 mono 16 kHz) carries base64 PCM16; codec 1 (WebM/Opus) is reported unsupported with `sample_rate:0`, `duration_ms:0`, `pcm16_base64:""` (never decoded/stored). Invalid args → 400 `bad_request`. |
| `GET /api/interface/audio/latest` | same `scarpa.phone.audio/1` envelope with at most the newest utterance (empty `utterances` before the first); non-consuming. |
| `POST /api/interface/say` | forward TTS chunks as `SCV1` to every connected interface phone. JSON: `{"audio_base64","codec":"pcm16"|"opus"|0|1,"sample_rate":16000,"timestamp_us"?}` or `{"chunks":[…],"codec"?,"sample_rate"?}`; raw binary: one chunk with query `codec`, `sample_rate`, optional `timestamp_us`. Caps ≤8 chunks/request, ≤1 MiB/chunk, ≤2 MiB decoded total/request, 4 MiB body, rate 8000–48000, PCM16 even, non-empty. 200 `{ok:true,chunks,seqs,epoch,phones,queued,dropped,speaking:true}`; per-phone enqueue failures counted in `dropped`; live only (no phones → dropped, never queued). Errors 400 `invalid_tts`/`unsupported_codec`/`invalid_sample_rate`, 413 `tts_too_large`. |
| `DELETE /api/interface/say` | stop TTS via the stop watch → 200 `{ok:true,stopped:true,phones,speaking:false}`; every phone gets `tts_stop {reason:"stopped",epoch}` even if its audio queue is full. |
| `GET /api/interface/status` | `{schema:"scarpa.relay.interface-status/1", connected_phones, phones:[{device_id,name,remote,connected_at_ms,last_audio_ms,audio_chunks,audio_bytes,streaming,tts_queued_bytes}], last_state_seq, state_published, last_intent_seq, queued_events, oldest_event_seq, decided_proposals, duplicates_rejected, tts:{speaking,epoch,last_seq,chunks_sent,dropped,queued_bytes_total,max_queued_bytes_per_phone,max_queued_bytes_total}, audio:{utterances,retained_bytes,max_utterances,max_bytes,max_utterance_bytes,max_utterance_duration_ms,max_utterance_pcm_bytes,last_id,next_id,finalized,dropped,evicted,partial_discarded,dropped_no_start,dropped_overflow,dropped_codec_mismatch,dropped_empty,overflow_bytes,unsupported_codec_chunks,codec1_utterances,active_partials}}` |

### Validation bounds for state snapshots

| field | bound |
|---|---|
| body | ≤256 KiB |
| `plan.name`, `active_space`, sheet item | ≤120 chars; ≤32 sheets |
| `agent.id`, `agent.name`, `camera.device`, `proposal.agent` | ≤80 chars |
| `transcript` | ≤100 entries; id 1..=96 chars; text ≤2000 chars |
| `proposals` | ≤40; id 1..=128 chars, unique, no control characters; summary ≤500; `affected_ids` ≤32 (each 1..=64 chars); `register_delta` ≤300 |
| `register.*` | ≤32 items each, item ≤200 chars |
| `errors.error/warn/info` | ≤1 000 000 |
| TTS request/chunk | ≤8 chunks/request, ≤1 MiB/chunk, ≤2 MiB/request, rate 8000–48000 |
| TTS delivery | ≤2 MiB queued/phone, ≤8 MiB queued total, 64-slot audio queue/phone |
| PTT utterance | ≤60 s (1 920 000 bytes PCM16) and ≤2 MiB per utterance; ring ≤8 utterances / ≤16 MiB retained PCM; oldest evicted and counted (`dropped`, `evicted`); excess bytes truncated and counted |
| PTT audio gating | `voice_start` opens, `voice_stop` finalizes; audio without an open `voice_start` dropped/counted (`dropped_no_start`); disconnect/error/restart discards partial (`partial_discarded`); codec 1 metadata retained unsupported (`codec1_utterances`), never decoded |
| page TTS queue | ≤32 chunks, ≤8 MiB decoded Float32 |
| intent text | prompt/edit text ≤4000 chars, context strings ≤160 chars, proposal id ≤128 chars |
| events queue / decisions | 256 events ring; 512 proposal ids FIFO; 256 code-attempt source buckets |

### Caps and accounting (camera/mic relay)

| limit | value | behaviour on violation |
|---|---|---|
| hard fps cap | 30 (`config.fps_cap`) | frames < 1/30 s after last accepted are dropped, acked `accepted:false, reason:"fps_cap"`, counted in `dropped_frames` / `total_dropped` |
| negotiated target fps | 12 (`--fps`) | sent as `negotiate.fps`; camera tab offers 5–30 fps |
| frame side | 4096 hard, `--max-width` 1280 default | `dimension_too_large`, counted rejected |
| frame payload | 8 MiB | `payload_too_large`, counted rejected |
| audio payload | 1 MiB | `payload_too_large`, counted audio_rejected for `SCA1` magic |
| WebSocket message | 8 MiB + 64 KiB | transport closes that connection |
| devices | `--max-devices` 8 default, max 64 | handshake `503 max_devices` (interface + camera sockets count) |
| frame ring | 8 frames / 64 MiB payload | oldest evicted (`frames.ring_evicted`); single frame > ring byte cap not retained |
| event log | 200 entries (status tail 100) | oldest dropped |
| pairing-code failures | 5 wrong per source → 60 s lock for that source | `429 too_many_attempts`; other sources unaffected; code single-use |
| TTS queued bytes | 2 MiB/phone, 8 MiB total | further frames dropped and counted; stop/control never queued behind audio |

## Snapshot output (`--out DIR`)

- Each accepted frame is persisted **atomically**: a unique hidden temp sibling
  `.frame-<seq>.<ext>.<pid>.<n>.tmp` is created with `create_new` (never follows a
  symlink), written, flushed and `sync_all`ed, then atomically replaces the final
  `frame-<8-digit ingest seq>.<jpg|png|rgb>` (`MoveFileExW(REPLACE_EXISTING |
  WRITE_THROUGH)` on Windows, `rename(2)` elsewhere). Final names never point at partial
  data. On any failure the temp is removed and a pre-existing final file is untouched; a
  hard crash may leave only hidden `.frame-*.tmp` dotfiles, never a partial `frame-*` file.
- **Ack semantics**: with `--out`, `ack accepted:true` is sent only after successful
  persist and includes `saved:true` and `ingest_seq`. If confinement or persistence fails,
  the relay sends `error {code:"snapshot_write_failed"}` and `ack {accepted:false,
  reason:"snapshot_write_failed", saved:false}` and does **not** accept the frame (no ring
  push, no accepted counter; `frames_rejected` and `snapshot_write_errors` increment). The
  failed frame consumes its ingest sequence (the next persisted frame may be
  `frame-00000002.jpg`). Without `--out` no `saved` field is sent and nothing is written.
- Filenames come only from the relay's sequence/format. `confine_join` refuses empty names,
  separators, `:`, `..`, control chars, trailing dots/spaces, Windows reserved names,
  absolute paths, existing symlinks and directories; `DIR` is created and canonicalized.
  Replacing an existing file atomically replaces the directory entry (does not follow a
  symlink swapped in later), closing most of the old TOCTOU window; same-user directory
  races remain a documented local limit.
- Audio (camera/mic or interface push-to-talk) and TTS are **never** written to disk. TLS
  keys live only in memory. Transcript/proposal text exists only in the latest snapshot in
  relay memory and in the bounded intent queue. `DIR` grows without bound per frame; opt-in
  and operator-owned cleanup.

## Security and privacy notes

- **No cloud, no telemetry, no outbound calls.** Runtime dependencies contain no HTTP
  client; the only TCP client is `status`, which refuses non-loopback hosts and only
  accepts the local ephemeral certificate on loopback. The only UDP socket is the LAN-IP
  route probe (`connect()` sends zero packets). The page has no external URLs, fonts,
  scripts, images or analytics; its only network calls are same origin (`fetch('/api/pair')`,
  WebSockets via `wsUrl`). Tests scan sources and page for forbidden endpoints/clients.
- **The phone only requests; the desktop decides.** Intents are queued; the relay never
  executes proposals; cards move only on desktop state. Idempotency is a duplicate guard.
- **Pairing code**: single use; per-source lockout 5/60 s; code reuse `code_used`; token
  unaffected by code usage/lockout. Rotate/restart for a fresh code.
- **LAN only, ephemeral trust.** Default bind `0.0.0.0` with ephemeral self-signed cert;
  fingerprint printed (`sha256:<64 hex>`), carried in the QR payload (`&fp=<64 hex>`) and
  displayed by the page from `?fp=` for comparison. `--no-tls` is refused on non-loopback
  binds unless `--allow-insecure-lan` is passed explicitly (plaintext on WiFi).
- **Capture privacy**: Stop, socket close/error, fatal revoke, hidden visibility,
  `pagehide` and `beforeunload` all stop tracks/recorders/PCM processors/timers and send
  `voice_stop` best effort; hidden visibility and page exit also close the TTS gate and
  silence local playback. Push-to-talk audio is streamed live, never stored in history
  or on disk.
- **Bounds**: camera ring 8 frames/64 MiB; WS message 8 MiB+64 KiB; audio 1 MiB; TTS 1 MiB/
  chunk, 2 MiB/request, 2 MiB queued/phone, 8 MiB total; 64-slot audio queue; control text
  16 KiB; state 256 KiB; events 256; decisions 512; code-attempt buckets 256; max devices 8.
- **Inputs are data.** State strings render with `textContent`/DOM nodes; proposal ids
  are stored in a `Map`; control characters in state proposal ids are refused. Frame
  payloads are opaque bytes; TTS payloads are length/codec/rate checked only. The
  `?debug=1` test hook is off by default.
- **Rate limits**: camera 30 fps; code per-source 5/60 s; no per-IP connection limit; a LAN
  peer can consume device slots or the intent queue (bounded).

## Screenshots and optional browser checks

`loop/relay/screenshots/` holds headless mobile-viewport captures (390×844 CSS px via CDP
device metrics) of the demo state through the real `applyState` path:

| file | bytes | view |
|---|---:|---|
| `screenshots/talk.png` | 53 984 | Talk light (Proposing banner, transcript, composer, quick actions) |
| `screenshots/review.png` | 60 077 | Review light (register chip, two pending cards, recently decided, Error Inbox) |
| `screenshots/camera.png` | 45 264 | Camera light (viewfinder illustration, badges, desktop sensor, relay controls) |
| `screenshots/view.png` | 42 004 | View light (placeholder plate, planned rows, Session box) |
| `screenshots/talk-speaking.png` | 52 934 | Talk light with `demo_status=speaking` |
| `screenshots/talk-dark.png` | 54 065 | Talk dark (Tokyonight) |
| `screenshots/review-dark.png` | 60 576 | Review dark |
| `screenshots/camera-dark.png` | 44 756 | Camera dark |
| `screenshots/view-dark.png` | 42 742 | View dark |

Regenerate with plain Node 22+ and Chrome/Edge (no npm; `CHROME_PATH` optional):

```powershell
cd loop\relay
$page = "file:///C:/Users/ravip/River%20Pilot/scarpa-paper-loop/loop/relay/assets/index.html"
node scripts\phone_shot.mjs "$page?demo=state&tab=talk" screenshots\talk.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=review" screenshots\review.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=camera" screenshots\camera.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=view" screenshots\view.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=talk" screenshots\talk-dark.png dark
```

`scripts\phone_e2e.mjs <scarpa-relay exe>` is the optional real-browser check (headless
Chrome/Edge + fake camera/mic, CDP, page opened with `&debug=1`): 56 checks covering state
delivery (including before join), Review accept → queued intent, state updates, PCM16/Opus
TTS handling, TTS stop gate/epoch logic (late frames after `tts_stop`, stale `tts_begin`,
state `speaking:false`), fake-camera capture + `SCF1` ingest, `visibilitychange` capture and
local TTS teardown (gate closed, queued audio discarded, late `SCV1` ignored), `pagehide`
teardown, `pageshow` reconnect without leaks, prototype-key proposal ids, stale
`proposal_update` guard, push-to-talk `SCA1` audio, per-device revoke while listening, and
no uncaught page exceptions. See the build report for the measured run.

## Limitations and deferred

Implemented: camera/mic relay v0; interface bridge (state validation + ordered fan-out,
intent queue + after-seq, proposal idempotency, SCV1 TTS forwarding with epochs/reliable
stops/lock-protected byte budgets, interface status); embedded four-tab phone interface
(PTT hold/tap, typed prompts, quick actions, proposal cards, register chip, Error Inbox
summary, gated PCM16 playback, honest Opus notice, camera tab, View placeholder, pairing
view, theme tokens, safe areas, capture teardown, hidden-page TTS stop, demo bootstrap);
atomic `--out` snapshots; QR fingerprint payload; single-use code + per-source lockout;
`--no-tls` loopback policy; Phase 2 relay addition — push-to-talk utterance queue and
`/api/interface/audio` delivery, page PTT prefers codec 0 PCM16 16 kHz; `--version` with
platform/target output; **152 Rust tests** (129 implementer tests including 4 seeded
property loops, the TTS-accounting concurrency stress test, 9 audio-delivery tests and 2
version/portability tests, plus **23 independent-pod tests** in
`tests/independent_tests.rs`; the Review 008b P1-4 independent test pod is complete and
passed review 009b) and **59 browser E2E checks**.

Deferred / not done (honest list):

- **Desktop agent/UI wiring (Phase 2)**: the relay now delivers push-to-talk utterances on
  `/api/interface/audio`; the desktop bridge consuming them (and consuming
  `/api/interface/events`) is a separate slice. Accepting on the phone still only queues a
  request.
- **ASR/TTS engines (Phase 3)**: no speech recognition or synthesis; the page streams
  push-to-talk audio and plays supplied PCM16 `SCV1`; Opus TTS is forwarded but not decoded.
- **View overlay (Phase 4)**: placeholder + Session box only.
- **Real phone on WiFi** not verified: evidence is loopback Rust tests + headless Chrome
  (CDP, fake media devices, 390×844). iOS/Android hardware certificate UX, permissions,
  real camera encoder, MediaRecorder/PCM paths, audio unlock, keyboard/safe areas, background
  policy and WiFi throughput remain device-lab checks.
- **No long-poll / `/ws/desktop`**; polling `after=<seq>` only. **TTS live-only** (no queue
  for later phones; drops counted). **Decision map** 512/session and pending snapshots
  never clear decisions (use a new proposal id to re-decide from the phone). **Interface
  mic audio** transport (`SCA1` ACK/counts) is still accepted at any time on audio-capable
  roles; only `role=interface` audio opens/appends utterances and audio without
  `voice_start` is dropped/counted, never queued. **PTT audio** is retained in memory in
  the bounded utterance ring (not on disk) until evicted; codec 1 is reported unsupported
  and never decoded. **Code limit** is per-source only
  (many source IPs can still guess; code is single-use so a second phone needs the token or
  a rotate). **mDNS**, QR PNG, native app, WebRTC, push notifications, offline cache,
  multiple desktops, IPv6 LAN advertisement: not built.
- **Ctrl+C** handler exists; automated shutdown uses `--once`, `request_shutdown` and close
  frames. Loopback control API is unauthenticated by design; token visible in URL/QR; camera
  frames are opaque; `--out` disk growth unbounded; crash leaves hidden `.frame-*.tmp`
  files; same-user directory races remain; TLS handshake/HTTP tasks unbounded; open WS
  survives token expiry; loopback status client trusts any cert (loopback only).

## Layout

| File | Contents |
|---|---|
| `src/protocol.rs` | `SCF1`/`SCA1`/`SCV1` headers encode/strict decode, caps, JSON control messages (`ack.saved`) |
| `src/interface.rs` | `scarpa.phone/1` state types + validation, intents, event queue, proposal decisions, TTS epochs/locked budgets/stop watch, PTT utterance ring/caps/`scarpa.phone.audio/1`, `InterfaceStatusReport` |
| `src/token.rs` | CSPRNG token/code, constant-time compare, single-use `redeem_code`, expiry, revoke, rotate, per-source `CodeLimiter`, pairing/QR-fingerprint URLs |
| `src/tls.rs` | ephemeral rcgen certificate, SHA-256 fingerprint, rustls server config, loopback status client config |
| `src/net.rs` | bind parsing, LAN IPv4 route probe, advertised/loopback hosts, certificate SANs |
| `src/qr.rs` | ASCII and SVG QR rendering |
| `src/ring.rs` | bounded frame ring buffer |
| `src/registry.rs` | device registry, roles/names, fps, streaming window, device stats |
| `src/files.rs` | `OutDir`, `confine_join`, atomic temp+fsync+replace snapshot writes |
| `src/state.rs` | config (incl. `--no-tls` loopback policy), shared state, auth/code limiter, events, status, interface bridge + TTS budget fields |
| `src/server.rs` | axum router, control API + interface handlers, camera/mic loop, interface phone loop (biased reliable control), TLS listener, `RelayServer` |
| `src/client.rs` | loopback-only blocking HTTPS/HTTP status client |
| `src/page.rs` + `assets/index.html` | embedded phone interface page (the only JS) |
| `src/error.rs` | typed `RelayError` with codes, HTTP statuses and CLI stderr lines |
| `src/main.rs` | CLI `serve` / `status` / `--version`, startup output (fingerprint/QR payload), event log, Ctrl+C |
| `build.rs` | bakes `SCARPA_VERSION` (root `VERSION` else `0.1.0`) and `SCARPA_TARGET` at build time |
| `examples/frame_probe.rs` | manual loopback load probe used for camera measurements |
| `scripts/phone_shot.mjs`, `scripts/phone_e2e.mjs` | optional Node 22+ headless Chrome screenshot / browser E2E helpers (no npm) |
| `screenshots/` | 390×844 headless captures (light + dark, Talk/Review/Camera/View, speaking demo) |
| `tests/` | 152 tests: protocol, token, ring, files, http, ws, tls, cli, interface (incl. PTT audio delivery), property, invariants, version/portability, independent pod (`independent_tests.rs`, 23) |

North-star: consulted — the interface and bridge claim only what is measured:
`streaming`/`sensing`/measured `fps`, remote status hides pairing secrets, `view` is a
future placeholder, Opus TTS is refused honestly in the page, demo state is labelled
synthetic and sends nothing, proposal cards wait for desktop state instead of pretending
local acceptance, QR fingerprint/policy/limits are stated exactly, and deferred/unverified
items are listed rather than implied.
