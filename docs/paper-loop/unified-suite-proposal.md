# Moving the paper loop forward — suite, voice, camera, agent, sensors and feedback

Status: **design proposal for principal decision (2027-01-02)**. Not a normative contract and not
implemented; no product code, tests or existing contracts were changed in this round. It
synthesises the 18 specialist memos under `docs/research/suite-pipeline/` (index at the end). Once
the principal decides the open questions, the chosen parts become contracts and slices.

---

## 0. The short version

1. **One Scarpa product, one suite.** `scarpa-ui` owns the suite: a new `loop/suite`
   (`SuiteEngine`) hosts the relay and the agent/bridge in-process; the installer enforces a
   versioned whole-suite manifest; standalone CLIs remain for headless use and tests. The relay
   is a docked **RELAY rail** in the drafting window and opens a real **detached OS window**
   when asked; closing it re-docks, it never silently stops the relay.
2. **Phone: two tabs only — Camera (default tab) and Chat.** Voice-first. One dominant Talk
   control; Chat is a minimal OpenCode-inspired architecture-intern thread with inline proposal
   and question cards. Talk/Review/View tabs, quick-chip rows, status banner and separate review
   surface are removed; safety information stays inline, never hidden.
3. **The camera talks; the agent gets selected moments, not video.** Audio and video share one
   canonical host timeline. When you say “look at this here”, the deictic word timing anchors a
   deterministic frame search around the spoken moment; frames are pinned at Talk-down so ASR
   latency cannot lose them. The agent receives transcript + chosen frames with provenance; a
   VLM describes, the sensor measures, Blood computes.
4. **The rolling buffer, made honest.** A 20–30 min full-video buffer in RAM is not realistic
   (720p JPEG ≈ 2.6–4.3 GB) and is a bad default for privacy. Default: a short pinned
   full-resolution ring + an always-on 20–30 min **thumbnail index** (~8–16 MB) + small extracted
   **moments** (top full-res frames per utterance), all session-only in memory. A 20–30 min
   **full-quality rewind buffer** (H.264, desktop-local, ~270–560 MB at 540p/720p) is an
   explicit **opt-in** feature with a visible indicator and one-tap clear. Audio is never recorded
   as a ring; PCM16 exists only for the active utterance and is discarded after ASR.
5. **A general architecture-intern agent, with follow-me as one mode.** A long-lived `AgentHost`
   runs multi-turn, tool-using, streaming conversation over the open plan working copy, with
   typed `ask_user` questions, declared facts, proposals, staleness/undo, memory and honest
   capability refusals. “Scarpa, follow me” is a standing event source/mode on the same loop,
   not a separate pipeline. The model never authors a coordinate: sensed geometry is referenced
   via deterministic `from_sensed`/`from_deictic` resolution.
6. **A real provider layer.** OpenAI-compatible (OpenAI, OpenRouter, OrcaRouter, Fireworks,
   Vercel AI Gateway, local servers), native Anthropic Messages, mock; streaming, tools, image
   inputs, capability checks, explicit-only fallback, env/OIDC/BYOK/token-pass auth, strict
   redaction. Vercel “token pass” turns out to be a real AI Gateway feature (`token-pass`); OIDC
   bearer and request-scoped BYOK are also covered.
7. **A deterministic visual sensor toolbox.** On top of `scarpa-sense`: inspect/quality
   diagnostics, crop/zoom, rectify, enhancement presets (contrast, binarise, invert, ink
   channel, shadow/glare flattening, denoise/sharpen, deskew), OCR (printed first, handwriting
   honest refusal), line/junction/overlay and frame compare — exposed to the agent as tools.
   Derived views are **views for the model**, never measurement sources; OCR text is an
   observation/`ESTIMATE`, never a length.
8. **Two local feedback loops.** The agent can record tools/sensors it wished it had
   (`report_gap` → local wishlist, Error Inbox/diagnostics, no telemetry). When the architect
   says “that's not what I drew / not up to the mark”, a bounded diagnostic turn gathers
   deterministic evidence (frame quality, derived views, sensed geometry, tool calls, model
   capabilities), labels an `ESTIMATE` cause (image quality / sensor coverage / calibration /
   ambiguity / model limitation), retries at most once on a different path, and otherwise says
   honestly what it cannot tell.
9. **Security and honesty are prerequisites, not polish.** Embedded relay requires
   token-always control API + Host/Origin/WS checks + CSP + token stripped from URL + bind only
   while armed; cloud pixels/transcripts require explicit per-provider consent and a persistent
   indicator; voice is input data, not approval (tap or two-step id-bound voice confirm);
   destructive commands never auto-apply or fall under standing consent.
10. **No surveyed product does this end-to-end.** Live cloud video APIs sample frames without
    deterministic audio-to-frame alignment; AEC tools do honest calibration and human
    correction but no live paper→exact-model loop. The local event-clocked frame selection and
    deterministic sensor + agent boundary are Scarpa's genuine opening.

---

## 1. What exists today (facts, with gaps)

| Area | Current reality | Consequence |
|---|---|---|
| Relay | Standalone CLI/server; phone page has 4 tabs Talk/Review/Camera/View; camera and interface are two WS/device slots; JPEG frames 1280×720@12; ring is 8 frames / 64 MiB; `--out` unbounded; control API trusts loopback without token and `/api/status` exposes pairing token; no CSP/Origin/Host checks; page stamps `Date.now()*1000` at send; SCA1 timestamp discarded; utterance has no start/end time | Relay is a separate product; sync/deixis impossible today; embedded server would be a browser-reachable surface with weak auth |
| UI | One gpui main window; no relay panel/window; Preferences says relay/agent are later placeholders; edits happen on a temp working copy; bridge has no access to it | Relay/bridge not wired; two writers if bridge accepts while UI holds unsaved edits |
| Bridge | Standalone CLI polling relay HTTP every 100 ms; serial one-turn queue; ASR/TTS via `scarpa-speech`; proposals accepted against plan file; audit | Phone only reaches an agent if user runs a separate bridge CLI; wiring differs from UI state |
| Agent | `scarpa-agent` declarative specs, proposals, audit, Rhai code mode, catalog command tools; only Mock + one text-only non-streaming `OpenAiCompatibleProvider`; one-shot turns; 16 KiB context; no images/streaming/ask-user/memory; no undo command | Not a general intern yet; no provider breadth; no vision; follow-me/questions unsupported |
| Blood catalog | line/polyline/arc/circle/ellipse/spline/text, layers, move/copy/rotate/erase/trim/extend/offset/accept, sheets/viewports; **no** dimensions, blocks, hatches, materials, rooms, or undo command | Agent must refuse or offer nearest representable form; undo needs host pre-image or kernel addition |
| Speech | ASR/TTS providers and model download exist; `Transcript` has only text/language/duration; transcribe provider parses only `text:`; `transcribe-cli` is not shipped by the installer | Word timing is new work; voice will fail on a clean install without an engine |
| Sense/vision | `scarpa-sense image` (PNG only) does quad→homography→binarise→thin→trace→line fit with residual; `scarpa-trace` does curve fit/check and JPEG/PNG/TIFF; both dev-only tools; relay frames are JPEG; no crop/filter/OCR/quality tools | Must ship/embed a vision binary/library; JPEG decode gap; sensor toolbox is new |
| Installer | `SHIPPED_BINS` = 7 incl. relay; `stage_payload` warns+omits missing unless `SCARPA_REQUIRE_ALL_SHIPPED=1` (release package only); installer layout validates only ui+loop; updater validates ≥1 file; process guard matches names globally; `.deb` licence says Apache-2.0; no single-instance/child supervision | **Question answered:** it does normally install `scarpa-relay`, but not guaranteed and not integrated; a non-release build can omit it. Whole-suite manifest needed |
| Privacy | Relay persists nothing by default except optional `--out`; phone stops capture on hidden; audio in memory only; transcripts audit opt-in; no rolling buffer | Any buffer/derived-view/image-egress feature must keep the honest default |

---

## 2. Target experience (what the architect feels)

**Install and launch.** One installer installs the whole suite; one Scarpa shortcut; no services,
no autostart, no admin. Launching `scarpa-ui` starts the suite engine; the drafting shell shows a
RELAY rail and status chip. Pairing shows QR + short code. A firewall prompt may appear once;
if the LAN blocks the phone, the panel says so honestly (hotspot fallback).

**Phone join.** Scan QR → compare certificate fingerprint → Join → camera primer (“Turn on
camera?”) → Camera tab. The viewfinder is the screen; a single 88 px Talk control, caption peek,
status line, Mark-frame, flip/torch. Switching to Chat keeps the camera on with a persistent
“Camera on” chip; backgrounding stops capture and returning asks “Resume camera”.

**Talking while pointing.**
1. The architect points at / circles a junction and says “look at this here — is this corner
   square?” (Tap-once-to-talk default; hold-to-talk setting; no wake word.)
2. `voice_start` pins the full-res frame ring from 1.5 s before. Audio streams as PCM16 16 kHz
   with monotonic capture timestamps; clock sync maps it to the host session timeline.
3. ASR returns text + word timings (or a labelled estimate). The deictic phrase anchor
   (“this here”) gives `anchor_t`; the agent calls `frames.resolve` → top frame(s) around the
   spoken moment + quality metrics + sensed primitives; the VLM may describe the approximate
   pointing area only as an estimate.
4. The agent answers from kernel geometry (e.g. the intersection/angle from sensed entities) or
   asks “which one?” with numbered candidate crops if ambiguous. Chat shows a provenance chip:
   “Looked at frame · 14:03:12”.

**A general intern request.** “What's on the annotation layer?”, “Do these two walls
intersect?”, “Give me two layout options for this partition”, “Draw the west wall 4.2 m”, “Move
that wall 200 mm right”, “Remember exterior walls are 200 mm on walls-ext”, “Add a door block”
→ agent uses query/report/sensor/preview tools; questions become typed cards; mutations become
`PROPOSED` previews/proposals with affected ids, register delta and ghosts; nothing changes the
plan until accepted; unsupported features get a clear refusal naming what is missing.

**Follow me.** “Scarpa, follow me — make this plan as I keep drawing.” Setup asks paper/scale
(A3 1:100 / A4 1:50 / unscaled sketch) and layer. Stable sensed strokes become proposed
lines/polylines whose geometry references sensed ids; a track table deduplicates; corrections
become proposals; missing strokes are never auto-erased (occlusion looks like erasure); stop
by voice/tap; pending proposals remain for accept.

**“That's not what I drew.”** Chat gets a muted “Not right?” action on frame-backed answers (or
you just say it). The agent re-inspects the anchor frame, quality metrics, enhanced/rectified
views, sensed primitives/overlays, its tool calls and model capabilities; states what it
actually saw; records an `ESTIMATE` diagnosis; tries at most one different sensor path; returns
a corrected proposal/question, or an honest “I can't tell from this frame — a closer crop /
steadier shot would help”. The wrong proposal stays pending/rejected; nothing is overwritten.

**Detach and quit.** Detach the RELAY rail → separate window (“Scarpa Relay”) with pairing QR,
devices, camera preview, mic meter, active question, looked-at frames, last turns, retention
row. Close it → re-docks. Close the last window → turns cancelled, relay shut down, phone
disconnected, updater can apply.

---

## 3. Suite architecture

**Decision: one `scarpa-ui` process, three engines, subprocesses only for short-lived tools.**

- New crate `loop/suite` (`scarpa-suite`): `SuiteEngine` owns a dedicated tokio runtime that
  runs the embedded `RelayServer` (port 0, TLS, token/QR), the state builder, the supervisor,
  and `AvTimeline`. `AgentHost`, provider calls, ASR/TTS workers run on dedicated std threads
  (existing bridge pattern), never the gpui thread.
- New crate `loop/vision` (`scarpa-vision`): deterministic visual sensor library/CLI, linked
  into suite/agent; consumes `scarpa_sense`/`scarpa_trace` libraries (their contracts/tests
  untouched); adds JPEG/PNG decode and the toolbox.
- `scarpa-agent` keeps runtime/providers/tools/proposals/audit; `AgentHost` lives on the suite
  side and owns conversation, questions, facts, triggers, proposals view, memory and frame pins.
- `scarpa-bridge` becomes a transport adapter (`RelayTransport` trait: existing HTTP impl for
  CLI/tests, in-process impl for suite); standalone `scarpa-relay`/`scarpa-bridge` CLIs stay
  shipping for headless use and frozen tests.
- Short-lived children remain `scarpa-loop` (Blood authority), ASR engine (`transcribe-cli` or
  equivalent), and TTS; vision/sense route through library calls (or the `scarpa-vision` CLI
  only for standalone agent parity).
- Prerequisite: unify rustls pin (relay 0.23.46 vs agent/speech/bridge 0.23.48); keep
  "no native-tls/OpenSSL" tests passing.

```
                    scarpa-ui process (one OS process)
 gpui main: Shell (plan/doc, Agent panel, Proposals, Error Inbox, RELAY rail)
     │  detach → RelayWindowView (own OS window)
     │◀─ SuiteEvent broadcast ──▶ commands (channels)
 SuiteEngine (tokio runtime, Arc global)
   RelayServer (axum/rustls, port 0, TLS, token/QR), phone WS
   StateBuilder → scarpa.phone/2 snapshots; intents/utterances/frames
   AvTimeline (session_t_us, per-device clock offset/drift, pins, FrameIndex)
   AgentHost (turns, stream, questions, facts, memory, proposals)
   Vision service (bounded workers) + content-addressed artifact store
   ASR/TTS workers; provider HTTP (consent-gated, only cloud egress)
        │ children: scarpa-loop (Blood), transcribe-cli / TTS
        ▼
 PHONE browser: /ws/phone /ws — Camera (default) + Chat, HTTS/WSS on LAN
```

**Authority and single writer.** `DocumentHost` (UI) owns the plan working copy, selection,
undo stack and document binding; the suite binds to the **working-copy path**, never the user's
saved `.scarpa`. A per-document mutex serialises UI edits and proposal acceptance on a worker
thread; after accept the UI reloads from the working copy, pushes undo, marks dirty, refreshes
register/proposals. A stale race is a typed busy/stale row, never a silent overwrite. Blood
(`scarpa-loop`) remains plan authority; `ProposalStore`/agent audit remain acceptance
provenance. Relay authority: pairing/devices/frames/utterance framing; `AvTimeline` authority:
canonical clock/word mapping/frame resolution; `AgentHost` authority: conversation/questions/
proposals; `scarpa-sense`/kernel authority: measurements.

**Document binding.** Relay starts with the app; with no plan open, the phone can pair but the
agent refuses typed (“No plan open — open a plan on the desktop”). Opening/switching a plan
binds/unbinds; closing cancels runs and publishes honest state.

**Relay rail and detachable window.** One app-level `RelaySession` snapshot; two thin gpui views
(`RelayPanel` docked rail, `RelayWindowView` detached). Detach via explicit action /
`RELAY DETACH`; re-dock on Dock/X; closing the detached window re-docks; closing the main
window while detached leaves the relay window running with no document; closing the last
window runs `on_app_quit` (cancel turns → shutdown relay with bounded wait → exit). Single
instance via per-user lock file in the data dir (second launch reports typed notice and exits;
focus-existing later). Verified gpui 0.3.0 limits: `open_window`, `WindowOptions`,
`on_window_closed`, `on_app_quit`, `on_window_should_close`, `img`/`svg` exist; no native
drag-to-detach/docking, no programmatic reposition, no owner/tool window; QR should be drawn as
gpui shapes or PNG, camera preview via `img` throttled ~6 fps. Multi-window gpui tests are new.

**Security boundary for the embedded relay (prerequisite).** Control API requires the session
token always except `GET /api/health` (version only); UI/bridge get token via inherited env or
private pipe, never argv; validate `Host` loopback/expected and reject cross-origin `Origin` on
state changes; WS upgrade rejects foreign `Origin`; no CORS wildcard; CSP on phone page
(`default-src 'none'` + hash/nonce for the single inline script, `connect-src 'self' wss:`,
`img-src 'self' blob: data:`, `frame-ancestors 'none'`); strip `?token=` from the URL after
pairing (exchange for in-memory session, `history.replaceState`); bind LAN only while the relay
is armed; `--no-tls` stays dev-only; no shell spawn, token not in child argv; max devices/frame/
audio caps unchanged; bounded restart of relay task on panic with an Error Inbox row.

**Default journey concretely:** install suite → launch UI → relay service ready, RELAY rail
shown (LAN listener armed by Start or remembered preference — open question) → phone QR →
camera primer → open plan binds agent → text or voice turn → question/proposal → accept →
working copy updates → SAVE writes user file → detach/redock → quit gracefully.

---

## 4. Phone interface — two tabs, Camera default, Chat minimal

Full design: `docs/research/suite-pipeline/phone-ux.md`. Skills loaded: `impeccable`,
`mobile-native`, `gestures`; OpenCode mobile researched (`opencode.ai/mobile`,
`anomalyco/opencode-mobile` transcript/composer/voice docs — exact screenshots not inspected).

**Tabs: Camera + Chat only.** Removed: Talk/Review/View, quick-action chips, status banner,
register strip, sensor/relay cards, permanent Interrupt/Cancel row. Three bottom sheets (Camera,
Session, Error Inbox) hold secondary controls. Proposals/approvals live inline in Chat; Error
Inbox is a sheet with counts and rows.

**Camera tab (default, optical surface — dark viewfinder in both themes).**
- Join → certificate fingerprint compare → Join → camera primer (“Turn on camera?”) → explicit
  Start (browser permission/consent; no capture on page load). Camera tab is what you see after
  joining; capture starts with the primer/Start.
- One 88 px Talk control: tap latches/toggles listening; hold = push-to-talk; tap while
  speaking/thinking = barge-in interrupt. Optional 1.5 s trailing-silence auto-send. Hold-to-talk
  is a setting for noisy sites; hands-free VAD is opt-in beta; no wake word.
- Mark frame (capability-gated manual shutter), flip camera, torch; one status line
  (Listening / Thinking / Speaking / Following / Ready); two-line caption peek; transient
  “Cancel run” only while busy.
- Transient moment marker: “Moment pinned · 14:03:12” (2.5 s). Steadiness cue only while mic
  live and quality is poor: “Hold steady for a clear frame” (never says “clear”).
- Sensor fix hints replace caption lower line, one at a time: “Move closer to the drawing”,
  “Glare — angle the paper away from the light”, “Hand over the drawing — move it aside”.
  They never block Talk.
- Camera keeps streaming while on Chat (persistent “Camera on” chip, live dot, one-tap stop in
  Camera sheet); backgrounding stops all capture; returning asks “Resume camera”.

**Chat tab (paper surface — Catppuccin light / Tokyonight dark; OpenCode-inspired).**
- One 48 px header: plan name/room, connection state, sheet link; agent turns are prose, user
  turns tinted bubbles with a mic badge for voice; tool activity rows (“Reading the frame at
  14:03:12…”, “Trying a closer crop…”).
- One persistent capsule composer: idle (talk button + text field + send), typing, listening,
  running (Send becomes Stop in place); typed dictation is an editable draft, not auto-sent.
- Empty state centres a short prompt; “Jump to latest” when browsing history; no pickers/chips/
  toasts.
- Inline **proposal cards**: actor, summary, affected ids, register delta, fixed purple dashed
  ghost rule + PROPOSED word, note, Accept / Reject / Edit (44 px; tap only). Cards remain
  Pending until desktop state confirms; never optimistic. Voice cannot accept.
- Inline **question cards** (generic): prompt, optional reason, up to 4 answer chips + Other,
  “or tap talk to answer”, optional candidate frame thumbnails for “which one?”; docked at
  transcript tail, also answerable from Camera caption.
- Inline **provenance chip**: `▣ Looked at frame · 14:03:12` / “2 frames · 14:03:11–14:03:13”,
  desktop-published only; tap expands source, calibration, “frames are what the agent looked
  at; geometry comes from sensor/kernel”. “Not right?” trailing action on frame-backed turns
  sets composer context for a correction; response prose + at most one `ESTIMATE · …` diagnosis
  line.
- One generic **active-mode strip** while a mode is active (e.g. “Following · 3 walls tracked ·
  Stop”); follow-me is just a desktop-published label, not bespoke UI. One-tap Undo only when
  host undo is available and hash-matched.
- Honest failure rows: blurry frame, evicted moment, camera was off, ambiguous reference,
  offline “Not sent”, capability absent — never fake streaming or sensing.

**State matrix:** unpaired/pairing (QR/token/code/fingerprint), connecting, ready-camera-off,
permission denied, camera unavailable, streaming/sensing, listening, thinking, speaking,
reconnecting with backoff, degraded network (stills only), backgrounded/returned, fatal revoked,
demo (?demo=state through same render path). Visual direction, tokens, motion (state transitions
130–180 ms only; reduced motion), accessibility labels, 44 px targets, safe areas, `100dvh`,
no external resources/storage/eval/innerHTML; system sans + mono (no embedded woff2 unless added
deliberately). Screenshots/CDP E2E at 390×844 light/dark + 844×390; real iOS Safari/Android
Chrome verification remains a device-lab check.

---

## 5. Media: audio, video, buffer, and audio/video sync

Full design: `media-streaming.md`, `av-sync.md`, `vision-events.md`.

### 5.1 Transport (staged)

- **Keep WebSocket over the existing self-signed HTTPS relay** for the next slices; split media
  from control: dedicated `/ws/audio` with AudioWorklet PCM16 16 kHz, 20 ms frames, 60 ms
  jitter buffer, desktop-synced clock, look-ahead TTS scheduling, barge-in with 500 ms pre-roll.
  WebRTC is deferred to a conditional spike only if real-phone WiFi measurements show jank;
  if adopted: host/srflx ICE only, no public STUN/TURN, token at signalling, same caps.
- **Audio:** PCM16 mono 16 kHz only; WebM/Opus is a spare, not a requirement (today's page
  prefers Opus, which the relay only counts and the bridge cannot decode — fix). Utterance-at-
  release batch ASR ships first; partials only for streaming models later. Tap-once-to-talk
  default (1.5 s trailing silence optional auto-send), hold-to-talk setting, hands-free VAD
  opt-in beta, no wake word. Explicit tap barge-in. Half-duplex plus host-side suppression of
  utterances inside the TTS window (phone-speaker echo is never trusted). TTS PCM16 streaming
  with one epoch per reply and phone `tts_played` drain ack.
- **“Relay just talks out”** = one output router in the suite: default “follow the talker”
  (phone speaker while the phone is the active interface); desktop speaker route is a setting /
  relay-window control; when no phone is active, desktop speaker is natural. (Open question.)
- **Video two lanes:**
  1. **Stills lane** (always): JPEG at 1–2 fps for preview, snapshot, deterministic sensing,
     agent context and quality metrics; plus `capture_still` high-res on demand (native camera
     resolution, existing SCF1 caps 4096 side / 8 MiB) for measurement-grade sensing.
  2. **Record lane** (opt-in H.264): WebCodecs hardware-encoded chunks `SCK1`
     (keyframe-indexed) into a desktop-local rolling buffer, extraction to JPEG via `openh264`.
     Browser/device support must be verified (WebCodecs on iOS Safari/Android Chrome); fallback
     is stills-only with honest quality label. H.264 bitstreams are never a parent for metric
     work.
  - WebRTC remains later; JPEG-only stays an honest fallback.

### 5.2 The rolling buffer — recommendation and reconciliation

The principal's idea (a few hundred MB for 20–30 min) is achievable **only with inter-frame
compression** and a desktop-local store; JPEG makes it 2.6–4.3 GB (estimates). And a continuous
30-min recording default is a privacy/trust change from today's no-persistence relay. So:

| Tier | Default | What | Where | Retention |
|---|---|---|---|---|
| **Pinned ring** | On while camera armed | Full-res stills in a bytes/time-bounded ring; pin from 1.5 s before `voice_start` through `voice_stop` + post-roll; pin-exempt; 48 MiB/talker cap (~20 s full-res est.; long utterances demote older frames to thumbs/signatures or half-res) | Relay RAM | Session; cleared on stop/revoke/clear |
| **Thumbnail index** | On while camera armed | 1–2 fps 160×90 JPEG + dHash/scores; ~8–16 MB for 20–30 min (est.) | Relay RAM | 20–30 min rolling, oldest evicted; tombstones on eviction |
| **Moments** | On | ≤4 full-res frames per utterance / ≤6 per look promoted into a bounded TTL moment store with provenance | RAM | TTL/cap; cleared with session |
| **Rewind buffer (opt-in)** | **Off** | H.264 record lane keyframe-indexed, ~270 MB (540p @1.2 Mbps) to ~560 MB (720p @2.5 Mbps) for 30 min (est.); extraction API; explicit Start Recording, persistent indicator, one-tap clear, disk only under user data with bounded ring file, deleted on session end unless “Keep” | Desktop disk (user data) | 20–30 min cap; never phone RAM/IndexedDB, never cloud |

No continuous audio ring. PCM16 is held only for the active utterance and dropped after ASR;
word timings + transcript + frames persist. The short ring is bytes/time bounded (not 8 static
frames). `--out` snapshots remain explicit dev/test only. All buffer sizes are estimates to be
measured.

### 5.3 Canonical clock and A/V sync

- **One authority: desktop suite host `AvTimeline`** — single monotonic `session_t_us` since
  session start; `session_epoch_unix_ms` only for display. Relay carries raw stamps and never
  converts clocks.
- **Phone time bases:** single mapped `performance.now()` domain (`performance.timeOrigin +
  performance.now()`), shared by AudioWorklet (map `currentTime`/`currentFrame` sample counter)
  and video `requestVideoFrameCallback.captureTime`; never `Date.now()`; `clock_id` +
  `stream_epoch`. WebCodecs/MediaRecorder timestamps are media-defined and never compared
  directly with audio. Legacy pages sending wall-ms are labelled `coarse_ms_uncalibrated`.
- **Envelopes:** new `SCF2` (40 B) / `SCA2` (36 B) additive headers with `capture_ts_us`,
  `sent_ts_us`, `clock_id`, `stream_epoch`, `capture_basis` flags; legacy `SCF1`/`SCA1` accepted
  and labelled `capture_basis:"arrival"`. Stored record adds `ingest_ts_us`, `session_t_us`,
  `ingest_jitter_us`, `sync{...}`. Utterance timing (`scarpa.phone.audio/2`) adds
  start/stop/audio/commit/ASR-done times; PCM dropped on `asr_ack`.
- **Offset + drift:** 4-timestamp NTP-style `clock_ping/pong` on `/ws/phone` (burst at connect,
  every 5 s, on reconnect), min-RTT filter, robust affine fit over ~120 s, per-lookup
  uncertainty, quality `calibrated | coarse | arrival`; drift matters (50 ppm ≈ 90 ms over 30
  min). Ingestion jitter is stored separately and never shifts capture time. Backgrounding/
  AudioContext interruption → `media_gap`; wall/NTP jumps never used.
- **Error budget (estimates; measure first):** target capture alignment ≤ ±40 ms p50 and A/V
  error ≤ one frame period (83 ms @12 fps; 33 ms @30 fps) p95; word-mode anchor ≤ 83 ms p95,
  segment-mode ≤ 170 ms, VAD-estimated ≤ 350 ms. Two unknowns to measure first: phone audio
  input latency (20–80 ms systematic) and `rVFC captureTime` accuracy on iOS Safari/Android
  Chrome. Low sync confidence widens the window or asks — never narrows and guesses.
- **Word timing:** extend `Transcript` with `WordTiming {text, start_ms, end_ms, confidence?,
  raw_index}`, `timing: engine | segment_aligned | estimated`. `transcribe-cli --timestamps
  word` (Parakeet token timestamps ~80 ms encoder frames) is the preferred engine; Whisper gives
  segments; Moonshine/Qwen3-ASR/SenseVoice/Cohere none (verify at pinned version). Fallback:
  deterministic energy-VAD + character-proportional alignment, labelled estimated with
  uncertainty. Deictics are extracted on the **raw** engine words before deletion-only cleanup,
  with index mapping; cleanup never alters numbers/units.
- **Deictic anchoring:** extract cue spans (“look at this here”, “this wall”, “that corner”,
  “right there”, en first; data-driven lexicon) → `anchor_t` = midpoint of primary deictic
  phrase; corrections keep spans with last superseding; “latest/now” anchors utterance end.
  Search window starting point **[anchor − 1.0 s, anchor + 0.5 s]** (pointing precedes/lingers),
  widened by sync/timing uncertainty; pin at `voice_start` with 1.5 s pre-roll + 1.0 s
  post-roll so ASR latency/60 s cap cannot lose frames. All values are proposed starting
  defaults, tuned by lab.
- **Frame selection (deterministic, no VLM in the ranking):** candidates inside the window, ≤24;
  rank: temporal proximity (Gaussian peaked ~150 ms before anchor) 0.30, sharpness 0.20,
  stability/motion 0.15, paper-quad/calibration 0.15, exposure 0.10, ink/stroke novelty 0.10;
  hard gates for paper deictics (relative blur floor, quad confidence ≥ ~0.5). Return top-1 +
  1–2 alternates when close/moving/coarse, or a diverse 3–4 contact sheet; `ambiguous` flag →
  agent inspects or asks “which one?” with numbered crops. Calibration `known` is required only
  for measured claims.
- **Quality-aware derivation:** every selected frame has a `quality` block (verdict
  good/degraded/poor, measurement_ok, sharpness, motion blur, exposure, glare fraction, paper
  quad, occlusion hand/pencil, effective dpi, calibration, reasons, suggested_fix). Fixably
  degraded (glare/shadow/contrast/blue ink/off-angle/too small) → deterministic derived views
  (view_id, parent frame, ops, sha256, `measurement_ok:false`) with original always retained;
  unfixable blur/occlusion/no paper → sharp in-window alternate recorded as `primary_rejected`,
  or `no_clear_frame` with attempts + suggested fix. Never an outside-window frame; never a
  sharpened blur passed off as clear.
- **Frame API and provenance:** `frames.resolve(ref, {views, window_ms, max_frames})` accepts
  utterance/anchor, word/phrase/time, moment, frame, latest, host-surfaced time; returns
  selected frame(s), views, timestamps, anchor, sync, calibration, scores, origin, candidates,
  refusals (`frame_not_buffered`, `anchor_evicted`, `no_clear_frame`, `ambiguous_reference`,
  `sync_uncalibrated`, `derived_view_not_measurement_source`). `look_at` accepts only resolved
  refs/ids and is the only image path; selected frames become provider image parts only when
  the model has vision and cloud consent is enabled. `Reference` records (anchor basis, window,
  candidates, bound sensed/entity ids, frame ids, resolved_by, sync quality) and audit events
  (`frame_selected`, `reference_resolved`, `reference_asked`, `frame_egress`, `view_derived`,
  `view_attached`) hold ids/times/hashes only. Answer UI/chip cites frame time; “frame backed”
  is stated; no frame → says so. VLM may describe an approximate pointing region in words as
  `ESTIMATE`; never pixel/paper coordinates, dimensions or entity ids. Host maps region →
  sensed primitives → entities; 0 candidates ask/look; 1 binds; ≥2 asks (“the other one”
  rebinds).

---

## 6. Agent runtime: a general architecture-intern agent

Full design: `follow-me.md` (general runtime; filename historical), `speech-agent.md`,
`field-workflow.md`, `agent-feedback.md`.

### 6.1 Runtime

- **`AgentHost`** long-lived per bound document, owned by the suite: transcript (bounded recent
  turns + deterministic digest), declared facts, pending questions, pending proposals, follow
  state, observation queue, tracks, memory, policy. One active model turn at a time; user input
  preempts event turns; event batches coalesce; cancel/interrupt at checkpoints; plan never
  partially written because commits are proposals. Host state persisted atomically per change
  (`scarpa.agent.session/1` for crash/resume).
- **General request taxonomy**: explain/answer, check/verify, create, modify/delete, annotate,
  organise, options/design help, clarify, memory/conventions, follow-me, capability question,
  meta/undo, critique/redo. All use the same tool loop; follow-me only adds an event source and
  session mode.
- **Tool surface** (spec-gated): command catalog tools (preview → proposal), `plan.query`
  (bounded entity/layer/space/selection/intersections/near), `report`/`export-json`/`commands`,
  `preview`, `propose_batch`, `ask_user`, `paper.events`, `frames.resolve`, `look_at`,
  `frame.inspect`, `image.view`, `image.overlay`, `sensor.ocr`, `sensor.lines`, `frame.compare`,
  `sketch.analyze`, `memory.get/set`, `capabilities`, `report_gap`, `record_diagnosis`,
  `proposal.list/reject`, `run_script` (Rhai sandbox), `host.undo` (human command).
- **The model never authors a coordinate.** Geometry args may be `{"from_sensed":
  {"sensed_id": …}}` or `{"from_deictic": ref_id}` resolved deterministically by the host from
  stamped `scarpa.sensed/1` artifacts/bindings, recording provenance. Human-spoken dimensions
  are converted mm→µm host-side (scaled by declared scale for paper quantities). No LLM/VLM
  number reaches a command arg unless the user typed/said it and it was converted by the host.
- **Context budget:** system spec + bounded plan summary + layers + active space/selection +
  conventions/notes + recent proposals + pending questions; recent entity briefs only for
  tracked things; targeted `plan.query`; target ≤24 KiB prompt context before transcript
  (legacy 16 KiB cap stays for legacy runs); explicit `context_truncated` markers; older turns
  digests; full log in audit JSONL. Facts have kinds (`measurement_assumption`, `naming`,
  `convention`, `preference`) and provenance so a guessed material is never treated as fact;
  conflicting facts supersede with new record.

### 6.2 Asking good questions (`ask_user`)

First-class typed host object (not model prose): `id, turn, reason, prompt, kind
(choice|scale|text|confirm|dimension), options, allow_free_text, blocking, timeout_ms,
refs{sensed_ids, frame_ids, entity_ids}`. Rules: ask only what the kernel cannot compute and
the user has not declared (scale, paper size, layer/meaning of ambiguous stroke, material/
annotation intent, choice among options); never ask for a coordinate/length/area/intersection;
never re-ask a declared fact; at most one question per turn; blocking for that proposal only
(session stays usable), non-blocking answers apply later; timeouts never default a measurement;
answers become `DeclaredFact{source:user, question_id, turn}` referenced by proposals using
them; harvest to layers on specific sensed ids; conventions are instructions, not measured
facts. Field cadence: ask/bundle/never-ask — “intern test” (would a good intern stop and ask?),
remember once per session; don't over-question.

### 6.3 Proposals, confirmation, staleness, undo

- Read/preview free. Mutations default `confirm` → pending `Proposal` (summary, commands,
  preview, affected ids, register delta, base_sha256, basis/facts_used). `commit:"auto"` only
  exact non-destructive allowlist entries; **not recommended for geometry in v1** because it
  writes `confirmed` entities. Accept on desktop or phone executes atomically, updates working
  copy, reloads UI, pushes undo, audits approver (`human:phone:<device>` etc.).
- **Standing consent** (e.g. follow-me auto-accept create-only) is a later opt-in, only by
  explicit user command stating mode/scope/layers/caps/revocation; never model-grantable; only
  `drawing.*.create` + `layer.create` with sensed-derived args; move/erase/accept/lock/sheet
  changes always explicit; every acceptance still audited with consent mode; revocation
  immediate. v1: per-proposal accept (recommended).
- **Staleness:** create-only proposals re-base automatically on human edit (re-preview, new
  predicted ids, `rebased_from`); move/erase/accept proposals expire and are re-asked — never
  silently re-based.
- **Undo:** host stores pre-image + accepted `after_sha256`; `host.undo {proposal_id}` restores
  only if current hash matches; typed `StaleBase` otherwise; later a kernel history/undo
  command.
- **Voice approvals:** research and UX converge on tap-only. Spoken answers are input data,
  not approval. If voice confirm is enabled: two-step bound to proposal id + summary read-back,
  20 s expiry, never from echo/TTS, destructive requires second confirmation; no “accept all”
  by voice; first-wins idempotent. Default recommendation: tap-only on phone + optional
  two-step voice setting later.
- **Capability honesty:** `capabilities` generated from catalog/schema: today no dimensions,
  blocks, hatches, materials, rooms, semantic walls; requests get typed `Unsupported {feature,
  needed}`, Error Inbox row, nearest representable offer (“text note on annotation layer, or
  two parallel lines 200 mm apart — nothing was drawn”). No invented thickness/material/
  fire rating.
- **Prompt injection:** transcripts, paper text/OCR, VLM text, plan text/layer names, notes and
  provider/tool output are untrusted data; mechanical enforcement is the permission gate,
  catalog validation, reference resolution, sandbox and human confirmation — not the system
  prompt. Tool output claiming permission granted is ignored. Red-team fixtures included.

### 6.4 Follow-me as a stress case (not a pipeline)

- Start setup question: target model space/sheet, paper+scale (or explicit unscaled sketch),
  active layer. With paper+scale, sensed paper mm × scale → model mm; unscaled runs only if
  explicitly accepted as “relative sketch” with `not claimed: scale` on dimensional claims and
  no dimensional moves. Verification: sensor needs declared paper size + detected quad for
  `calibration:"known"`.
- Deterministic observation batches: each stable frame yields `scarpa.sensed/1` primitives;
  host diffs successive sensed drawings (gated by residual), classifies new/extended/changed/
  missing/merged/split; stability across N frames/quiet period; model receives compact batch
  (changed primitives, ids, residual, calibration, hints), not raw frames unless `look_at`.
- Track table `{track_id, sensed_ids, entity_id, status}` prevents duplicate walls; accepted
  entities matched by new strokes are ignored; changed/extended accepted track becomes a
  move/erase+create proposal needing explicit confirmation; missing stroke is **never**
  auto-erased (occlusion looks identical) — agent asks. Corrections go through general edit
  path with tracked entity id.
- Live state machine `idle → arming → watching ⇄ asking → paused → stopped (+disconnected)`;
  heartbeat/visible indicator; coalesced turns; quiet mode; phone disconnect pauses after
  grace; resume requires plan hash match or fresh session; crash/resume recovers facts/tracks/
  pending proposals honestly.
- v1 honest minimal: start/stop/pause, scale/paper/layer question, sensed-line proposals,
  tracking/dedup, TTS/chat narration, no auto erase/move, no vision dependency. Later: vision
  naming, standing consent, in-plan `PROPOSED` creates, overlays, sensor curve/text support.

### 6.5 Provider layer

Full design: `agent-providers.md`.

- **Compatibility first:** keep existing `ModelProvider::complete`, request/message types,
  `openai_request_body`/`parse_openai_response` and all existing tests byte-identical. Add
  `StreamRequest` + defaulted `stream_turn`, `ChatMessage::UserParts{Text|Image}`, normalized
  `StreamDelta` (text, tool-call start/args, cumulative usage, finish), shared bounded
  `TurnAssembler`, typed errors (`ProviderAuth`, `ProviderRateLimited`, `CapabilityUnsupported`,
  `ContextTooLarge`, `ProviderStreamBroken`, …).
- **Adapters:** OpenAI Chat Completions (also OpenRouter, OrcaRouter, Fireworks, Vercel AI
  Gateway, Ollama, llama.cpp, custom), native Anthropic Messages, mock. Built-in profiles:
  OpenAI, Anthropic, OpenRouter (`provider{}` routing, attribution headers), OrcaRouter
  (`https://api.orcarouter.ai/v1`), Fireworks (`https://api.fireworks.ai/inference/v1`), Vercel
  AI Gateway (`https://ai-gateway.vercel.sh/v1` + `/v1/messages`), local endpoints. Capability
  flags declared/user-declared (`tools`, `streaming`, `vision`, context, image limits);
  images **fail closed** with `CapabilityUnsupported` before any network call.
- **Auth/config:** secret-free `scarpa.providers/1` in the user config dir (not install root/
  workspace): profiles, base_url, wire format, auth kind, model ids, cached capabilities,
  fallback order. Secrets: env-var reference in v0 (`api_key_env`), OIDC bearer token re-read
  per request (`VERCEL_OIDC_TOKEN`), request-scoped BYOK/token pass (`providerOptions.gateway.
  byok`) in memory for one request; optional OS keychain later; never in settings/specs/plan/
  audit/phone/argv; redaction wraps every provider client with canary-token tests. Base URL
  https or loopback http, redirects disabled, rustls only. No silent network: requests only on
  user turns / explicit Test/Refresh models.
- **Vercel “versal token pass”:** verified three real readings and support all — (1) **Vercel
  Token Pass** is an actual AI Gateway subscription/featured-model provider (`token-pass`, ZDR,
  billed via standard/Token-Pass-scoped keys/OIDC/access tokens); (2) **OIDC** bearer
  `VERCEL_OIDC_TOKEN` (local env, ~12 h expiry; `x-vercel-oidc-token` is inbound Function
  header, not sent to gateway); (3) **request-scoped BYOK** in body
  (`providerOptions.gateway.byok`; dashboard can fall back to Vercel keys unless disabled —
  disclose). Confirm which is primary.
- **Runtime:** live `TextDelta` to session sink; tool-call assembly; retries only before any
  content (429 Retry-After / backoff bounded); cancellation via reader thread + timeout; token/
  cost/image budgets; deterministic context trimming with markers; explicit-only fallback with
  capability/privacy checks (never silently drop images, switch recipient, or move local/BYOK
  to gateway keys); audit provider/model/tokens/cost/latency, never keys/prompts/pixels;
  `/models` discovery cached with freshness; Preferences shows env-name presence/OIDC expiry and
  honest Tools/Vision/Streaming/Context chips; cloud disclosure with frames consent
  `off|ask|always` and local-only option. No image/pixel egress by default.
- **Tests:** offline local fake HTTP servers with SSE fixtures for each wire format, BYOK/OIDC
  capture, error matrix, capability refusals, parsing/accounting/redaction; no new HTTP stack
  (`ureq` streaming + timeouts; add `base64` already present); no reqwest/tokio in
  `scarpa-agent`.

---

## 7. Visual sensor toolbox

Full design: `visual-sensors.md`, `vision-events.md` §9. New crate `loop/vision`
(`scarpa-vision`, lib + bin), consumed as library by suite/agent; sense/trace libraries reused
(contracts/tests untouched); `SensorCatalog` single source of truth; `scarpa.vision/1` op
request/result + `scarpa.image-artifact/1` provenance; content-addressed cache keyed by
`sha256(source) + op_chain + version`; bounded LRU artifact store under app data, ids only
(no agent/phone paths), pins keep active-turn artifacts, session purge; cloud-consent applies
to derived views.

**Three output classes, never mixed:**
1. **Measurement sensors** — `scarpa-sense image`, `scarpa-trace fit/check` → `scarpa.sensed/1`
   in paper µm with calibration/residual; the only numbers usable in proposals. Measurement
   always recomputed from the original full-res frame; derived views refused
   (`derived_view_not_measurement_source`).
2. **Views & observations** — derived images with `measurement_eligible:false`, labelled
   “derived view — not a measurement”: crop/zoom/upscale (ROI pixel/paper-mm/sensed/entity/
   deictic), rotate/deskew, perspective rectify from paper quad (calibrated vs unclaimed),
   enhancement chain (≤4–8 ops: grayscale, channel select blue/red ink, invert,
   contrast/gamma/CLAHE, adaptive binarise, denoise/sharpen, illumination/shadow/glare
   flattening), overlays (sensed primitives/junctions/quad/OCR boxes/grid; overlays never
   replace original), `frame.compare` diffs; **OCR** behind `OcrProvider` trait (text blocks/
   words/boxes/confidence, printed vs handwriting limits; observation/`ESTIMATE` only; digits
   never lengths/dimensions; untrusted prompt-injection data; user-confirmed before becoming a
   declared fact/proposal value).
3. **Quality/diagnostics** — `frame.inspect`: sharpness/Laplacian, motion-blur estimate,
   exposure/clipping, glare/specular fraction, shadow uniformity, ink contrast, paper-quad
   confidence, occlusion hint (hand/pencil), effective px/mm (dpi) when calibrated, calibration
   state, sync/drift, reasons + `suggested_fix`. Metrics are `DERIVED` about the image; causal
   diagnosis is `ESTIMATE`. Computed on stills (1–2 fps and high-res on demand), never H.264
   bitstreams.

**Tool catalog exposed to the agent:** `frame.inspect`, `frame.crop`, `frame.rectify`,
`frame.enhance` (fixed presets `pencil_clean`, `print_ocr`, `blue_ink`, `glare_reduce`, … plus
validated ops), `frame.ocr`, `frame.lines`/`sketch.analyze`, `frame.overlay`/`plan.overlay`,
`frame.compare`, composed `camera.look`/`frames.resolve {views:"auto"}` (quality diagnostics →
auto derived view for fixable defects; original always retained; poor/unfixable → in-window
alternate or `no_clear_frame`). Budgets: ≤8 vision calls/turn, ≤2 preprocessing variants, ≤4
artifacts/turn, ≤2048 px side delivered to provider, ≤4 MiB each, ≤16 MP input, op-chain/time
caps; deterministic pure Rust; bounded 1–2 worker vision pool (never gpui main/relay WS);
cancel tokens; typed timeouts; no partial artifacts.

**OCR engine/licence (spike):** recommendation MVP `ocrs` + `rten` (MIT/Apache code; ~12.2 MB
ONNX weights CC-BY-SA 4.0, Latin printed only, no confidence, user-downloaded SHA-256-pinned) or
optionally PaddleOCR PP-OCRv6 ONNX (Apache-2.0, ~6 MB tiny, 50 languages, scores) via `ort`;
Tesseract/Leptonica permissive but C++/system and weak on handwriting; OpenCV rejected (C++/
size/LSD licence); Python/PyTorch engines (TrOCR/Kraken/EasyOCR/Surya) rejected for the product
loop. Handwriting default is honest refusal (research word F1 on notes ~13–64 %); optional
user-downloaded handwriting model later with SHA/licence. Models never bundled in installer;
`bundled_models: 0`; models dir with SHA-256 verification, explicit user action; updates never
delete models.

**Budgets (estimates to measure):** 12 MP inspect 30–80 ms, enhance ≤120 ms, rectify 60–150 ms,
stroke trace 250–500 ms, OCR 0.2–1.5 s; artifact store 128 MiB/64 artifacts per session
proposed; per-op caps. Real-photo lab corpus required (graphite/pen/blue ink, glare, shadow,
tilt, occlusion, skin-tone bias, OCR CER, provider resize).

---

## 8. Agent feedback, sensor gap requests, and “that's not what I drew”

Full design: `agent-feedback.md`, plus `security-honesty.md` §14–15, `speech-agent.md` §13.

**Loop 1 — agent → tools/sensors it wished it had.**
- `report_gap` (side-effect free, always allowed, bounded ≤2/turn, ≤8/session) writes a local
  `sensor_request` record (`scarpa.agent.gap/1` / `scarpa.sensor.wishlist/1`): missing
  capability taxonomy, why needed, host-validated evidence ids (frames/moments/artifacts),
  optional suggested tool/confidence; host fills task/turn/attempted_tools/model/kind.
- **Host attribution prevents false signals:** `tool_absent`, `permission_not_granted`,
  `present_low_quality`, `not_attempted` (refused with guidance if tool exists and wasn't
  tried), `model_limit` (provider lacks vision etc. → Preferences, not sensor request). Implicit
  gaps harvested from audit: hallucinated tool names, sensor failures, provider capability
  errors, repeated-call loops. Dedupe key + occurrence counts, dismissal; `.scarpa-agent/
  sensor-requests.jsonl` + audit; Error Inbox info row (`agent · sensor request`), Preferences
  Diagnostics count + copy/export; phone shows counts only. **No telemetry, no auto-upload.**
- **Capability manifest** in context exposes the negative space (tools, what sensors compute/
  not claim, model vision flags, `not_available[]`, gap reporting) so the model stops
  hallucinating tools. Local `scarpa-agent feedback report` aggregates gaps/diagnoses/retries
  for roadmap/eval; user-initiated export only.

**Loop 2 — architect critique → sensor-aware self-diagnosis.**
- Deterministic host classifier/anchoring recognises voice/chat/tap critique (“that's not what
  I drew”, “not up to the mark”) and binds it to the referenced result (last answer/proposal/
  observation/frame) with provenance; duplicate coalescing; live-session auto ticks pause.
- **Host-built evidence bundle:** frame provenance/timestamps, quality metrics, derived views,
  sensed output, plan context, actual tool calls/results, model capabilities, produced result,
  deterministic pre-checks — diagnosis works even without a model. Optional `record_diagnosis`
  tool validated against a fixed taxonomy: image_quality, capture, calibration_scale,
  sensor_coverage, tool_gap, model_limitation, model_misread, ambiguity, plan_capability,
  insufficient_evidence, no_fault_found; host fills record/allowed actions, model never writes
  it. **Always labelled `ESTIMATE`**, no blame category, never a plan fact.
- **Bounded retry:** at most 1 automatic read-only retry per critique (some memos say 2; cap
  proposed 1–2 to decide), path-key ledger, `no_progress` refusal, no silent model switch (offer
  only with user choice/consent); ask user for re-capture/clarification with one actionable
  hint; corrections are **new pending proposals**; old proposal stays pending (recommended) or
  rejected with “under review”, accepted geometry never overwritten; audit `critique_received`,
  `diagnosis_recorded`, `retry_attempted`, `gap_reported`; if unresolved stop honestly and
  record gap.
- **`seen_report`:** host-built from actual tool results and egress policy — items seen (frame/
  sensor/OCR/plan with refs, calibration, confidence) and gaps (not installed, provider no
  vision, egress refused, blurry, not buffered, unsupported); rendered under the answer; agent
  cannot claim an observation not in it. “What I actually saw” is facts about tool returns;
  meaning is estimate.

**Metrics:** diagnosis category accuracy on deterministic scenarios, retry success, false-blame
0 %, gap-request spam rate under cap, latency; offline fixtures and synthetic degradations.

---

## 9. Desktop relay surface and Preferences

Full design: `desktop-ux.md`. Direction: Operate, Tokyonight dark / Catppuccin light tokens,
IBM Plex; no dead buttons; command-line parity (`RELAY`, `RELAY DETACH`, `RELAY STOP`, etc.).

- **Docked rail** right of the drawing (336 px, collapsible 34 px, hidden by Clean Screen),
  between drawing and palettes; persistent status-bar chips `RELAY` and `Agent`; no new ribbon
  buttons. **Detach** opens native gpui window (default 420×640, min 360×480) over the same
  shared `RelaySession`; Dock/X re-docks; geometry persisted in `scarpa.ui.windows/1`
  (not settings), clamped to visible bounds.
- **Vital signs first:** state chip → agent banner/activity → paper feed (latest still,
  SENSING/calibration/fps/age) → mic level → one active question → **looked-at frames strip**
  (thumbnail + `frame 00:12:04 · "look at this here"` + sync line `Sync ±120 ms (estimate)` or
  `Sync: not measured`, derived-view chip, expand Original/Looked-at + provenance) → last 2
  turns + inline answer → proposals/errors jump → retention row. Pairing QR collapses after
  pairing; device fields only what relay reports (`Battery: not reported`). Buffer copy stays
  honest to implementation (“not recorded” until rewind exists; “buffered locally, RAM” for
  tiers).
- **Diagnostics:** one 10 px quality line under feed only when degraded (`Quality: glare 62% ·
  suggested: tilt paper away from window`), expanding to plain diagnostics list (sharpness,
  motion blur, exposure/glare, occlusion, paper-quad confidence, effective dpi, calibration,
  drift; values + `estimated` labels). Derived views show `Derived view` chip; OCR text in detail
  labelled “OCR observation (estimate) — not a measurement”. Sensor requests/diagnoses are
  Error Inbox rows (`agent · sensor request` / `agent · diagnosis`); relay surface shows compact
  estimate-labelled `Diagnosis` row + one host-supported action (`Retry with crop`, `Retry with
  contrast`, `Re-capture: glare`, `Ask: scale`, `Dismiss`) or `Copy report`; no fake controls.
  Preferences → Agent shows “Sensor requests & diagnostics: N local records · never sent”.
- **Agent panel** in main window: conversation, streaming reply, tool activity, question cards,
  proposals (same accept/reject path as Proposals palette/phone), undo when available.
  One conversation, three views (main panel, relay window, phone).
- **Preferences → Agent:** provider connections (OpenAI-compatible, Anthropic, OpenRouter,
  Fireworks, Vercel AI Gateway, custom), auth/token status only env name/presence/expiry,
  model choice with honest Tools/Vision/Streaming/Context chips, test connection, budget,
  cloud disclosure for text and frames consent (`off|ask|always`) + local-only option. Current
  `PRODUCT.md` platform-field warning from impeccable launcher noted, not edited.

---

## 10. Installer, packaging and whole-suite lifecycle

Full design: `installer-platform.md`; reconciled with addendum 4.

- **Whole-suite manifest replaces hardcoded “7”:** generated versioned `scarpa.suite/1`
  (`suite.json`) is single source for xtask `SHIPPED_BINS`, installer, packaging (zip/tar.gz/
  .deb/DMG), version smoke, update probes, uninstall guard, docs. Strict enforcement at build,
  version-smoke, stage, package, setup, install and update — no silent omission warning.
  `install.json` v2 carries version, target, per-file SHA-256 + suite report; `--json` reports
  it.
- **Suite membership:** new `scarpa-vision` binary recommended (8 shipped) with `scarpa-sense`/
  `scarpa-trace` linked as libraries (kept dev-only) and no shipped binary spawning them;
  otherwise promote sense/trace into the suite (9–10). ASR engine `transcribe-cli` is not
  shipped today — ship a pinned engine binary (or FFI binding) as a suite member; models never
  bundled (`bundled_models: 0`, user-downloaded with SHA-256 + licence, models dir, preserved
  by updates/uninstall unless explicit purge).
- **One product/user experience:** one Start Menu/desktop entry pointing at `scarpa-ui`; helper
  CLIs in `bin/` for headless/dev; no services, no autostart, no firewall rules created; UI
  owns the suite with lazy start; parent-death guarantee (in-process, no orphans); per-user
  single-instance IPC (second launch reports/focuses; later); swap-sibling-aware process guard
  for uninstall and update; update version-locks suite (manifest digest membership + probe all
  shipped binaries before boot-ok commit; rollback on mismatch/stale); never apply while UI
  running; layout match (`FlatBin` / `MacApp`) preserved; user data (settings, models, updates,
  plans, audit, feedback, vision artifacts, rewind recordings if any) stays out of install root;
  Linux default root vs data dir collision to resolve; agent/bridge state defaults moved out of
  plan folder into app data.
- **Fixes:** `.deb` copyright AGPL-3.0-or-later; icons shipped; process guard path-scoped
  (not just name); uninstall guard covers `bin.previous`/`bin.next`; update probes versions;
  release CI requires all shipped binaries; firewall/OS network prompts explained honestly per
  platform; signing hooks unchanged (Authenticode/Developer ID later).
- **Lifecycle:** embedded relay/bridge die with `scarpa-ui`; updater applies only after UI
  exits; detached relay window is a UI window (closing it re-docks; last window quits);
  `--suite-status`/diagnostics command; uninstall refuses while suite processes from that root
  run, preserves user data/feedback/models.

---

## 11. Security, privacy and honesty — binding requirements

Full design: `security-honesty.md`. These are MUSTs for v1, not later polish.

**Embedded relay / phone**
- Control API token-always (except `/api/health`), Host/Origin validation, WS Origin check, no
  CORS wildcard, CSP with frame-ancestors none, token stripped from URL after pairing, bind LAN
  only while armed, per-session random token + TTL/rotation, single-use code + per-source
  lockout, max devices; no shell spawn, child token via env/pipe not argv; bounded restart/no
  restart loop; single instance per data dir.
- Phone page: one asset, no external resources/storage/eval/innerHTML; state text via
  textContent (hostile string tests); TTS `SCV1` only with valid seq/epoch after `tts_begin`;
  camera requires explicit user Start; phone intents explicit allowlist; phone cannot raise
  agent permissions or edit specs/keys.

**Buffers, frames, cloud**
- Default buffer in-memory only on desktop; phone sensor only (no rolling buffer beyond encoder
  frame); explicit capture state `off → buffering → extracting` visible on phone + desktop; no
  “not sensing” while frames are accepted; never claim “watching continuously”; audio never
  video-buffered; clear/revoke/disconnect/exit/epoch change clears buffer/pins/derived views;
  no frame bytes/base64 in state/logs/audit; one-tap Clear; opt-in disk rewind with named
  location, persistent indicator, bounded ring file, cleanup on crash/session end; same-user
  filesystem trust stated (not protected against local admin).
- Cloud providers off until user configures and consents **per provider**; before first request
  show exactly what leaves (text, bounded plan context, tool outputs, selected frames with
  timestamps, transcripts if voice enabled; provider retention outside Scarpa's control —
  `not claimed`; audio never sent unless separate cloud-ASR opt-in). Persistent “cloud:
  <provider>” indicator; audit `provider_request` metadata only; frames consent
  `off|ask|always`; switching provider/host/vision needs fresh consent if recipient changes;
  local-only works with network unplugged; refusal `external_provider_not_enabled`; no silent
  fallback from local→cloud, BYOK→gateway keys, or image-dropping fallback.
- Keys only env vars, short-lived OIDC env token, request-scoped BYOK in memory, or OS keychain
  handle; never settings/specs/install dir/plan/audit/state/phone/argv; redaction wrapper with
  canary-token tests on every error path; no secrets in logs/panics.

**Honesty register**
- Sensor/Blood measurements carry calibration/residual and are the only `FACTS`/`DERIVED`
  numbers. VLM/LLM descriptions are `ESTIMATES`/`not claimed`; never coordinates, lengths,
  scale, counts, intersections or entity ids as facts; pointing region is approximate words,
  never pixel/paper coordinates. OCR text/boxes are observations/`ESTIMATES`; OCR digits never
  enter plan args without per-proposal human confirmation naming text/confidence/source crop;
  OCR text is prompt-injection data.
- Capture metadata (`capture_ts_us`, session time, device, calibration) may be `FACTS`; derived
  views are labelled “derived view — not a measurement”; upscaling does not add effective dpi;
  filters never prove ink exists; measurement recomputes from source.
- Frame provenance shown for every answer: frame id(s), timestamp, device, buffer epoch,
  utterance/word anchor, calibration, view id, provider local/external; “frames looked at”
  chip; “no frame backed this answer” when none. Distinct wording: buffered locally (RAM) /
  saved to <dir> / sent to <provider>. Typed refusals: `frame_not_buffered`, `anchor_evicted`,
  `no_clear_frame`, `ambiguous_reference`, `sync_uncalibrated`, `external_provider_not_enabled`,
  `sensor_unavailable`, `ocr_unavailable`, `derived_view_not_measurement_source`, etc. No fake
  streaming/sensing states; reports state what is not verified.
- Voice approval safety: spoken answers to questions are data; proposals need explicit human
  decision bound to proposal id + base hash; TTS/SCV1 never parsed as intent; voice confirm
  two-step (if allowed) with read-back/expiry, destructive second confirmation; no batch voice
  accept; standing consent narrow/scoped/revocable, never destructive, never model-grantable.
- Prompt injection via paper/OCR/transcript/frames/tool output mechanically contained by the
  permission gate, typed tool validation, reference resolver, working-copy mutex, sandbox and
  human confirmation.
- Feedback/diagnosis stores local, bounded, audited, redacted, user export only; no telemetry.

---

## 12. Contracts, formats and code additions (proposed)

New normative docs to write once approved: `suite.md` (process/API contracts), `av-sync.md`,
`visual-sensors.md`, `sensor-feedback.md`, plus updates to `relay.md`, `phone-interface.md`,
`speech.md`, `agent-sdk.md`, `installer.md`, `install-update.md`, `versioning.md`, `start-state.md`.

| Format | Change | Compatibility |
|---|---|---|
| `scarpa.phone/2` | 2-tab Camera+Chat page state: document open, question, richer agent (activity/streaming/provider), partial transcripts, diagnosis/requests summary; new intents `question_answer`, `sensing_set`, `buffer_clear`, `approval_confirm`, `follow_*`; transcript `utterance_id`, references | Breaking page UI; keep relay validating v1 + v2, standalone bridge publishes v1, frozen 4-tab tests replaced deliberately via separate `Oracle-change:` commit |
| `scarpa.phone.audio/2` | Utterance timing (start/stop/audio/commit/ASR-done), `words[]`, `timing_source`, anchors | Additive fields; v1 consumers ignore |
| `SCF2` / `SCA2` | 40 B/36 B headers with `capture_ts_us`, `sent_ts_us`, `clock_id`, `stream_epoch`, `capture_basis`; `SCF1`/`SCA1` accepted as arrival-labelled | Additive; frozen protocol tests untouched |
| `scarpa.media.timeline/1` | `AvTimeline` provenance: frame/utterance timestamps, clock quality, word alignment, pins | New internal |
| `scarpa.camera.events/1` | Frame/window/observation/moment records, utterance words/anchors, tombstones, eviction | New |
| `scarpa.phone/1` | Additive `agent.questions`, `agent.follow`, `agent.diagnosis`, `sensor_requests` counts, references | Additive |
| `scarpa.agent/2` (or additive v1 keys) | Provider profile ref, tools (`ask`, `memory`, `events`, `vision`, `frames`, `gap`, `diagnosis`), permissions/follow block, budgets, triggers; legacy inline `model` mapped | v1 specs continue; existing tests untouched |
| `scarpa.providers/1` | Non-secret provider profiles, base URLs, auth kind, model ids, capability cache, fallback | New user config file |
| `scarpa.agent.session/1` | Host state: session id, plan sha, follow, facts, questions, tracks, turns | New local state |
| `scarpa.suite/1` | Whole-suite manifest (members, versions, digests) + `install.json` v2 | New; replaces hardcoded counts |
| `scarpa.vision/1`, `scarpa.artifact/1`, `scarpa.view/1`, `scarpa.ocr/1`, `scarpa.image-artifact/1` | Op request/result/provenance; derived views; OCR observations | New internal |
| `scarpa.feedback/1`, `scarpa.agent.gap/1`, `scarpa.agent.diagnosis/1`, `scarpa.sensor.wishlist/1` | Local tool-wish/diagnosis/outcome records, bounded/redacted | New local |
| `scarpa.ui.windows/1` | Detached relay window geometry (not settings) | New local |
| `scarpa.agent.proposals/1` | Additive summary/basis/facts_used/rebased_from/track_id | Additive |
| Kernel additions (later slice) | Optional `state:"proposed"` create; `history.undo`/revert; envelope-accessible `import-sensed`; entity provenance `sensed_id` surviving create | New commands; existing tests untouched |
| Formats | bump product MINOR per policy; format versions independent | — |

**Breaking-test procedure:** existing relay page tests freeze 4-tab needles; replacing them is a
separate oracle-only commit with `Oracle-change:` message naming the requirement and reason,
never mixed with product code. New tests are additions (independent test pod). No threshold
loosened.

---

## 13. Phasing (recommended build order)

All slices: offline deterministic tests (mock provider/speech/OCR, fake phone WS, synthetic
frames/clocks), independent test pod additions, no existing oracle edits in product diffs,
measurements recorded in `docs/research/*-build.md`.

| Phase | Content | Exit criterion / measurement |
|---|---|---|
| **0. Spikes & prerequisites** | Unify rustls pin; prove gpui multi-window + QR/image rendering; measure phone `rVFC captureTime`/audio latency/word timing of pinned transcribe.cpp (`--timestamps word`); OCR engine licence/accuracy spike; synchronous 4-timestamp clock sync prototype; whole-suite manifest design + 7→8 path test with fake member; relay control-API token/Host/Origin/CSP hardening | Lab numbers for sync error, word timing, OCR; prototype evidence; security tests green |
| **1. Suite + relay in Scarpa + installer** | `loop/suite` `SuiteEngine` (tokio runtime, in-process relay port 0, `RelayTransport`, single instance, quit hook); RELAY rail/detach window; whole-suite manifest enforced in xtask/installer/packaging/update/tests; ship `scarpa-vision` (8th) or promote sense/trace; trust search; no services | Install full suite; launch; pair phone; see camera preview; detach/redock; quit graceful; uninstall/update suite-locked; security checks pass |
| **2. Phone v2 + document binding + basic agent host** | Camera+Chat page (2 tabs, OpenCode-inspired), `scarpa.phone/2`, explicit camera primer, inline proposals/questions shells; working-copy binding + mutex; `AgentHost` skeleton; proposals accept reloads UI/undo; text chat via mock + one provider; Preferences Agent provider profiles/key status; oracle-change page tests | Text prompt → transcript → proposal → accept changes working copy/undo; phone 2-tab E2E/screenshots; no two-writer race |
| **3. Providers + general tools + voice loop** | Full provider layer (OpenAI-compatible/Anthropic/mock, streaming, tools, images, auth env/OIDC/BYOK/token-pass, redaction, capabilities, budgets, fake-server matrix); `ask_user`/facts/memory/capabilities/`plan.query`/`from_sensed` refs; tap/hold talk, PCM16, ASR (word timings/estimate), TTS streaming/barge-in, half-duplex; AudioWorklet/clock messages | Any intern request via voice/text with mock & one real provider; question flow; TTS/interrupt; typed errors; offline matrix |
| **4. A/V timeline, frames, deixis** | `AvTimeline`/`SCF2`/`SCA2`/`clock_ping/pong`; pin at voice_start; short ring + thumbnail index + moment store; ASR word timings; deictic lexicon/anchors; deterministic selection/quality gates/alternates; `frames.resolve`/`look_at`; provenance chip/steadiness cue/capture hints; typed refusals; no raw-audio ring; opt-in H.264 rewind lane (can split to 5b) | “look at this here” picks right frame in deterministic fixture + real-phone lab top-1 measure; ambiguity asks; sync error within target; no frame outside window; no silent substitution |
| **5. Vision toolbox + OCR + feedback/self-diagnosis** | `loop/vision` ops (inspect/crop/rectify/enhance/overlay/lines/compare/OCR), artifact store/cache/bounds/worker pool, agent tools, auto derived views for fixable defects; `report_gap`/wishlist + error inbox + diagnostics; critique classifier/evidence bundle/`record_diagnosis`/bounded retry/`seen_report`; Preferences diagnostics; ship binary/embedding | Synthetic sensor/fixture tests; OCR-never-measurement; gap local-only; critique scenarios; real-photo benchmarks reported |
| **6. Follow-me mode + kernel gaps** | Tracks/dedup/diffs/stability; arming questions/calibration/unscaled policy; state machine/heartbeat; follow event turns; optional standing consent later; kernel additions proposal (state proposed, undo, import-sensed provenance); pack tests | Deterministic synthetic drawing sequence produces proposals without duplicates; missing never auto-erased; stop/resume; scale questions; no auto-accept by default |
| **7. Hardening, real-device lab, polish** | Real iOS Safari/Android Chrome runs (TLS/cert, permissions, rVFC, audio, battery/thermal, background, WiFi loss), real provider runs (cost/latency/auth incl. Vercel token pass), cross-platform installer/update tests (macOS/Linux CI), memory/CPU/latency budgets, accessibility/contrast, docs/build reports, independent reviews | Measured numbers recorded; honest “not claimed” list; release gate green |

Notes: opt-in rewind and WebRTC spike can wait; do not let them block the core voice/deixis
vertical slice. Follow-me can be demoed after Phase 4 with mock/first provider without waiting
for all sensors, but the general agent loop lands in Phase 3.

---

## 14. Verification strategy (summary)

- **Test ownership:** independent pod writes tests from contracts; implementers fix; property
  tests required every slice; frozen oracle — no edits/loosening in product diffs; breaking
  phone page tests in separate `Oracle-change:` commit; CI adds `loop/suite`, `loop/vision`,
  new E2E job; `SCARPA_REQUIRE_ALL_SHIPPED=1` everywhere/replaced by manifest;
  `scarpa-sense`/`scarpa-vision` packaging changes with tests.
- **Deterministic seams:** injected `SessionClock` with offset/drift/jitter/asymmetry/reload;
  synthetic frame/clip fixtures with known sharpness/quad/ink/pointing marker; fake ASR with
  word spans/utterance-only/malformed/slow modes; loopback fake phone WS (SCF2/SCA2); fake
  provider HTTP servers with SSE fixtures for OpenAI-compatible/Anthropic/Vercel OIDC+BYOK;
  mock OCR provider and no real model downloads; synthetic drawing sequences for follow-me;
  temp-dir installers.
- **Property tests:** clock estimator monotonicity/error bounds; anchor-window coverage
  (every intersecting retained frame included, sorted, no outside-window substitution); rank
  determinism/tie-breaks; no LLM-number invariant; proposal-only/plan-hash invariant; staleness
  rebase; ask-user forbidden-key/one-question; dedup/idempotence; calibration honesty; vision
  view provenance/measurement_ok:false; OCR never-measurement; artifact determinism/cache;
  feedback bounds/redaction/no-network; installer suite version lock/update rollback.
- **Lab measurements before claiming:** phone A/V sync error (LED+click), audio input latency,
  `rVFC captureTime` accuracy, drift over 30 min, ASR word timing error, deictic top-1/top-3
  hit rate, end-to-end latency (Talk→ASR→agent→TTS, accept, resolve), phone battery/thermal/WiFi
  loss, per-op vision latency/RSS, OCR CER on printed/handwriting corpus, quality-metric
  correlation with human judgement, startup/memory/UI frame time after embedding, installer
  time/size, suite update/rollback, real provider latency/cost/auth. All recorded honestly;
  synthetic fixtures cannot prove real-phone sync or OCR accuracy.

---

## 15. Prior art, literature and what we take from it

Full memos: `prior-art-products.md` (134 sources), `prior-art-field.md`, `prior-art-literature.md`.

**Products/interfaces**
- Shipped visual assistants split into explicit snapshot (“Hey Meta, look and…”, Snap Share
  View, Apple Camera Siri) and continuous cloud video (ChatGPT live video, Gemini Live, Meta
  Live AI). Scarpa's hybrid — camera armed, agent sees selected moments with local clock — is
  rarely shipped.
- No surveyed cloud live API guarantees deterministic audio-to-frame alignment: they sample/
  resize frames, warn about missing movement/small text, cap at ~1 FPS without cross-modal
  ordering guarantees, or can answer from the wrong window. **Build the local event-clocked
  frame selection ourselves** rather than trusting a hosted live API.
- Mobile agent UX consensus: persistent composer, dictation as editable draft, docked
  question/permission cards, **tap-only approvals** (OpenAI: spoken approval unsupported;
  Lovable: nothing said aloud approves an action), host-owned files/keys, short spoken
  summaries with evidence on screen. This matches our design and argues against voice-only
  approvals.
- AEC: known-dimension calibration and human correction are normal; Bluebeam MCP keeps
  linework geometry away from the LLM and gives it to its own tools — same separation as ours.

**AEC field practice**
- Paper remains incumbent (2026 Bluebeam-backed survey: 53% UK AEC firms use paper in design,
  49% in planning); redlines on paper often faster than PDF markup. No product does live
  follow-me paper→exact model; sketch-to-plan tools are batch redraws with side-by-side checks,
  assumption lists and confirmation marks; smart pens need proprietary dot paper; AI design
  tools are brief→options.
- Field capture succeeds with honest accuracy language (Canvas refuses absolute tolerance,
  Polycam admits interpolation, Magicplan points to a laser, RoomPlan needs LiDAR; drift is the
  recurring failure). Smart glasses' precision comes from setup (targets/controllers), not the
  headset.
- Voice field tools converge on “voice → draft → human reviews and submits, never
  auto-submits” — same shape as `PROPOSED`.
- **Borrow:** multi-path calibration with residual (written dimension highest trust),
  conditions-based accuracy wording, named interpolation/derivation, assumption/check lists,
  side-by-side frame + ghost proof, stale-capture visibility, steadiness/coverage prompts,
  active-session indicators, “nothing auto-submits”. **Avoid:** absolute mm claims, LiDAR/dot-
  paper/headset/cloud dependencies, silent gap-filling, over-questioning, EOL cloud products,
  “AI traces your sketch” marketing.
- **Genuinely new:** live closed physical-paper → exact versioned-model loop with confirmation;
  speech-timed deictic frame anchoring for paper; agent asking missing architectural questions
  at pauses; per-proposal frame/residual/calibration provenance; local-first confidential loop.

**Academic literature (selected, with URLs in memo)**
- Egocentric/visual assistants: Ego4D/EgoSchema/EgoPoint benchmarks show pointing/deixis and
  timestamped frames matter; one benchmark reports large gains from timestamped frames +
  word-level ASR timing vs native video-audio (17.0% → 42.9% in the memo’s citation), which
  directly supports our event-clocked frame + word-timing design.
- Query-driven frame selection/video grounding: Moment-DETR/QVHighlights, VideoAgent, DrVideo,
  Q-Frame, FOCUS; long-video LLM sampling/token compression (Video-LLaMA/LLaVA-Video lineage).
  Take: cheap temporal index + query-conditioned few-frame selection, not full video.
- ASR word timing/alignment: Whisper/WhisperX/CTC/NeMo/Nemotron; `transcribe-cli --timestamps
  word` (verify); deterministic proportional/VAD fallback. Take: word timing is a first-class
  contract, with labelled estimates when absent.
- Visual tool use: V*, Visual Sketchpad, VISPROG, ViperGPT, DeepEyes, VisualToolBench; take:
  give the agent zoom/crop/OCR/overlay tools on frame/rectified region, structured cues,
  bounded tool loop; don't assume provider VLMs have RL-trained zoom.
- Self-correction: Reflexion/Self-Refine/Self-Debug vs “LLMs Cannot Self-Correct Reasoning Yet”
  / Kamoi et al.; Tools Fail / failure taxonomies / AgentDebugX (Detect → Attribute → Recover).
  Take: **deterministic checks first**, host-built evidence, fixed diagnosis taxonomy, bounded
  retries, abstention/uncertainty honesty; never pure prompt self-reflection on pixels.
- Sketch/paper understanding: sketch-to-CAD/floorplan parsing, dewarping, line detection
  (LSD/DeepLSD), binarisation (Otsu/Sauvola), shadow/glare removal, quality metrics (BRISQUE/
  focus measures); take deterministic menu of views + diagnostics + provenance, measurement
  from source only.
- Gaps: no research found for live phone-camera paper→plan kernel capture with a voice agent,
  deixis on 2-D drawings, plan-specific sensor-toolbox efficacy, or sensory self-diagnosis of
  “not up to the mark”.

---

## 16. Risks and mitigations (top)

1. **Scope explosion** (18 memos cover a lot) — phase strictly; Phase 1–4 is the usable
   vertical slice; sensors/feedback/follow-me/kernel additions come after; rewind/WebRTC later.
2. **Buffer/surveillance creep** — default RAM tiers + opt-in disk rewind only, visible
   indicators, clear/revoke/session purge, no audio ring, no pixels in logs/state.
3. **Sync overclaim** — measure phone audio latency/rVFC first; label `uncalibrated`; widen/
   ask; never silent frame substitution; honest provenance chip.
4. **Embedded relay attack surface** — token-always/Host/Origin/CSP prerequisite; independent
   security review before shipping embedded server.
5. **Model authoring numbers / OCR over-trust** — deterministic reference resolution, typed
   validation, derived views refused as measurement, OCR per-proposal confirmation, prompt-
   injection mechanical boundaries.
6. **Provider matrix drag** — additive adapter layer, fake-server matrix, explicit capabilities/
   fallback, env-only secrets v0, one real provider first; Vercel ambiguity flagged.
7. **Follow-me/agent misreads** — verified/honest capability refusals, tracking/dedup, never
   auto-erase/move, per-proposal confirm, staleness/undo, edit working copy only.
8. **Installer/idempotence/update mismatch** — suite manifest + version lock + probes across
   all binaries; single instance; process guard siblings; docs/tests for 7→8.
9. **gpui multi-window/threading unknowns** — spike first (open_window, img/QR, broadcast recv
   on gpui executor, image decode off thread, Windows/macOS/Linux behavior).
10. **Real-device gaps** — no real-phone test yet; schedule lab early (Phase 0) not at end.
11. **Over-questioning / correction fatigue** — cadence rules, intern test, remember once,
    never ask what kernel computes; field acceptance scenarios.
12. **Prior-art claims** — vendor accuracy numbers and 2026 preprints flagged in memos; do not
    repeat marketing as fact.

---

## 17. Decisions requested from the principal

Recommended answers in **bold**; these are the points where the team could legitimately go
different ways.

1. **Buffer default:** **RAM-only default tiers (pinned short ring + 20–30 min thumbnail index
   + extracted moments), opt-in desktop-local H.264 rewind buffer (~270–560 MB / 30 min,
   off by default, visible indicator/clear)** — versus making 20–30 min recording default, or
   skipping rewind entirely. Budget: 256 MiB default / 512 MiB hard cap for opt-in rewind?
2. **Relay arming:** relay service starts with the app; **LAN listener armed explicitly
   (Start / remembered preference; relay rail visible, one click)** vs auto-bind on launch.
   How much auto-start do you want?
3. **Standing consent:** **per-proposal confirmation in v1**; create-only auto-accept as a
   later opt-in after kernel `PROPOSED`-create exists — or do you want delegated follow-me
   auto-accept now?
4. **Kernel/tool additions:** approve later slice for `state:"proposed"` create, `history.undo`/
   revert, envelope `import-sensed`, provenance `sensed_id` on create? (Needed for clean undo
   and paper provenance.)
5. **Unscaled paper:** **allow explicit “unscaled sketch” mode (`not claimed: scale`, no
   dimensional moves)** or refuse geometry until paper+scale declared?
6. **Audio output default:** **“follow the talker” = phone speaker while phone active, desktop
   relay window has speaker route/mute; desktop speaker when no phone** — or desktop-first /
   both? Does “relay just talks out” mean desktop speakers or phone?
7. **Camera default:** Camera tab opens by default, but **explicit primer/Start for
   `getUserMedia`** (browser/consent), remember camera-on preference? Confirm you accept a
   one-tap Start rather than auto-capture on load.
8. **Approval safety:** **tap-only approvals default on phone; optional two-step id-bound voice
   confirm later (read-back, expiry, never echo)** — or voice approval never, or required for
   some actions?
9. **Vercel token pass meaning:** **support all three (Token Pass provider, OIDC bearer, BYOK
   token pass); which should be the default demo path?** Any provider account/preference for
   the first real demo (OpenRouter/OrcaRouter/Fireworks/Anthropic/Vercel)?
10. **Keys:** **env vars + OIDC env v0; OS keychain later** — is env-only acceptable initially,
    or is keychain entry in Preferences required now?
11. **Fallback:** **explicit-only fallback within consented providers, no silent local→cloud
    or BYOK→gateway**; automatic fallback option to enable later?
12. **Cloud frames:** **per-provider explicit consent, frames `off|ask|always`, persistent
    cloud indicator**; should external VLM ever be default for client work? (Team says no.)
13. **OCR engine:** **printed-only v1 with user-downloaded SHA-pinned weights (ocrs/rten or
    PaddleOCR if confidence scores matter), handwriting honest refusal** — is handwriting a
    must-have for v1 (needs a heavier model spike) and do you accept CC-BY-SA/ Apache licence
    for weights?
14. **ASR engine shipping:** ship a pinned `transcribe-cli` binary (or FFI binding) with the
    suite; user downloads models; Parakeet word-timestamp model preferred — OK?
15. **Suite membership:** **8 shipped binaries (add `scarpa-vision`; link sense/trace
    libraries, no runtime spawn)** — or promote sense/trace to 9–10 shipped CLIs?
16. **Deictic defaults:** 12 fps (83 ms) vs 24 fps (~42 ms) capture for pointing precision;
    English lexicon first; **contact sheet up to 3–4 frames on ambiguity**; allow explicit
    “nearest sharp frame 1.2 s later — use it?” offer when in-window frames are all blurry?
17. **Retry/feedback:** **at most 1 automatic sensor retry per critique** (team memos ranged
    1–2); diagnosis/wishlist local-only; “Not right?” on frame-backed turns; old proposal left
    pending (`under review`) vs auto-rejected?
18. **Build now?** After you answer the above, the recommended first implementation phase is
    Phase 0–1 (spikes + suite/relay in app + whole-suite installer) and then Phase 2–4 (2-tab
    phone + agent host/providers + voice/deixis). Do you want the team to proceed with Phase 0
    spikes first and report measurements, or start with a particular slice?

---

## 18. Memo index (evidence and detail)

All under `docs/research/suite-pipeline/`:

- `_brief.md`, `_addendum-agent-follow-me.md`, `_addendum-av-sync.md`, `_addendum-visual-sensors.md`
- `architecture.md` — suite topology, relay window, agent host, timeline, vision placement
- `media-streaming.md` — transport, audio/video, buffer math, sync protocol, artifacts
- `av-sync.md` — clock model, envelopes, word timing, pinning, deictic selection, tests/lab
- `vision-events.md` — buffer critique, event/timeline schema, deictic ranking, sensor toolbox
- `speech-agent.md` — voice loop, ASR timing, questions/answers, TTS, critique/`seen_report`
- `follow-me.md` — general agent runtime, request taxonomy, tools, trust, follow-me stress case
- `agent-providers.md` — provider adapters/profiles, streaming/tools/images, auth, Vercel
- `visual-sensors.md` — sensor catalog, algorithms/crates/licences, budgets, provenance
- `agent-feedback.md` — gap wishlist, critique self-diagnosis, bounded retries, local reports
- `phone-ux.md` — Camera+Chat design, OpenCode research, states, copy, E2E plan
- `desktop-ux.md` — RELAY rail/window, detach, Preferences, diagnostics, goldens
- `installer-platform.md` — suite manifest, 8th binary/models, lifecycle, update/uninstall
- `security-honesty.md` — buffer/security/honesty rules, voice approvals, injection, keys
- `qa-oracle.md` — test strategy, fixtures, property tests, contracts, lab plan, slices
- `field-workflow.md` — scenarios, pointing/deixis, sensor conditions, intern bar, acceptance
- `prior-art-products.md` — 134-source product teardown, 15 ideas / 9 anti-patterns
- `prior-art-field.md` — AEC capture/sketch/voice/glasses practice, honest accuracy
- `prior-art-literature.md` — papers/methods, 15-method shortlist, gaps
