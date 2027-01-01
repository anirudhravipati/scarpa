# scarpa-relay

Local WiFi device relay for the Scarpa paper loop (`loop/relay`, crate `scarpa-relay`, lib
`scarpa_relay` + binary `scarpa-relay`). A LAN-only HTTPS + WebSocket server on the desktop
pairs phones (or other devices on the same WiFi) and serves two surfaces over the same
pairing token:

1. **Camera / microphone relay** (`relay.md`, v0): `role=camera|mic|view` devices stream
   JPEG/PNG/RGB frames (`SCF1`) and audio (`SCA1`) into a bounded in-memory frame ring with
   optional snapshot files.
2. **Phone interface** (`phone-interface.md`, Phase 1 — this slice): the embedded phone
   page is the architect's handheld companion to the agent — four bottom tabs **Talk ·
   Review · Camera · View** — driven by `scarpa.phone/1` state snapshots published by the
   desktop, sending typed/voice intents (prompt, push-to-talk, proposal accept/reject/edit,
   interrupt, cancel run), and playing desktop TTS audio (`SCV1` binary frames).

The embedded phone page is the only JavaScript in the product: one static self-contained
`assets/index.html` with no npm build, no external assets and no cloud calls. The relay is a
**bus**: the desktop agent host/UI publishes state and consumes phone intents; the phone can
only **request** actions — it never executes an approval and cannot raise permissions.

Status: bounded v0 + interface Phase 1, implemented and tested on loopback (HTTP, WebSocket,
TLS, WSS, interface bridge) and exercised in headless Chrome through the DevTools protocol
with fake media devices. **Not yet run against a real phone on WiFi**, and the desktop agent
host/UI wiring, ASR/TTS engines and View overlay are later phases — see
[Limitations and deferred](#limitations-and-deferred). Normative contracts:
[docs/paper-loop/relay.md](../../docs/paper-loop/relay.md),
[docs/paper-loop/phone-interface.md](../../docs/paper-loop/phone-interface.md). Build
reports: [docs/research/relay-build.md](../../docs/research/relay-build.md) (Phase 0) and
[docs/research/relay-phone-build.md](../../docs/research/relay-phone-build.md) (Phase 1).

## Build and test

```powershell
. .\scripts\env.ps1          # CARGO_TARGET_DIR etc. (worktree/caches on C:)
cd loop\relay
cargo test                   # 99 tests, 0 failed (debug; execution ~6 s, wall ~22 s with recompile)
cargo build --release        # binary: $env:CARGO_TARGET_DIR\release\scarpa-relay.exe
```

Exact versions are pinned in `Cargo.toml` and `Cargo.lock` (`axum 0.8.9`, `tokio 1.55.1`,
`rustls 0.23.46`, `tokio-rustls 0.26.6`, `rcgen 0.14.12`, `qrcode 0.15.0`, `sha2 0.10.9`,
`base64 0.22.1`, `getrandom 0.3.4`, `serde`/`serde_json`; test-only `tokio-tungstenite
0.29.0`, `futures-util 0.3.34`). Optional dev scripts under `scripts/` use plain Node 22+
built-ins and Chrome/Edge (no npm packages).

## Run

```powershell
scarpa-relay serve                         # HTTPS on 0.0.0.0:47653, prints URL/token/code/fingerprint
scarpa-relay serve --qr                    # also prints an ASCII QR of the LAN pairing URL
scarpa-relay serve --qr-out pairing.svg    # also writes the pairing URL QR as an SVG file
scarpa-relay serve --out .\frames          # save accepted frames as frames\frame-00000001.jpg ...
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
   `/join?token=...` opens the interface directly. Opening `/` without a token shows the
   pairing view: paste the token **or** enter the 6-digit code (exchanged for the token via
   `POST /api/pair`) and a device name.
3. Accept the self-signed certificate warning once after comparing its SHA-256 fingerprint
   with the `cert` line on the desktop (the certificate is new every run; browsers need
   HTTPS for `getUserMedia` on a LAN address).
4. The page connects to `/ws/phone?token=...&device=...` as `role=interface`. The header
   pill shows **Live** (green), **Connecting…**, **Reconnecting… n**, **Pairing refused** or
   **Demo — synthetic**; tap it when not connected to retry or re-pair. While disconnected
   the last state stays visible and the banner is marked as stale; there is no offline
   cache across reloads.
5. **Talk**: the top banner shows the agent status (`Idle` · `Listening` · `Thinking` ·
   `Proposing` · `Speaking`) with a solid red Listening and solid primary Speaking banner;
   transcript bubbles are driven by `state.transcript`. **Hold** the big talk button to
   speak (release to stop) or **tap** it to toggle listening; while listening the phone
   sends `voice_start`, streams `SCA1` microphone audio on the interface socket and sends
   `voice_stop` on stop. Audio is streamed only; it is never stored in the transcript or
   on disk. Typed input + Send is the fallback; quick actions ("What's selected?",
   "Summarise the plan", "Explain last change") send prompts. **Interrupt** stops TTS
   playback and sends `interrupt`; **Cancel run** stops playback and sends `cancel_run`.
   Reply audio arrives as `SCV1` PCM16 chunks and plays through WebAudio; a tap anywhere
   unlocks sound if the browser suspended audio (`Play audio` button appears when queued).
   Opus TTS chunks are **not** decoded by the page — it shows an honest notice instead.
6. **Review**: register chip `FACTS · DERIVED · ESTIMATES · PROPOSED · not claimed` (counts
   from `state.register`), pending proposal cards (agent, summary, affected ids, register
   delta) with **Accept / Reject / Edit** (Edit opens Talk with a proposal-edit context
   chip and sends `proposal_edit {id, text}` on submit; without text it sends
   `proposal_edit {id}`), short "Recently decided" history, and the Error Inbox summary
   (counts by severity, expandable; full rows stay on the desktop). Cards are state-driven:
   tapping Accept only queues an intent and shows "Sent to the desktop — waiting for
   confirmation"; the card moves to history when the desktop publishes the decision. A
   duplicate action is refused by the relay with `already_decided`.
7. **Camera**: the existing paper-sensor controls live here — live viewfinder, red
   **SENSING** / neutral **NOT SENSING** badge, calibration badge (`Calibration known` /
   `Calibration unclaimed` / `not reported` from `state.camera`), desktop sensing /
   device / last-frame age, resolution and fps selectors, "Also send microphone",
   Start sensing / Stop, local frame/byte/skipped/ack stats. Camera streaming opens a
   second WebSocket as `role=camera` (`/ws?token=...&device=<name> camera&role=camera`)
   with the same token, so it uses one extra device slot while streaming.
8. **View**: honest placeholder — the aligned plan/proposal ghost overlay on the camera
   feed is planned for Phase 4 (paper pose tracking); the tab explains this and draws a
   labelled geometry diagram, never fake data.
9. **Demo for screenshots / UI checks**: `/?demo=state` (optionally `&tab=talk|review|camera|view`
   and `&demo_status=idle|listening|thinking|proposing|speaking`) injects a synthetic sample
   state through the same `applyState` render path with no server, labelled **Demo —
   synthetic**; controls show "Demo state — nothing is sent to a desktop." and camera/voice
   capture stays off.
10. Theme follows `prefers-color-scheme`: Catppuccin light / Tokyonight dark tokens from
    `docs/DESIGN.md`; 44 px minimum targets, safe-area insets, no hover-only controls,
    150–180 ms state transitions, reduced-motion honoured. Stop camera/mic with **Stop** /
    the talk button; mobile browsers throttle background tabs, so keep the page in front
    while sensing.

## CLI

```
scarpa-relay serve [--port N] [--bind IP] [--out DIR] [--fps N] [--max-width N]
                   [--token auto|TOKEN] [--qr] [--qr-out FILE.svg] [--no-tls] [--once]
                   [--max-devices N] [--token-ttl SECS]
scarpa-relay status [--port N] [--host 127.0.0.1] [--token TOKEN]
scarpa-relay --help
```

| Option | Default | Meaning |
|---|---|---|
| `--port N` | `47653` | TCP port; `0` binds an OS-assigned port and prints it (tests) |
| `--bind IP` | `0.0.0.0` | IP literal only (no hostnames): `0.0.0.0` = all LAN interfaces, or a specific LAN/loopback IP |
| `--out DIR` | off | create DIR and save each accepted camera frame as `frame-<8-digit ingest seq>.<jpg\|png\|rgb>` (TTS audio is never written) |
| `--fps N` | `12` | negotiated target fps (1..30); the hard accepted-frame cap stays 30 (`config.fps_cap`) |
| `--max-width N` | `1280` | maximum camera frame side in pixels (64..4096); caps width and height |
| `--token auto\|TOKEN` | `auto` | `auto` = random 128-bit token per run; fixed tokens must be 8–128 chars of `[A-Za-z0-9_-]` |
| `--qr` | off | print the pairing URL as a terminal ASCII QR (Dense1x2 half-blocks) |
| `--qr-out FILE.svg` | off | write the pairing URL QR as an SVG file |
| `--no-tls` | off | **dev/localhost only**: plain HTTP; browsers refuse camera/mic on plain HTTP over a LAN |
| `--once` | off | exit after the first connected device (including an interface phone) disconnects (test hook) |
| `--max-devices N` | `8` | maximum simultaneously connected devices/connections (1..64); interface + camera sockets each count |
| `--token-ttl SECS` | `1800` | session token + pairing code lifetime; after it, new joins are refused `token_expired` |

`status` is loopback-only (`127.0.0.1`, `::1` or `localhost`; any other `--host` is a usage
error). It tries HTTPS first and falls back to plain HTTP when the relay runs `--no-tls`.
It prints the `/api/status` JSON pretty-printed; `--token` adds `Authorization: Bearer`.

Exit codes: `0` success; `1` typed failure printed to stderr as
`scarpa-relay for <path|addr>: <reason>`; `2` usage error as
`scarpa-relay for usage: <reason>`. Ctrl+C requests graceful shutdown (devices receive
`server_shutdown` + close, listener stops, exit 0). Graceful shutdown is covered by tests
through `--once`, `request_shutdown` and connected-device close tests; Ctrl+C itself is
implemented with `tokio::signal::ctrl_c` but not automated-tested on Windows.

## Pairing and trust

- **Token**: 16 bytes from the OS CSPRNG (`getrandom`) → 32 lowercase hex chars (128 bits),
  regenerated every run, compared in constant time.
- **Code**: uniform random 6 digits, rejection-sampled. `POST /api/pair {"code":"123456"}`
  or `WS ...?code=123456` exchanges it for the current token. After 5 wrong attempts the
  code locks for 60 s (`too_many_attempts`); a correct exchange resets the counter.
- **Expiry**: token and code share one expiry (`--token-ttl`, default 1800 s). Expired
  credentials are refused `token_expired`. Expiry is checked at handshake / control-API
  authentication; an already-open WebSocket is not cut off merely because the join
  credential expires (use revoke to cut it).
- **Rotation**: `POST /api/token/rotate` issues a new token + code and fresh expiry; the old
  token is refused for new joins, existing connections stay.
- **Revocation**: `POST /api/revoke` with `{}` revokes the session token and signals every
  connected device (camera or interface) with a `token_revoked` error + close frame 1008;
  new joins are refused `403 token_revoked` while loopback control stays available. A body
  `{"device_id":"dev-1"}` disconnects only that device; the token stays valid.
- **TLS**: ephemeral ECDSA P-256 self-signed certificate (rcgen + ring) per server start,
  SANs `localhost`, `127.0.0.1`, `::1`, the bound IP and the detected LAN IPv4; TLS 1.2/1.3
  via rustls. SHA-256 fingerprint of the DER certificate is printed (`cert sha256:<hex>` and
  colon form). No trust store, no CA, no persistence to disk.
- **LAN address**: the default-route IPv4 is found with the UDP `connect` route-lookup
  trick against TEST-NET-1 `192.0.2.1:9` — a UDP `connect` sends zero packets. If no route
  exists the LAN URL is omitted and the local URL is printed.

## Protocol — camera/microphone relay (v0)

All integers are little-endian. Binary messages are decoded strictly with bounds checks
and no allocation beyond the received message; a malformed message gets a typed `error`
control reply and the connection stays open (oversized transport frames are closed by the
WebSocket layer).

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
| 26 | `payload_len` | image bytes | treated as opaque bytes (not decoded or re-encoded) |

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

`code=<6 digits>` may replace `token`. `device` is optional (default `phone`) and limited
to 1–48 chars of ASCII letters, digits, space, `_`, `-`, `.`. `role` is required:
`camera` may send frames and audio; `mic` may send audio only; `view` may send neither;
`interface` is the phone interface role (see below — audio only, frames refused).

## Protocol — phone interface (`scarpa.phone/1`)

`WS /ws/phone?token=...&device=<name>` (equivalent to `/ws?...&role=interface`; passing
`role` other than `interface` to `/ws/phone` is refused `400 invalid_role`). Same token or
6-digit code auth, expiry, revocation and max-device limit as `/ws`. On connect the relay
sends `negotiate`, `status`, then the latest `state` snapshot if one has been published.

### Desktop → phone messages (JSON text, plus binary `SCV1`)

- `state` — full snapshot, idempotent to apply (older `seq` ignored by the page):
  `{"type":"state", "schema":"scarpa.phone/1", "seq":u64, "plan":{"name","sheets":[…],
  "active_space"}, "agent":{"id","name","status":"idle|listening|thinking|proposing|speaking"},
  "transcript":[{"id","role":"user|agent|system","text","at_seq"}],
  "proposals":[{"id","agent","summary","affected_ids":[…],"register_delta",
  "state":"pending|accepted|rejected","created_seq"}],
  "register":{"facts":[…],"derived":[…],"estimates":[…],"proposed":[…],"not_claimed":[…]},
  "errors":{"error","warn","info"}, "camera":{"sensing","calibration":"known|unclaimed",
  "device","last_frame_ms"}, "tts":{"speaking","seq"}}`. Missing optional sections default
  (empty arrays, `agent.status: "idle"`, `camera.calibration: "unclaimed"`, `tts.speaking:
  false`); malformed enums/types are refused.
- `proposal_update` — `{"type":"proposal_update","id","state","seq"}` sent for each
  proposal whose state changed between two published snapshots.
- `ack` — `{"type":"ack","ok":true,"kind":"prompt|voice_start|…|proposal_accept|…",
  "seq":<event seq>,"id"?:<proposal id>}` for a queued intent, or `{"type":"ack","ok":false,
  "kind","id","reason":"already_decided"}` for a duplicate proposal action. Audio frames
  are acknowledged as `{"type":"ack","kind":"audio","seq":u32,"accepted":bool}` (camera
  relay style); the page ignores those for UI.
- `error` — `{"type":"error","code","message"}` (`bad_intent`, `bad_control`,
  `role_not_allowed`, `token_revoked`, `device_revoked`, `server_shutdown`, …). Fatal
  codes are followed by close frame 1008.
- `pong` — `{"type":"pong","at_ms","last_state_seq","last_intent_seq"}` reply to `ping`.
- `tts_stop` — `{"type":"tts_stop","reason":"stopped|state|interrupt|…"}` clears the
  playback queue on every phone.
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

  The page decodes PCM16 into WebAudio buffers (using the header sample rate) and plays
  them sequentially; **Opus chunks are not decoded by the page** — it shows an honest
  notice and counts them. The phone never sends `SCV1`; `decode_binary` on device sockets
  rejects it as `bad_magic`.

### Phone → desktop intents (JSON text; validated, queued once)

| intent | fields | notes |
|---|---|---|
| `prompt` | `text` (1..4000 chars after trim), optional `context:{selection?,proposal_id?}` (each ≤160 chars) | queued |
| `voice_start` / `voice_stop` | — | queued; `SCA1` audio frames on the same interface socket carry the microphone while active (interface role allows audio; not gated by the relay) |
| `interrupt` | — | relay clears TTS on every phone (`tts_stop reason:"interrupt"`), then queues the intent |
| `cancel_run` | — | queued |
| `proposal_accept` | `id` (1..128 chars, no control chars) | first proposal action per id wins; duplicate → `ack {ok:false, reason:"already_decided"}` and not queued |
| `proposal_reject` | `id` | same idempotency rule |
| `proposal_edit` | `id`, optional `text` (≤4000 chars; empty treated as absent) | same idempotency rule; edit counts as the first decision |
| `tab` | `name` in `talk|review|camera|view` | queued (other names → `bad_intent`) |
| `camera_start` / `camera_stop` | — | queued; the embedded page uses the camera-role socket on the Camera tab instead |
| `ping` | — | answered directly with `pong`; **not** queued |

Unknown fields on an intent are ignored; missing/wrong-typed fields, empty text, too-long
text/context, unknown tabs or ids are refused `error {code:"bad_intent"}` and not queued.
Malformed JSON, missing string `type`, unknown message types and control text over 16 KiB
are `bad_control`. The existing device controls `hello`, `status`, `ack`, `error`, `stop`
are still accepted on an interface socket. The socket stays open after refusals.

**Proposal idempotency (relay side).** The relay records the first decision per proposal
id: `proposal_accept`, `proposal_reject` or `proposal_edit`. A second action from any
phone for that id gets `ack {ok:false, reason:"already_decided"}` and is not queued again.
A published state that lists a proposal as `accepted` or `rejected` also records a
desktop decision for that id, so a stale pending card tapped later is answered
`already_decided` without bothering the desktop. Decisions persist for the server session
in a bounded FIFO map (512 ids, oldest evicted); publishing a state that still lists a
proposal as `pending` does **not** clear a recorded decision. **The desktop remains the
authority**: the relay only deduplicates; it never applies a proposal. Use a new proposal
id for a revised proposal. Events carry the proposal id and device; the desktop's audit
log attributes the human approval.

### Control API for the interface (same trust rule as the rest of the control API)

Loopback peers are trusted; every other peer must present the session token
(`Authorization: Bearer`, `X-Scarpa-Token`, `?token=`). Remote token-authenticated callers
never receive pairing secrets.

| route | behaviour |
|---|---|
| `POST /api/interface/state` | body = `scarpa.phone/1` snapshot (≤256 KiB). `seq` must strictly increase: `seq > last` → 200 `{ok:true,seq,duplicate:false,broadcast:<phones>,proposal_updates,last_state_seq}` and fan-out; identical retransmit of `last` → 200 `{ok:true,duplicate:true,broadcast:0}` (not rebroadcast); older seq or same seq with different content → **409** `{ok:false,error:"stale_seq",got_seq,last_state_seq}`. Invalid schema/fields/bounds → 400 `invalid_state`; body over cap within the layer limit → 413 `state_too_large`. Holds the latest snapshot in memory (also for phones joining later). |
| `GET /api/interface/events?after=<seq>&limit=<n>` | JSON array of queued intents/events with `seq > after`, oldest first (default `after=0`, `limit=256`, max 256). Each event: `{seq, at_ms, device_id, device, type, text?, context?, id?, name?}`. Reading does not consume. Queue keeps the last **256** events (oldest evicted; a poller detects a gap by the seq jump). Invalid `after`/`limit` → 400 `bad_request`. Immediate (no long-poll blocking; poll with `after=<last seq>`). |
| `POST /api/interface/say` | forward TTS chunks as `SCV1` to every connected interface phone. JSON (`Content-Type: application/json`): `{"audio_base64":"…","codec":"pcm16"|"opus"|0|1,"sample_rate":16000,"timestamp_us"?}` or `{"chunks":[{…},…],"codec"?,"sample_rate"?}` (top-level codec/sample_rate are fallbacks). Raw binary (other content type): request body is one chunk with query `codec=pcm16|opus`, `sample_rate=16000`, optional `timestamp_us`. Caps: ≤8 chunks/request, ≤1 MiB/chunk, ≤2 MiB decoded total/request, 4 MiB body layer, sample rate 8000–48000, PCM16 even length, non-empty. 200 `{ok:true,chunks,seqs:[…],phones,queued,dropped,speaking:true}` (`queued`/`dropped` count per-phone enqueues; slow phones drop TTS when their bounded channel of 64 is full). Live only: with no phone connected, chunks are counted as dropped and never queued for later. Errors: 400 `invalid_tts` / `unsupported_codec` / `invalid_sample_rate`, 413 `tts_too_large`. |
| `DELETE /api/interface/say` | stop TTS: clear the active flag, queue `tts_stop {reason:"stopped"}` to every interface phone → 200 `{ok:true,stopped:true,phones,speaking:false}` |
| `GET /api/interface/status` | `{schema:"scarpa.relay.interface-status/1", connected_phones, phones:[{device_id,name,remote,connected_at_ms,last_audio_ms,audio_chunks,audio_bytes,streaming}], last_state_seq, state_published, last_intent_seq, queued_events, oldest_event_seq, decided_proposals, duplicates_rejected, tts:{speaking,last_seq,chunks_sent,dropped}}` |

Publishing a state with `tts.speaking: false` while relay TTS is active also broadcasts
`tts_stop {reason:"state"}`; `tts.speaking: true` marks TTS active. An `interrupt` intent
stops TTS on every phone before the intent is queued. The relay logs `tts_dropped` when
backpressure drops chunks (first-class counters in status).

### Validation bounds for state snapshots

| field | bound |
|---|---|
| body | ≤256 KiB (`MAX_STATE_BODY_BYTES`) |
| `plan.name`, `active_space`, sheet item | ≤120 chars; ≤32 sheets |
| `agent.id`, `agent.name`, `camera.device`, `proposal.agent` | ≤80 chars |
| `transcript` | ≤100 entries; id 1..=96 chars; text ≤2000 chars |
| `proposals` | ≤40; id 1..=128 chars, unique; summary ≤500; `affected_ids` ≤32 (each 1..=64 chars); `register_delta` ≤300 |
| `register.*` | ≤32 items each, item ≤200 chars |
| `errors.error/warn/info` | ≤1 000 000 |
| TTS | ≤8 chunks/request, ≤1 MiB/chunk, ≤2 MiB/request, sample rate 8000–48000 |
| intent text | prompt/edit text ≤4000 chars, context strings ≤160 chars, proposal id ≤128 chars |
| events queue | 256 events (ring); decision map 512 proposal ids (FIFO) |

### Caps and accounting (camera/mic relay)

| limit | value | behaviour on violation |
|---|---|---|
| hard fps cap | 30 (`config.fps_cap`) | frames arriving less than `1/30 s` after the last accepted frame are dropped, acked `accepted:false, reason:"fps_cap"`, counted in `dropped_frames` / `total_dropped` |
| negotiated target fps | 12 (`--fps`) | sent to the page as `negotiate.fps`; the camera tab offers 5–30 fps starting at 12 |
| frame side | 4096 hard, `--max-width` 1280 default | `dimension_too_large`, counted in `frames_rejected` |
| frame payload | 8 MiB (8 388 608) | `payload_too_large`, counted in `frames_rejected` |
| audio payload | 1 MiB (1 048 576) | `payload_too_large`, counted in `audio_rejected` (when the message carries `SCA1` magic) |
| WebSocket message | 8 MiB + 64 KiB (`MAX_WS_MESSAGE_BYTES`) | transport closes that connection; memory stays bounded |
| devices | `--max-devices` 8 default, max 64 | handshake `503 max_devices` (interface and camera sockets both count) |
| frame ring | 8 frames / 64 MiB payload | oldest frames evicted first; evictions counted in `frames.ring_evicted`; a single frame above the ring byte cap is not retained |
| event log | 200 entries in memory (`events` tail 100 in status) | oldest entries dropped |
| pairing-code failures | 5 wrong → 60 s lockout | `too_many_attempts` (HTTP 429) |
| interface outbound channel | 64 messages per phone | TTS frames dropped when full and counted (`tts_dropped`); control messages use `try_send` |

Accounting: a protocol-valid frame increments the device's `frames_received` and global
`frames.total_received`; then it is accepted, dropped by the fps cap, or rejected for
role/negotiated dimension. Malformed binary messages increment `frames_rejected` (or
`audio_rejected` for `SCA1`). `fps` is *measured* over a 2 s window and `0.0` until two
accepted frames exist. `streaming` means connected and an accepted frame/audio chunk
arrived within 5 s; global `sensing` means at least one device is streaming (an interface
phone streaming microphone audio counts as streaming). Interface phone audio stats are
visible in both `/api/status` (device `role:"interface"`) and
`/api/interface/status` (`phones[]`).

### Error codes (`error.code`, also the JSON `error` field on HTTP refusals)

| code | HTTP | meaning |
|---|---|---|
| `truncated` | 400 | header/magic shorter than required |
| `bad_magic` | 400 | binary message does not start with `SCF1`/`SCA1`/`SCV1` as expected |
| `reserved_non_zero` | 400 | frame `reserved` byte != 0 |
| `length_mismatch` | 400 | declared payload length differs from bytes carried |
| `payload_too_large` | 400 | declared frame > 8 MiB, audio > 1 MiB or TTS > 1 MiB |
| `unsupported_format` | 400 | frame format not 0/1/2 |
| `unsupported_codec` | 400 | audio/TTS codec not valid (0/1) |
| `zero_dimension` | 400 | frame width or height 0 |
| `dimension_too_large` | 400 | side > 4096 or > negotiated `--max-width` |
| `empty_payload` | 400 | zero-length frame/audio/TTS payload |
| `rgb_length_mismatch` | 400 | raw RGB payload != width×height×3 |
| `pcm_length_mismatch` | 400 | PCM16 payload has odd byte length (binary decode) |
| `invalid_sample_rate` | 400 | TTS sample rate outside 8000..=48000 |
| `bad_control` | 400 | malformed/oversized/unknown JSON control message |
| `bad_intent` | 400 | phone intent failed validation (WS `error`) |
| `invalid_state` | 400 | `scarpa.phone/1` snapshot invalid |
| `state_too_large` | 413 | state body > 256 KiB |
| `stale_seq` | 409 | state `seq` not greater than last accepted (or same seq, different content) |
| `invalid_tts` | 400 | malformed/invalid `/api/interface/say` request |
| `tts_too_large` | 413 | TTS chunk/request/body above cap |
| `missing_token` | 401 | no `token`/`code` supplied |
| `invalid_token` | 401 | token does not match the current session |
| `token_expired` | 401 | session token/code expired |
| `token_revoked` | 403 | session token revoked |
| `invalid_code` | 401 | wrong 6-digit pairing code |
| `too_many_attempts` | 429 | code locked after 5 wrong attempts |
| `invalid_device_name` | 400 | device name outside the allowed 1–48 chars |
| `invalid_role` | 400 | role not `camera`, `mic`, `view` or `interface` |
| `max_devices` | 503 | connected device limit reached |
| `unknown_device` | 404 | control-API selector names an unregistered device |
| `role_not_allowed` | — | WS-only: role may not send frames/audio |
| `unauthorized` | 401 | remote control API call without a token |
| `no_frame` | 404 | snapshot/latest requested before any matching frame |
| `unsafe_out_path` | — | snapshot filename failed path confinement |
| `snapshot_write_failed` | — | WS-only: `--out` write failed (frame still ingested) |
| `device_revoked`, `server_shutdown` | — | WS-only close reasons sent before close frame 1008 |

## HTTP control API

| route | auth | behaviour |
|---|---|---|
| `GET /`, `GET /join` | none | embedded phone interface page (`text/html; charset=utf-8`, `Cache-Control: no-store`, `nosniff`, `Referrer-Policy: no-referrer`); reads `token`, `code`, `device`, `role`, `tab`, `demo`, `demo_status` from the query string |
| `GET /ws` | token or code | camera/mic/view/interface WebSocket upgrade |
| `GET /ws/phone` | token or code | interface WebSocket upgrade (same as `/ws?...&role=interface`) |
| `POST /api/interface/state` | loopback or token | publish state snapshot (above) |
| `GET /api/interface/events` | loopback or token | queued intents/events after seq (above) |
| `POST /api/interface/say` / `DELETE /api/interface/say` | loopback or token | push / stop TTS (above) |
| `GET /api/interface/status` | loopback or token | connected phones, seqs, queue, TTS counters (above) |
| `POST /api/pair` | code | body `{"code":"123456"}` → `{"ok":true,"token":"..."}`; typed 400/401/403/429 otherwise |
| `GET /api/status` | loopback or token | `scarpa.relay/1` JSON: schema, service, version, tls, bind, port, urls, sensing, sensing_devices, connected_devices, devices[], frames{…}, config{…}, pairing{…}, events[], generated_at_ms. Loopback sees `pairing.token`, `pairing.code` and `urls`; remote token-authenticated callers see them as `null` |
| `POST /api/snapshot` | loopback or token | body optional `{"device":"dev-1"}` (or `?device=`); JSON `scarpa.relay.snapshot/1` with metadata, `sha256`, `saved_path` and top-level `path`; `?raw=1` or `Accept: image/*` returns the raw bytes; 404 `no_frame` / `unknown_device` |
| `GET /api/frame/latest` | loopback or token | raw bytes of the latest **JPEG** frame in the ring (`Content-Type: image/jpeg`, `X-Scarpa-*` headers); 404 `no_frame` if no JPEG exists |
| `POST /api/revoke` | loopback or token | `{}` revokes token + disconnects all devices (camera and interface); `{"device_id":"dev-1"}` disconnects one; 404 `unknown_device` |
| `POST /api/token/rotate` | loopback or token | rotates token + pairing code, returns the new token and remaining expiry |

**Control API auth rule**: requests whose TCP peer is loopback (`127.0.0.1` / `::1`) are
trusted without a token (that is the desktop's own control channel). Any other peer must
present the current session token as `Authorization: Bearer <token>`, `X-Scarpa-Token:
<token>` or `?token=<token>`; missing token → `401 unauthorized`, wrong/expired/revoked →
typed 401/403. Remote token-authenticated callers never receive pairing secrets. Limitation:
any local process can read the loopback control API; there are no user accounts/roles
beyond loopback-vs-token.

## Snapshot output (`--out DIR`)

- With `--out`, every accepted camera frame is written to
  `DIR/frame-<8-digit server ingest sequence>.<jpg|png|rgb>`; the sequence is global,
  monotonic and starts at 1. A failed write does not drop the frame from the ring; it
  increments `snapshot_write_errors`, emits `snapshot_write_failed` and sends a
  `snapshot_write_failed` error message.
- Filenames come only from the relay's own sequence and format — never from device names
  or client strings. `confine_join` refuses empty names, separators, `:`, `..`, control
  characters, trailing dots/spaces, Windows reserved names, absolute paths, existing
  symlinks and directories; `DIR` is created and canonicalized. Same-user TOCTOU between
  the symlink check and write is not defended.
- Without `--out` ingestion writes nothing to disk. Audio (camera/mic or interface
  push-to-talk) and TTS audio are **never** written to disk. TLS key material lives only
  in memory. Transcript/proposal text exists only in the latest `scarpa.phone/1` snapshot
  held in relay memory (bounded; replaced on each publish) and in the bounded intent
  queue (last 256 events).
- `DIR` grows without bound while frames are accepted; opt-in and operator-owned cleanup.

## Security and privacy notes

- **No cloud, no telemetry, no outbound calls.** Runtime dependencies contain no HTTP
  client; the only TCP client is `status`, which refuses non-loopback hosts before opening
  a socket and only accepts the local ephemeral certificate on loopback. The only UDP
  socket is the LAN-IP route probe (`connect()` sends zero packets). The phone page has no
  external URLs, fonts, scripts, images or analytics; its only network calls are same
  origin (`fetch('/api/pair')`, WebSockets via the `wsUrl` helper). Tests scan crate
  sources and the page for forbidden endpoints/clients.
- **The phone only requests; the desktop decides.** Intents (`prompt`, `voice_*`,
  `proposal_*`, `interrupt`, `cancel_run`, `tab`, `camera_*`) are queued for the desktop;
  the relay never executes a proposal. Accept/Reject/Edit cards wait for the desktop's next
  state snapshot to move to history. The relay's idempotency map (`already_decided`) is a
  duplicate guard, not the approval authority.
- **LAN only, ephemeral trust.** Default bind `0.0.0.0` with an ephemeral self-signed
  certificate regenerated each run; verify the printed SHA-256 fingerprint. Do not expose
  the port to the internet. `status` accepts the loopback certificate without verification
  by design (loopback only).
- **Token in URL/QR.** Anyone who sees the QR/screen/log during the session can join until
  expiry/revoke. Rotate (`/api/token/rotate`) or restart after sharing your screen.
- **Permissions.** Camera/mic are requested only on an explicit Start sensing / press of
  the talk button; red `● SENSING` / solid red Listening banner show live capture; Stop /
  page hide release tracks. Push-to-talk audio is streamed live, never stored in UI
  history or on disk. `--no-tls` gives no transport encryption (dev/localhost only;
  browsers only allow `getUserMedia` on `https` or `localhost`).
- **Bounds.** Camera ring 8 frames / 64 MiB; WS message ceiling 8 MiB + 64 KiB; audio
  chunk 1 MiB; TTS chunk 1 MiB, ≤2 MiB per request, per-phone outbound channel 64; control
  text 16 KiB; state body 256 KiB; events queue 256; decision map 512; max devices 8
  (default); event log 200. Oversized declared frames/TTS are refused without allocation.
- **Inputs are data, not markup.** Phone/desktop strings are rendered with `textContent`
  and DOM nodes (no `innerHTML` of state data), so transcript/proposal text cannot inject
  script. Frame payloads are not inspected as images (v0); TTS payloads are length/codec/
  sample-rate checked only.
- **Rate limits.** Camera fps cap 30; pairing code 5 wrong → 60 s lockout; no per-IP
  connection rate limit; a LAN peer can consume device slots or the intent queue (bounded).

## Screenshots and optional browser checks

`loop/relay/screenshots/` holds headless mobile-viewport captures (390×844 CSS px, CDP
device metrics) of the demo state rendered through the real `applyState` path:

| file | view |
|---|---|
| `screenshots/talk.png` | Talk tab, light (Catppuccin), demo state (Proposing banner, transcript, composer, quick actions) |
| `screenshots/review.png` | Review tab, light (register chip, two pending cards, recently decided, Error Inbox) |
| `screenshots/camera.png` | Camera tab, light (viewfinder illustration, sensing/calibration badges, desktop sensor card, relay controls) |
| `screenshots/view.png` | View tab placeholder, light |
| `screenshots/talk-speaking.png` | Talk tab with `demo_status=speaking` |
| `screenshots/talk-dark.png`, `review-dark.png`, `camera-dark.png`, `view-dark.png` | same views in dark (Tokyonight) |

Regenerate with plain Node 22+ and Chrome/Edge (no npm packages; `CHROME_PATH` optional):

```powershell
cd loop\relay
$page = "file:///C:/Users/ravip/River%20Pilot/scarpa-paper-loop/loop/relay/assets/index.html"
node scripts\phone_shot.mjs "$page?demo=state&tab=talk" screenshots\talk.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=review" screenshots\review.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=camera" screenshots\camera.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=view" screenshots\view.png light
node scripts\phone_shot.mjs "$page?demo=state&tab=talk" screenshots\talk-dark.png dark
```

`scripts\phone_e2e.mjs <scarpa-relay exe>` is an optional real-browser check (headless
Chrome/Edge + fake mic): it launches a loopback `--no-tls` relay, loads the real page with
the token URL, and checks state delivery (including snapshots published before the phone
joins), Review Accept → queued intent, accepted-state card move, PCM16/Opus TTS handling,
Camera-tab state, push-to-talk `voice_start` → `SCA1` audio → `voice_stop`, and no page
exceptions (26/26 checks passed in the measured run; see the Phase 1 build report).

## Limitations and deferred

Implemented: camera/mic relay v0 (frames, audio, ring, snapshots, control API, TLS/WSS),
interface bridge (state validation + fan-out, intent queue + after-seq, proposal
idempotency, SCV1 TTS forwarding/stopping, interface status), embedded four-tab phone
interface page (Talk/Review/Camera/View, PTT hold/tap with mic streaming, typed prompts,
quick actions, proposal cards, register chip, Error Inbox summary, TTS PCM16 playback,
Opus notice, theme tokens, safe areas, demo bootstrap), 99 Rust tests, 9 screenshots.

Deferred / not done (honest list):

- **Desktop agent/UI wiring (Phase 2)**: nothing in the desktop publishes state or consumes
  `/api/interface/events` yet in this crate; the bridge is exercised by tests, scripts and
  the demo state. Accepting on the phone still waits for a desktop host to execute and
  publish the decision.
- **ASR/TTS engines (Phase 3)**: no speech recognition or synthesis is implemented. The
  page streams push-to-talk audio and plays `SCV1` chunks it is given; text prompts work
  without audio. Opus TTS is not decoded by the page (PCM16 16 kHz is the working path).
- **View overlay (Phase 4)**: placeholder only; aligned plan/proposal ghosts need paper
  pose tracking.
- **Real phone on WiFi**: not verified in this environment. Loopback Rust tests and
  headless Chrome (CDP, fake media devices, 390×844) are not a phone on WiFi; browser
  certificate acceptance, iOS Safari/Android Chrome behaviour, MediaRecorder/PCM audio,
  real TTS playback, wake/sleep, safe areas and sustained WiFi throughput need the device
  lab run. Headless Chrome on Windows enforces a minimum window width, so screenshots use
  CDP device metrics rather than `--window-size`.
- **mDNS**, **QR PNG**, native app, WebRTC, push notifications, offline cache, multiple
  desktops, QR in the gpui UI, IPv6 LAN advertisement.
- **Long-poll / `/ws/desktop`**: the desktop consumes intents by polling
  `GET /api/interface/events?after=<seq>`; there is no blocking long-poll or desktop
  socket yet.
- **Ctrl+C** handler exists but automated shutdown tests use `--once`, `request_shutdown`
  and close-frame assertions.
- Known limits: loopback control API is unauthenticated by design; token visible in
  URL/QR; camera frames are opaque bytes; `--out` disk growth unbounded; a revoke racing
  the microsecond window between device registration and cancel-channel install can miss
  that fresh connection; interface microphone audio is not gated by `voice_start` state
  on the relay (role allows `SCA1` at any time); the relay's decision map forgets the
  oldest ids past 512.

## Layout

| File | Contents |
|---|---|
| `src/protocol.rs` | `SCF1`/`SCA1`/`SCV1` headers encode/strict decode, caps, JSON control messages |
| `src/interface.rs` | `scarpa.phone/1` state types + validation, intents, event queue, proposal decisions, TTS parsing/forwarding, `InterfaceStatusReport` |
| `src/token.rs` | CSPRNG token/code generation, constant-time compare, expiry, revoke, rotate, code lockout, pairing URL |
| `src/tls.rs` | ephemeral rcgen certificate, SHA-256 fingerprint, rustls server config, loopback status client config |
| `src/net.rs` | bind parsing, LAN IPv4 route probe, advertised/loopback hosts, certificate SANs |
| `src/qr.rs` | ASCII and SVG QR rendering |
| `src/ring.rs` | bounded frame ring buffer (count + byte caps, eviction accounting) |
| `src/registry.rs` | device registry, roles/names, fps measurement, streaming window, device stats |
| `src/files.rs` | `OutDir`, snapshot naming, `confine_join` path confinement |
| `src/state.rs` | config, shared state, auth/revocation/rotation, events, status, interface bridge fields |
| `src/server.rs` | axum router, control API + interface handlers, camera/mic loop, interface phone loop, TLS listener, `RelayServer` |
| `src/client.rs` | loopback-only blocking HTTPS/HTTP status client |
| `src/page.rs` + `assets/index.html` | embedded phone interface page (the only JS) |
| `src/error.rs` | typed `RelayError` with codes, HTTP statuses and CLI stderr lines |
| `src/main.rs` | CLI `serve` / `status`, startup output, event log, Ctrl+C |
| `examples/frame_probe.rs` | manual loopback load probe used for camera measurements |
| `scripts/phone_shot.mjs`, `scripts/phone_e2e.mjs` | optional Node 22+ headless Chrome screenshot / browser E2E helpers (no npm) |
| `screenshots/` | 390×844 headless captures (light + dark, Talk/Review/Camera/View, speaking demo) |
| `tests/` | 99 tests: protocol, token, ring, files, http, ws, tls, cli, interface, invariants |

North-star: consulted — the interface page and bridge claim only what is measured:
`streaming`/`sensing`/measured `fps` (0.0 until two accepted samples), remote status hides
pairing secrets, `view` is labelled as a future placeholder, Opus TTS is refused honestly
in the page, demo state is labelled synthetic and sends nothing, proposal cards wait for
desktop state instead of pretending local acceptance, and the deferred list above states
what is not built or not verified (what-an-output-claims / capability boundaries).
