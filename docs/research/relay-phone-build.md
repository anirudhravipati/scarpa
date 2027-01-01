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
3. **Tests + screenshots**: 99 Rust tests pass (0 failed, 0 warnings; 18 new bridge/SCV1
   tests + 1 new page/Node test, plus updated page assertions); `node --check` passes;
   9 headless 390×844 screenshots under `loop/relay/screenshots/` (light + dark); a real
   headless-Chrome E2E over the live WebSocket path passed 26/26 checks.

Not built (later phases / deferred, stated honestly below): desktop agent/UI wiring
(publishes state, consumes intents, executes approvals), ASR/TTS engines, View overlay,
real-phone WiFi verification, Opus decoding in the page.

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
