# Phone as visual + audio interface to the Scarpa agent

The phone is not only a camera/mic relay: it is the architect's **handheld companion to the
agent**. It sees (camera), listens (microphone), speaks (speaker) and shows (screen, touch).
Paper stays the design surface; the desktop holds the plan and the agent; the phone is the
remote senses and the remote control/feedback surface. Same local-WiFi pairing, token and TLS as
`relay.md`; no cloud by default.

```
        PHONE (browser page, same WiFi)                 DESKTOP
  ┌──────────────────────────────────────┐   WS /ws/phone   ┌─────────────────────────────┐
  │ Talk · Review · Camera · View tabs   │◀── state JSON ───│ scarpa-relay (bus, pairing)  │
  │ push-to-talk / transcript / cards    │── intent JSON ──▶│   ↕ control API (loopback)   │
  │ camera viewfinder + sensing state    │◀── TTS audio ────│ agent host / UI (scarpas-agent│
  │ Accept · Reject · Edit · cancel      │── mic audio ────▶│ proposals, ASR/TTS, sensor)  │
  └──────────────────────────────────────┘                  └─────────────────────────────┘
```

## Phone UI (mobile-first; load `impeccable`, `mobile-native`, `gestures` skills)

One page, four bottom tabs (44 px touch targets, safe-area insets, no hover-only controls,
landscape/portrait, works one-handed):

1. **Talk** — agent conversation and voice. Status line (`idle` · `listening` · `thinking` ·
   `proposing` · `speaking`), scrollable transcript of user/agent turns, **hold/tap-to-talk**
   button (push-to-talk default; no wake word), typed input fallback, cancel/interrupt button,
   quick actions (e.g. "What's selected?", "Summarise the plan", "Explain last change").
   Listening/speaking indicator is unmistakable; audio never recorded in the UI history.
2. **Review** — the approval surface: pending **proposal cards** (agent name/actor, plain
   summary, affected ids, register delta, before/after ghost thumbnail optional), **Accept**,
   **Reject**, **Edit** (opens Talk/prompt with the proposal context); register chip
   (`FACTS · DERIVED · ESTIMATES · PROPOSED · not claimed`); **Error Inbox** summary (counts by
   severity, expandable rows). Accepted/rejected cards move to a short history.
3. **Camera** — the paper sensor: live viewfinder preview, red/green sensing indicator,
   resolution/fps selector, start/stop, calibration state (`known`/`unclaimed`), last frame
   stats; the existing camera/mic relay controls live here.
4. **View** — later: the plan/drawing feedback surface (aligned overlay on the camera feed
   once paper pose is tracked; proposals ghosted).

Theme: phone system light/dark mapped to Catppuccin light / Tokyonight dark tokens from
`DESIGN.md`; one accent; no decorative motion; 150–200 ms state changes only; accessible labels,
focus, large tap targets; clear disconnected/reconnecting states.

## Protocol — `scarpa.phone/1` over the paired WebSocket

Phone joins as `role=interface` (may simultaneously be camera/mic). Same token/TLS/pairing.
Relay is a **bus**: the desktop agent host/UI publishes state to the relay's local control API
and consumes phone intents; the relay fans state to phones and queues intents for the desktop.

Desktop → phone (JSON text unless noted):
- `state` — full snapshot (versioned; idempotent to apply):
  `{schema:"scarpa.phone/1", seq, plan:{name, sheets:[...], active_space}, agent:{id,name,
  status:"idle|listening|thinking|proposing|speaking"}, transcript:[{id,role:"user|agent|system",
  text, at_seq}], proposals:[{id, agent, summary, affected_ids, register_delta, state:
  "pending|accepted|rejected", created_seq}], register:{facts,derived,estimates,proposed,
  not_claimed:[...]}, errors:{error,warn,info}, camera:{sensing,calibration,device,last_frame_ms},
  tts:{speaking, seq}}` (bounded sizes; long transcripts/proposals trimmed with counts).
- `proposal_update` (single proposal state change), `error`/`ack`, `pong`.
- **TTS audio** binary `SCV1` frames (seq u32, timestamp_us u64, codec u8 0=PCM16 mono 16k /
  1=Opus, sample_rate u32, payload_len u32) — phone queues and plays; `interrupt` clears.

Phone → desktop (JSON text):
- `prompt {text, context?:{selection/proposal_id}}`, `voice_start` / `voice_stop` (mic audio
  frames follow as existing `SCA1` audio frames while active), `interrupt`, `cancel_run`,
  `proposal_accept {id}`, `proposal_reject {id}`, `proposal_edit {id, text?}`,
  `tab {name}`, `camera_start` / `camera_stop`, `ping`.
- Idempotency: proposal actions carry the proposal id; first action wins; a second phone gets
  `ack {ok:false, reason:"already_decided"}`; accept/reject is executed on the **desktop** as
  a human-approved action (`actor` human via phone + proposal id, audit logged), never bypassing
  agent permission policy. Proposals created by an agent are only "pending" until a human
  accepts on desktop or phone.

Relay control API (loopback or token-authenticated, same trust model as `relay.md`):
- `POST /api/interface/state` — desktop publishes the state snapshot (JSON; validated, bounded,
  stored as latest + broadcast to `interface` devices; 409 stale seq allowed/refused typed).
- `GET /api/interface/events?after=<seq>` — desktop long-poll/queue of phone intents/transcript
  events since seq (bounded queue; returns JSON array; or WS `/ws/desktop` later).
- `POST /api/interface/say` — desktop pushes TTS audio chunk(s) for relay to forward as `SCV1`
  to phones (binary/JSON base64 chunk; caps); `DELETE /api/interface/say` or state
  tts.speaking=false stops.
- `GET /api/interface/status` — connected phones, last intent seq, last state seq.

## Audio

- **Input (phone → agent):** push-to-talk streams mic over the existing audio channel while the
  button is held / voice mode is active (WebM/Opus chunks or PCM16 fallback). Desktop local ASR
  (engine TBD by research spike: whisper.cpp bindings / sherpa-onnx / Vosk; no cloud by default,
  opt-in cloud later with explicit policy) turns audio into transcript text; transcript and
  `agent.status: listening→thinking` are published as state. Partial transcripts can update the
  in-progress bubble; final transcript commits the user turn.
- **Output (agent → phone):** desktop local TTS (TBD: Windows SAPI/OneCore, piper-tts, or other
  open model; research spike) synthesises short replies and streams `SCV1` audio frames; phone
  plays via WebAudio/Audio element; `interrupt` (button or phone tap-to-talk) stops playback and
  cancels the run; no audio stored by default.
- **Timestamps/caps:** audio chunks carry seq/timestamp; bounded sizes, buffers, retries; on
  poor WiFi the interface degrades to typed text/transcript while the agent keeps working.

## Security / privacy

- Same pairing/TLS/token as the relay; interface role uses the same authenticated WS; token
  visible in QR (local); device list and revocation in relay; secrets never on the phone page.
- Phone can only **request** intents; the desktop agent/UI enforces permissions and executes
  proposals (with human-phone approval recorded); phone cannot raise agent permissions or read
  arbitrary files; only the published state snapshot and audio go to the phone.
- Camera/mic explicit start/stop with visible indicators; local-only default; no telemetry;
  audio not persisted unless an explicit dev `--out`/log option; text transcripts stored only in
  memory/agent audit as configured on desktop.

## Phases

1. **Relay bridge + phone interface page (this slice):** `/ws/phone` interface role, state/
   intent queue + control API (`state`, `events`, `say`, `status`), embedded phone page with
   Talk/Review/Camera (View placeholder) tabs driven by live state, Accept/Reject/Edit (intent
   queued for desktop), proposal cards, register chip, Error Inbox summary, push-to-talk mic
   streaming indicator, TTS `SCV1` playback queue + interrupt, 4 mobile-first styling with
   `impeccable`/`mobile-native`/`gestures`; loopback/WS tests + mobile-viewport screenshots.
   Desktop agent/UI wiring comes next (agent SDK publishes state, consumes intents).
2. **Wire agent SDK + UI to the bridge:** `scarpa-ui` / `scarpa-agent` publishes state and
   consumes intents; accept on phone executes proposal via desktop approval; TTS text hook
   (system speech stub or real local TTS); transcript live.
3. **Local ASR + TTS research + implementation** (model size/licence/perf; offline first,
   cloud opt-in), push-to-talk voice loop, barge-in, partial transcripts.
4. **View tab:** aligned plan/proposal overlay on camera feed once paper pose tracking exists;
   feedback prints/screenshots; optional native phone app on the same protocol.

## Honest limits for phase 1

Browser page only (no native app yet); real phone on WiFi not yet verified; ASR/TTS engines not
yet chosen/built (phase 1 streams audio and plays received `SCV1` chunks; text prompts work
without voice); View tab is a placeholder until paper pose tracking; no push notifications;
single desktop; phone UI state is snapshot-based (no offline cache).
