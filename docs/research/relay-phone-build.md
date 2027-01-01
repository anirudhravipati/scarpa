# scarpa-relay — Phase 1 phone interface build report

Date: 2027-01-01. Host: Windows, worktree on C:, cargo target dir on C:
(`scripts/env.ps1`), cargo/rustc 1.101.0, Chrome headless (CDP), Node v26.13.1 (optional
dev scripts only). Crate: `loop/relay` (`scarpa-relay`). Contracts:
[docs/paper-loop/phone-interface.md](../paper-loop/phone-interface.md) (Phase 1),
[docs/paper-loop/relay.md](../paper-loop/relay.md), prior report
[docs/research/relay-build.md](relay-build.md). User guide: [loop/relay/README.md](../../loop/relay/README.md).

## Outcome

Phase 1 of the phone interface is implemented, tested and captured:

1. **Relay bridge + control API**: `/ws/phone` (and `role=interface` on `/ws`) interface
   role with the existing token/code/TLS pairing; validated `scarpa.phone/1` state
   snapshots stored as latest and fanned out to every phone; bounded phone-intent queue
   with `GET /api/interface/events?after=<seq>`; proposal idempotency records with
   `already_decided`; TTS forwarding as strict `SCV1` frames with `POST/DELETE
   /api/interface/say`, state/interrupt stops and caps; `GET /api/interface/status`.
   Camera/mic/view paths are unchanged and still pass their tests.
2. **Phone interface page**: the embedded `assets/index.html` is now the four-tab
   **Talk · Review · Camera · View** interface driven by live `state` snapshots, with
   push-to-talk hold/tap (real `SCA1` mic streaming on the interface socket), typed
   prompt fallback, quick actions, interrupt/cancel run, proposal cards
   Accept/Reject/Edit (intents only; cards wait for desktop state), register chip, Error
   Inbox counts + expandable summary, Camera tab with the existing viewfinder/relay
   controls + calibration/sensing state, honest View placeholder, TTS PCM16 playback
   queue, honest Opus notice, pairing view, reconnect/backoff states, light/dark tokens
   from `DESIGN.md`, 44 px targets, safe-area insets, reduced-motion handling, and a
   `?demo=state` bootstrap that runs through the same `applyState` render path.
3. **Tests + screenshots**: **141 Rust tests pass** (0 failed, 0 warnings) at current head:
   118 implementer tests (including 4 seeded property loops and the 009b TTS-accounting
   concurrency stress test) plus **23 independent-pod tests** in
   `tests/independent_tests.rs` (the Review 008b P1-4 pod is complete; review 009b passed
   it). `node --check` passes; 9 headless 390×844 screenshots under
   `loop/relay/screenshots/` (light + dark); a real headless-Chrome E2E over the live
   WebSocket path passed **56/56 checks** after the 009b follow-ups (53/53 at review 009b
   head `83ed6fa`; 26/26 at first Phase 1 delivery).

Not built (later phases / deferred, stated honestly below): desktop agent/UI wiring
(publishes state, consumes intents, executes approvals), ASR/TTS engines, View overlay,
real-phone WiFi verification, Opus decoding in the page.

**Review 008b fixes + Review 009b follow-ups (current head):** all Review 008b relay
findings are addressed: P1-1 reliable TTS stop/interrupt under backpressure + page stop
gate; P1-2 atomic `--out` snapshots and honest `saved` acks; P1-3 capture teardown on socket
close/error, visibility hidden, pagehide/beforeunload and Stop; P2-1 `proposal_update`
ordering + prototype-key proposal ids; P2-4 QR payload certificate fingerprint; P2-5
`--no-tls` loopback-only bind policy; P2-6 single-use pairing code + per-source lockout;
P2-7 TTS byte budgets, 44 px edit-context cancel, Map-keyed acks. The independent relay
test pod (23 tests, `tests/independent_tests.rs`) is complete and passed review 009b. The
Review 009b P2 follow-ups are also fixed: locked TTS queued-byte accounting (no
disconnect/unregister race) with a concurrency stress test, hidden visibility now stops
local TTS playback, and these reports/README are reconciled with the current 141 tests
(118 implementer + 23 independent), complete pod and 56/56 E2E. Details and exact results
are in the [Review 008b fix pass](#review-008b-fix-pass-2027-01-01-follow-up) and
[Review 009b P2 follow-up](#review-009b-p2-follow-up-2027-01-01)
sections below.

## Skills loaded and design process

Loaded before any UI work: **`impeccable`** (ran its `context --target
loop/relay/assets/index.html` launcher; read `reference/new-work.md`,
`reference/craft-floor.md`, `PRODUCT.md`, `DESIGN.md`), **`mobile-native`**,
**`gestures`**, **`animate`**.

- The impeccable context launcher reported no surface brief for the target and a
  platform-field warning in `PRODUCT.md` (`Phone relay … later` not a recognised platform
  value; not edited — out of scope). Running as a subagent with no structured question
  tool, the brief in `phone-interface.md` plus `DESIGN.md` settled the direction
  (Operate mode, Catppuccin light / Tokyonight dark, code-led); no question round was
  possible, so that substitution is disclosed here.
- The skill flow expects `.impeccable/` artifacts (surface brief/direction contract,
  review captures) and a shipped finish reviewer. The phase constraint allows touching
  only `loop/relay/` and this report, so no `.impeccable/` files were written; the
  direction contract is recorded below instead, screenshots live in
  `loop/relay/screenshots/`, and the available harness has no `impeccable-finish-reviewer`
  subagent (only `explore`/`general`), so the craft-floor pass was done in-thread and
  `impeccable detect --json` was run on the changed targets: it returned `[]` (no
  mechanical findings). A fresh-context finish review was **not** run — disclosed, not
  silently substituted.

### Direction contract (development record, not in the page)

- **THESIS**: a handheld field instrument for the drafting loop — one unmistakable agent
  state banner, a scannable transcript, a thumb-sized talk key and a four-tab bar; it
  refuses a chat-app clone and decorative motion.
- **OWN-WORLD**: Catppuccin light / Tokyonight dark tokens from `DESIGN.md`; keyline
  cards (radius 12–14 px), one primary accent for action/focus, fixed purple dashed
  `PROPOSED` ghost, the register chip as signature element, an authored 24 px stroke icon
  sprite, system sans + mono for ids/seqs/tabular numerals.
- **STORY**: the architect sees what the agent is doing, talks or types, checks evidence
  and decides proposals, runs the paper camera — all on local WiFi; nothing claims more
  than the desktop published (cards move only when state says so; Opus is refused
  honestly; View says it is not built).
- **FIRST VIEWPORT**: 58 px chrome top bar (brand mark, plan name · room, connection
  pill), status banner with icon tile + word + subline, scrollable transcript, bottom
  composer (quick-action chips, 54 px PTT key + 16 px input + 48 px send, Interrupt /
  Cancel run), four-tab bar (58 px + safe-area inset) with pending badge and camera live
  dot.
- **FORM**: Operate, code-led; single-screen list + thumb-reachable composer; tab bar
  with active top indicator; tabs switch instantly (frequent action), only state changes
  animate.
- **FINISH**: captured at 390×844 light/dark and checked interactively (accept note,
  expanded Error Inbox, 844×390 landscape); `impeccable detect --json` returned `[]`.
  Fresh-context finish review unavailable in this harness (disclosed above).

### mobile-native / gestures / animate decisions

- **mobile-native**: `viewport-fit=cover`, `interactive-widget=resizes-content`, per-scheme
  `theme-color`, `100dvh` with `100vh` fallback, `env(safe-area-inset-top/bottom)`,
  inputs at 16 px, `-webkit-tap-highlight-color: transparent`,
  `touch-action: manipulation` on controls, `overscroll-behavior: none` on root and
  `contain` on scroll areas, `user-select: none` only on controls, hover rules gated by
  `@media (hover: hover) and (pointer: fine)`, press feedback on `:active` (scale 0.97,
  100 ms), no `user-scalable=no`/`maximum-scale`. Real-hardware items (sticky hover,
  keyboard resize, safe-area values, iOS zoom) remain phone-verification checks.
- **gestures**: push-to-talk is direct manipulation — pointerdown starts immediately
  (1:1, no delay), pointer capture, pointerup/pointercancel/lostpointercapture end it;
  short tap (<350 ms) keeps listening as tap-to-talk, longer hold stops on release; a
  press while "Starting…" cancels; contextmenu suppressed; `touch-action: none` on the
  key; keyboard Space/Enter toggles; hit target 54×146 px. The quick-action row owns
  horizontal pan (`touch-action: pan-x`) with a mask fade cue. No custom sheets/drawers
  were built (none required).
- **animate**: gate — no decorative or page-load motion; only state indication
  (background/border/color transitions at 130–180 ms, strong ease-out
  `cubic-bezier(0.23, 1, 0.32, 1)`), press scale 100 ms, chevron rotation 180 ms; tab
  switches are instant (frequent action); no keyframes; `prefers-reduced-motion` removes
  the active-scale transforms.

## Design system as built

- **Light (Catppuccin, from DESIGN.md)**: canvas `#eff1f5`, chrome `#e6e9ef`, card
  `#f7f8fc` (derived), raised `#dce0e8`, line `#bcc0cc`, ink `#4c4f69`, muted `#5c5f77`,
  primary `#7287fd` (text/action `#4e5fd6`, white label ≈5.4:1), accent `#d20f39`,
  success `#40a02b` (text `#256d18`), warning `#df8e1d` (text `#855409`), error `#d20f39`
  (text `#a90e2c`), info `#04a5e5` (text `#046b96`), ghost `#7c3aed`, focus `#4e5fd6`.
- **Dark (Tokyonight)**: canvas `#1a1b26`, chrome `#1e2030`, card `#222436`, raised
  `#292e42`, line `#3b4261`, ink `#c0caf5`, muted `#9099b2`, primary `#7aa2f7`, accent
  `#ff9e64`, success `#9ece6a`, warning `#e0af68`, error `#f7768e`, info `#7dcfff`,
  ghost `#a78bfa`, focus `#7aa2f7`.
- **Semantics**: status banner — idle neutral, proposing warning icon tile + Review
  button, thinking info tile, **listening solid accent** (`#d20f39` / `#ff9e64`),
  **speaking solid action primary**; state badges and register counts pair icon/word with
  colour; `PROPOSED` uses the fixed ghost purple and `not claimed` warning text.
- **Typography**: system UI stack (no external fonts are allowed by the no-external-
  resources invariant; embedding IBM Plex woff2 was not done — noted as a deviation),
  mono (`ui-monospace`/Consolas) for ids, seqs, scan stats and tabular numerals.
- **Components**: topbar + connection pill; status banner; transcript bubbles (user
  tinted primary right, agent keyline card left with spark avatar, system centered with
  info icon); composer (context chip, quick chips, PTT key, typed input + send, Interrupt /
  Cancel run + hint); register chip (5 cells, dividers, bold counts; `not claimed`
  lowercase as binding); proposal cards (actor + Pending badge, summary, Affected id
  chips, Register delta, note, Accept/Reject/Edit 44 px); Recently decided rows; Error
  Inbox summary + expandable severity rows (info only — the contract's state has counts,
  not rows, so rows are honestly said to stay on the desktop); camera viewfinder with
  authored SVG sheet/ghost illustration and dark translucent badges; desktop sensor 2×2
  grid; camera relay controls; View placeholder plate + three "Planned · phase 4" rows.
- **Icons**: one authored inline SVG sprite (24 viewBox, 1.8 stroke, round caps/joins):
  talk, review, camera, view, mic, send, x, check, pencil, speaker, warn, info, error,
  idle, think, agent, chevron, play, interrupt, flag, sheet. No unicode/emoji icons.
  Icons are cloned from `<template>` content in JS (no `createElementNS`, no URL
  strings).

## Architecture and protocol additions

```
phone browser  ──WS /ws/phone (JSON state/intents, SCA1 mic, SCV1 TTS)──▶ scarpa-relay
desktop host   ──HTTP POST state / GET events / POST say / GET status──▶   │
                  ▲                                                         │
                  └── queue: last 256 intents (seq, at_ms, device, type…) ─┘
```

- **Roles**: `Role::Interface` added (`camera|mic|view|interface`). Interface allows
  `SCA1` audio (push-to-talk) and refuses `SCF1` frames (`role_not_allowed`). The Camera
  tab opens a separate camera-role socket with the same token (`<device> camera`), so a
  phone streaming camera uses two device slots.
- **State store + fan-out**: `InterfaceState` (serde) with `validate()` bounds (table in
  README). `publish_interface_state` compares `seq`: older or equal-with-different → 409
  `stale_seq`; equal identical → 200 `duplicate:true` with no rebroadcast; greater →
  stores `Arc<InterfaceState>`, serializes `{type:"state", …}` once, and uses a tokio
  `watch` channel (`send_replace`) so every interface task coalesces to the latest
  snapshot while a single phone's bounded outbound channel (64) carries
  `proposal_update` / `tts_stop` / TTS frames. Interface tasks send `negotiate`, `status`
  and then the latest state on connect. **Bug caught by the browser E2E**: the watch
  originally used `send()`, which fails without receivers and dropped the snapshot when no
  phone was connected yet; switched to `send_replace` and covered by the Rust test
  `state_published_before_any_phone_connects_is_delivered_on_join`.
- **Proposals**: relay records the first action per proposal id (accept / reject / edit)
  in a 512-entry FIFO map; duplicates get `ack {ok:false, reason:"already_decided"}` and
  are not queued. States listing a proposal as accepted/rejected record a desktop
  decision so stale phone taps are refused locally. Pending snapshots never clear a
  decision. The desktop remains the authority; the relay never applies a proposal.
- **Intents**: `parse_interface_message` dispatches intent types (validated) vs existing
  device controls (`hello/status/ack/error/stop`); malformed → `bad_control`, invalid
  intent → `bad_intent`; socket survives. Events are flat `InterfaceEvent`s in a
  256-entry ring; `after`/`limit` filter. `ping` → `pong` directly, not queued.
  `interrupt` stops TTS on all phones then queues the intent.
- **TTS (`SCV1`, 25 bytes)**: `SCV1 | seq u32 | timestamp_us u64 | codec u8 |
  sample_rate u32 | payload_len u32`. Relay assigns `seq` (starting 1), validates codec
  (0 PCM16 / 1 Opus), sample rate 8000–48000, payload 1..=1 MiB, even PCM16 length;
  `POST /api/interface/say` accepts JSON base64 single/`chunks` or raw binary with query
  params; ≤8 chunks and ≤2 MiB decoded per request, 4 MiB body layer. Live only: chunks
  for no phone are counted dropped; per-phone channel-full drops counted and logged.
  `DELETE /api/interface/say`, state `tts.speaking:false` and `interrupt` each broadcast
  `tts_stop` with a reason; `tts.speaking:true` marks active.
- **Control API auth**: all five interface routes go through the existing `control_auth` /
  `authorize_control` helper (loopback or session token), unchanged trust model.
- **Page JS**: one IIFE, state-driven render functions with signature checks to skip
  unchanged DOM; text rendered with `textContent`/DOM nodes (no `innerHTML` for state
  data). Interface WS auto-reconnects with 1/2/4/8 s backoff, 20 s ping, resume on
  visibility; fatal `token_revoked` / `device_revoked` / `server_shutdown` stop reconnect
  and route to re-pair with an honest message. TTS: strict `SCV1` bounds in the page,
  PCM16 → Float32 → `AudioBuffer` (header sample rate) → sequential WebAudio playback;
  suspended-context chunks queue with a `Play audio` unlock button; Opus shows an honest
  notice and is never faked. Voice: MediaRecorder `audio/webm;codecs=opus` (codec 1), or
  WebAudio PCM16 16 kHz fallback (codec 0), then `SCA1` frames on the interface socket.
- **Compatibility**: existing camera/mic/view tests, control routes, CLI, TLS/WSS and
  status client are unchanged. New error variants: `BadIntent` (`bad_intent`),
  `InvalidState` (`invalid_state`), `StateTooLarge` (413 `state_too_large`),
  `StaleState` (409 `stale_seq`), `InvalidTts` (`invalid_tts`), `TtsTooLarge` (413
  `tts_too_large`), `InvalidSampleRate` (`invalid_sample_rate`).

## Test and build results (measured 2027-01-01)

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test                # 99 passed, 0 failed, 0 warnings
cargo build --release     # incremental 18.79 s wall; binary in $env:CARGO_TARGET_DIR\release\scarpa-relay.exe
node --check <page script>   # exit 0; 71 128 bytes of JS inside a 125 132-byte HTML asset
```

| test target | tests | time (debug) | Phase 1 coverage |
|---|---:|---:|---|
| `tests/cli_tests.rs` | 4 | 3.00 s | unchanged CLI/process tests still pass |
| `tests/files_tests.rs` | 6 | 0.01 s | unchanged |
| `tests/http_tests.rs` | 11 | 0.22 s | page tests updated to the interface page (tabs, state-driven UI strings, camera controls, SCV1/voice/proposal protocol names, theme/safe-area/touch rules, honest Opus/View text, forbidden external resources/storage/zoom bans) + new `embedded_page_script_parses_with_node_when_available` (extracts the single inline script, checks no `<script src`, runs `node --check`, skips only if node is absent) |
| `tests/interface_tests.rs` | 19 | 0.31 s | **new**: SCV1 exact layout/roundtrip/truncated/bad magic/codec/rate/oversize/empty/PCM-odd/encode/fuzz+mutation; decided-map bound + first-wins; state minimal/valid/invalid schema/enums/bounds/oversize body (413); stale older, identical duplicate idempotent, equal-different 409, next seq accepted; snapshot before any phone delivered on join; broadcast to 3 phones + late joiner + `proposal_update` + duplicate not rebroadcast + `role=interface` on `/ws`; handshake 401 invalid/missing token, 400 role/name, code path, token revoke closes + 403; expired token + max devices 503; intents queued once with monotonic seq, after/limit filters, per-device ids, ping/pong not queued, invalid `after`/`limit` 400; bad intents (empty/long prompt, context, tab, ids, edit, wrong types, malformed/unknown/oversize text) refused typed with socket surviving + controls still work; queue bounded to 256 (oldest seq 5..260); proposal accept/reject/edit first-wins across two phones, duplicates `already_decided` not queued, desktop-decided from state refused, edit with/without text, pending republish doesn't clear decisions, status counters; say JSON single/chunks fallback + raw binary PCM16/Opus forwarded as exact SCV1 to 2 phones, seqs monotonic, DELETE stop; say cap/format refusals (empty, malformed, base64, odd PCM, codec, rate, 9 chunks, >1 MiB, >2 MiB total) forward nothing and leave seq untouched; TTS stops on first state `speaking:false`, state true→false, interrupt (both phones + queued intent), no phones live-only (no late delivery), `tts_stop` before/after state in either order; interface mic audio `SCA1` accepted + counted, `SCF1` refused `role_not_allowed`, audio not an intent; `--once` exits on interface disconnect; typed minimal state parse |
| `tests/invariant_tests.rs` | 6 | 0.06 s | page source scan updated: still one same-origin `fetch('/api/pair')` and no external URLs; asserts same-origin `wsUrl` helper for `/ws/phone` and `/ws`, demo bootstrap presence, no storage/cookie/eval; source scan unchanged and passes with `interface.rs` (no outbound calls) |
| `tests/protocol_tests.rs` | 15 | 0.01 s | unchanged |
| `tests/ring_tests.rs` | 8 | 0.00 s | unchanged |
| `tests/tls_tests.rs` | 5 | 2.06 s | unchanged (HTTPS/WSS still pass) |
| `tests/token_tests.rs` | 11 | 0.00 s | unchanged |
| `tests/ws_tests.rs` | 14 | 0.27 s | unchanged camera/mic/view integration tests |
| **total** | **99** | **~5.9 s execution** | 0 failed, 0 ignored; `cargo test` wall 22.42 s including recompile |

The interface tests do not assert exact page DOM beyond static content; the live page
behaviour is exercised by the optional browser E2E below.

## Browser E2E and screenshots (measured)

**Headless Chrome E2E** — `node scripts/phone_e2e.mjs <debug exe>` (Chrome CDP, 390×844
mobile metrics, `--use-fake-ui-for-media-stream --use-fake-device-for-media-stream
--autoplay-policy=no-user-gesture-required`, loopback `--no-tls` relay): **26/26 checks
passed**:

- state published via `POST /api/interface/state` **before** the page connects is shown
  on join: Live pill, plan line, Proposing banner, 2 transcript turns, Review badge 1;
- Review: 1 pending card, 5 register cells, clicking Accept shows "Sent to the desktop…"
  and queues exactly one `proposal_accept` event (`id p-1`, device `e2e-phone`);
- publishing seq 2 with p-1 accepted + agent speaking moves the card to history (0
  pending, 1 accepted row) and switches the banner to Speaking;
- `POST /api/interface/say` PCM16 reaches the page with no Opus notice; an Opus chunk
  shows the honest "Opus TTS chunk … PCM16" notice; `DELETE` stops;
- Camera tab shows "Calibration known", "Not sensing", device `phone-back` from state;
- push-to-talk with the fake microphone: pointerdown → aria-pressed true, banner
  Listening, `voice_start` queued, **3 audio chunks / 1 314 bytes** reached the relay
  (`audio_chunks:3`, `audio_bytes:1314`, `streaming:true`); pointerup → `voice_stop`
  queued, label back to "Hold to talk"; zero uncaught page exceptions.

**Interactive/visual checks (temporary CDP script, not shipped)**: demo Review Accept
shows the disabled buttons + "Demo state — nothing was sent to a desktop." note and
info notice bar; expanding Error Inbox sets `aria-expanded="true"`; 390×844 has
`scrollWidth 390` (no horizontal overflow); 844×390 landscape has `scrollWidth 844`,
`scrollHeight 390` and, after adding a `max-height: 520px` rule that trims chrome without
dropping targets below 44 px, still shows the last transcript turn + composer + tabs.

**`impeccable detect --json`** on the changed targets: `[]` (no findings).

**Screenshots** (`loop/relay/screenshots/`, 390×844 PNG via
`scripts/phone_shot.mjs`, demo state through the real `applyState` path; the Camera
"last frame" age is relative to capture time):

| file | bytes | view |
|---|---:|---|
| `talk.png` | 53 984 | Talk light — Proposing banner, transcript, quick actions, PTT, Interrupt/Cancel run |
| `review.png` | 60 077 | Review light — register chip 4/4/2/3/2, 2 pending cards, 1 accepted history row, Error Inbox summary |
| `camera.png` | 45 264 | Camera light — viewfinder illustration, NOT SENSING / Calibration known badges, desktop sensor grid, relay controls, stats |
| `view.png` | 35 312 | View light — "Feedback overlay is not in this build", diagram, three planned rows |
| `talk-speaking.png` | 52 934 | Talk light with `demo_status=speaking` — solid primary Speaking banner |
| `talk-dark.png` | 54 065 | Talk dark (Tokyonight) |
| `review-dark.png` | 60 576 | Review dark |
| `camera-dark.png` | 44 778 | Camera dark |
| `view-dark.png` | 36 023 | View dark |

The demo state is authored synthetic content (Hana House — Ground floor, Scarpa Agent,
two pending proposals + one accepted rename, register 4/4/2/3/2, errors 0/2/1) and is
labelled **Demo — synthetic** in the header pill; demo controls never send intents or
open capture.

## Honest limits of Phase 1

- **Desktop wiring is Phase 2.** Nothing in `scarpa-ui` / `scarpa-agent` publishes
  `scarpa.phone/1` state or polls `/api/interface/events` yet; accepting on the phone only
  queues a human-approved request. The relay remains the bus and duplicate guard; the
  desktop must still execute the proposal and publish the decided state.
- **ASR/TTS engines are Phase 3.** Push-to-talk streams audio to the relay and queues
  `voice_start` / `voice_stop`; there is no transcription or speech synthesis. TTS
  playback works for `SCV1` PCM16 chunks supplied to `/api/interface/say`; Opus is
  forwarded but not decoded by the page (honest notice).
- **View overlay is Phase 4** (placeholder only).
- **Real phone on WiFi not verified.** Evidence is loopback Rust tests plus headless
  Chrome with fake media devices and CDP metrics. Real iOS Safari/Android Chrome
  behaviour, certificate acceptance, permissions, rear camera, MediaRecorder/PCM audio,
  audio unlock policies, safe areas, keyboard resize, background throttling, and WiFi
  latency/throughput remain device-lab checks. Chrome on Windows enforces a minimum
  window width, so plain `--window-size=390,844` crops a wider layout; the screenshot
  script uses CDP `Emulation.setDeviceMetricsOverride` instead.
- **Long-poll / desktop WS** not built: desktop polls events with `after=<seq>`; the
  queue is a 256-entry ring and gaps show as seq jumps.
- **Interface mic audio is not gated by `voice_start`** on the relay (the role allows
  `SCA1` any time); the page sends `voice_start` before streaming and `voice_stop` after
  stopping. Audio is never persisted.
- **Idempotency map is bounded** to 512 proposal ids (oldest evicted) and lasts only for
  the server session; a pending state snapshot never clears a decision, so revised
  proposals need a new id if they must be decided from the phone again.
- **TTS is live-only** (no queuing for later phones) and drops chunks under phone
  backpressure (counted/logged); there is no retransmission.
- **Fonts**: system UI + system mono are used because external font loading is forbidden
  and embedding IBM Plex was not done; colours, spacing discipline, icon family and
  register vocabulary follow `DESIGN.md`.
- **Process**: the impeccable finish-reviewer subagent and `.impeccable/` artifacts were
  unavailable / outside the allowed paths; the in-thread craft-floor pass, screenshots and
  detector run are the evidence supplied. `PRODUCT.md`'s Platform-field warning from the
  impeccable context launcher was left unedited (out of scope).
- Camera relay v0 limits from `relay-build.md` still apply (opaque frame bytes, `--out`
  disk growth, loopback control API trust, etc.); camera streaming from the Camera tab
  uses a second device slot.

North-star: consulted — the interface shows measured/local truth rather than
targets: the status banner and listening/speaking colours reflect local microphone/TTS
activity or the published agent status, cards never claim acceptance before the desktop
publishes it, duplicate decisions say `already_decided`, Opus and the View tab are stated
as unsupported/not built, the demo is labelled synthetic and sends nothing, the pairing
view and remote status hide pairing secrets from non-loopback callers, and this report
lists every unverified/deferred item (what-an-output-claims / capability boundaries /
defaults that could overstate knowledge).

## Review 008b fix pass (2027-01-01 follow-up)

Scope: only `loop/relay/` (plus this report and `loop/relay/README.md`). `loop/ui` and other
slices were not touched. Contracts read: `docs/paper-loop/reviews/review-008b-relay-phone-ui-prefs.md`,
`docs/paper-loop/phone-interface.md`, `docs/paper-loop/relay.md`.

### P1-1 — TTS stop/interrupt reliable under backpressure + phone stop gate

- **Relay delivery model rewritten** (`src/interface.rs`, `src/server.rs`, `src/state.rs`):
  each interface connection now has three independent outbound paths instead of one shared
  64-slot queue:
  1. *State + proposal updates* travel as one coalescing `watch` value
     (`StateBroadcast { text, seq, updates }`); the task sends `state` then its
     `proposal_update`s in order. A full audio queue cannot delay or drop them.
  2. *TTS stop* is a coalescing `watch` (`TtsStopSignal { epoch, reason }`) updated by
     `DELETE /api/interface/say`, state `tts.speaking:false`, `interrupt` and `cancel_run`.
     Interface tasks use `biased` select order cancel → stop → state → audio → socket, read
     the watch value in the branch (`changed()` marks seen), send `tts_stop {reason, epoch}`
     immediately and skip every queued `InterfaceOut::Tts { epoch, .. }` with
     `epoch <= stopped_epoch` (never written to the wire).
  3. *TTS audio* uses the bounded mpsc queue only, tagged with a monotonic speech epoch.
     A new epoch starts on the first `say` of a speech session; the task emits `tts_begin
     {epoch}` before the epoch's first `SCV1` frame.
- **Phone stop gate** (`assets/index.html`): `S.tts.gateOpen` starts closed. `tts_begin
  {epoch}` opens it (ignoring stale `epoch <= closedEpoch`); `tts_stop {epoch, reason}`,
  any state with `tts.speaking:false` (even false→false, no `prev` condition), interrupt /
  cancel buttons and connection loss call `closeTtsGate()` + `silencePlayback()` which
  clears the queue and queue-byte counter, disconnects and stops the WebAudio source and
  clears `blocked`. `SCV1` frames arriving while the gate is closed are discarded and
  counted (`lateIgnored`). A newer `tts_begin` reopens playback.
- **Bug found while testing**: the first biased-select implementation used
  `has_changed()` at the top plus a select branch `changed() => continue`; tokio's
  `changed()` marks the value seen itself, so the top check then saw "unchanged" and never
  sent the new state. Replaced by handling the value inside each select branch (reading
  `borrow_and_update()`).
- **Also fixed while E2E ran past 10 s**: `RelayServer::wait` had a 10 s internal timeout
  intended for tests; the CLI `serve` called it for the server lifetime and exited after
  10 s with "timed out waiting for graceful shutdown". `wait` now awaits the task without
  an internal timeout; tests wrap it in their own timeouts.
- Tests: `tts_stop_watch_survives_a_full_audio_queue_and_budget_caps_queued_bytes`
  (70 frames into an unconsumed 64-slot queue → 64 queued / 6 dropped; stop watch delivers
  interrupt at epoch 1 while queue is full; next say is epoch 2 seq 71),
  `tts_stop_is_delivered_under_real_socket_backpressure_and_no_frame_follows_it` (real WS
  phone that does not read; 12 × 1 MiB `say` requests → drops; `DELETE` returns while audio
  queue is full; draining client receives in-flight frames then `tts_stop {epoch 1}` and no
  binary after it; new say yields `tts_begin {epoch 2}` + `SCV1 seq 13`),
  `cancel_run_also_stops_tts_and_is_queued`, E2E gate checks (late frame after stop,
  stale `tts_begin`, newer epoch, state false).

### P1-2 — Atomic `--out` snapshots and honest acks

- `src/files.rs`: `atomic_write_in_dir` / `OutDir::write_snapshot_atomic` create a unique
  hidden temp sibling with `create_new` (`.frame-<seq>.<ext>.<pid>.<n>.tmp`), write, flush,
  `sync_all`, then atomically replace the final `frame-<seq>.<ext>` using
  `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` on Windows
  (`windows-sys 0.61.2`, target-cfg dependency) and `rename(2)` elsewhere. Any failure
  removes the temp and leaves an existing final file untouched; a final-named partial file
  is never produced. Format/name confinement is unchanged (`confine_join` first).
- `src/server.rs`: snapshot failure now increments `snapshot_write_errors` and
  `frames_rejected`, sends `error {code:"snapshot_write_failed"}` + `ack {accepted:false,
  reason:"snapshot_write_failed", saved:false}` and **rejects the frame** (no ring push, no
  accepted counter, no `accepted:true` claim). With `--out`, accepted frames ack
  `saved:true` only after persist; without `--out` no `saved` field is sent. The failed
  frame consumes its ingest sequence (next file `frame-00000002.jpg`).
- Tests: `files_tests` +4 (atomic write/replace with no temp leftovers; directory target
  refused with no partial/temp; missing directory fails cleanly and recovers; Windows
  read-only replace failure preserves original + removes temp; Unix read-only directory
  failure leaves nothing); `ws_tests::snapshot_persist_failure_rejects_frame_without_partial_files_and_recovers`
  (remove out dir → typed error + `accepted:false saved:false`, no `frame-*` partial, stats
  0 accepted / 1 rejected / 1 write error; recreate dir → next frame accepted `saved:true`,
  file `frame-00000002.jpg` exact, only that entry remains); camera test asserts
  `ack.saved == true`.

### P1-3 — Phone capture cleanup

- `assets/index.html`: `haltLocalCapture(reason, sendStops)` stops push-to-talk capture
  (`stopVoice` now always tears down recorder/PCM processor/AudioContext/tracks and sends
  `voice_stop` best effort when the interface socket is open) and camera capture
  (`camStopInternal`: timers, MediaRecorder, AudioContext/ScriptProcessor, all tracks,
  video pause/clear, camera WS close, pending-open rejection). It is invoked on interface
  WS close/error, fatal server errors (`token_revoked` / `device_revoked` /
  `server_shutdown`), camera WS close/error, `visibilitychange` to hidden, `pagehide` and
  `beforeunload`; `teardownForPageExit` additionally closes the interface socket, clears
  reconnect timers/ping and closes the TTS AudioContext. `pageshow` from bfcache
  reconnects; `startVoice`/`camStart` first tear down any leftover stream/recorder/
  processor/socket/timer so reconnect cannot leak tracks. Hidden visibility and page exit
  also stop TTS locally (gate closed, queued audio discarded); visibility-hidden keeps the
  relay socket and state.
- Tests: static page needle checks (`haltLocalCapture`, `teardownForPageExit`,
  `visibilitychange`, `pagehide`, `beforeunload`, `pageshow`, `voice_stop`,
  `camStopInternal`); E2E with fake camera+mic checks: camera Start captures tracks, opens
  camera WS and `SCF1` frames reach `/api/status`; with camera + PTT both capturing,
  simulated `visibilitychange` hidden yields zero voice/camera tracks, recorders,
  processors, timers and camera WS, and queues `voice_stop`; `pagehide` stops capture and
  closes the TTS gate; `pageshow {persisted:true}` reconnects Live with zero leaked tracks
  and state redelivered; per-device revoke while listening stops voice tracks/recorder,
  sets `fatal: device_revoked` and returns to the pairing view.

### P2 fixes

- **P2-1 `proposal_update` ordering + prototype keys**: relay sends state then its
  `proposal_update`s from the same ordered watch branch; page `applyProposalUpdate` applies
  only when `msg.seq === S.stateSeq` (ignores `<` and `>`), accepts only known proposal
  states; `S.proposalAck` is a `Map` (keys like `__proto__` / `constructor` safe);
  `InterfaceState::validate` refuses control characters in proposal ids. Tests:
  `proposal_update_follows_its_state_snapshot_in_wire_order`,
  `state_proposal_ids_with_control_characters_are_refused`, E2E prototype-key cards/accept
  and stale `seq 499` update ignored / `seq 500` applied.
- **P2-4 QR fingerprint contract**: canonical format is SHA-256 of DER cert as 64 lowercase
  hex chars; logs print `cert sha256:<hex>` + colon form; QR payload = pairing URL +
  `&fp=<hex>` (`token::qr_payload_url`, only for a valid 64-hex value; printed
  local/lan URLs stay short); `/join` page reads `?fp=`, validates it, shows it in the
  pairing view and View tab Session box (`&fp=` never leaks secrets). Tests:
  `token_tests::pairing_urls_and_qr_fingerprint_payload_are_well_formed`; `cli_tests` TLS
  run asserts the `scan to join ...&token=<token>&fp=<cert hex>` line equals the printed
  cert fingerprint and the QR SVG is written; page needle checks for `pairFp`/`viewSession`.
- **P2-5 `--no-tls` bind policy**: `ServerConfig::validate` refuses `no_tls` with a
  non-loopback bind as usage error 2 unless `allow_insecure_lan` (`--allow-insecure-lan`)
  is set; CLI help/docs updated; override prints a stronger plaintext-LAN warning. Tests:
  `cli_tests::no_tls_non_loopback_bind_is_refused_unless_allow_insecure_lan` (0.0.0.0,
  192.168.1.50, :: refused exit 2; loopback 127.0.0.1/::1 allowed; override allowed);
  invariant config validation cases.
- **P2-6 single-use code + per-source lockout**: `SessionAuth` now has `code_used` and
  `redeem_code` (single-use; reuse `RelayError::CodeUsed` / `401 code_used`; rotation
  resets); per-session global lockout removed from `SessionAuth` and replaced by
  `CodeLimiter` on `RelayState` (per-source IP buckets, 5 wrong → 60 s lock for that
  source only, 256-bucket FIFO bound, 10-minute idle prune; lock order auth→limiter). All
  `pair` / WS `code=` paths use `exchange_code_from(peer.ip())`; `/api/status` `pairing`
  adds `code_used` and `code_locked` = any source currently locked. Tests: `token_tests`
  rewritten for `redeem_code` + `CodeLimiter` (per-source lock, unlock 60 s, neighbour
  unaffected, success clears bucket, bucket bound/prune); `http_tests` asserts reuse →
  `code_used`, plus `pairing_code_lockout_is_per_source_and_redemption_is_single_use`
  (attacker IP locked, neighbour redeems, third IP `code_used`, token still valid, rotate
  gives fresh code). Docs state code is single use (second phone needs token or rotate).
- **P2-7 TTS memory budget + touch target + Map**: relay per-phone queued TTS byte cap
  2 MiB and aggregate 8 MiB with atomic reservation/rollback and drop accounting; budgets
  released on dequeue/unregister; status exposes `tts.queued_bytes_total` and per-phone
  `tts.queued_bytes`, plus `epoch`, budgets; page queue bounded to 32 chunks / 8 MiB
  decoded Float32 with oldest-drop counter; edit-context cancel button `min-height` 40 →
  44 px; Map-keyed acks (above). Tests: budget unit test (single phone 52 × 40 025-byte
  frames queued / 12 dropped; five phones fill global 209 frames / 111 dropped; per-phone
  and aggregate counters match; unregister releases bytes), seeded property loop
  (`tts_backpressure_budgets_epochs_and_stop_watch_hold_for_seeded_traffic`), static
  44 px check.

### P1-4 test ownership

Manager-level process finding. At the Review 008b fix pass the implementer added
`tests/property_tests.rs` with four deterministic fixed-seed LCG loops (state seq rules,
event ring/after/limit, proposal first-wins/desktop-decisions/bounds, TTS
epochs/budgets/stop-watch accounting) as additional honest coverage; those were not an
independent pod. The independent relay pod has since been added: **23 contract-derived
tests in `tests/independent_tests.rs`**, passing and reviewed in Review 009b (PASS); P1-4
is complete. Existing relay tests edited in the 008b fix pass were updated only for the
deliberately changed behaviours (single-use code / per-source limiter API, `Ack.saved`
field, `tts_begin` extra message, atomic snapshot failure path, new page content); no
assertion was loosened.

### Measured results after 008b fixes + 009b follow-ups (current head)

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test --offline       # 141 passed, 0 failed, 0 warnings (118 implementer + 23 independent pod)
cargo build --release      # see wall time below
node --check <page script> # exit 0
node scripts\phone_e2e.mjs <exe>   # 56/56 checks passed
```

| test target | tests | time (debug) | notes |
|---|---:|---:|---|
| `tests/cli_tests.rs` | 5 | ~3.1 s | + no-tls bind policy; TLS run also asserts QR `&fp=` payload + SVG |
| `tests/files_tests.rs` | 10 | ~0.05 s | + 4 atomic snapshot write/failure/temp-cleanup tests |
| `tests/http_tests.rs` | 12 | ~0.25 s | page needles for new UI + hidden-page TTS stop; code reuse `code_used`; per-source/single-use unit test; Node page syntax test |
| `tests/independent_tests.rs` | **23** | ~0.57 s | independent pod (contract-derived, real sockets, independent cert hash, seeded loops); complete per Review 009b |
| `tests/interface_tests.rs` | 26 | ~0.45 s | + 6 008b tests + 009b concurrency stress test (`tts_budget_accounting_survives_concurrent_unregister_and_say_stress`) |
| `tests/invariant_tests.rs` | 6 | ~0.08 s | + no-tls non-loopback config refusals |
| `tests/property_tests.rs` | 4 | ~0.01 s | seeded property loops (implementer tests; not the independent pod) |
| `tests/protocol_tests.rs` | 15 | ~0.01 s | `ServerControl::Ack` literal includes `saved: None` |
| `tests/ring_tests.rs` | 8 | ~0.00 s | unchanged |
| `tests/tls_tests.rs` | 5 | ~2.1 s | unchanged |
| `tests/token_tests.rs` | 12 | ~0.00 s | single-use redeem, per-source CodeLimiter, bounded buckets, QR payload helper |
| `tests/ws_tests.rs` | 15 | ~0.26 s | + atomic snapshot failure/recovery test; `ack.saved:true` check |
| **total** | **141** | **~6.8 s execution** | 0 failed, 0 ignored, 0 warnings |

Final `cargo test --offline` wall time on this host: 29.6 s including incremental test
recompile (was 117 tests / 53 E2E at the 008b fix pass before the independent pod existed);
`cargo build --release` incremental and E2E were re-run after the 009b follow-ups (exact
times and counts reported in the Review 009b section and the handoff).

**Browser E2E** (`scripts/phone_e2e.mjs`, headless Chrome/CDP, 390×844, fake camera+mic,
page opened with `&debug=1` for a test-only `window.__scarpaDebug` hook): **56/56 checks
passed** at current head (53/53 at review 009b head `83ed6fa`), including the original 26
(state before join, Review accept, accepted-state move, PCM16/Opus TTS, camera-tab state,
PTT audio), the 27 008b fix-pass checks (TTS gate closed after DELETE, late SCV1 discarded,
stale `tts_begin` ignored, new epoch opens, stop silences and clears queue, in-flight frame
after stop never accepted, newer epoch plays; fake-camera Start opens tracks + camera relay
socket and `SCF1` frames reach the relay; hidden visibility stops camera + mic
tracks/recorders/processors/timers and sends `voice_stop`; pagehide stops capture + closes
TTS gate; pageshow reconnects Live with no leaked tracks and state redelivered;
`__proto__` / `constructor` proposals render enabled, accepting `__proto__` queues an intent
and stores the ack in the Map; stale `seq 499` update ignored and `seq 500` applied; state
`speaking:false` closes gate; per-device revoke while listening stops tracks/recorder, sets
`fatal: device_revoked` and returns to the pairing view; zero uncaught page exceptions),
plus 3 009b checks: TTS gate open with queued audio before page hidden, page hidden stops
TTS locally (gate closed, queued bytes cleared, closedEpoch advanced), and late `SCV1`
after page hidden is ignored. E2E runtime is ~20 s (>10 s, which exposed and fixed the CLI
`wait()` timeout bug above).

**Screenshots** regenerated (390×844, demo state): `talk.png` 53 984 B, `review.png`
60 077 B, `camera.png` 45 264 B, `view.png` 42 004 B (new Session box), `talk-speaking.png`
52 934 B, `talk-dark.png` 54 065 B, `review-dark.png` 60 576 B, `camera-dark.png` 44 756 B,
`view-dark.png` 42 742 B. `impeccable detect --json` after the UI edits returned `[]`.

### Remaining deferred / risks after the fix pass

- Real phone on WiFi, real browser TLS trust UX, iOS/Android MediaRecorder/PCM/audio
  unlock, real camera encoder, background policies and WiFi throughput remain unverified
  (headless Chrome + fake devices are not a phone).
- Desktop Phase 2 wiring, Phase 3 ASR/TTS engines, Phase 4 View overlay not built; Opus
  TTS is forwarded but not decoded by the page.
- Pairing code rate limiting is per source IP only (token URL unaffected; single-use code
  means a second phone needs the token or a rotate; many source IPs can still spend
  guesses within the TTL). Lockout buckets persist across token rotation for the locked
  source until expiry.
- `proposal_update` is sent from the same watch value as its state; under rapid publishes
  intermediate states and their updates coalesce to the latest snapshot (authoritative).
- TTS is live-only (no queue for later phones) and drops under budget/channel pressure with
  counters; an over-cap TTS request is refused before assigning seqs/epoch. Crash during a
  snapshot write can leave a hidden `.frame-*.tmp` file (never a partial `frame-*`); same-
  user directory TOCTOU is narrowed (atomic replace) but local adversarial filesystem races
  remain out of scope. Windows read-only replace behaviour is covered conditionally (test
  accepts either atomic success or preserved-original failure).
- Earlier Phase 0/1 limits remain: loopback control API trusted; token visible in URL/QR;
  opaque camera frames; unbounded `--out` growth; unbounded TLS-handshake/HTTP tasks;
  device-revoke/registration race; open WS survives token expiry; loopback status client
  trusts any local cert; interface mic audio not gated by `voice_start`; decision map
  512/session; no long-poll/desktop WS.

## Review 009b P2 follow-up (2027-01-01)

Scope: `loop/relay/` plus this report and `loop/relay/README.md` only; `loop/ui`, `loop/speech`
and other crates were not touched. Source: `docs/paper-loop/reviews/review-009b-relay-prefs.md`
(P2-1 stale reports, P2-3 TTS queued-byte accounting race, P2-4 report vs page on hidden
visibility; all relay-only items).

### P2-3 — Lock-protected TTS queued-byte accounting

- **Race fixed (`src/interface.rs`, `src/state.rs`, `src/server.rs`)**: queued TTS byte
  accounting no longer uses independent `fetch_add`/`fetch_sub`/`swap` counters. A single
  `Mutex<TtsBudget>` (`RelayState.inner.tts_budget`) holds the aggregate `total` and a
  per-sink `by_sink: HashMap<usize, usize>` keyed by the sink counter `Arc` address (the
  `Arc<AtomicUsize>` returned by `interface_out_register` is still the observable per-phone
  counter used by status/tests). Lock order everywhere is `interface_tx -> tts_budget`.
- `interface_tts_reserve(counter, len)` checks aggregate and per-phone caps and increments
  both under the same mutex (no rollback window); returns false when the sink was
  unregistered concurrently, in which case `interface_say` sends nothing and counts a drop.
- `interface_tts_release_queued(counter, len)` releases bytes on task dequeue and on a
  failed `try_send`; it is a no-op when the sink is no longer in `by_sink` (unregister
  already returned its remaining bytes once), so a stale release can never double-subtract.
- `interface_out_unregister` removes the sink from the map and its budget entry under the
  same locks, returns the exact remaining bytes to `total` once and zeroes the observable
  counter. A concurrent `interface_say` holding a cloned sink either reserved before
  unregister (its bytes are included in the release) or reserves after (refused as
  unregistered, no send/leak). Re-registering the same device id replaces the old sink and
  releases the old sink's remaining budget. The server task calls
  `interface_tts_release_queued(&out_queued_bytes, len)` on every received frame.
- `interface_status` reads per-device queued bytes and `queued_bytes_total` under the same
  lock order so reported per-phone sum equals the aggregate snapshot; status JSON shape is
  unchanged.
- **Stress test** (`tests/interface_tests.rs::tts_budget_accounting_survives_concurrent_unregister_and_say_stress`):
  4 threads hammer `interface_say` while the test thread performs 300–5,000
  unregister/register cycles for the same device keeping retired receivers alive (so stale
  cloned sinks can attempt sends after unregister — the exact leak window), then joins,
  unregisters the active sink and asserts aggregate and per-phone queued bytes are exactly
  0; draining retired channels and dropping them changes accounting nothing (no
  underflow/double-subtract). `interface_tests` is now 26 tests.

### P2-4 — Hidden visibility stops TTS locally (page + E2E + docs)

- Decided to implement the stronger privacy/UX behaviour rather than weaken the report:
  `assets/index.html` `visibilitychange` handler now calls
  `haltLocalCapture('page hidden', true); stopTtsLocal('page hidden');` when hidden. This
  closes the TTS gate, stops/disconnects WebAudio, clears queued chunks and queued-byte
  count, and discards late `SCV1` frames (`lateIgnored`); a later `tts_begin` (newer epoch)
  is required to play again. The relay WebSocket and last applied state stay; no relay
  `interrupt` intent is sent on hide.
- E2E (`scripts/phone_e2e.mjs`) adds 3 checks: TTS gate open with queued audio before
  page hidden (epoch 70), page hidden closes the gate/clears queued audio (`closedEpoch >=
  70`), and a late `SCV1` after page hidden is ignored. Static page needle in
  `tests/http_tests.rs` asserts `stopTtsLocal('page hidden')`. E2E count is now 56/56.
- README Talk/Capture cleanup/privacy notes updated to match the implemented behaviour.

### P2-1 — Stale reports reconciled

- `loop/relay/README.md` and this report now state current head: at review 009b head
  `83ed6fa` the suite was **140 tests** (117 implementer + **23 independent pod**) and
  53/53 E2E; after this follow-up's new concurrency stress test and 3 hidden-TTS E2E
  checks it is **141 Rust tests** (118 implementer tests including 4 seeded property loops
  and the stress test + **23 independent-pod tests** in `tests/independent_tests.rs`) and
  **56/56** browser E2E checks. The independent pod is **complete** (review 009b PASS;
  P1-4 no longer listed as pending/deferred). Historical 008b-pass numbers (117 tests /
  53 E2E before the pod existed) are labelled as such where kept.
  `docs/research/relay-build.md` is the dated Phase 0 report (79 tests at its date) and
  was left as historical.

### Measured results after Review 009b follow-ups

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test --offline       # 141 passed, 0 failed, 0 warnings
cargo build --release --offline   # Finished release profile in 18.1 s (incremental)
node --check <page script> # exit 0; 80 949 bytes JS in 136 220-byte HTML asset
node scripts\phone_e2e.mjs <release exe>   # 56/56 checks passed in ~12.5 s
```

- `cargo test --offline`: **141 passed, 0 failed, 0 ignored, 0 warnings** across targets:
  cli 5, files 10, http 12, independent_tests 23, interface 26, invariant 6, property 4,
  protocol 15, ring 8, tls 5, token 12, ws 15 (sum ~6.7 s execution; 29.6 s wall including
  incremental test recompile).
- `cargo build --release --offline`: finished release profile in 18.1 s (wall 18.3 s).
- Page script `node --check`: exit 0; 80 949 bytes of JS in a 136 220-byte HTML asset.
- Browser E2E (`scripts/phone_e2e.mjs`, release binary, headless Chrome/CDP 390×844, fake
  camera+mic, `?debug=1` hook): **56/56 checks passed** in ~12.5 s.
- Screenshots unchanged in pixels (no visual CSS/HTML layout change; only the hidden
  visibility JS handler changed); 9 captures remain under `loop/relay/screenshots/`.

### Remaining deferred / risks after 009b follow-ups

No relay Review 009b P2 item remains open. Previously deferred items still stand: real
phone/WiFi/TLS trust/permissions/MediaRecorder/audio-unlock verification; Phase 2 desktop
wiring, Phase 3 ASR/TTS engines, Phase 4 View overlay; Opus TTS not decoded by the page;
per-source-only pairing-code guessing (single-use code still requires token/rotate for a
second phone); TTS live-only and drops under budget/channel pressure with counters; crash
may leave hidden `.frame-*.tmp` (never partial `frame-*`); same-user directory TOCTOU
remains out of scope; earlier Phase 0/1 limits (loopback control API trust, token in
URL/QR, unbounded `--out` growth, unbounded TLS/HTTP tasks, open WS until revoke/expiry,
loopback status client trusting any local cert, interface mic audio not gated by
`voice_start`, decision map 512/session, no long-poll/desktop WS).

## Phase 2 relay addition — deliver phone push-to-talk audio to the desktop (2027-01-01)

Scope: `loop/relay/` plus this report and `loop/relay/README.md` only. Contract:
[phase2-bridge.md](../paper-loop/phase2-bridge.md) section "Relay addition — deliver phone
push-to-talk audio to the desktop". No other crate was touched.

### Implemented

- **Utterance queue (`src/interface.rs`)**: `InterfaceBridge` now holds per-interface-device
  active partial utterances (`voice_start` opens, keyed by device id, `created_seq` = the
  queued `voice_start` event seq), a bounded ring of finalized
  `Utterance { id (monotonic u64 from 1), device (name), codec, sample_rate, duration_ms,
  pcm16, created_seq }`, and audio drop/codec counters. `SCA1` codec 0 (PCM16 mono 16 kHz)
  chunks append to the open utterance; caps are 60 s (= 1 920 000 bytes) and 2 MiB per
  utterance — excess bytes are truncated and counted (`dropped_overflow`, `overflow_bytes`,
  included in `dropped`); `duration_ms = pcm16_bytes * 1000 / 32000`. Codec 1 (WebM/Opus)
  is retained as metadata only (`codec:1, sample_rate:0, duration_ms:0`, empty PCM) and
  counted (`unsupported_codec_chunks`, `codec1_utterances`); its bytes are never stored or
  decoded, and mixing codecs in one utterance is dropped/counted (`dropped_codec_mismatch`).
  Audio arriving with no open `voice_start` is ignored/counted (`dropped_no_start`);
  `voice_start` without chunks or `voice_stop` with no audio drops/counts as empty
  (`dropped_empty`, no id consumed); disconnect, socket error, revoke or a malformed `SCA1`
  error discards the partial and counts it (`partial_discarded`, in `dropped`). Ring bounds:
  8 utterances / 16 MiB retained PCM; the oldest is evicted and counted (`evicted`, in
  `dropped`). Only `role=interface` sockets feed the queue (`handle_binary` gate); camera/mic
  audio ingest is unchanged and never queued, view audio remains `role_not_allowed`.
- **Control API (`src/server.rs`)**: `GET /api/interface/audio?after=<id>&limit=<n>` (same
  `control_auth` loopback-or-token rule) returns non-consuming
  `{schema:"scarpa.phone.audio/1", utterances:[{id, device, codec, sample_rate, duration_ms,
  pcm16_base64}], dropped, next_after}`; `next_after` is the last returned id (or echoes
  `after`); `limit` 1..=256 (default 256); bad `after`/`limit` → 400 `bad_request`.
  `GET /api/interface/audio/latest` returns the same envelope with at most the newest
  utterance. `GET /api/interface/status` adds `audio:{utterances, retained_bytes,
  max_utterances, max_bytes, max_utterance_bytes, max_utterance_duration_ms,
  max_utterance_pcm_bytes, last_id, next_id, finalized, dropped, evicted, partial_discarded,
  dropped_no_start, dropped_overflow, dropped_codec_mismatch, dropped_empty, overflow_bytes,
  unsupported_codec_chunks, codec1_utterances, active_partials}`. `voice_start`/`voice_stop`
  intents are still queued as before; `voice_stop` finalizes before queueing the intent and
  `voice_start` opens after its ack seq is assigned.
- **Phone page (`assets/index.html`)**: PTT previously tried `MediaRecorder`
  (WebM/Opus, codec 1) first and used PCM16 only as a fallback. It now prefers
  `startVoicePcm` (codec 0, PCM16 mono 16 kHz) and keeps WebM/Opus only as fallback; the PCM
  path requests `AudioContext({sampleRate:16000})`, falls back to a default-rate context and
  downsamples by `ctx.sampleRate / 16000` so every `SCA1` chunk is 16 kHz PCM16 even when the
  browser ignores the rate hint. `?debug=1` `captureState()` now exposes `voiceMode`.

### Tests and measured results

- `tests/interface_tests.rs` grew from 26 to 35 (+9): utterance framing/created_seq/empty
  drop; 60 s/2 MiB caps and overflow accounting; 8-utterance ring eviction plus non-consuming
  `after`/`limit`/`latest`; codec 1 metadata unsupported + codec mismatch + no-start drops;
  disconnect and malformed-audio error partial discard; non-interface roles never queued;
  audio control auth (loopback/token/invalid); page PTT prefers PCM16; over-the-wire WS
  framing + `/api/interface/audio`, `/latest`, status, invalid query params, and intent queue
  unchanged.
- `cargo test --offline`: **150 passed, 0 failed, 0 ignored, 0 warnings** (127 implementer +
  23 independent pod; interface 35, cli 5, files 10, http 12, independent 23, invariant 6,
  property 4, protocol 15, ring 8, tls 5, token 12, ws 15).
- `cargo build --release --offline`: finished release profile in 17.95 s.
- `node --check` on `scripts/phone_e2e.mjs` and the extracted page script: exit 0; page JS
  81 576 bytes.
- Browser E2E (`node scripts/phone_e2e.mjs <release exe>`, headless Chrome/CDP 390×844,
  fake camera+mic, `?debug=1`): **59/59 checks passed**, including the three new checks:
  page PTT mode is `pcm16 16 kHz` with `voiceProc` and no `voiceRecorder`; releasing PTT
  (`voice_stop`) finalizes a `codec:0, sample_rate:16000` utterance for device `e2e-phone`
  with non-empty `pcm16_base64` on `GET /api/interface/audio`; `/api/interface/status`
  reports the audio utterance queue.

### Honest limits

- Only the newest 8 utterances are queryable; evicted ids appear as gaps via `next_after`
  (desktop sees `dropped`). PTT audio lives in memory only (no disk persistence) until
  eviction.
- Codec 1 is metadata-only: `sample_rate`/`duration_ms` are 0 because the relay does not
  decode WebM/Opus; the desktop bridge must report it unsupported.
- `created_seq` is stored on the internal `Utterance` (voice_start event seq) and is not in
  the `scarpa.phone.audio/1` JSON envelope, which carries exactly the contract fields.
- Real-phone PTT audio, real ASR of delivered PCM, and the desktop bridge consumer remain
  device/bridge-slice work.

## Portability follow-up (2027-01-01)

Scope: `loop/relay/` plus this report and `loop/relay/README.md` only; no other crate was
touched. Contract: [install-update.md](../paper-loop/install-update.md) (Version,
TLS / HTTP, Tests and gate, Supported OS matrix).

### Implemented

- **`--version`**: `scarpa-relay --version` (also `-V` and `version`) prints
  `scarpa-relay <version> (<target-triple>)` and exits 0. `loop/relay/build.rs` bakes
  `SCARPA_VERSION` from repository-root `VERSION` when present and non-empty, otherwise
  `0.1.0`, and `SCARPA_TARGET` from Cargo's `TARGET`. The startup banner and `/api/status`
  `version` field now use the same `scarpa_relay::VERSION` constant. Existing commands and
  flags (`serve`, `status`, `--help`) are preserved; help usage now also lists
  `scarpa-relay --version`. On this host: `scarpa-relay 0.1.0 (x86_64-pc-windows-msvc)`.
- **Cross-platform tests reviewed**: tests already use `CARGO_BIN_EXE_scarpa-relay` (Cargo
  supplies the platform executable path/`.exe` suffix); no hard-coded `.exe` exists in
  tests; OS-specific fixtures/assertions are under `cfg(windows)` / `cfg(unix)` /
  `cfg(not(windows))` (`files_tests.rs`, `independent_tests.rs`). No test outside
  `cfg(windows)` calls PowerShell or `.cmd`; the only subprocesses are the relay binary and
  optional `node --check` (skipped when node is absent). The optional E2E/screenshot
  helpers are a plain Node 22+ script whose Chrome/Edge lookup already covers Windows,
  macOS and Linux.
- **TLS dependency audit**: no OpenSSL/native-tls anywhere in the graph.
  `cargo tree --offline --edges normal,build,dev` matches **0** lines for
  `openssl|native-tls|schannel|security-framework`; `Cargo.lock` contains no `openssl*`,
  `native-tls`, `schannel`, `security-framework*`, `boring*` or `rustls-native-certs`
  package; runtime TLS is `rustls 0.23.46` + `ring` + `rcgen` (`windows-sys` is
  `cfg(windows)` only). Added `tests/version_portability_tests.rs` (2 tests) covering the
  `--version` contract and this dependency guard.
- **Docs OS matrix**: `loop/relay/README.md` states the supported matrix (`windows-x64` =
  Windows 10/11 x64, `macos-arm64` = macOS 15+ Apple Silicon, `linux-x64` = x86-64 glibc
  >= 2.34 / Ubuntu 24.04+), cross-platform build/test commands (Windows `scripts/env.ps1`
  kept as an optional helper), the `--version` contract and the no-OpenSSL stack.

### Measured results (Windows x64, 2027-01-01)

```powershell
. .\scripts\env.ps1
cd loop\relay
cargo test --offline              # 152 passed, 0 failed, 0 ignored, 0 warnings; exit 0
cargo build --release --offline   # Finished release profile in 33.23 s (wall 33.34 s)
scarpa-relay.exe --version        # scarpa-relay 0.1.0 (x86_64-pc-windows-msvc)
```

- `cargo test --offline`: **152 passed, 0 failed, 0 ignored, 0 warnings** (129 implementer
  + 23 independent pod). Targets: cli 5, files 10, http 12, independent 23, interface 35,
  invariant 6, property 4, protocol 15, ring 8, tls 5, token 12, version_portability 2,
  ws 15; lib/main/doc-tests 0. Test-profile compile: 9.59 s (wall 22.85 s including all
  test execution). Per-target test times: cli 2.24 s, files 0.04 s, http 0.22 s,
  independent 0.38 s, interface 0.33 s, invariant 0.05 s, property 0.01 s, protocol 0.00 s,
  ring 0.00 s, tls 2.05 s, token 0.00 s, version_portability 0.04 s, ws 0.27 s.
- `cargo build --release --offline`: finished release profile in **33.23 s** (wall
  33.34 s); `scarpa-relay --version` and `-V` print
  `scarpa-relay 0.1.0 (x86_64-pc-windows-msvc)` and exit 0.
- `cargo tree --offline --edges normal,build,dev` lines matching
  `openssl|native-tls|schannel|security-framework`: **0**.
- Browser E2E and screenshots were not re-run because this follow-up changes no page asset
  or runtime behaviour; the last measured 59/59 browser E2E remains the reference run.

### Honest limits

- Only Windows x64 was built and tested here. macOS arm64 and Linux x64 are the documented
  supported targets, and the test/source audit found no Windows-only exe name or
  PowerShell/`.cmd` assumption outside `cfg(windows)`, but this follow-up did not execute
  the suite on those hosts (CI/xtask execution there remains the contract gate).
- The repository-root `VERSION` file (present as `0.1.0` during this follow-up; `build.rs`
  tracks `../../VERSION` and falls back to `0.1.0` when absent or empty) is the version
  source; a future version bump needs only a rebuild, not a code edit.
