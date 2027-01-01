# Suite topology & process architecture — systems architect memo

Date: 2027-01-01 · Design-only round (no product code/contracts/tests edited). Inputs read:
`_brief.md`, `_addendum-agent-follow-me.md`, `docs/paper-loop/{relay,phone-interface,phase2-bridge,install-update,installer,agent-sdk}.md`,
`docs/research/{phase2-bridge-build,relay-phone-build}.md` (and tail), `loop/{ui,relay,bridge,agent,install}` source,
`tools/xtask/src/main.rs`, gpui 0.3.0 crate source in the cargo registry. Labels used below:
**[F]** fact read in code/docs · **[E]** estimate · **[P]** proposal/recommendation.

---

## 0. Recommendation (decision, not a menu)

**[P] One process, three engines, subprocesses only for short-lived tools.**

`scarpa-ui` links `scarpa-relay` and `scarpa-bridge` (plus a new thin `scarpa-suite` crate) as libraries.
Inside the UI process: (a) gpui main thread + gpui executors own pixels/input; (b) a **SuiteEngine** owns one
dedicated tokio runtime that runs the embedded relay server (port 0, TLS, token/QR) and the suite actor loop;
(c) the bridge's existing worker threads run agent turns, ASR and TTS off the UI thread. `scarpa-loop`,
`transcribe-cli` and TTS subprocesses stay child processes exactly as today. Standalone `scarpa-relay` and
`scarpa-bridge` binaries keep shipping unchanged for headless use, tests and the frozen oracle.

The relay **window** is a gpui view (two view entities over one shared app-level relay model): embedded as a
panel in the main window, detachable as its own OS window, re-docking on close. The relay **service** lives for
the app lifetime, independent of any window; quitting (last window closed) stops it gracefully.

```
                     scarpa-ui process (one OS process)
 ┌───────────────────────────────────────────────────────────────────────────────┐
 │ gpui main thread (render/input)      gpui foreground/background executors     │
 │   MainWindow: Shell (plan/doc, Agent panel, Proposals, Error Inbox, Relay     │
 │     panel)  ──detach──▶  RelayWindow (RelayWindowView, own OS window)         │
 │        │  observes SuiteEvent (tokio broadcast)   ▲ commands (channels)       │
 │        ▼                                          │                           │
 │ SuiteEngine (plain Rust, Arc in gpui Global)      │                           │
 │   tokio runtime thread: RelayServer (axum/rustls, port 0, TLS)                │
 │     phone WS  ◀── scarpa.phone/2 state ── SuiteEngine StateBuilder            │
 │     phone WS  ──▶ intents / SCA1 audio / SCF1 frames (relay ring + index)     │
 │   AvTimeline (canonical session_t_us, per-device clock sync, frame/utterance  │
 │     alignment, FrameIndex queries)  ◀── raw capture+ingest stamps from relay  │
 │   bridge engine: turn worker, ASR worker, TTS worker (std threads)            │
 │   AgentHost (conversation, questions, triggers, budgets, provider calls,      │
 │     frame/look-at/vision/gap-feedback tools)                                  │
 │   Vision service (loop/vision lib, bounded workers) + artifact cache (§5)     │
 │        │ provider HTTP (only cloud egress, opt-in)                            │
 └────────┼──────────────────────────────────────────────────────────────────────┘
          ▼ child processes (short-lived)                    PHONE (browser)
   scarpa-loop (Blood, plan authority)              /ws/phone  /ws  (HTTPS+WSS, LAN)
   transcribe-cli / TTS engine                      Camera+Chat page (embedded asset)
```

Why not supervised children for relay/bridge:
- **[F]** Updater swaps the whole `bin/` directory and is only applied while the UI is not running
  (`install-update.md:150-172`). Extra long-lived exes inside `bin/` add Windows file-lock and orphan risks.
- **[F]** Relay already exposes in-process state methods (`RelayState::publish_interface_state`,
  `interface_events_after`, `interface_audio_after`, `interface_say`, `interface_tts_stop`, `interface_status`,
  `loop/relay/src/interface.rs:1294-1650`) and the HTTP handlers are thin wrappers (`server.rs:597-760`).
  Pushing snapshots/intents through loopback HTTP *inside one process* buys only failure modes.
- **[F]** Bridge requires `--relay-url`, a token/port handshake and a plan file (`bridge.rs:284-299`); relay
  binds a port and generates a per-session token. Two processes need port/token passing, single-instance
  locking and stale-process cleanup. In-process, port 0 + `RelayServer::port()` (`server.rs:1949`) and a shared
  token make coordination trivial.
- **[E]** Startup: two fewer process launches and no TLS/HTTP round trips (tens to low hundreds of ms saved);
  memory roughly comparable (one copy of each library). Binary/build cost increases (axum, tokio, rustls,
  rcgen, qrcode, agent, speech into `scarpa-ui`) — measure.
- **Cost of embedding:** a hard fault in relay/bridge can take the UI down. Mitigation: both are pure Rust
  (no C deps), tokio catches task panics (`JoinError`), and SuiteEngine supervises + restarts the relay task,
  surfacing a typed Error Inbox row. If crash isolation is ever required, `scarpa-relay serve` as a supervised
  child remains available behind the same `RelayTransport` port (hybrid hedge, not the default).

Prerequisites (must land before linking; **[F]**):
1. **Unify the rustls pin.** relay pins `rustls =0.23.46` (`loop/relay/Cargo.toml:25`), agent/speech/bridge pin
   `=0.23.48`. Cargo can compile two copies, but unify to one (and keep the bridge "no native-tls" portability
   test passing, `bridge/src/lib.rs:33-52`).
2. **New crate `loop/suite` (`scarpa-suite`, lib).** Depends on `scarpa-relay` (lib), `scarpa-bridge` (lib),
   `scarpa-agent`, `scarpa-speech`. `scarpa-ui` depends only on `scarpa-suite` (not directly on relay/bridge).
   Crates stay separate directories/lockfiles, as today; CI `CRATES` list gains `suite` (xtask `main.rs:36-38`).
3. Bridge's relay client (`bridge/src/relay.rs`) becomes a trait (`RelayTransport`) with the existing `ureq`
   HTTP impl (CLI/tests unchanged) and an in-process impl calling `RelayState` methods.
4. Relay's interface storage/queries get explicit `pub` methods where missing (event enqueue notify) so the
   suite never reaches into private fields. The HTTP/WS contract is untouched.

**Facade split inside the process (what runs where):**

| Concern | Owner | Thread |
|---|---|---|
| Pixels, input, view state, panels, windows | `scarpa-ui` (gpui) | gpui main |
| Relay listener, TLS, WS fan-out, frame ring/index, pairing token/QR, device registry | `RelayServer` in `scarpa-suite` | SuiteEngine tokio runtime |
| `scarpa.phone/*` snapshot assembly, seq ownership, intent/audio cursors, chat/agent state machine | `SuiteEngine StateBuilder` | SuiteEngine runtime/actor |
| Agent turn loop, provider calls, proposals creation, ASR, TTS synthesis | bridge workers + `AgentHost` | dedicated std threads (existing bridge pattern) |
| Plan reads/writes (Blood), preview/commit, export/report | `scarpa-loop` child via `CoreClient`/`LoopCli` | brief blocking calls (bg thread) |
| Frame buffer, vision frame selection, rolling storage | relay + media pipeline (media memo) | relay runtime + disk |

---

## 1. Event/message backbone

**[P] Typed in-process ports inside the process; the relay's HTTPS/WS API stays the *phone* boundary only.**

- **Relay → suite (intents, utterances, device/camera events):** use the existing non-consuming cursor
  semantics (`interface_events_after(after, limit)`, `interface_audio_after(after, limit)`) so behavior matches
  `scarpa.phone/1`, `scarpa.phone.audio/1` and the bridge tests, but replace 100 ms HTTP polling with a
  `tokio::sync::Notify`/`broadcast` wake from `RelayState::submit_interface_intent` (`interface.rs:1393`) and
  utterance finalize (`interface.rs:908`). Audio PCM16 bytes stay bytes (no base64) — skip the base64 encode/
  decode round trip of the HTTP API.
- **Suite → relay (state, TTS):** call `publish_interface_state` (`interface.rs:1294`) and `interface_say`
  (`interface.rs:1525`) directly. **One owner of `state.seq`**: the StateBuilder in `scarpa-suite` (today the
  bridge owns it; standalone bridge keeps that behavior).
- **Suite → UI:** `broadcast::Sender<SuiteEvent>` of typed events: `RelayStatusChanged`, `DeviceListChanged`,
  `CameraFrameAvailable(seq)`, `PhoneStatePublished(seq)`, `AgentDelta{turn, text}`, `AgentActivity`,
  `QuestionAsked`, `ProposalChanged`, `ErrorRowAdded`, `DocumentBound/Unbound`, `EngineStatus`. gpui consumes it
  with `cx.spawn(async move |cx| while let Ok(ev) = rx.recv().await { ... })`; `tokio::sync::broadcast::recv` is
  executor-agnostic (does not need a tokio reactor) — verify in the first spike. UI → engine: methods on the
  `SuiteEngine` handle (start/stop relay, rotate token, detach is UI-only, prompt, answer question, accept/
  reject/edit proposal, cancel run, bind document).
- **Binary vs JSON:** JSON only for the phone-facing `scarpa.phone/*` snapshot and control messages; camera
  frames (`SCF1`), audio (`SCA1`, `SCV1`) stay binary on the phone WS and in-process as `Arc<[u8]>`/`Vec<u8>`
  (JPEG frame in relay ring; PCM16 utterance; PCM16 TTS chunks). No video ever goes to an LLM; `AgentHost` tools
  request specific frame ids (`look_at_frame(id)`) and the provider layer turns *those* into image content parts
  only when the model has vision and cloud consent is on (vision/media memo owns extraction).
- **Where authority lives:** relay is authority for pairing/devices/frames/utterance framing and for the
  current phone-facing snapshot; `AvTimeline` (suite) is authority for the canonical session clock, per-device
  clock alignment and utterance↔frame timing (§4); `DocumentHost` (UI) is authority for plan content,
  selection, undo and "which document is open"; `AgentHost` is authority for conversation, runs, questions and
  proposals; `scarpa-agent`
  `ProposalStore`/agent audit remain authority for proposal records and acceptance provenance on disk; Blood
  (`scarpa-loop`) is plan authority. No duplicated mutable state: UI views render `SuiteEvent`-derived caches +
  their own document model.

**Document binding (plan-open dependency):** **[F]** bridge `new()` requires an existing plan file
(`bridge.rs:284-299`); relay requires nothing. **[P]** Relay starts at app launch. The suite binds/unbinds a
document when the UI opens/closes/switches a plan; with no document the phone still pairs, camera/preview works,
PTT audio is accepted but the agent turn is refused typed ("No plan open — open a plan on the desktop") and the
phone shows an honest state. Standalone bridge requires `--plan` as today.

**Single writer for the plan:** **[F]** the UI edits a temp working copy (`core.work_plan()`, `shell.rs:599,
1069`) through `apply_edit` → `core.exec_chain(&self.work_plan, ...)` → reload model/report (`shell.rs:2241-2300`);
the user's `.scarpa` only changes on SAVE. **[P]** Bind the suite to the **working copy path**, never the user's
doc path. Every UI edit keeps the working copy byte-current, so bridge previews/accepts (existing
`ProposalStore::accept(id, Some(plan), ...)`, `phase2-bridge-build.md:147-161`) see true state. Serialize
mutations with one per-document `Arc<Mutex<()>>` taken by UI edit paths and bridge accept/reject; after an
accepted proposal the engine emits `PlanMutatedByProposal` and the UI reloads from the working copy, pushes an
undo snapshot (undoable acceptance), marks dirty, refreshes register + proposals. **[E]** accept latency
~0.3-1 s (Blood preview/commit); the UI must not block its render thread waiting on it. Note: today `apply_edit`
runs Blood synchronously on the gpui thread (`shell.rs:2253`) — pre-existing; do not copy that pattern for
phone-originated accepts (run on the bridge worker, notify UI after). If the document is Home or a phone accept
races an in-progress UI command, the mutex serializes; the loser gets a typed busy/stale error row, never a
silent overwrite.

---

## 2. Relay window inside Scarpa (gpui 0.3.0)

**Verified gpui 0.3.0 capabilities [F, registry `gpui-0.3.0/src/`]:** `App::open_window(options, build_root_view)
-> Task<Result<WindowHandle<V>>>` (`app.rs:1768`), `WindowOptions` (bounds, title, min size, app_id),
`Window::on_window_should_close` (`window.rs:7905`), `App::on_window_closed` observer (`app.rs:3132`),
`App::windows()` (`app.rs:1714`), `Window::remove_window` (`window.rs:3039`), `Context::activate_window`
(`window.rs:7660`), `observe_window_bounds` (`app/context.rs:397`), `on_app_quit` (`app/context.rs:195`),
`cx.spawn`/background executors (`app.rs:2712`). Elements include `img(ImageSource)` (`elements/img.rs:212`) and
`svg()` (`elements/svg.rs:30`).
**Limits:** no native docking/drag-to-detach — detach is an explicit action swapping presentation; Scarpa only
uses one window today (`main.rs:202`; Preferences is an in-window overlay, `shell.rs:665`); rendering one gpui
`Entity` simultaneously in two windows is unverified — avoid it; multi-window gpui tests are not exercised in
this repo (must be added); QR `Svg`/image preview need an asset/source path (app currently registers only
fonts, `main.rs:120-136`) — verify `img`/`svg` rendering of QR + JPEG frames before committing (spike).

**[P] Structure:**
- **One app-level model** (`RelayModel` / suite snapshot) created once in `App` (stored via a gpui `Global`
  holding `Arc<SuiteEngine>` + a `RelaySnapshot`), so it survives closing either window. It holds: engine
  status, bound port/URLs, token/code/QR payload + fingerprint, device list (role, fps, last frame, sensing),
  latest-frame counter/handle, audio/transcript/agent summary, error rows, relay start/stop state.
- **Two thin view entities** subscribing to `SuiteEvent`: `RelayPanel` (rendered in the main window, e.g. a
  docked palette next to Proposals/Error Inbox with a `Detach` action; main window status bar always shows a
  relay chip `Relay: ready · 0 devices` / `1 phone · camera on` / `stopped`) and `RelayWindowView` (root of the
  detached window: same sections + full device list, large QR, camera preview, agent activity/questions mirror,
  `Dock back` + `Stop relay` + `Rotate token`).
- **Detach:** hide `RelayPanel`, `cx.open_window(WindowOptions{ title "Scarpa Relay", min 380×480, default
  ~520×760, app_id "scarpa-ui", window_bounds from saved settings }, |w,cx| RelayWindowView::new(model))`;
  keep the `WindowHandle` in the model; if already detached, `activate_window`. Re-dock: `window.remove_window()`
  (via handle update) → `on_window_closed` observer flips `detached=false` → `RelayPanel` visible again; also
  re-dock from the panel/command if the user re-invokes "Relay". Closing the detached window by the OS X
  re-docks (least surprise: the relay never silently disappears; the service keeps running either way).
- **State sharing:** both views read the same `RelaySnapshot` (single source) and issue commands to the same
  `SuiteEngine`; no duplicated relay/bridge state, no second relay.
- **No hidden listener:** relay auto-starts at launch (default, configurable) but the status chip, sensing
  indicator and Stop/Start make it visible. Open question #1.

**Lifecycle / quit:** `QuitMode::LastWindowClosed` stays (`main.rs:162`). Closing the main window (after the
existing dirty-plan guard, `shell.rs:1708`) leaves a detached relay window alive: app keeps running, document
unbinds (bridge idle, phone sees honest "no plan open"), relay keeps serving camera/pairing. Closing the last
window runs the `on_app_quit` hook: cancel active turns/ASR/TTS → `RelayServer::request_shutdown()` → bounded
wait (~500 ms **[E]**) so phone WS clients get `server_shutdown`/close → exit. The updater is unaffected: it
applies only after the UI process exits; embedded relay/bridge die with it, leaving no orphan exe in `bin/`.
**Single instance:** take a per-user lock in the data dir at UI startup (outside `RelayServer::start`, so tests
spawning many relays on port 0 keep working); a second `scarpa-ui` reports a typed notice and exits (focus-existing
is a later nicety). Embedded relay always binds **port 0**; standalone CLI keeps 47653.

**QR/pairing/preview in-app:** derive the QR payload from `RelayState::build_status(true)` + `token::qr_payload_url`
(`token.rs:131`), render with `qrcode`/`qr::render_svg` (`qr.rs`) — preferred: draw modules directly as gpui
shapes (no SVG asset pipeline), fallback `svg()`. Camera preview: latest frame bytes from relay ring →
`img()`; **[E]** decode cost at 12 fps is fine on the background executor, refresh throttled to ~6 fps for the
panel. Pairing token rotation (TTL 1800 s, `token.rs:24`) refreshes the QR surface; devices can be revoked from
the list (existing relay API).

---

## 3. Agent host & provider layer (addendum)

**Current facts [F]:** `scarpa-agent` has one `ModelProvider` trait with blocking
`complete(&mut self, &CompletionRequest) -> AgentResult<CompletionResponse>` (`provider.rs:109-131`);
`ChatMessage` is text-only (no image content parts, `provider.rs:53-95`); only `MockProvider` and one
`OpenAiCompatibleProvider` (`provider.rs:231,307`); `AgentEvent` is session/text/tool_call/preview/proposal/
commit/tool_result/error/done, non-streaming (`session.rs:36-87`); tool surface = command catalog + queries +
sensor + code mode (`tools.rs:161-170`), no `ask_user`, no memory. Bridge builds a fresh `AgentSession` per
prompt (`TurnJob`, `bridge.rs`), so there is no persistent conversation. UI has no agent wiring (Proposals palette
only shows report PROPOSED entities, `shell.rs:8284-8342`). Settings have speech/voice/theme only
(`prefs.rs:203`); no provider config; specs carry `provider/base_url/api_key_env` with keys in env only.

**[P] Placement:** runtime, provider layer, tool surface and proposals stay in `scarpa-agent` (pure library).
A new **`AgentHost`** in `scarpa-suite` owns conversation/session state and lives on the SuiteEngine side — never
on the gpui thread. The UI is only views + commands. The bridge CLI's `--provider mock|openai` maps onto the
same provider layer for compatibility.

**General agent runtime (not follow-me-specific):**
- **Conversation model** per bound document: bounded turn log (user/agent/tool/system, persisted beside the
  plan/project only if the user enables memory), plan/paper context assembled fresh per turn (never stale:
  `DocumentHost::snapshot()` + relay camera status + chosen frames + memory notes), agent spec/profile selection.
- **Tool surface (all gated by spec permissions + proposals):** existing `scarpa-loop` command tools (preview →
  Proposal), plan queries (report/export/commands), sensor tools (`scarpa-sense`/`scarpa-trace`), code mode; new
  read-only context tools `get_paper_observations`, `look_at {reference}` and `look_at_frame(frame_id)`
  (§4 — timed utterance/word/moment frame resolution with provenance), vision tools
  (`vision_ops`/`view_artifact`, §5), `report_sensor_gap`/`record_diagnosis` (§5), `remember(note)`/
  `recall(query)` (workspace-scoped, explicit, audited); and **`ask_user {question, kind, options?}`**
  which is non-mutating and never answered by the model.
- **`ask_user` is a first-class turn, not a blocked thread:** the tool validates and records a pending
  `Question{id, text, kind, context_refs}` (frame ids, entity ids, missing facts); the run ends with status
  `waiting_answer`. Any answer (phone voice/text, desktop chat) starts the next turn quoting the question id.
  This is restartable, works with any provider/tool loop, and is exactly how scale/material/annotation
  clarifications flow — for any request, not just a named mode.
- **Event-triggered turns (generic):** a session profile may subscribe to generic triggers (new marked frames /
  speech highlights, new paper observation batches, plan edits). The host coalesces/rate-limits triggers and
  starts a normal turn when idle or queues one. "Scarpa, follow me" is then just a long-running conversation
  configured with a standing instruction, sensor/frame tools and triggers — **no follow-me code path**; plan
  questions, checks, edits, explanations, options, memory and refusals use the same loop. The agent's mutating
  output stays `PROPOSED`; standing consent never bypasses per-proposal acceptance (security memo).
- **Streaming:** extend the provider trait to an event stream (text deltas, finalized tool calls, usage, finish
  reason, error) with a default adapter that wraps today's `complete` (mock/existing provider unchanged).
  `AgentHost` maps deltas to `SuiteEvent::AgentDelta` and coalesced phone snapshot updates (≤ ~4 Hz **[E]**,
  bounded text, stable transcript id with `streaming:true`). Cancellation handle stays (`session.rs:341`).
- **Budgets & honesty:** per-turn token/cost caps, max tool calls (existing `RunCounters`), timeout; every
  provider/ASR/TTS failure becomes a typed Error Inbox row + system transcript line; no fake transcript or
  geometry; measurements only from kernel/sensor tools.

**Provider layer (in `scarpa-agent`):** replace inline spec fields with **provider profiles**
(`scarpa.providers/1`, non-secret: id, wire format `openai_chat | anthropic_messages | responses`, base_url,
auth method reference, headers, model catalog + cached capabilities [streaming, tools, vision, context size,
pricing], fallback order). Built-in profiles: OpenRouter, Fireworks, Anthropic, OpenAI-compatible (custom
base_url), and **Vercel AI Gateway**; OrcaRouter as an OpenAI-compatible profile pending its docs.
**Auth methods:** env API key; env bearer/OIDC token (re-read per request, never persisted — e.g.
`VERCEL_OIDC_TOKEN`); request-scoped token pass/BYOK headers per gateway contract. The principal's "versal
token pass" wording is ambiguous — design covers API key, OIDC bearer and BYOK/token-pass; confirm which
(open question #5). Streaming parsers per wire format, retry/backoff for 429/5xx/network (never after a tool
side effect; respect Retry-After), cancellation, typed errors, capability check before sending images/tools
(refuse typed if unsupported), model listing with manual refresh + honest "unknown" capabilities.
**Keys/secrets:** never in settings, specs, plan, audit or phone state; `SecretStore` port — env var first,
OS credential store (keyring) for keys entered in Preferences, redact in logs/diagnostics; Preferences shows
configured/missing/expired status only.

**UI wiring:** Preferences gains an "Agent providers" section (profile choice, model picker, key status/entry,
test connection, budget, explicit cloud-disclosure toggles for text and for frames). Main window gains an
**Agent panel** (conversation, streaming reply, tool activity, question cards, proposal cards calling the same
accept/reject path as the Proposals palette/phone). Relay window shows the mirror (status, question card,
recent transcript). One conversation, three views.

---

## 4. A/V sync & canonical session timeline (Addendum 3)

**Current facts [F]:** the phone page stamps **both** `SCF1` frames and `SCA1` chunks with
`BigInt(Date.now()) * 1000` — wall clock, **millisecond granularity**, no capture-latency info
(`relay/assets/index.html:1722,2292,2343`). Relay stores `StoredFrame { ingest_seq, seq, timestamp_us,
received_at_ms }` (`ring.rs:10-26`) and `Utterance { id, device, codec, sample_rate, duration_ms, pcm16,
created_seq }` (`interface.rs:679-691`) — the SCA1 header `timestamp_us` is **discarded** in
`audio_chunk` (`interface.rs:866`), and utterances carry **no start/end time at all**, so today there is
no frame↔utterance sync beyond arrival order. Bridge speech returns duration only (`speech.rs:416`);
transcribe.cpp word/segment timestamps are not surfaced (must verify the CLI's JSON output; fallback
needed). Phone audio and video share one browser clock (`Date.now()`), which is the only sync asset today;
it can jump with NTP and is quantised to 1 ms.

**[P] One canonical timeline, owned by the suite host; relay carries raw clocks, never canonical time.**

- **Canonical clock (`AvTimeline`, in `scarpa-suite`):** a single monotonic microsecond clock started once
  with `SuiteEngine` (`session_t_us = host_monotonic_us − t0`, with `t0` anchored to Unix time once for
  display). Every frame, audio chunk, utterance, transcript word, intent, proposal and question gets a
  `session_t_us` derived only from this clock. Wall time is metadata, never used for ordering or windows.
- **Capture vs ingest stamps:** each media sample carries *both* raw stamps end-to-end and a derived
  canonical time: `capture_ts_us` (phone clock domain), `relay_rx_mono_us` (relay's monotonic receive time
  at ingest), `session_t_us` (computed by `AvTimeline`), plus `clock_quality`. Relay records the raw pair
  at ingest; it does **not** convert clocks. Suite computes canonical times and attaches them to the
  in-process frame/utterance records (same struct that feeds the ring/index and the agent).
- **Phone clock sync protocol (additive, legacy-compatible):** phone page v2 uses **monotonic**
  `performance.timeOrigin + performance.now()` (µs) for capture stamps in the *same* SCF1/SCA1
  `timestamp_us` field and declares `clock:"mono_us"` in the WS `hello`; relay WS control adds
  `clock_ping {id,t0_us}` / `clock_pong {id,t0_us,t1_us,t2_us}` (NTP-style; client sends t0, server
  stamps t1 receive/t2 reply; client reports t3 or server computes offset+RTT). `AvTimeline` keeps a
  per-device `DeviceClockModel { offset_us, drift_ppm, uncertainty_us, quality, last_sync }` from the
  min-RTT handshake samples + every frame/chunk arrival (smooth offset, linear drift bounded per
  session). Legacy phone pages/fixtures that send no `clock` are mapped as wall-µs with quality
  `coarse_ms_uncalibrated` (uncertainty ≥ 1 ms + no capture latency) — honoured honestly, no fake
  precision. Uncalibrated media pipeline latency (camera/encoder/audio buffering, unobservable in JS) is
  a per-device constant offset default 0 marked `pipeline_latency: uncalibrated`; pre/post-roll absorbs
  it (lab-measured constant once measured).
- **Audio timeline:** relay retains per-utterance timing while assembling: `voice_start` intent time,
  first/last SCA1 chunk `capture_ts_us` and `relay_rx_mono_us`, `voice_stop` time, finalize time. No
  continuous raw-audio ring (per addendum): PCM16 lives only for the open utterance + bounded utterance
  queue until ASR consumes it, then is dropped; the **timing + transcript + word times** are retained.
  `UtteranceRecord { id, device, t_start_session_us, t_end_session_us, duration_ms, words: Vec<Word{
  text, start_ms, end_ms, source: asr|estimated }>, timing_quality }` is the unit the suite publishes to
  AgentHost and transcript state. ASR worker maps word times from utterance-relative to session time
  (`t_start + start_ms*1000`); if the ASR engine gives no word timings, `AvTimeline` produces a
  deterministic proportional alignment of the cleaned text over the utterance interval, explicitly marked
  `source:"estimated"` (segment-level timings marked `segment_only`).
- **Deictic anchoring ("look at this here"):** timing of the anchor phrase comes from the timed words
  (speech-agent owns detecting deictic phrases); architecture provides the window:
  `anchor_window = [phrase.start − pre_roll, phrase.end + post_roll]` (**[E]** default pre 1.5 s / post
  0.75 s, tuned in field tests; clamped to the utterance ± buffer). Because ASR latency is seconds while
  retention is 20–30 min (media memo), the frames still exist when words arrive; still, on `voice_start`
  the host creates a **pin marker** for the device's open utterance, and on resolution pins the selected
  candidate frames (`FramePin{bounded count/ttl}`) so eviction under buffer pressure cannot lose them
  mid-turn. Evicted / never-captured / blurry windows return a typed "moment not available" — never a
  silently substituted later frame.
- **Deterministic frame resolution (`FrameIndex::resolve`):** input is a `Reference`: `Utterance{id,
  anchor: word_range | whole | explicit_window}` | `Moment{session_t_us, ±window}` | `Latest`. Output is
  `Resolution { frames: [FrameRef{ frame_id, session_t_us, capture_ts_us, relay_rx_mono_us, width, height,
  sharpness, paper_confidence, calibration, provenance }], ambiguous: bool, alternatives_contact_sheet?,
  unavailable_reason? }`. Candidate set = frames whose canonical time falls in the window; ranking is
  deterministic (temporal proximity to anchor, sharpness, paper-quad confidence, stability/motion,
  stroke/ink novelty, calibration state — vision/media memo owns weights). Ambiguity ⇒ alternatives /
  "which one?" question, never a silent pick. Pointing/pencil region from a VLM is descriptive only,
  never coordinates or measurements (sensor/kernel remain the numbers).
- **Agent interface (general, not follow-me):** every user turn carries the utterance id + timed words;
  tools `look_at { reference, max_candidates? }` (returns the `Resolution` JSON above, with provenance
  and honesty flags) and `look_at_frame(frame_id)` (returns the frame as an image content part when
  the model has vision + cloud consent). The agent pulls frames on demand; it may also cite a
  `Moment`/`Latest` or ask for a wider window. Nothing streams video to a provider.
- **Timing ownership summary:** phone = raw capture stamps + clock handshake; relay = raw ingest stamps
  + utterance assembly timing (no clock conversion); `AvTimeline` (suite) = canonical `session_t_us`,
  offset/drift models, word-time mapping, pins, window math; vision/media = candidate scoring;
  `AgentHost`/provider layer = passing selected frames/provenance; `scarpa-agent`/audit = recording which
  frame ids/times were used per turn. Standalone `scarpa-relay`/`scarpa-bridge` keep working: relay
  exposes raw timing, standalone bridge ignores it (v1 behavior).

---

## 5. Visual sensor toolbox, artifacts & sensor-gap feedback (Addendum 4)

**Current facts [F]:** `loop/sense` (`scarpa_sense` lib+bin) does DXF, synthetic sheets and raster
`image` stroke tracing with only `png`/`sha2`/serde deps (`loop/sense/Cargo.toml`); `loop/trace`
(`scarpa_trace` lib+bin) does curve trace/fit/check and already links `image` (png/jpeg/tiff) plus
overlay/calibration modules; both are deterministic Rust with frozen tests. `loop/agent/src/sensor.rs`
invokes them as **subprocesses** with strict workspace confinement (`confined_input`/`confined_output`,
refusing `..`, symlinks/junctions/reparse points; `sensor.rs:20-360`), env overrides `SCARPA_SENSE_EXE` /
`SCARPA_TRACE_EXE`. There is no crop/zoom/filter/OCR/quality toolbox, no derived-artifact store, no
artifact cache, and no tool-wish/diagnosis record. Relay frames arrive as **JPEG**; `scarpa-sense image`
reads **PNG** only (it has no JPEG decoder) — a concrete gap.

**[P] New crate `loop/vision` (`scarpa-vision`, lib + bin) — sibling to sense/trace, not inside them.**
- **Why not extend `loop/sense`:** sense is the paper sensor with its own frozen schema/tests and minimal
  deps; the toolbox needs `image` (JPEG/PNG decode, resize), possibly OCR engine/model assets and more
  code, and should feature-gate heavy pieces. `scarpa-vision` **calls** `scarpa_sense`/`scarpa_trace`
  libraries for paper detection/rectification, line/stroke tracing, junction and calibration logic rather
  than duplicating them. `loop/sense` and `loop/trace` contracts/tests stay untouched.
- **Toolbox (deterministic pure Rust ops, each `(frame bytes, params) -> derived bytes + metadata`):**
  crop/zoom/upscale (the starting example), rotate/deskew, perspective rectify (using sense paper-quad),
  enhancement chain — grayscale, channel select (e.g. blue ink), invert, contrast/brightness/gamma,
  threshold/adaptive binarise, denoise/sharpen, illumination/shadow/glare flattening; quality/diagnostic
  sensors — sharpness/motion blur, exposure/glare, paper-quad confidence, occlusion (hand/pencil),
  effective dpi, calibration state, drift; overlay rendering ("show what the sensor detected");
  vector/sketch understanding beyond `sense image` (line detection, junctions, corrections/diffs via
  sense/trace); **OCR** as a pluggable local adapter behind a `vision.ocr` op (engine TBD in a research
  spike — AGPL-compatible, offline, model assets checksummed like speech models), returning text +
  boxes + confidence, with explicit `handwriting: low-confidence/unsupported` honesty and typed
  `OcrUnavailable` when no engine/model is installed. **OCR text is labelled observation/`ESTIMATES`,
  never a measurement; numbers used for dimensions come only from sensed geometry + kernel.**
- **Schema & bounds:** `scarpa.vision/1` request/result (`{schema, op, params, input_frame_id | artifact_id,
  output:{artifact_id, width, height, sha256}, metrics, provenance, warnings}`). Versioned op names and
  parameters; caps on source pixels, upscale factor, op-chain length, output bytes, per-request wall
  deadline; unknown op/param refused typed; every result carries `op_chain`, input sha256, frame id,
  session time and clock quality. Unicode/oversized text bounded.

**Where it runs / threading:** linked as a library into `scarpa-suite` and invoked on a **bounded vision
worker pool (1–2 dedicated std threads, queue cap, cancel token checked between ops)** — never on the gpui
main thread, never inside relay WS handlers, never on the relay/tokio runtime blocking a listener. A thin
`scarpa-vision` CLI exists for standalone `scarpa-agent` parity and tests, using the same workspace
confinement helpers as `sensor.rs`. Cancellation on turn cancel/interrupt; per-request deadline returns a
typed timeout row, no partial artifact registered. Determinism: same input bytes + op params + version →
same output bytes/hash (golden tests); OCR adapter declares engine+model version in provenance (model
output is the only non-byte-deterministic part and is labelled as such).

**Artifact storage, caching, confinement [P]:**
- **Separate suite-owned artifact store, not the user's plan folder.** Root under the app data dir
  (`…/Scarpa/vision/<session-id>/`), with an explicit confined path API (no agent/phone-supplied paths).
  Agent tools accept **ids only** (`frame_id`, `artifact_id`), never filesystem paths; the store resolves
  them. Persisting an artifact into the plan folder is a separate explicit user action (confined,
  proposal/command).
- **Content-addressed cache:** key = `sha256(source bytes) + op_chain + vision version`; derived PNG (+
  JPEG thumbnail for providers/phone-size previews) plus a `scarpa.artifact/1` sidecar
  `{artifact_id, kind, source:{frame_id, sha256, session_t_us, capture/ingest stamps, clock_quality},
  op_chain, version, bytes, dims, metrics, created_session_t_us, expires_session_t_us, pinned}`.
  Bounded **LRU by bytes and age** (defaults to be set from measurement; session end purges unpinned
  artifacts unless the user saved them). Pins from §4 frame pins keep their source frames and derived
  artifacts alive for an active turn.
- **Flow to suite host/agent:** `AgentHost` tools call the vision service with `frame_id`/`artifact_id` +
  op chain; results return the artifact id + metrics/provenance, and only `look_at_frame`/`view_artifact`
  turns the artifact bytes into an image content part for a vision-capable model (same cloud-consent gate
  as §4; disclosure shows derived views leave the machine too). Relay window preview can request overlay
  artifacts off the UI thread. Audit records artifact ids, op chain and hashes — never image bytes.

**Sensor-gap feedback & self-diagnosis (local only, no telemetry) [P]:**
- **Three local append-only JSONL streams** in the data dir (`…/Scarpa/feedback/`, size-rotated, no
  keys/audio, text bounded/redacted), schema `scarpa.feedback/1`:
  1. `tool_wish {turn_id, session, needed_op, why, example_frame_ids, source:"agent"}` — produced by a
     dedicated non-mutating agent tool **`report_sensor_gap {needed, why, example_frame_ids?}`** (always
     allowed, bounded) and/or by the host when a tool call returns typed `ToolUnavailable` /
     `OcrUnavailable` / `MomentNotAvailable`.
  2. `diagnosis {turn_id, complaint:"not up to the mark", categories:[image_quality | sensor_coverage |
     calibration_scale | ambiguity | model_limitation], evidence:{quality metrics, artifact ids, frame
     ids}, confidence, suggested_next:[recapture | crop | filter | rectify | ask | try_model | unsupported],
     model_capabilities_missing, label:"ESTIMATE"}` — written by the agent through
     **`record_diagnosis {...}`** after inspecting quality metrics/enhanced variants/sensed primitives
     (bounded retries e.g. ≤2 alternate paths; never presented as fact).
  3. `outcome {diagnosis_id, retried_with, improved, user_satisfied?}` — closes the loop when a retry
     succeeds/fails.
- **Surfacing:** Error Inbox info rows ("Sensor gap: OCR needed for handwritten note", "Diagnosis:
     shadow/blur — suggested recapture") and a **Diagnostics → Sensor gaps & diagnoses** panel in
     Preferences/relay window: counts by category/op, recent records, "copy/export JSON" (user-initiated).
     No upload; product decisions about new sensors can be made from exported local files. Diagnostics
     snapshot includes aggregate counts only.
- **Model capability differences:** the diagnosis records which capabilities the active model/profile
     lacked (vision, image detail/size, OCR, context) from the provider profile's capability metadata
     (§3); the agent may suggest "try a vision-capable model", but never silently switches provider
     without user consent/budget policy.

---

## 6. Contracts, compatibility, migration

| Interface | Change | Compatibility |
|---|---|---|
| Relay HTTPS/WS phone protocol | Media framing + intents unchanged; additive clock control messages + capability negotiation for the new phone page | legacy page/fixtures take the legacy path |
| Relay loopback control API | None; suite bypasses HTTP in-process | standalone bridge/CLI/tests unchanged |
| `scarpa.phone/1` | Keep. Additive **`scarpa.phone/2`** published by the suite: document `{open, …}`, `question`, richer `agent` (activity/streaming/provider label), partial transcript entries, new `answer` intent (+ optional `question_id` on voice flows), transcript `utterance_id` | Relay validates both v1 and v2; phone page handles both; bridge CLI keeps publishing v1; frozen v1 tests untouched |
| `scarpa.phone.audio/1` | Additive optional timing fields (first/last capture+ingest stamps, clock quality, timing source); payload/keys unchanged | v1 consumers ignore; relay still emits v1 shape when no timing |
| SCF1/SCA1 headers | Layout unchanged; `timestamp_us` documented as capture stamp in the declared clock domain (mono µs when `hello.clock="mono_us"`, legacy wall ms otherwise); additive WS control `clock_ping/pong`, hello `clock` + `clock_sync` status | legacy pages/fixtures map to `coarse_ms_uncalibrated` |
| New `scarpa.media.timeline/1` | Provenance record for utterance/frame timing + word alignment (`source: asr|estimated`, clock quality, pins); emitted to audit/agent tool results | new, internal |
| New `scarpa.vision/1`, `scarpa.artifact/1`, `scarpa.feedback/1` | Vision op request/result; derived-artifact provenance sidecar; local tool-wish/diagnosis/outcome records | new, internal/local; sense & trace contracts unchanged |
| `loop/sense`/`loop/trace` | Unchanged (vision crate consumes them as libraries); add JPEG/PNG decode in vision, not sense | frozen tests untouched |
| Installer payload | `scarpa-vision` binary added for standalone `scarpa-agent` parity (SHIPPED_BINS 7→8, release required; installer required-layout set unchanged) | new tests only; verify xtask tests on bin count |
| `scarpa.agent/1` | Read still; **`scarpa.agent/2`** spec with `provider_profile`, extra tool permissions (frame/look-at, ask_user, memory), budgets, triggers | v1 specs mapped; existing agent tests untouched |
| `scarpa.providers/1` (new) | Non-secret provider profiles + capability cache | new file under config dir |
| Installer payload | All 7 binaries staged in release (`SCARPA_REQUIRE_ALL_SHIPPED=1`); layout requirement stays ui+loop (frozen installer tests) | adding new tests only |
| Product version | minor bump at release, changelog per policy | — |

---

## 7. Default journey (what starts automatically vs needs config)

1. **Install** (suite payload, all 7 binaries; no services registered).
2. **Launch `scarpa-ui`**: engine starts → embedded relay on port 0 (LAN, TLS self-signed, fresh token/code) →
   main window with status chip `Relay ready`. Home: no plan bound; relay panel shows QR + 6-digit code
   (**auto**: listener, pairing, device list; **needs user**: phone scans/joins, OS firewall prompt may appear).
3. **Phone pairs** (QR → Camera+Chat page): device appears; camera starts by default on the phone → relay ring →
   relay window preview (**auto** once phone grants camera; consent on phone).
4. **Open/create a plan**: document binds; bridge starts; phone state shows plan/register; agent available if a
   provider is configured (**needs**: plan for agent turns/proposals; provider profile + key for LLM turns;
   ASR model + binary for voice-in; TTS engine + voice.enabled for voice-out; text prompts work without ASR/TTS).
   Missing pieces are typed Error Inbox rows + phone system lines — nothing is faked.
5. **Talk / ask / accept**: voice or chat → transcript (timed utterances, frames pinned) → agent
   (tools/queries/look-at, previews) → questions or proposals → accept on phone or desktop → working copy
   updated → UI reloads, dirty, undoable → SAVE writes the user's file. A deictic request ("look at this
   here") resolves to candidate frames via the timeline and answers, acts, or asks "which one?".
6. **Detach relay** → separate OS window; close it → re-docks; relay service unaffected.
7. **Quit** (last window) → turns cancelled, relay gracefully shut down, phone sees disconnect; updater can
   then apply.

---

## 8. Failure modes, security, observability

- **Relay bind/TLS/LAN:** bind failure or cert failure → typed Error Inbox row + relay panel `failed` with
  retry; no LAN IPv4 → loopback URL only, panel says phone cannot reach it (hotspot hint); firewall blocks →
  phone shows reconnect/timeout, desktop shows 0 devices honestly. Relay task panic → supervisor restarts once,
  Error Inbox row.
- **Phone loss/backpressure:** existing bounded TTS queues/audio limits; reconnect resends latest snapshot;
  partial utterances discarded (already tested).
- **Engine/document races:** document closed/switched mid-turn → cancel run, unbind, publish "no plan";
  proposal accept racing UI edits → mutex + base-hash stale check → typed row, plan untouched; document dirty
  does not leak to the user file (working copy only).
- **Agent/provider:** missing key/profile/model/vision capability, 401/429/timeout/stream break/context too
  long → typed row + system transcript, text still shown; partial streamed text is marked `streaming:false`
  with the failure line, never presented as a complete answer. ASR/TTS missing → typed as today
  (`SpeechUnavailable`/`TtsFailed`).
- **A/V sync:** phone clock jump/unsynced page → quality drops to `coarse_ms_uncalibrated`, windows widen or
  the agent asks, never claims precise timing; anchor window evicted/unbuffered or no frames (camera off) →
  typed "moment not available" with reason, no silent later-frame substitute; ASR gives no word timing →
  `estimated` alignment flagged in provenance; ambiguity among candidate frames → question/contact sheet;
  camera and mic on two different phones → per-device clock models (no cross-device assumption).
- **Visual sensors:** source frame evicted/expired artifact → typed `MomentNotAvailable`/artifact expired,
  never silently re-derived from a different frame; op cap/timeout/cancel → typed row, partial temp files
  removed; OCR engine/model missing → `OcrUnavailable` with text input still working; OCR low confidence /
  handwriting → labelled estimate, never a measurement; cache quota exceeded → LRU eviction of unpinned
  artifacts, pinned turn artifacts protected; vision worker queue full → typed busy refusal, relay ingest
  unaffected; artifact id from another session/unknown → refused typed (ids are session-scoped).
- **Process death:** UI crash closes WS → phone page shows disconnected (no hidden daemon survives); no orphan
  relay/bridge exes exist by construction; child `transcribe-cli` killed via cancel token on turn cancel.
- **Security boundaries:** LAN listener only with TLS + per-session token (QR) + single-use code/lockout (as
  today); phone never holds provider keys, only published state + its own media. **[F]** control API trusts
  loopback without a token (`server.rs:81-110`) — in-process removes internal use of that trust, but local
  processes can still call it; flag to security memo whether to require a token for control API in suite mode
  (would change bridge CLI ergonomics). Cloud egress only via provider layer; explicit consent + visible
  indicator when frames leave the machine; no telemetry; strict redaction of keys/audio in logs; path
  confinement for out dirs, models, provider cache; prompt-injection via paper text/transcript cannot raise
  permissions — tools go through the same policy/proposal gate.
- **Observability:** one redacted diagnostics snapshot (relay bound/port/devices/fps/drops; state seq; turn
  state/provider/latency/tokens; ASR/TTS status; child process errors; startup timings using the existing
  `app_start`/`boot_open_ms`/`first_frame_ms` metrics, `shell.rs:691-693`) shown in relay window/Preferences,
  copyable; logs keep subsystem tags (`relay`, `suite`, `agent`, `speech`, `vision`) and never log
  keys/audio/image bytes; diagnostics shows artifact-cache size/hits, sensor-gap counts by category.

---

## 9. Phasing (slices, risk, oracle-safe)

| Slice | Content | Risk |
|---|---|---|
| **S0 foundations** | Unify rustls pin; `loop/suite` crate with `SuiteEngine` (tokio runtime, in-process `RelayServer` port 0, start/stop/status, supervisor, single host monotonic clock); `RelayTransport` trait + in-process impl; relay helper methods; new tests only | Low–Med |
| **S1 relay in Scarpa** | UI starts engine, single-instance lock, relay panel (QR/code/URL/devices/preview/start-stop/rotate), status chip, detach/re-dock window, quit shutdown, Error Inbox rows; QR/image spike; relay raw timing fields (capture + ingest stamps, retained SCA1 chunk timestamps/utterance start-end) + `clock_ping/pong` | Med (gpui multi-window, image/QR render, threading) |
| **S2 document + bridge** | Document binding to working copy + mutation lock; embedded bridge engine; phone state v2 (document open, real plan/register); proposals shared desktop/phone; accept reloads UI + undo; in-process ASR/TTS; Home "no plan" honest state; **`AvTimeline`** (per-device clock offset/drift from handshake+arrivals, `session_t_us` on frames/utterances/intents, utterance pins on `voice_start`) | High (authority, concurrency, contracts, timeline correctness) |
| **S3 agent host + providers** | Conversation/memory, streaming provider trait + image content parts, `ask_user` turns, triggers, timed-word transcript in context, `look_at`/`look_at_frame` tool surface, provider profiles + auth variants + capability catalog + budgets, Preferences provider UI, key store, Agent panel, streamed phone/relay events, cloud disclosure | High (provider matrix, secrets, vision consent) |
| **S4 media + deixis** | Rolling frame buffer + `FrameIndex::resolve` (window candidates, deterministic ranking, contact sheet/ambiguity), ASR word timings (verify transcribe.cpp; estimated fallback), deictic phrase windows, phone 2-tab surface (UX memo) | High (media, ASR timing; separate memos) |
| **S5 vision toolbox + feedback** | `loop/vision` crate (crop/zoom/filters/rectify/overlay + quality metrics first; OCR adapter spike), JPEG/PNG decode, artifact store + cache + confinement, vision worker pool, agent tools (`vision_ops`/`view_artifact`/`report_sensor_gap`/`record_diagnosis`), local feedback JSONL + diagnostics panel, `scarpa-vision` binary + confinement tests | Med–High (OCR engine choice/licence, cache bounds, oracle-safe additions) |

Each slice: independent tests added (no existing oracle edits), offline by default — mock provider/speech, fake
phone WS on loopback, engine injectable/testable without binding LAN; real provider/phone manual runs recorded
in a build report.

**Must measure before claiming:** cold/warm startup to first frame and to relay-ready; `scarpa-ui` size/build
time after linking; memory with frame ring + buffers; UI frame time while phone streams 12 fps and ASR/TTS run;
PTT→transcript→agent→TTS end-to-end latency (mock and one real provider/phone); accept-proposal latency and UI
reload; shutdown time and phone disconnect notice; updater apply-after-quit; gpui multi-window behavior on
Windows/macOS/Linux; streaming first-token latency and 429/fallback behavior; test-suite duration.
**A/V sync:** phone↔host clock offset and drift over a 30-min session (handshake residuals); audio↔video
relative skew on a real phone with a visual/audio event (clap + on-screen flash), including camera/encoder
and mic pipeline latency bias; ASR word-timing error vs forced alignment; deictic frame-selection hit rate on
recorded pointing sessions at 12 fps; anchor tolerance in units of frame period; eviction/pin behavior under
buffer pressure. All lab numbers recorded in a build report — loopback synthetic fixtures cannot prove sync.
**Vision:** per-op latency and memory on 1280×720 / 12 MP frames on target hardware (crop/zoom, filters,
rectify, overlay, OCR); cache hit rate and artifact-store size over a 30-min session; OCR accuracy and
confidence calibration on printed vs handwritten notes (lab corpus); quality-metric correlation with
human "bad frame" judgement; vision queue wait and relay-ingest jitter under concurrent load; derived-
artifact determinism (hash equality across runs/platforms); feedback JSONL growth per hour.

---

## 10. Open questions for the principal

1. **Auto-start LAN listener at launch** (recommended: yes, visible + one-click Stop) or explicit Start first?
2. **Main window closed while relay window is detached:** keep relay window/app running (recommended) or quit all?
3. **Standalone CLIs:** keep shipping `scarpa-relay`/`scarpa-bridge` as supported headless tools (recommended)
   and require all 7 binaries in release installs?
4. **Proposal acceptance target:** modify the working copy, dirty until SAVE, undoable (recommended) — or
   auto-save accepted proposals to the user's file?
5. **"versal token pass":** which of Vercel AI Gateway API key, OIDC (`VERCEL_OIDC_TOKEN`), and request-scoped
   BYOK/token-pass is required first? (Design covers all three; order matters for S3.)
6. **Key storage:** OS credential store from the start (recommended) or env-only for the first release?
7. **Cloud frames:** require explicit per-session consent before any frame leaves the machine (recommended)?
8. **No plan open:** refuse agent turns with a typed message (recommended) while ASR/camera still work?
9. **Second launch:** refuse with notice (recommended for S1) or focus the existing window via IPC?
10. **Control API loopback trust:** keep loopback-trusted for compatibility or require the token in suite mode?
11. **Deictic pre/post-roll defaults** (~1.5 s before / 0.75 s after the anchor phrase, adjustable) and whether
    the phone page may require a modern browser for monotonic clock sync (fallback stays honest-legacy)?
12. **Ambiguous reference behavior:** always ask "which one?" when ≥2 candidates differ materially, or answer
    with all candidates shown as a contact sheet when the intent is clearly descriptive?
13. **OCR engine:** is bundling a local OCR engine + model asset (e.g. Tesseract, Apache-2.0, downloaded with
    SHA-256 like speech models) acceptable, or should OCR be an optional user-installed tool first?
14. **Derived-artifact retention:** session-scoped cache purged at quit unless saved (recommended) or kept
    across sessions in the data dir with a quota; and should `scarpa-vision` be a shipped 8th binary or
    internal-only (suite links the library, standalone agent CLI loses the toolbox)?
