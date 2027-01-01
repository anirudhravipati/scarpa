# Speech + agent-context design — voice-first conversation pipeline and speech-anchored agent turns

Role: speech + agent-context engineer. Date: 2027-01-01. Design-only (no product edits).
Scope: interaction model, capture→ASR→turn→TTS pipeline, utterance↔video-moment linkage,
agent context budget/turn model, proposal accept surface on the 2-tab phone UI, "relay just
talks out", failure/fallback, protocol/state additions, phasing, testability, open questions.
Depends on the media/vision memo for the rolling buffer and session-clock origin; this memo
fixes the *speech side* of those contracts and marks every dependency.

Citations are repo paths (+ line numbers where useful). **[measured]** = recorded in repo
reports; **[estimate]** = my engineering estimate, must be measured before claiming.

---

## 0. Decisions at a glance

| Question | Recommendation | Alternative rejected / deferred |
|---|---|---|
| Default talk gesture | **Tap once to talk, tap again to send**, on the Camera tab (large thumb-zone mic control); same control works from Chat. Optional **auto-send after trailing silence** (default 1.5 s, visible countdown) | Ambiguous hold-vs-tap-by-duration (current `index.html:1911-1924`) — a short hold silently becomes tap; hold-to-talk as a setting only |
| Hands-free | **Off by default.** Opt-in "hands-free" beta with desktop VAD segmentation and an explicit armed state that auto-disarms | Always-on listening; wake word (no wake word in v1 — browser tab mic, no bundled wake model, TTS echo would trigger it; native app later) |
| Barge-in | **Explicit tap always wins** (stops local TTS, sends `interrupt`, opens mic — already the page's pattern `index.html:1839-1841`). No acoustic barge-in claim in v1 | Acoustic "stop when I speak" over phone speaker — echo makes it unsafe |
| ASR mode | **Utterance-at-release (batch)** is the shipping path. Partials only as Phase 2, and only under a streaming model | Promising partials on batch models (Parakeet TDT / Qwen3 / Cohere are non-streaming per `docs/paper-loop/speech.md:78-90`) |
| Codec | **PCM16 mono 16 kHz (`SCA1` codec 0) only**, 100–200 ms chunks | WebM/Opus (codec 1) — bridge refuses honestly today (`bridge.rs:2071-2091`); keep refused |
| Utterance time | Relay stamps **session clock** on `voice_start`/`voice_stop`/chunk arrival; phone `Date.now()` timestamps are kept as provenance only | Using phone wall clock for video alignment (skew, index.html:1722) |
| Agent sees video? | **Never pushed.** Agent gets transcript + utterance ref + tool-pulled frames (`frame.request`), capped and audited | Attaching thumbnails each turn; continuous video to a model |
| External LLM pixels | Explicit, per-session consent before first image egress + visible per-turn indicator + audit row; text-only if declined | Silent image upload; local VLM as default (not shipped, still naming-only) |
| TTS | **Sentence-chunk streaming** over `SCV1` PCM16, one epoch per reply; phone acks drain | Whole-reply synthesis then send (today, `bridge.rs:1235-1252`); Opus |
| "Relay just talks out" | Suite host (relay window) owns **one output router**: phone speaker / desktop speaker / both / muted, default "follow the talker" | Always both outputs (double voice, feedback on phone mic) |
| Proposals on phone | **Inline cards in Chat** + pending sheet via badge; voice accept is **two-step** (`accept proposal 2` → host asks → `confirm`) | One-shot voice accept (ASR mis-hear or echo of TTS accepting a plan edit) |
| Agent turns | One **general tool-using conversation loop** (stream, tools, `ask_user`, frames, memory, proposals) for every request; "follow me" is a host-owned **live session** on top, not a separate pipeline (§11) | A follow-me-specific script; free-text-only Q&A; one-shot turns with no history |
| Live / follow-me consent | Triggering utterance grants **standing consent to observe + propose + ask** for that session only; applying edits still needs confirm (default) unless auto-apply is explicitly enabled for non-destructive allowlisted commands | Standing consent to commit edits; per-frame approvals (too noisy) |
| "Look at this here" (deixis) | Word/phrase-timed **deictic anchors** on one session clock; frames pulled at the anchor word ± pre/post-roll; deterministic ranking; ask when ambiguous (§12) | Selecting the frame at utterance end; continuous raw-audio ring; silently substituting a later frame |
| "That's not what I drew" | Structured **critique turn**: agent first states what it actually saw (frames/times, sensor outputs, gaps), runs a bounded diagnosis/retry, or refuses honestly; missing tools become local audited `sensor_request` rows (§13) | Defensive free-text apology; silent re-read with a different frame; claiming it saw what it didn't |

---

## 1. Interaction model — "camera just talks"

**Default state.** Phone home is the Camera tab (live viewfinder). The talk control is a
single large mic button anchored in the camera bottom bar (44 px+, thumb reach); tapping
*anywhere on the viewfinder that is not a control* toggles the same talk state. Chat tab
shows the same control in its compose row so the user never has to switch tabs to speak.

**Tap-to-talk semantics (default).**
1. Tap → if TTS is playing locally or `state.tts.speaking`, immediately stop local playback
   and send `interrupt`; then send `voice_start {mode:"tap"}`. (Reuse today's ordering.)
2. While listening: pulsing mic + elapsed timer; the camera keeps streaming (user keeps
   pointing at paper while talking).
3. Tap again → `voice_stop` → "heard: …" user bubble appears when ASR commits. If
   `speech.auto_send_on_silence` is on (default **on**, 1.5 s trailing silence), the page
   stops the mic itself after speech was detected and silence persists; the cap is the
   existing 60 s (`speech.rs` caps, relay `interface.rs:48-61`).
4. Empty utterance (no speech) is dropped and counted (relay already drops empty utterances,
   `interface.rs:928`); page shows "Nothing heard" for ~1.5 s, no agent turn.

**Hold-to-talk fallback (setting, for noisy sites).** Purely press-and-hold: `voice_start`
on press, `voice_stop` on release, no tap toggle and no duration heuristic. This is the
recommended mode when the principal is on a loud site or wearing gloves; a setting stored in
`scarpa.settings/1` (`voice.talk_mode: "tap" | "hold" | "hands_free"`, default `"tap"`).
Page mic constraints stay `echoCancellation:true, noiseSuppression:true` (best-effort per
browser/device, `index.html:1823`) — do not claim AEC quality.

**Hands-free (opt-in beta, Phase 2).** Explicit arm/unarm control (mic indicator must always
be visible; auto-unarm after 5 min idle or on page hide — `haltLocalCapture` already tears
down on `visibilitychange`/`pagehide`, `index.html:1876-1894`). Desktop segments with VAD
(local, not energy-only: Silero VAD ONNX, MIT, ~1–2 MB [estimate]; **not implemented** — the
only VAD today is the energy gate `dsp::trim_silence`, `docs/research/speech.md:244-247`).
Suggested defaults: 700 ms pre-roll, 900–1200 ms trailing silence commit, 30 s soft-split.
No wake word in v1: a browser page cannot provide reliable always-on wake detection (mobile
browsers suspend tabs; mic indicator stays lit), and wake models would be a new download.

**Echo / own-voice rules (phone speaker is the hard case).**
- *Half-duplex default*: in tap mode, starting to talk always interrupts first, so the phone
  mic is never live while the phone is playing TTS; in hands-free, capture is gated off while
  `tts.speaking` (phone copy) or local playback is active, and re-arms 300 ms after
  `tts_stop`/drain. [estimate: 300 ms tail guard]
- *Host backstop (never trust the page alone)*: the host suppresses any utterance whose
  `started_us` falls inside an active TTS window (`tts started … stopped + 300 ms`) **and**
  that has no explicit `interrupt`/`voice_start` intent before it: drop, audit
  `voice_while_speaking`, no ASR, state row "Ignored speech while the reply was playing".
  This trades rare false drops for never executing an echoed "accept proposal".
- Acoustic barge-in is explicitly **not claimed**; the honest interruption is the tap.

---

## 2. Audio pipeline: capture → relay → desktop ASR

**What exists (verify).** Page captures PCM16 mono 16 kHz (`index.html:1752-1789`; 4096-frame
ScriptProcessor, downsample if context rate ≠ 16 kHz), sends `SCA1` frames with phone
wall-clock `timestamp_us`, opens with `voice_start`, closes with `voice_stop`. Relay opens a
per-device utterance, caps 60 s / 2 MiB, keeps a ring of 8 utterances / 16 MiB, assigns the
utterance id at finalize (`loop/relay/src/interface.rs:48-61, 844-965`). Bridge polls
`GET /api/interface/audio?after=` (100 ms default poll), decodes base64 PCM, one ASR worker
with queue 4 (`bridge.rs:53, 1062-1108, 2055-2166`), `TranscribeCppAsr` spawns
`transcribe-cli` per call against a private transient WAV (`speech.rs:218-251`,
`docs/research/speech.md:164-215`), deterministic cleanup, user transcript, turn, then TTS
of the complete reply.

**Gaps this design closes.**
1. Audio is only referenced by relay utterance id; nothing ties it to a clock the video
   layer shares. The relay's `SCF1`/`SCA1` `timestamp_us` are phone `Date.now()*1000`
   (`index.html:1722, 2292`) — not a common clock.
2. `voice_start`/`voice_stop` are intents in the same seq stream as `prompt`; fine, but the
   utterance envelope has no device mode, no received-time bounds, no speech/silence stats.
3. Per-call subprocess spawn + model load sits in the critical latency path; the 0.6B-class
   catalog models (731 MB–1.56 GB) are much heavier than the measured `moonshine-tiny`
   (35 MB, 0.32–0.52 s for 11.0 s audio, model load 33–38 ms [measured, `docs/research/speech.md:204-215`]).
4. **Out-of-box gap:** the installer ships `scarpa-speech` but not `transcribe-cli`
   (`SHIPPED_BINS` in `tools/xtask/src/main.rs`); real ASR needs `SCARPA_TRANSCRIBE_BIN` or a
   binary in the models dir (`bridge.rs` `resolve_real_asr_setup`, `speech.rs:177-202`).
   A "whole suite" install that cannot transcribe is not voice-first. The installer/platform
   memo must ship a pinned, SHA-verified `transcribe-cli` per platform (MIT, ~3.7 MB Windows
   build [measured, `docs/research/speech.md:156`]) **or** the speech crate adopts the
   official transcribe.cpp Rust FFI binding (`docs/research/speech.md:224-230`) so no second
   process is needed. Recommendation: ship the pinned CLI now; FFI as the latency fix later.

**Streaming vs utterance-at-release.** Ship batch. The streaming models in the catalog
(`parakeet-unified-en-0.6b`, `nemotron-3.5-asr-streaming-0.6b`) plus `transcribe-cli
--stream-chunk-ms` (`docs/research/speech.md:159-162`) make partials *possible*, but nothing
in `loop/speech` wires streaming today (`docs/research/speech.md:228-230`). Partials change
the UX contract (committed vs provisional transcript, what the agent may act on), so they are
Phase 2 under a `speech.streaming` capability flag; never promise live text with a batch
model.

**Latency budget, 5 s tap utterance, end-of-speech → first reply audio** (all [estimate]
except the marked measured pieces):

| Stage | Today | Proposed |
|---|---|---|
| Phone chunks → relay over local WiFi | 30–80 ms | same (AudioWorklet, 100 ms chunks) |
| Relay finalize + host poll | ≤100 ms (`--poll-ms 100`) | event push or 50 ms poll: ≤50 ms |
| ASR: engine spawn + model load | moonshine 33–38 ms load [measured]; 0.6B-class **unmeasured** (guess 200–800 ms) | warm worker (long-lived process/FFI): load once |
| ASR inference 5 s audio | moonshine-tiny ~0.15–0.25 s [derived from measured 0.32–0.52 s/11 s]; 0.6B-class guess 0.3–1.0 s [estimate] | same |
| Agent turn (text) | provider round-trip, unmeasured | streaming deltas |
| TTS first sentence | whole reply synthesized first (measured 73–80 ms for short sentences release [measured, `docs/research/speech.md:360-375`]; TTFB not measured) | synth chunk 1 only → 100–300 ms [estimate] |
| Chunking + relay `say` + phone queue | ~50–150 ms | same |

Targets to *measure*, not claim: batch tap-to-first-audio ≤ 2.5 s p50 / ≤ 4 s p95 with a
warm 0.6B model; warm ASR adds ≤ 1.0 s for a 5 s utterance. If the numbers miss, the fix is
the warm worker/FFI and streaming models — not silently swapping to a weaker model.

**Protocol evolution (additive).**
- Intents: `voice_start {mode:"tap"|"hold"|"hands_free", at_ms?}` — relay reserves
  `utterance_id` here (today it is assigned at finalize) and records `started_us` in session
  clock; `voice_stop {utterance_id?}` records `ended_us`. Keep accepting the old field-less
  form for compatibility.
- Utterance envelope: publish `scarpa.phone.audio/2` alongside `/1`:
  `{schema, session_id, id, device, device_id, codec:0, sample_rate:16000, duration_ms,
  started_us, ended_us, commit_us, audio_start_us, audio_end_us, mode, speech_ms, pcm16_base64}`.
  `*_us` are **session clock** (relay monotonic µs since session start, anchored once to UTC);
  `audio_start_us = started_us + (first_chunk_received_us − started_us − buffered_audio_ms)`
  is an estimate and labelled as such — the phone's own `Date.now()` first/last chunk stamps
  may be carried as `device_start_ms` provenance only. The media/vision memo owns the clock
  origin and the frame index; this memo requires only that one clock exists and every
  utterance carries its range in it.
- Media/ASR stats carried honestly: `trimmed_ms` (energy-trim leading/trailing silence,
  existing `trim_silence`), `speech_ms` (energy-VAD active), `language` from the transcript
  (may be `null` — transcribe.cpp auto does not report it, `docs/research/speech.md:194-196`).
- VAD/trim stays server-side deterministic; the page does not decide what is speech except
  for the optional silence auto-stop. `speech_ms` tiny → host shows "very short utterance"
  rather than guessing.

**Language/model selection & honest missing-model behaviour.** From `scarpa.settings/1`
`speech.{model_id, language, cleanup_style, vocabulary_note}` (existing, `loop/bridge/src/settings.rs:15-49`);
model resolution as today (`resolve_model` / active model / `SCARPA_TRANSCRIBE_MODEL`);
no silent fallback. Publish a `speech` block in state so the phone can be honest **before**
the user talks: `speech:{asr:{available, model_id, streaming, language}, tts:{available,
engine, voice_id, enabled}, reason?}`. If `asr.available=false`: the mic control is visibly
disabled with "Voice setup needed — Preferences" (one tap opens Chat with a one-line
explanation); a typed Error Inbox row is added once per session, not per tap. Same for TTS
(agent replies still arrive as text; the reply bubble carries "voice unavailable"). Cleanup
unchanged: deterministic styles, raw retained in memory/audit, numbers/units never rewritten
(`docs/research/speech.md:494-572`); the **agent receives the cleaned text** plus a note that
it came from speech.

---

## 3. Utterance ↔ video-moment linkage contract

**Principle.** What is said selects the frames; the agent pulls, never receives a stream.
The media/vision layer owns the rolling buffer and frame index; the speech layer owns turn
identity and text. Both meet at the session clock and the **utterance ref**.

**Turn record (host, per user turn).** `{turn_id, source:"voice"|"text"|"proposal_edit",
utterance?: {id, started_us, ended_us, commit_us, device, mode}, text_cleaned,
text_raw_chars (raw only in audit), markers:[marker_ref]}`. Transcript entries in state
gain optional `ref` and `attachments` (`transcript[]` today is `{id, role, text, at_seq}`,
`loop/bridge/src/state.rs:97-104`).

**Explicit markers.** Camera bar "Mark" button (works while listening and idle) sends
`marker {t_us?}`; the relay stamps `session_us` and forwards as a timeline marker
`{id, kind:"marker", t_us, device, utterance_id?}`. Voice phrases like "mark this" /
"mark the corner" are recognised *after* cleanup in the host command parser (deterministic
phrase match, on the cleaned transcript) and create a marker at utterance midpoint, never
mid-listen. Markers are metadata only (no audio, no new frame capture by themselves).

**Selection window.** For utterance `u`, the candidate moment is
`[started_us − 1000 ms, ended_us + 500 ms]` plus ±2 s for "before/after" asks. The vision
layer decides keyframes/frames available in that window (buffer eviction applies).

**Agent tool calls (new, spec-gated tools — agent spec `tools.moments: true` style, disabled
for read=false agents).**
- `utterance_get {turn_id | utterance_id}` → cleaned text, range, markers, attached obs ids.
- `frame_request {utterance_id?, at:"start"|"mid"|"end"|"before_1s"|"after_1s"|"at_us",
  count≤4}` → host resolves against the timeline; returns `{ok, observation_id, t_us,
  frame_ref, width, height, source:"buffer"|"marker"}`, or typed refusal
  `FrameNotBuffered` ("that moment is no longer in the rolling buffer; not claimed").
  The image is included to the model only if vision egress is permitted (§4); otherwise the
  tool returns metadata + a deterministic sensor caption route.
- `sensor_image` (exists, `loop/agent/src/tools.rs:259`) is the *measurement* path: frames
  the agent wants measured are routed here and all numbers come from `scarpa-sense`, not
  from a VLM. `frame_request` is for naming/what-is-on-the-paper evidence only.

**Observations in conversation.** Each frame request yields a stable `obs_id` (e.g. `o-12`)
shown as a non-spoken attachment chip on the agent turn ("frame @ 12:31.4 · o-12", with the
thumbnail on tap). The model context later refers to `o-12`; the host attaches pixels again
only if the provider needs them and egress is allowed, else the cached caption/summary
(`obs_id → {t_us, frame_sha256, caption, source:"sensor"|"vlm", model_id}`).

**Proposals/drawings flow back.** Unchanged: agent preview → `Proposal` (PROPOSED) →
card in Chat; accept executes via the host with actor `agent:<id>` + approver (existing
`bridge.rs:1692+`); the preview's ghost thumbnail, if any, is produced by the kernel/SVG
render, not by a VLM, and is referenced by `proposal_id`.

---

## 4. Agent context budget and turn model

**What exists.** Each bridge turn is a fresh `AgentSession::run_streaming` with a fresh
message list (system + prompt + bounded structured context ≤16 KiB,
`loop/agent/src/context.rs:18-19, 251-407, 410-444`), provider `complete()` is **non-streaming**
and supports text/tool-call/tool-result messages only — no image content
(`loop/agent/src/provider.rs:3, 49-131, 385-430`). Mock provider is the offline default.

**Conversation layer (host-owned; the agent runtime stays stateless per turn).**
- Host keeps a bounded conversation: last 8 turns or ~6 KiB of text, whichever is smaller,
  rendered into the prompt as "recent conversation (speech-derived; may contain recognition
  errors)". Raw audio is never part of it. Tool calls/results inside a turn keep the
  runtime's own loop; only final texts and compact tool summaries persist.
- Per-turn context = structured plan/report context (existing builder, unchanged rules) +
  conversation window + current utterance ref + pending proposals + `observations` index
  (ids, t_us, one-line caption — no pixels) + egress policy.
- **Streaming assistant text**: add `ChatMessage`/provider streaming (SSE deltas across
  the provider harness — OpenRouter/Anthropic/Fireworks/Vercel AI Gateway/OpenAI-compatible
  profiles live in the provider memo, §11.1; `MockProvider` scripted deltas). Events become `TextDelta`
  alongside `Text`. Host publishes `assistant:{turn_id, text_partial (≤2000 chars),
  streaming:true}` in state so Chat renders words as they arrive and TTS can start on the
  first complete sentence. Non-streaming providers keep today's whole-reply path.
- **When pixels attach**: only on `frame_request`; max 2 images per request, 4 per turn,
  one observation per `(frame_sha256, question)` cached for the session. Default model gets
  zero images.
- **Pixels leaving the machine — explicit.** If the configured provider is remote
  (`OpenAiCompatibleProvider` host not loopback) and a `frame_request` would attach an image:
  1. first time in a session, host publishes a consent row
     `agent.image_egress_request {provider_host, images:1, frame_ref}`; only a human
     Accept on desktop/phone arms egress for that session (or "always for this agent" in
     desktop Preferences);
  2. while armed, each turn's state shows `agent.egress:{images_sent, provider_host}` and the
     Chat turn chip reads "1 frame sent to <host>"; audit gets
     `frame_egress {obs_id, frame_sha256, provider_host, bytes}`;
  3. if declined/offline/unarmed: `frame_request` returns the image-free result plus
     "image not sent (egress not permitted)" — the agent may still use deterministic sensor
     outputs (text) or say it cannot see the moment. Never claim it saw the frame.
  Audio never goes to the LLM provider — only transcripts (and only the text that is in the
  conversation/context). State this in the consent row too.
- **Local VLM**: not shipped in this suite round; if ever added it runs under the same
  `frame_request`/caption path and is still naming-only (never coordinates/dimensions —
  `docs/paper-loop/README.md:16-22`).

---

## 5. Proposals on the 2-tab phone UI (protocol/agent side)

- **Inline cards in Chat**: a pending proposal renders as a card under the agent turn that
  produced it (agent name, plain summary, affected ids, register delta chip, voice summary
  text, Accept / Reject / Edit). A pending badge on the Chat tab opens a bottom sheet listing
  all pending proposals; the Camera tab shows a small "N proposals" chip that opens the same
  sheet. No Review tab. History after decision stays as compact inline rows.
- **Spoken proposal summary**: the agent turn that creates proposals ends with a deterministic
  voice line built from the proposal cards (not written by the LLM): e.g. "Proposal 2: add
  three lines on layer walls. Proposed, not applied. Say accept proposal two." Numbering is
  the card's stable index in the pending list; never spoken for more than 2 proposals (say
  "3 more proposals are in chat"). `ProposalCard` gains `voice_summary` (≤160 chars) and
  `index`.
- **Two-step voice confirmation** (safety; deterministic, not LLM): a pending-decision parser
  in the host matches cleaned transcripts for `(accept|reject|confirm|cancel) (proposal)
  <n|this>` and `confirm`. Flow:
  1. "accept proposal two" → host does **not** accept. It publishes
     `confirm:{id, proposal_id, question, expires_us: now+20s}` and TTS asks "Apply proposal
     2 — add three lines on layer walls? Say confirm or tap Accept." No other utterance
     between request and answer except an exact `confirm`/`cancel` is treated as the answer
     (anything else cancels the confirmation). Ambiguous number/name → ask again or show the
     sheet; never guess.
  2. "confirm" → host sends the decision internally with
     `via:"voice", confirmation_id, utterance_id`; accept executes exactly as today with
     approver + audit (`proposal_accept` audit fields gain `via`, `utterance_id`,
     `confirmation_id`). "cancel"/timeout → no change, card stays pending.
  Tap Accept remains one step (`proposal_accept {id}` intent; first action wins, duplicates
  ignored — existing `bridge.rs:1738-1756`). Utterances inside a TTS window are suppressed
  (§1) so the host's own "say confirm" can never be the confirmation. Destructive/delete
  proposals (if ever allowed by the agent spec) require a tap, not voice.
- **Error Inbox without a tab**: count chip in Chat header + sheet. When a turn produced
  error/warn rows, the voice line appends the first error/warn in one sentence ("One
  warning: speech model is not installed."); never read stack messages or raw errors.

---

## 6. TTS output — "relay just talks out"

**What exists.** Host synthesizes the whole reply (`synthesize_reply`, `speech.rs:365-423`),
chunks 16 kHz PCM into 200 ms `SCV1` frames (PCM16 only) and posts them to the relay
`POST /api/interface/say`; relay numbers frames, opens a TTS **epoch** on first chunk,
emits `tts_begin {epoch}` / `tts_stop {epoch, reason}`, forwards only the active epoch, and
phones drop frames while the gate is closed (`loop/relay/src/interface.rs:1525-1640`,
`index.html:1535-1680`). Host holds `tts.speaking` for audio duration + 150 ms
(`bridge.rs:1389-1394`). Phone plays PCM16 via sequential WebAudio buffer sources; Opus
(codec 1) is honestly refused (`index.html:1625-1628`). **No desktop audio output exists**
(relay has no audio dependency; `loop/relay/Cargo.toml`).

**Design.**
- **Sentence streaming**: split reply text with `tts_prep` sentence chunking; synthesize
  sentence 1 → open epoch → send frames; while it plays, synthesize sentence 2 → append to
  the *same* epoch (`tts_begin` carries `{epoch, turn_id, reply_id}`); stop means
  `DELETE /api/interface/say` + `tts.speaking=false` (gate closes, in-flight frames
  discarded). Cap spoken text (existing 2000 chars / 65 s reply cap); strip markdown/code/URLs
  — never read code aloud (`docs/research/speech.md:574-628`).
- **Playback truth**: phone sends `tts_played {epoch}` when its queue drains and each
  `AudioBufferSource` is scheduled gaplessly (track `nextStart = max(now, nextStart)`).
  Host sets `tts.speaking=false` on `tts_played` or on `duration + 400 ms` timeout
  (fallback), whichever first; state `tts:{speaking, seq, epoch, turn_id, route}`. This
  fixes the current estimate drifting from real playback.
- **One output router in the suite host** (the relay window inside Scarpa, or detached
  relay window): routes = `off (muted)`, `phone` (all interface phones currently paired), or
  `desktop` (host plays the same PCM through the OS output device — new, bounded queue,
  same reply cap), or `both` (explicit only). **Default = follow the talker**: last
  utterance's device family — phone-talked → phone speaker only; desktop mic/text → desktop
  speaker. The relay window shows a speaker toggle + "Speaking on phone / desktop / muted".
  Phone status line mirrors it ("Reply playing on desktop"). Mute is a human control:
  muted still delivers text, state row says "voice muted".
- **Interrupt**: any paired phone's `interrupt`/tap stops TTS on every route and cancels the
  run (existing epoch/stop semantics); accept/decisions are per proposal.
- **Opus**: stay PCM16; 32 kB/s on LAN is negligible; codec 1 remains reserved and refused.
- **Short spoken summaries**: proposal line (§5), error line (§5), and at most one short
  "PROPOSED, not applied" reminder when a proposal is spoken. No verbose plan readouts.

---

## 7. Failure and fallback

| Condition | Behaviour | Typed row / state |
|---|---|---|
| No ASR model / `transcribe-cli` missing | Mic disabled with "Voice setup needed"; text chat works; no mock fallback in real mode | Error Inbox `SpeechUnavailable` once; `speech.asr.available=false` |
| ASR error / timeout / cancelled | Audio dropped (never stored); system line "Voice message not transcribed"; user retries | `SpeechFailed` (warn/error) |
| Empty transcript / very short | "Nothing heard"; no turn; counted | relay already counts drops; info row |
| Low confidence | **No confidence exists** in `Transcript {text, language, duration_ms}` — do not invent one. Mitigation: transcript shown as an editable user bubble ("Edit & resend"); optional `speech.confirm_transcript` setting for guests/noisy sites | — |
| TTS unavailable / synthesis fails | Reply stays in Chat text; phone shows "voice unavailable" on the bubble | `TtsUnavailable`; `speech.tts.available=false` |
| Relay offline mid-utterance | Page stops capture (`haltLocalCapture`); utterance in flight is lost at the relay — page returns to idle without pretending it was sent; "Not sent — reconnecting" | `RelayUnavailable` (existing) |
| No agent configured | Host answers in text/voice "No agent is configured for this plan." | `AgentUnavailable` row |
| Long silence / mic left on | 60 s cap; auto-send only after speech detected; hands-free auto-disarms after 5 min | info row on cap |
| Two phones | One active talker = device of latest `voice_start` (others see "Listening on <device>"); TTS routed to talker by default; interrupt allowed from any paired phone; first proposal decision wins (existing) | — |
| Echo while TTS plays | Suppressed before ASR; no turn | audit `voice_while_speaking`; info row |
| Frame evicted / egress refused | `frame_request` typed refusal; agent told it cannot see the moment | `FrameNotBuffered`, `ImageEgressRefused` |
| Confirmation expired / ambiguous | No change; card stays pending; TTS asks again or points to the sheet | `ConfirmationExpired` |
| Privacy | Audio never persisted (documented transient temp-WAV exception in `speech.rs`); transcript audit only with `--audit-transcripts`; state transcript bounded; images only with consent | — |

---

## 8. Phasing

- **P0 — voice-first MVP (suite host owns bridge):** tap-to-talk on Camera + Chat; relay
  session-clock utterance envelope (`scarpa.phone.audio/2`); `speech` availability block in
  state + honest disabled mic; warm ASR worker or shipped pinned `transcribe-cli`;
  sentence-streamed TTS over one epoch with PCM16; inline proposal cards + pending sheet;
  two-step voice confirm; typed failure rows; 2-tab page wired to live state.
- **P1 — linkage + routing:** `marker` intent; `utterance_get` / `frame_request` tools
  against the media buffer (depends on the vision memo's frame index); observation chips +
  caption cache; image egress consent + audit; desktop speaker route in the relay window
  and output router; playback-drain ack; hold-to-talk setting; confirm-transcript setting.
- **P2 — fluency:** streaming ASR partials under streaming models (long-lived worker/FFI);
  hands-free VAD segmentation + auto-disarm; local caption model evaluation (optional);
  low-confidence confirmation if engine provides a score; wake word only if a native phone
  app is ever built.

## 9. Testability (offline, deterministic, no real phone/model)

- Existing `MockAsr`/`MockTts` (`loop/speech/src/mock.rs`) and the real-relay +
  mock-agent/mock-speech bridge test pattern (`docs/research/phase2-bridge-build.md`) carry
  over. Extend `MockAsr` to echo the utterance id/text; scenario fixtures script the
  partial/whole reply.
- Inject a fake session clock in tests; assert utterance ranges are monotonic and that
  `frame_request {utterance_id, at:"mid"}` resolves to the injected frame index. Pure
  functions: selection window (`−1 s…+0.5 s`), `voice_while_speaking` suppression,
  confirmation state machine (expire, ambiguous, echo), TTS epoch stop gate (no frame
  accepted after stop), utterance caps.
- Fake `transcribe-cli` script tests for missing binary/model vs real run; egress consent
  tests assert no image payload leaves when denied (loopback stub server records requests).
- Property tests: utterance buffer bounds; cleanup never changes numbers/units (exists);
  confirmation can apply at most once; every accepted voice decision has a prior
  confirmation tied to the same proposal id and a non-suppressed utterance.
- Must be measured before claims: warm ASR latency + accuracy per catalog model on target
  hardware; TTS TTFB per sentence; phone→desktop→phone round trip on real WiFi; echo
  leakage with phone speaker at volume; end-of-speech→first-audio p50/p95; ASR behavior in
  site noise.

## 10. Open questions for the principal

1. **Auto-send on trailing silence** (default on) vs explicit second tap — silence cut-off
   risk for slow speakers vs "just talk" feel?
2. **Voice accept** of proposals: is the two-step confirmation acceptable friction, or
   should accepts be tap-only (voice only picks/rejects)? Destructive proposals tap-only?
3. **Default TTS output** when the phone is the talker: phone speaker only ("follow the
   talker") or also the relay window speaker?
4. **ASR engine shipping**: bundle the pinned `transcribe-cli` per platform in the suite
   installer (few MB each, MIT) vs adopt the in-process FFI binding now?
5. **External LLM images**: allow any `frame_request` image to a user-configured remote
   provider with per-session consent, or keep images local-only until a consent UX is
   designed?
6. **Hands-free** priority: ship in this round's P2 or keep tap/hold only until a native app?
7. **Live-session apply policy**: keep every follow-me/live increment as PROPOSED needing
   confirm, or allow "auto-apply while following" for small additive allowlisted commands
   (never move/delete) after an explicit voice confirm?
8. **Answer capture during live sessions**: explicit tap-to-answer (safe, recommended) or
   hands-free answer with echo gating for question replies?
9. **Unanswered question lifetime**: after how long does a parked question become an
   unanswered card in Chat and let the live session continue with "not claimed"? (suggest 30 s)

---

## 11. Addendum — general tool-using agent turns, clarifying Q&A, and follow-me as a stress case

Per the principal's addendum (`_addendum-agent-follow-me.md`): the agent must handle anything
an architecture intern could be asked — questions about the plan, checks, edits, options,
explanations, clarifications, memory across turns — over voice or chat, while the architect
keeps drawing. "Scarpa, follow me — make this plan in the app as I keep going" is the
**stress case** (long-running, real-time, incremental, question-rich), not a fixed script.
No follow-me-specific pipeline or phrase list in the kernel; it is one session goal on the
same general loop.

### 11.1 Architecture (speech/agent-context view)

- **Agent host inside Scarpa** = the bridge logic promoted into the suite host (§8 P0):
  owns `conversation` (turns, summaries, memory), `turn_scheduler`, `Question` records,
  `live_session`, confirmation state and the provider harness. The agent runtime
  (`loop/agent`) stays the stateless-per-invocation tool executor: bounded structured
  context, tool calls through permissions/proposals/audit, mock provider for offline tests.
- **Provider harness** is a `loop/agent` extension behind the existing `ModelProvider` trait
  (provider profiles/auth/discovery are designed in the provider/protocol memos; the speech
  side needs the contract): the host asks the harness for a `ProviderCaps {streaming, tools,
  vision, context_tokens, model_id, provider_host}` record. From it the host decides:
  streaming deltas → `assistant.partial` + sentence-streamed TTS (§6); no streaming → wait
  for whole reply; `tools:false` → honest refusal ("This model can't use Scarpa's tools;
  pick a tool-capable model in Preferences"), never a chat-only agent that pretends to edit;
  `vision:false` → `frame_request` returns deterministic sensor text or "this model can't
  see frames". Token usage per turn is reported for live-session budgets.
- **Everything the phone and relay window see is published state** (`scarpa.phone/1`
  additive fields below); the phone never calls a provider, never holds a key. Secrets live
  in env/OS keychain only (never in settings, state, phone page, audit, or logs).
- **One entry point**: `host.run_turn(TurnInput {source: voice|text|answer|live_tick,
  text_cleaned?, utterance?, question_answer?, live_session?, attachments?})`. Every request
  type — "what's the area of that room?", "check the north wall against the notes", "make
  three options for the stair", "why is proposal 4 like that?", scale clarification, follow
  me — runs this loop: model stream → tool calls (commands preview, queries `report` /
  `export-json`, sensors, `frame_request`, `utterance_get`, `ask_user`, `memory_note`) →
  results → continue until final text/proposals/question/budget stop. Streaming events reach
  the host as `TextDelta`, `ToolCall`, `ToolResult`, `Preview`, `Proposal`, `Question`,
  `Error`, `Done`; only text deltas and a compact tool trace go to the phone.

### 11.2 Clarifying questions: `ask_user` and Q&A turn-taking

Today an agent turn cannot ask and wait (`AgentSession::run` always ends `Done`). Add:

- **Tool `ask_user {questions:[{id, text, kind:"text"|"choice"|"number"|"scale"|
  "material"|"confirm", options?:[…], why, blocking?:bool}], max 2}`**. Calling it parks
  the turn: the runtime returns `stop_reason:"awaiting_user"` with the serialized
  provider messages + budget snapshot; the host publishes `Question` records and keeps the
  parked turn resumable (`run_turn` with `answers` appended as tool-result/user content).
  Question text must be speakable (≤140 chars, one question at a time to the voice user;
  a second question waits until the first is answered/skipped). `why` explains what it
  blocks ("needed to scale the paper measurements; without it, no dimensions are claimed").
- **Voice-first answer attribution (host, deterministic):** if exactly one open question,
  the next voice/typed utterance is its answer (`answer {question_id, text, utterance_id,
  choice_index?}`); options get a deterministic matcher ("yes/no", "the first one",
  "plywood", "1:50", "one to fifty") that *adds* `choice_index` but always keeps raw text
  for the agent to interpret. If the utterance is plainly a new request (question still
  open), handle the request and leave the question parked — the agent may be re-asked only
  once ("Still need the scale for dimensions"); no nagging.
- **Known-unknowns policy (system prompt + tools):** ask rather than invent for scale
  (paper calibration `unclaimed` until the architect declares it or the sensor calibrates —
  a declared "1:50" is recorded as `architect_declared` with utterance provenance, never
  as measured), material/spec not in the plan, annotation/dimension/tag conventions,
  sheet/space ambiguity, and anything the kernel can't represent. The agent host writes
  answers into **session memory** only as `architect_confirmed {key, value, utterance_id,
  turn_id}` (e.g. declared scale, material, unit convention) — model guesses never enter
  memory; the plan file is only changed through proposals/commands.
- **Question lifecycle:** `open → answered | skipped | expired`. Expiry (30 s for the voice
  prompt) moves the question into Chat as an answerable card; the parked turn resumes with
  `"not answered"` and the agent must proceed with **not claimed / no assumption** or stop
  honestly ("I can't place dimensions without the scale"). Any typed/voice answer later
  resumes it. State: `questions:[{id, turn_id, live_session_id?, text, kind, options,
  why, state, asked_us, expires_us}]`; phone answers via `answer {question_id, text |
  choice_index}` chips or normal voice; Talk control shows an "Answer" state while a
  question is being asked (no auto-opened mic — the architect taps to answer; §1).
- **Question cards in Chat**: inline under the agent turn, option chips + text field +
  Skip; the spoken question goes through TTS once, never repeated unless asked ("say that
  again").

### 11.3 Live session state machine ("follow me" as stress case)

A **live session** is generic host state for any long-running goal ("follow me and make
this plan", "keep checking my walls as I draw", "keep reading this sheet"). The agent opens
it with a tool `live_begin {goal, label}` (the triggering utterance is the consent record;
the host never pattern-matches specific phrases itself), and any tool/command works inside
it.

```
idle ──live_begin (user utterance)──▶ observing ──tick / settled drawing change──▶ turn running
                                         │                                             │
                                         │◀──── proposals / silent ────────────────────┤
                                         ├──ask_user──▶ querying (live ticks paused) ──┤ answer ──▶ parked turn resumes
                                         ├──user speech / interrupt (always preempts) ──▶ normal turn, then resume
                                         ├──live_pause / idle 10 min / page hidden ──▶ paused
                                         └──live_end / "stop following" / disconnect ─▶ ended (audit + summary)
```

- **Standing consent vs proposal confirmation.** The opening utterance authorises, for
  this session only: camera sensing while armed (already visible), pulling frames,
  incremental **PROPOSED** output, questions and short spoken replies. It does **not**
  authorise commits. Default: every increment is a pending proposal → inline card → tap
  or two-step voice confirm (§5). Optional policy (`agent.commit:"auto"` +
  `commit_command_allow` + architect toggles "auto-apply while following" with an explicit
  voice confirm): small additive allowlisted commands may be applied during the session;
  move/delete/overwrite/accept-like commands never. Consent is shown as a chip every
  moment ("Following · 4 proposals · Pause · End"), is scoped to the plan/space, expires on
  End/idle/pause/disconnect, and is audited (`live_consent {granted|revoked, goal,
  utterance_id, scope}`). `live_end` or "stop" ends it; proposals remain pending and
  undoable/decidable afterwards.
- **Turn cadence while the architect keeps drawing.** No agent turn per frame. The
  vision layer emits settled change events (e.g. stroke stable ~600 ms [estimate]); the
  host coalesces: at most one live turn every 2.5–4 s [estimate], only while sensing is
  live, one live turn in flight, user speech always preempts (cancel live turn + TTS, run
  the user turn, resume after + debounce). Each live turn receives: plan context, the last
  observation set (few keyframes + deterministic sensed outputs with provenance), recent
  conversation, open questions, live goal. The agent may emit proposals, ask a question
  (pauses live ticks until answered/expired — no piling up questions), or **stay silent**
  (tool `no_action` or empty text: no TTS, no Chat bubble, audit only). Voice during live:
  questions + at most one short line when proposals are created ("Proposal 4: three lines
  added as proposed."), rate-capped to ≤1 spoken line per ~10 s [estimate]; no narration
  of every increment. Token/cost budget per live session with typed stop
  (`BudgetExceeded`) and pause on provider 429 (state "Following paused — provider rate
  limit"; resume button/voice).
- **Corrections, rejections, undo.** "No, that wall is 240" / "reject proposal 5" /
  "undo that" are normal turns with the live session + pending proposals + recent accepted
  proposal stack in context. Reject/accept by number uses the same two-step voice flow
  (§5; numbering = card index). Undo of an accepted proposal is offered only when the
  kernel/proposal store can revert it: host checks the current plan hash equals the
  accepted proposal's `after_sha256`; if yes → a revert goes through the normal
  confirm path (voice two-step) with actor/approver audit; if the plan changed since or
  the command is not reversible → typed refusal `UndoUnavailable` ("proposal 3 was applied
  on an older plan state; not undone") and the agent offers a correction proposal instead.
  A live session never edits accepted geometry silently; every correction is a new
  proposal.
- **Honest capability refusals.** The system prompt includes a capability summary
  generated from the command catalog + available sensors + provider caps (not prose the
  model can invent). Requests beyond Scarpa (freehand handwriting OCR not supported,
  material inference from a photo is not a measurement, 3D/BIM, DWG export while
  deferred, a command absent from the catalog, reading text the sensor can't read) get a
  plain spoken refusal: "Scarpa can't do that yet — I can […]" + typed Error Inbox row
  `CapabilityUnsupported` (warn) + no fabricated geometry. Unknown tool calls are typed
  errors to the model. In follow-me, paper reading is bounded by what the deterministic
  sensor/trace actually returns; unread/invalid regions are stated ("three marks not
  resolved"), never guessed. Calibration `unclaimed` means no claimed dimensions, only
  proposed shapes with that label.

### 11.4 Protocol additions for this section

- State: `questions[]` (above), `live:{id, active, state, goal_label, consent:{standing,
  scope:"propose_only"|"auto_apply_additive", granted_utterance_id}, pending_proposals,
  last_live_turn_us, paused_reason?}`, `assistant:{turn_id, text_partial, streaming}`,
  `agent.egress` (§4), and `speech` (§2).
- Intents: `answer {question_id?, text?, choice_index?}`, `live_pause`, `live_resume`,
  `live_end`, `undo_last {proposal_id?}` (existing `proposal_accept/reject/edit`,
  `interrupt`, `cancel_run`, `voice_*` unchanged); agent tools `ask_user`, `live_begin`,
  `live_end`, `no_action`, `memory_note`, `frame_request`, `utterance_get` (plus existing
  command/query/sensor tools).
- Audit: `question_asked`, `question_answered|expired|skipped`, `live_consent`,
  `live_turn {turn_id, outcome, tokens}`, `live_paused`/`live_ended`, `undo_result`,
  `capability_refused`; transcripts included only with `--audit-transcripts`.

### 11.5 Tests and what to measure for this section

Mock/scripted provider scenarios: intern-style question → `report` tool → spoken answer;
edit request → preview → proposal → two-step voice accept / reject / ambiguous number;
missing scale → `ask_user` park → spoken "one to fifty" answer → resume → declared
calibration provenance, dimensions still "not claimed" until calibrated; non-answer
utterance while question open; expiry → card; follow-me live session with scripted ticks →
silent turns produce no TTS, proposal turn speaks one line, user speech preempts, question
pauses ticks, End revokes consent; provider caps `tools:false`/`vision:false`/no-streaming
fallbacks; capability refusal with no command issued; undo allowed vs `UndoUnavailable`;
no secrets in state/audit (grep test). All offline with loopback fake provider; no real
phone or cloud. Measure: live-turn latency p50/p95 per provider/model [estimate target ≤3 s
for small text models], token/cost per live minute, question-answer round-trip
(end-of-answer → resumed proposal), false-question rate / annoyance in a scripted field
walkthrough, and ASR accuracy of short numeric/material answers in site noise.

---

## 12. Addendum 3 — A/V sync and deictic frame selection ("look at this here")

Per `_addendum-av-sync.md`: the words that point ("look at this here", "that corner",
"right there", "this wall") are spoken at a specific moment while the architect points or
pencils; the frames at/around that spoken moment are the referent. This applies to the
general agent loop (§11), follow-me included. It needs word-level time on the same session
clock as frames, deterministic frame selection around the deictic anchor, and a way for the
agent to pull those frames with honest provenance. The media/vision memo owns the frame
index, capture-clock offset/drift estimation, ranking implementation and pins; this memo
fixes the speech side and the contract between them. **No continuous raw-audio ring**:
audio lives only in the active utterance and the relay's existing short finalized ring
(8 utterances / 16 MiB, `interface.rs:61`) until ASR consumes it; only timestamps,
transcripts, word timings and anchors persist.

### 12.1 Word/phrase timing: what exists, what we add

**Facts.** `Transcript {text, language, duration_ms}` carries **no word times**
(`loop/speech/src/lib.rs:91-99`); `Transcript.duration_ms` is the audio length. The
transcribe.cpp provider parses only the CLI `text:` line (`docs/research/speech.md:192-199`);
`transcribe-cli` has `--timestamps` and streaming token timestamps for the Nemotron model
(`docs/research/speech.md:159-162, 240`), not wired. `WhisperAsr` reads whisper.cpp segments
(`loop/speech/src/whisper.rs:274-281`) whose start/end times exist in the binding but are
not returned. `SCA1` `timestamp_us` is the phone's `Date.now()*1000`
(`index.html:1722`) — wall clock, not capture-monotonic. So word timing is new work, and
the fallback must be deterministic and labelled as estimated.

**Extend the speech crate.**
- `WordTiming {text, start_ms, end_ms, confidence?, raw_index}` and
  `Transcript.words: Option<Vec<WordTiming>>`, `Transcript.timing: TimingProvenance
  ("engine"|"segment_aligned"|"estimated")`. Audio-relative ms from the start of the
  utterance's captured PCM (after the page's first chunk; before trim, with `audio_lead_ms`
  = leading silence trimmed so the host can map back to capture time).
- **Engine timing (preferred):** transcribe.cpp `--timestamps` / token timestamps
  (Parakeet/Nemotron/Qwen paths — verify per engine/model at build time; Whisper via
  whisper-rs segment times or token timestamps). Word times are for **raw recognizer
  tokens**; cleaned text is a deletion/case/punctuation transform only (never adds or
  reorders words, `docs/research/speech.md:560-566`), so each cleaned word maps
  monotonically to a `raw_index`. Anchors are extracted on raw tokens and carried through
  cleanup even when the filler next to them is removed.
- **Deterministic fallback alignment** (when the engine gives only text or coarse
  segments): (a) if segments have t0/t1, distribute the segment's words across the span
  weighted by characters/vowel groups; (b) with no timing at all, use the energy-VAD
  activity mask (10 ms frames, same basis as `dsp::trim_silence`,
  `docs/research/speech.md:469-471`) and distribute words across speech-active regions by
  the same character weight. Marked `estimated`, with `uncertainty_ms` = max(segment slack,
  ±450 ms [estimate]); tests pin estimator error bounds on synthetic speech/silence
  fixtures. The agent is told the provenance; a guess is never presented as measured.

### 12.2 Clock model (speech side of the contract)

- One **canonical session timeline**: suite-host monotonic clock anchored once to UTC
  (origin owned by the media/vision memo). Every `SCF1` frame and `SCA1` chunk gets
  `capture_ts_us` (device) + `ingest_ts_us` + `session_t_us` (relay-stamped). Phone capture
  timestamps must become monotonic per stream (e.g. stream-start `performance.now()` plus
  sample counter; today's `Date.now()` is only provenance). Per-device offset and drift
  (EMA/linear fit from phone capture clock vs relay session clock over chunks/frames) are
  computed by the relay per the media memo; speech consumes the result.
- **Utterance mapping:** `audio_start_us` = session-clock time of the utterance's first
  captured sample (from chunk `capture_ts_us` + offset, not arrival); `ended_us`/`commit_us`
  from `voice_stop`; `sync_err_us` carried on the utterance. Word/anchor session time =
  `audio_start_us + (word_time_ms + audio_lead_ms)·1000`. `started_us` (mic open) stays
  distinct from `audio_start_us` (first sample) and from the first **speech** sample.
- **Tolerance targets** [estimates to verify]: capture-time alignment error ≤ half a frame
  period (12 fps → 41.7 ms; target ≤ ±40 ms p95); deictic anchor placement ≲ ±100 ms
  (frame-level choice), tolerating ±250 ms speech/anchor jitter. If `sync_err_us` or
  `uncertainty_ms` widens the anchor window past ~0.5 s, the anchor is flagged low-confidence
  and the ambiguity rule (§12.5) applies. State exposes `sync:{state:"synced"|"degraded",
  offset_us, drift_ppm, last_err_us}` so phone/relay window can say "sync degraded".
- **Pinning vs ASR latency.** The anchor moment is mid-utterance; frames keep arriving and
  ASR/turn latency runs seconds later, so the moment must not be evicted while we resolve
  it. Contract: the host/relay **pins** the window `[voice_start − max_pre_roll, gate_end +
  tail]` for each open utterance (extended while listening), held until that utterance's
  agent turn finishes (or a 5 min TTL / live-session end). Frames at the anchor remain
  fetchable for the whole turn; after unpin, normal buffer eviction applies and
  `frame_request` refuses honestly (§12.5). Audio itself is not kept — only the decode of
  the utterance in the ASR worker and the short finalized ring.

### 12.3 Deictic anchor extraction (deterministic, data-driven)

- **Cue lexicon as data** (embedded JSON, extendable; English + Chinese at minimum):
  demonstratives/directionals ("this", "that", "these", "those", "here", "there", "right
  here/there", "over here", "look at …", "see …", "on the paper") and deictic noun phrases
  ("this/that/these/those <noun>": wall, corner, edge, line, point, spot, room, door,
  window, sheet, drawing, sketch, mark, dimension). "This" inside a non-pointing phrase
  ("this means…", "is this right?") is filtered by the phrase pattern and, if it survives,
  the agent handles the ambiguity.
- **Anchor record:** `{id:"a1", phrase, words:[raw_index..], t_start_us, t_end_us,
  t_anchor_us, window:[t_anchor_us − 1500 ms, t_end_us + 500 ms], timing, uncertainty_ms,
  source:"utterance"|"word"|"marker"}`. `t_anchor_us` = midpoint of the deictic word (or
  span first-deictic-token → head noun); pre-roll 1.5 s / post-roll 0.5 s are proposed
  defaults [estimate] — pointing/pencil travel usually precedes the word and settles just
  after it; calibrate from lab data. `latest` = the last anchor; an utterance with no cue
  gets one implicit anchor over `[speech_start − 500 ms, ended_us + 200 ms]`.
- **Multiple anchors** ("look at this wall and that corner"): one anchor per phrase, in
  spoken order; frame lookup is per anchor. **Corrections** ("no, this one", "I mean here"):
  anchors are extracted from raw tokens (self-correction resolution is opt-in and off by
  default, `docs/research/speech.md:547-555`); the host labels the later anchor `amends:
  a1` when a correction marker precedes it, keeps both in provenance, and the agent works
  from the latest unless the user says otherwise. Explicit markers (§3) are anchors with
  `source:"marker"` and no word span.

### 12.4 Frames for an anchor — contract to the vision layer

- **Resolve:** given an anchor (or `at_us`/`utterance_id`/`latest`), the vision layer
  samples available frames across the anchor window (±`sync_err_us`/`uncertainty_ms`), and
  **ranks deterministically** by: temporal proximity to `t_anchor_us` (weighted by timing
  provenance), sharpness, paper-quad confidence, lack of motion blur (stability), ink/stroke
  novelty (what was just drawn), and calibration state; ties break by deterministic keys
  (frame seq). Returns the best frame plus up to 3 alternates (optionally as a contact
  sheet) and provenance `{frame_id, t_us, capture_ts_us, delta_ms, quality{…},
  calibration:"known"|"unclaimed", selected_because, sync_err_us}`.
- **Pointing/pencil location:** only the deterministic sensor may produce geometry; a VLM
  (only if image egress is permitted, §4) may describe an approximate region in words
  ("pencil tip near the upper-left of the sheet") attached to the observation as a caption
  — never coordinates, lengths or measurements. Entities are mapped via the deterministic
  sensed output for that paper state; if the sensor has not run on that moment the agent
  may route the frame to `sensor_image` (existing tool) and use its provenanced result.
- **No silent substitution:** if the anchor window has no buffered frame, the frame is too
  blurry to read, or the paper state is inconsistent (e.g. page moved mid-window with two
  distinct states), the tool returns a typed refusal or `ambiguous:true` with candidates —
  never a later frame dressed up as the anchor. Asking for `ref:"latest"` returns the
  newest frame explicitly labelled `match:"latest"`, not `"anchor"`.

### 12.5 Agent interface and ambiguity

- Turn input to the agent for a voice turn includes `utterance {id, text_clean,
  audio_start_us, audio_end_us, ended_us, commit_us, timing, uncertainty_ms}` and
  `anchors:[…]` (metadata only; no pixels). Agent tools:
  - `frame_request {ref: {utterance_id, anchor_id?|word?:{raw_index}|at_us?|window?} |
    {utterance_id, at:"start"|"mid"|"end"|"before_1s"|"after_1s"} | "latest", count≤4,
    purpose?}` — the earlier §3 tool, generalised; returns frames + provenance, or typed
    refusal `FrameNotBuffered` / `FrameTooBlurry` / `AnchorLowConfidence`.
  - `utterance_get` returns text, word timings, anchors, markers, observation ids.
- **Ambiguity questions (deterministic triggers):** the host/agent asks via `ask_user`
  (option chips in Chat, spoken question) instead of guessing when: ranking has ≥2
  comparably good candidates with distinct paper content; timing is `estimated` and the
  anchor window spans a drawing change; two deictic anchors are close together and the
  request said just "this"; the best frame's calibration/quality is unclaimed or blurry; or
  the resolved region could match two entities in the sensed state. Example: "Which one —
  the wall you just pencilled (12:31.2) or the corner above it?" with thumbnails as the
  choices. The agent's system prompt requires `ask_user` on `ambiguous:true`, and proposals
  that arose from deixis carry the frame ids/times used in provenance (`proposal.source
  {utterance_id, anchor_id, frame_ids, t_us}`) so the card can show "from frame @ 12:31.2".
  Spoken provenance is optional and short ("looking at the frame at 12:31").

### 12.6 Protocol/state additions, tests, measurements

- Utterance envelope: `words[]`, `anchors[]`, `audio_lead_ms`, `timing`,
  `uncertainty_ms`, `audio_start_us/audio_end_us`, `sync_err_us`. State: `sync` block
  (§12.2); `observations[]` chips name the anchor ("this @ 12:31.2 · o-14"); audit
  `frames_resolved {obs_id, utterance_id, anchor_id, frames:[…], rejected, ambiguity}` and
  `anchor_ambiguous`; pins/unpins recorded by the relay for diagnosis.
- **Tests (offline, deterministic):** fake clock with offset/drift/jitter → utterance and
  word session times within tolerance; synthetic 12 fps frames with a known marker + mock
  ASR word timings (engine, segment-aligned, estimated) → `frame_request {anchor:"a1"}`
  picks the marker frame; anchor lexicon (en/zh, multi-anchor, corrections, "this means"
  false positive); estimated-timing widening and `AnchorLowConfidence`; evicted/blurry/
  moved-page refusal and `ambiguous:true` → `ask_user` → chosen frame; no substitution
  test (requesting an evicted anchor never returns "latest"); property tests (word times
  monotonic and inside `[audio_start, audio_end]`, anchor windows within utterance ± rolls,
  cleaned-word→raw_index monotone); no raw audio retained after ASR (fixture asserts the
  audio ring is empty/dropped while anchors + frames remain).
- **Measure in the lab:** phone audio-video sync error (clap/fiducial test, p50/p95, drift
  over 20–30 min); deictic hit rate on scripted pointing tasks ("look at this here" at
  known marked spots) with engine vs estimated timing; frame-selection hit rate and
  ambiguity/question rate; end-of-speech → resolved-frame latency; behaviour under motion
  blur and poor light.

### 12.7 Open questions for the principal

1. **Pre/post-roll defaults** (1.5 s before the deictic word, 0.5 s after): confirm after
   lab pointing data, and whether a brief "point then speak" habit should widen pre-roll
   (or use an explicit "Mark" gesture)?
2. **Estimated-timing tolerance**: acceptable frame ambiguity rate when the ASR model has
   no word timings (fallback alignment), or restrict precise deixis to word-timed models
   and ask more often otherwise?
3. **Contact sheet vs single frame** returned by default when candidates are close — show
   the agent up to 4 alternates always (more tokens) or only on `ambiguous`?

---

## 13. Addendum 4 — "that's not what I drew": critique turns, seen/not-seen explanations, tool-gap requests

Per `_addendum-visual-sensors.md`. The sensor toolbox (crop/zoom, OCR, enhance, quality
diagnostics) is designed in the vision/sensor memos; this section fixes the **speech/agent
side**: how a spoken or typed critique starts a diagnosis/retry turn, how the agent explains
what it could and could not see, and how missing tools are requested honestly. All local,
deterministic where possible, no telemetry.

### 13.1 Critique intake → diagnosis/retry turn

- **What counts as a critique:** cleaned transcript or typed text matched as feedback on a
  prior result ("that's not what I drew", "that's wrong", "the wall doesn't look like
  that", "not up to the mark", "you misread it") — a deterministic host classifier
  (phrase list + `context.reference` if the user tapped a proposal/card); otherwise it is a
  normal edit request. Voice and chat are identical inputs.
- **What the host attaches before the agent runs:** the referenced item — explicit
  proposal id / observation id if tapped, else the most recent agent result in the
  conversation (proposal, spoken answer, or live-session increment) — plus its provenance:
  source utterance + anchors, frames used (`frame_id`, `t_us`), sensor outputs and their
  calibration state, and the current paper state. Critique while a live session is active
  pauses auto ticks (§11.3) until the turn resolves.
- **Diagnosis turn (bounded, honest, no silent redo):**
  1. The agent **first states what it actually saw**, built from provenance, not from
     memory: "I used the frame at 12:31.2; the sensor traced 4 lines with calibration
     unclaimed; no OCR was available for the pencil note." This is a structured
     `seen_report` (below) rendered as text and spoken briefly.
  2. It inspects the available evidence through existing tools — the frames at the
     anchors, quality-diagnostic/derived variants and deterministic sensed primitives
     (crop/filter/rectify/OCR tools from the sensor toolbox; every derived image is a view,
     never a measurement).
  3. It records a **diagnosis** labelled as an estimate (not a fact): one of image quality
     (blur/glare/occlusion/too far), sensor/tool coverage (needed crop/OCR/enhance not
     available), calibration/scale (`unclaimed`), ambiguity (two readings), or model
     limitation (capability missing on the current provider/model, e.g. no vision) — with
     the concrete evidence and the suggested fix.
  4. It takes **at most one bounded retry per critique** with a better permitted path
     (a different anchor frame, a cropped/enhanced/rectified view, `sensor_image`, a
     re-capture request via `ask_user`: "can you hold the phone flatter / closer?"), or it
     says honestly that the current sensors/model cannot tell. Retrying the same path with
     the same evidence is not allowed (a `no_progress` stop). Every retry is audited and
     shown as a new attempt; the old proposal stays pending/rejected — **nothing is
     silently replaced or reverted**; a corrected result is a new proposal (or `undo`
     via §11.3 for accepted ones, with confirmation).
  5. If the cause is ambiguous, it asks via `ask_user` with option chips ("Is the wall in
     the wrong place, or is it the wrong shape?") rather than guessing.
- **Spoken vs text:** diagnosis is text-first (precise, auditable), with a short spoken
  summary (≤2 sentences, e.g. "I think the shadow hid the second line — the sensor only
  traced three. I can retry with a high-contrast crop, or hold the phone flatter.") and the
  full `diagnosis` card in Chat. Never read long evidence aloud.

### 13.2 Agent explanation of what it could / couldn't see (structured)

New host-built record attached to any turn that used observations or refused for lack of
them: `seen_report {items:[{kind:"frame"|"sensor"|"ocr"|"plan"|"none", ref, t_us?,
frame_ids?, source, calibration?, confidence?}], gaps:[{capability:"ocr"|"vision"|
"crop_enhance"|"sensor_x"|"model_vision", why:"not_installed"|"provider_no_vision"|
"egress_refused"|"blurry"|"not_buffered"|"unsupported"}], note}`. It is derived from the
actual tool results and egress policy — not written freehand by the model — and rendered
in Chat under the answer ("Seen: frame @ 12:31.2 (uncalibrated paper); not seen: pencil note
(no OCR)"). The agent may refer to it in words but may not claim any item not in it
(system rule + test: a turn whose text claims OCR/vision when the tool wasn't called/available
is a test failure). This is the same honesty register applied to perception: **seen is
FACTS about what the tool returned; what it means is an ESTIMATE.**

### 13.3 Tool-gap requests — spoken/recorded honestly, local only

- New agent tool **`tool_request {capability, description, task_context, evidence_refs?}`**
  (bounded: ≤2 per turn, ≤8 per session, deduped by `(capability, normalized description)`).
  The agent calls it when it lacked a tool/sensor/model capability for the task (e.g. "OCR
  for handwritten note", "separate pencil line from shadow", "high-contrast crop").
- Host behaviour: record locally in the workspace audit/`sensor_requests.jsonl`
  (`{id, ts, capability, description, agent_id, model_id, provider_host, turn_id,
  utterance_id?, evidence_refs, status:"open"}`), add an **info** row to the Error Inbox
  ("Sensor request: handwritten OCR — not available"), include in state
  `requests:{open, recent:[…]}` and the desktop relay window; a review surface (Preferences
  / diagnostics) lists them with copy/export. **No telemetry, no automatic network call,
  no silent model download.** If a speller/fixer later ships, the entry can be marked
  addressed locally.
- Spoken behaviour: when a `tool_request` is recorded, the turn's closing line says it
  plainly: "I couldn't read the handwritten note — Scarpa has no OCR yet; I saved that as a
  sensor request." Do not promise it will be added; do not fabricate the missing reading.
  If the missing capability is actually a provider/model limit (no vision/tools on the
  chosen provider), say that and point to Preferences ("the selected model can't see
  images; pick a vision-capable model"), not a sensor request.
- Provider/model-agnostic: `model_id`/`provider_host` are recorded with the request, so
  gaps are attributed to the sensor set or to the current model rather than assumed global.

### 13.4 Protocol, tests, open questions

- State additions: `diagnosis[]` (latest 20: `{id, turn_id, proposal_id?, cause, evidence,
  suggested_fix, status:"estimate"}`), `requests` (above), `seen_report` on transcript
  entries/assistant turns. Audit: `critique_received`, `diagnosis_recorded`,
  `retry_attempted {n, path}`, `tool_requested`, `seen_report_emitted`. No new binary/audio.
- **Tests (offline):** scripted "that's not what I drew" after a proposal → agent calls
  diagnosis tools → `seen_report` present → at most one retry → new proposal or honest
  refusal; retry with same path stops `no_progress`; unavailable OCR → `tool_request` row +
  spoken line + no fabricated text; provider without vision → `provider_no_vision` gap, not
  a sensor request; claim test (text mentioning OCR without the tool call fails);
  property tests (≤2 requests/turn, dedupe, request JSONL confined to workspace, no
  network).
- **Open question:** should a critique ever auto-reject the pending proposal it refers to
  (convenience) or always leave it pending until the architect rejects/replaces it?
  Recommendation: leave it pending, mark it "under review — critique at turn N" on the card.
