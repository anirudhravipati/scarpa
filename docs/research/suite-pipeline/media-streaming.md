# Media / streaming — real audio + video transport for the phone companion

Role: media/streaming engineer. Design round 2027-01-01. **Design only** — no product code,
contracts, tests or existing docs were changed. Sources read: `_brief.md`,
`_addendum-agent-follow-me.md`, `loop/relay/src/{protocol,server,state,ring,interface}.rs`,
`loop/relay/assets/index.html`, `loop/relay/Cargo.toml`, `loop/bridge/src/{relay,speech}.rs`,
`docs/paper-loop/{relay,phone-interface}.md`, `docs/research/{relay-build,relay-phone-build}.md`,
plus web checks on browser/Rust-library support (cited inline as web facts, 2027-01-01).

Labels: **FACT** = read in repo or cited source; **EST** = estimate, not measured; **PROPOSED** =
design target/decision. Nothing below is measured on a real phone or on WiFi yet.

## 1. Recommendation (one paragraph)

Keep **WebSocket over the existing self-signed HTTPS relay** as the only transport for the next
two slices, but **split the media plane from the control plane and make the recording reliable,
not real-time**. Audio stays **PCM16 mono 16 kHz over a dedicated audio socket**, captured by
**AudioWorklet** (not `ScriptProcessor`), timestamped on a **desktop-synced clock**, played back
by look-ahead WebAudio scheduling. Video becomes two lanes: (1) a **WebCodecs H.264 hardware
chunk stream** (`SCK1`) recorded on the **desktop disk** into a segmented 20–30 min rolling
buffer (~270–560 MB EST), with keyframe-indexed frame extraction and provenance; (2) a **1–2 fps
JPEG still lane** (`SCF1`, unchanged) for live preview, `/api/snapshot`, deterministic sensing
and VLM context, plus a full-resolution on-demand still. JPEG-only streaming stays as the
honest fallback. **WebRTC is not first**: it solves lossy low-latency duplex, which our LAN WS
path largely already meets, while adding a large Rust media stack, UDP/ICE/mDNS failure modes
and much harder offline tests; revisit it only if real-device WiFi measurements show WS/TCP
stalling, or for a future native app.

## 2. What exists today (FACT, with gaps that matter)

- Relay deps are only `tokio`, `axum` (ws), `serde`, `rustls`/`rcgen`, `qrcode`
  (`loop/relay/Cargo.toml:17-28`): no decoder, no RTP/WebRTC, no Opus, no container parser.
- Wire headers: `SCF1` 26 B (JPEG/PNG/RGB, 8 MiB cap, 30 fps, 4096 side), `SCA1` 21 B (codec 0
  PCM16 mono 16 kHz, codec 1 "WebM/Opus chunk", 1 MiB cap), `SCV1` 25 B TTS (codec 0 PCM16 /
  codec 1 Opus) (`protocol.rs:6-23,30-49`). Defaults: 12 fps, max width 1280, ring 8 frames /
  64 MiB (`protocol.rs:36-42`).
- Phone camera (`index.html:2264-2320`): main-thread canvas `drawImage` + `toBlob('image/jpeg',
  0.8)` on a `setTimeout` loop; drops a frame when `ws.bufferedAmount > 1 MiB`; timestamp is
  `Date.now()*1000` (phone wall clock). No capture timestamp, no fps/bitrate adaptation, no
  worker, no frame buffering.
- Phone mic (`index.html:1752-1789`): `AudioContext({sampleRate:16000})` + deprecated
  `ScriptProcessor(4096)` downsampling → PCM16 (good: the bridge only decodes codec 0,
  `bridge/src/speech.rs:270-353`). Fallback is `MediaRecorder` WebM/Opus. **The camera lane
  prefers WebM/Opus first** (`index.html:2352-2398`); relay retains codec-1 utterances as
  metadata only (`interface.rs:675-690,866-903`), so camera-tab mic audio is not transcribable.
- TTS (`index.html:1535-1704`): `SCV1` PCM16 → Float32 → `AudioBuffer` → chained
  `createBufferSource().start()` on `onended` (no look-ahead scheduling); Opus chunks ignored
  with an honest notice. Bridge prepares 16 kHz mono PCM16 (`bridge/src/speech.rs:2,356-420`).
  Gate/epoch, `tts_begin`/`tts_stop`, interrupt and hidden-page teardown already exist.
- Relay ingest is a bounded latest-N ring (`ring.rs`). Measured loopback with *synthetic*
  payloads: 120 KB @ 40 ms pacing → 21 fps, ack avg 1.89 ms p95 2.83 ms; 1 MB frames → ~19 fps,
  ack avg 7.45 ms p95 18.8 ms; idle working set ≈6.4 MB (`relay-build.md:184-204`). These are
  server throughput/ack numbers, **not** camera encode, WiFi or browser numbers.
- No rolling video buffer, no recording, no real-phone run; browser E2E is headless Chrome +
  fake devices (`relay-phone-build.md:314-318,566-568`).

## 3. Transport options compared

| Option | Bandwidth 720p | Latency / loss behaviour | Browser reach | Rust cost | Verdict |
|---|---|---|---|---|---|
| **A. WS JPEG + PCM16** (today) | 6–12 Mbps @12 fps EST | TCP HOL; drop-by-skip; fine on clean LAN | universal over HTTPS | zero new deps | **keep** as fallback, still lane, talk-only |
| **B. WS + WebCodecs H.264 chunks** | 1.5–3 Mbps EST | reliable (recording-grade); no PLC; keyframe control | Chrome 94+, Safari/iOS 16.4+ VideoEncoder (audio encoder only Safari 26+)* | `openh264` decode (~BSD-2), pure WS | **primary video record lane** |
| **C. WS + MediaRecorder containers** | ~same as B | opaque chunks, container timestamps, no keyframe control | Safari 14.5+ MP4 H.264/AAC; WebM only Safari 18.4+; Chrome WebM VP8/VP9/Opus or MP4 if OS encoder* | demuxer (MP4/WebM) + AAC/VP8 decode | **fallback recorder only** |
| **D. WebRTC (Opus + H.264/VP8/AV1)** | 1–3 Mbps | best: UDP SRTP, jitter buffer, NACK/PLI, loss concealment | iOS Safari WebRTC yes; H.264/VP8 safe, AV1 not universal* | `str0m` (sans-IO, MIT/Apache-2.0) or `webrtc-rs` (MIT/Apache-2.0, ~226 crates per third-party catalog)* + ICE/mDNS/UDP | **defer**; spike only on measured need |
| **E. Hybrid: WebRTC live + WS record** | double encode or RTP tap | best live + reliable record | as D | as D + depacketizer | later/native |

\*Web facts (searched 2027-01-01): Safari video-only WebCodecs 16.4, full incl. AudioEncoder/
Decoder Safari 26 (Sep 2025); MediaRecorder Safari 14.1–18.3 only MP4 H.264/AAC, 18.4+ adds
WebM Opus/VP8/VP9 and fMP4; AudioWorklet Safari 14.5+/Chrome 66+; `RTCRtpScriptTransform`
Safari 15.4+; `hardwareAcceleration:'prefer-hardware'` is a hint — always call
`VideoEncoder.isConfigSupported()`; iOS Safari and Chrome Android stop/mute camera capture when
the app backgrounds/locks. Rust: `webrtc-rs` dual MIT/Apache-2.0 with mDNS (rtc 0.7+); `str0m`
MIT OR Apache-2.0, sans-IO, MSRV 1.89, explicitly omits TURN/NIC enumeration/codecs/jitter
buffer — you write the RTP and event loop. Both are AGPL-3.0 compatible.

Why not WebRTC first: (a) our recording buffer *wants* reliability and completeness; UDP drops
are wrong for a 30-min evidence trail unless we add RTX/NACK and server-side depacketizing;
(b) audio is 32 kB/s and barge-in is local, so WebRTC's loss handling buys little on a clean LAN;
(c) deterministic offline tests and "no real phone" default are far simpler with WS + explicit
headers; (d) ICE/mDNS on phones with client isolation or hotspot fallback adds support burden
that the QR/WSS path avoids. Why not JPEG forever: 30 min of 720p JPEG is **~2.6 GB EST**, and
main-thread `toBlob` is the visible jank source. Why not MediaRecorder primary: no keyframe
control, no PTS from capture, container/AAC decoding work, and codec matrix differs per OS.

## 4. Target architecture and staged slices (PROPOSED)

```
PHONE page (single embedded HTML/JS, no npm)
  getUserMedia(video+audio, once, AEC/NS on)
   ├─ mic track → AudioWorklet (128-sample, 20 ms PCM16) ── WS /ws/audio  SCA1 ─┐
   ├─ camera → rVFC captureTime → [WebCodecs H.264 encoder] ─ WS /ws/video SCK1 ─┤
   │            └─ 1–2 fps JPEG still (OffscreenCanvas/worker) ─ WS /ws/video ──┤
   └─ speaker ← look-ahead WebAudio queue ← SCV1 PCM16 on existing interface WS ─┘
DESKTOP scarpa-relay
  audio jitter buffer (60 ms target) → utterance ring (start/end in desktop clock) → bridge ASR
  SCK1 chunks → segment store on disk (ring, indexed by pts/keyframe) → extraction API
  stills → frame ring (existing) + /api/snapshot + relay-window preview
  interface state/intents/TTS (existing scarpa.phone/1)
```

**Slice M1 — "smooth talk + honest stills"** (no new codecs): AudioWorklet capture; look-ahead
TTS scheduling; dedicated `/ws/audio`; clock sync; barge-in pre-roll; camera lane stops picking
WebM/Opus; camera JPEG resized to 960×540@10–12 fps via OffscreenCanvas+worker when available;
optional **still ring** on desktop disk at 2 fps (bounded bytes/time) with explicit
"stills only, not video" label. Removes current jank and mic/ASR breakage.

**Slice M2 — "real rolling video buffer"**: WebCodecs H.264 lane (`SCK1`) + still lane kept;
desktop segment store + index + retention; keyframe-indexed extraction API; `openh264` decode
to JPEG; adaptive bitrate/fps from ack latency and send queue; forced keyframe on start,
resume, utterance start, and on request. Fallback chain: H.264 hw → H.264 sw → MediaRecorder
fallback → stills-only (visible degradation notice).

**Slice M3 — field hardening**: real-phone lab (iOS Safari + Android Chrome), wake lock,
camera switch, permission re-acquire after background, gap events, battery/thermal tuning,
optional torch/focus if capabilities expose them.

**Slice M4 — conditional**: WebRTC live plane (`str0m` spike, audio+video, LAN host candidates
only, no STUN/TURN) only if M3 measurements show WS jank; native app later on same media
formats.

## 5. Budgets (PROPOSED targets; all estimates until measured in M3)

| Quantity | Target | Notes |
|---|---|---|
| Camera capture | 960×540 default, 1280×720 "detail" option, 10–12 fps | paper drawing is slow; 24 fps only if H.264 hw and measured cheap |
| Video bitrate | H.264 540p 1–1.5 Mbps; 720p 2–3 Mbps; JPEG 540p 3–6 Mbps EST | 20–30% headroom below measured WiFi uplink |
| Preview latency (glass→relay window) | ≤300 ms p95 (desktop preview from stills at 2–5 fps) | phone viewfinder is local `<video>` = 0 network |
| Frame extraction | ≤150 ms p95 for a 1–2 s GOP EST | from preceding keyframe; provenance attached |
| Audio frame | 20 ms / 320 samples PCM16 (32 kB/s) | seq + pts; no Opus needed on LAN |
| Mic→desktop | ≤100 ms p95 transport; jitter buffer 60 ms target, 200 ms max | Jitter hidden up to buffer |
| TTS start | ≤250 ms from first SCV1 chunk to audible; no gaps within utterance | look-ahead scheduling |
| Barge-in | ≤100 ms local silence + `interrupt`; 300–500 ms pre-roll replayed | phone VAD is convenience; desktop ASR is truth |
| Backpressure | adapt when send queue >250 ms or ack RTT >500 ms; drop whole GOP to next keyframe, never mid-GOP | steps: bitrate → fps → stills-only |
| Reconnect | on socket loss: stop tracks (existing privacy rule), re-acquire, new keyframe, `media_gap` | no silent continuity |
| Phone cost | ≤10–15% of one core avg and <8%/30 min battery EST | must measure on low/mid Android + iPhone |

## 6. Audio path (specifics)

- **Capture**: one `getUserMedia({video, audio})` while camera is on (single permission, keeps
  AEC reference consistent); talk-only uses audio-only. Constraints `echoCancellation:true,
  noiseSuppression:true, autoGainControl:true`. AudioWorklet emits 20 ms frames; record a
  monotonic frame counter anchored to a synced timestamp (never `Date.now()` per chunk).
- **Full duplex / barge-in**: mic stays open while TTS plays; TTS is rendered through the same
  page `AudioContext` so browser AEC can cancel it. Phone keeps a 500 ms PCM pre-roll ring;
  energy VAD during TTS triggers local stop + `interrupt {epoch}` + flush of pre-roll as a new
  utterance tagged `barge_in:true`. Fallback setting "mute mic while Scarpa speaks" for rooms
  where AEC fails (half-duplex; no barge-in). iOS hardware silent switch can mute WebAudio —
  open question, verify on device.
- **Upload**: PCM16 16 kHz only (`SCA1` codec 0). Remove MediaRecorder codec-1 selection from
  the camera lane; codec 1 stays typed-unsupported until a raw-Opus codec exists. Opus via
  WebCodecs is not worth it now (Safari only 26+; 32 kB/s is negligible on LAN).
- **Desktop**: per-device reorder buffer keyed by seq; feed ASR at a steady 20 ms cadence;
  missing seq waits ≤40 ms then conceals silence (counts as discontinuity); utterance finalized
  on `voice_stop` (existing queue, `interface.rs`) with `started_at_us`/`ended_at_us` in
  desktop clock.
- **Downlink TTS**: `SCV1` PCM16 16 kHz unchanged; phone schedules chunks on a timeline
  (`start = max(ctx.currentTime + 0.04, prev_end)`), trims backlog >400 ms to stay aligned with
  state, and keeps existing gate/epoch/`tts_stop` semantics. Opus TTS deferred.
- **Clock**: 4-timestamp sync over the existing socket (`t0` desktop → phone `t1,t2` → desktop
  `t3`), repeat 10 s and on reconnect; offset + RTT kept; phone maps `performance.now()` through
  the offset. If RTT/offset unstable (>150 ms RTT or drift >50 ms), tags switch to
  `clock:"arrival"` and extraction widens its window. All media timestamps and utterance
  boundaries use desktop clock; phone wall clock is never trusted.

## 7. Video path (specifics)

- **Capture/encode on phone**: `<video>` with `requestVideoFrameCallback` for `captureTime`
  (Safari 15.4+/Chrome); feed `VideoFrame` to `VideoEncoder` with `hardwareAcceleration:
  'prefer-hardware'`, `avc1.42E01E/4D001F`, `bitrateMode:'variable'`, `latencyMode:'realtime'`;
  keyframe every 1 s (12 frames) forced via `{keyFrame:true}`; close frames immediately; cap
  `encodeQueueSize` ≤6. Send `SCK1` chunk + one `SCK1` config chunk carrying avcC. Low-res JPEG
  still at 1–2 fps on the same socket for preview/sensing.
- **Where decoded/buffered**: nowhere on the phone (only ≤1–2 s encoder queue, ≤2 MB). Desktop
  writes chunks to a **disk segment store** under the user data dir — never the RAM frame ring
  (8 frames/64 MiB stays for stills only). RAM keeps latest still + index + recent ~10 s.
- **Segment store**: append-only segments (10 s or 5 MB), each self-describing `scarpa.video/1`-
  style log (codec config + chunk records: pts_us, dts_us, keyframe, len); side index by
  keyframe pts; ring evicts oldest by time **and** bytes (default 20 min / 512 MB, configurable).
  Marked/extracted frames are copied to session artifacts before eviction. No MP4/WebM muxing
  in M2; player-export is a separate later slice (be honest: raw segments are not VLC-playable).
- **Extraction**: `GET /api/media/frames?device=&from_us=&to_us=&count=` → locate preceding
  keyframe, decode forward with `openh264` (BSD-2-Clause, AGPL-compatible; patent-policy review
  needed) to JPEG/PNG; return `{pts_us, keyframe_pts_us, codec, width, height, method,
  calibration, decode_ok}`; typed error + nearest keyframe on decode failure.
- **Backgrounding/visibility**: preserve the existing privacy teardown; on resume re-acquire
  tracks (iOS mutes/ends tracks), force keyframe, emit `media_gap {from_us,to_us,reason}` to
  state and the buffer viewer. Request Screen Wake Lock while sensing where supported; never
  capture in background.
- **Camera switching**: default `facingMode:environment`; toggle stops/reacquires video
  (keep audio track if possible), emits `camera_switch`, forces keyframe; torch/focus only if
  `track.getCapabilities()` exposes them (mainly Chrome Android) — M3 optional.
- **Phone preview**: local `<video>` directly; camera tab must not render via canvas.

## 8. Rolling buffer — sizing and placement (EST; image content dependent)

| Stream | Avg bitrate | 20 min | 30 min |
|---|---|---|---|
| JPEG 720p q0.8 @12 fps (~120 KB/frame) | ~12.3 Mbps | ~1.7 GB | ~2.6 GB |
| JPEG 540p q0.8 @12 fps (~50 KB/frame) | ~5.1 Mbps | ~0.72 GB | ~1.08 GB |
| JPEG 540p q0.8 @2 fps (still ring) | ~0.85 Mbps | ~120 MB | ~180 MB |
| **H.264 720p @2.5 Mbps** | 2.5 Mbps | **375 MB** | **560 MB** |
| **H.264 540p @1.2 Mbps** | 1.2 Mbps | **180 MB** | **270 MB** |
| H.264 720p @1.5 Mbps | 1.5 Mbps | 225 MB | 340 MB |
| VP8 720p @2.5 Mbps | 2.5 Mbps | 375 MB | 560 MB (higher phone CPU) |
| H.265 720p @1.2 Mbps | 1.2 Mbps | 180 MB | 270 MB (browser encode unreliable; skip) |
| AV1 720p @1.2 Mbps | 1.2 Mbps | 180 MB | 270 MB (no universal hw encode; skip) |

The principal's "few hundred MB for 20–30 min" is true **only** with inter-frame compression at
~1–2.5 Mbps (560 MB at 720p/2.5 Mbps for 30 min; 270 MB at 540p/1.2 Mbps). **Placement:
desktop disk ring**, not phone memory (IndexedDB is evictable and capture stops on background),
not relay RAM. Phone holds only an encoder/re-send window. Buffer has a visible recording
indicator on phone and desktop, local-only, auto-clear on session end (configurable), excluded
from snapshots.

## 9. Addendum — media service for a general agent loop (follow-me is one stress case)

Per the principal's clarification, "follow me" is illustrative of complexity, not a fixed
script or scope. Media transport must serve **any** agent turn the way an architecture intern
would: questions about the plan/paper, checks, proposals/edits, clarifications — where the
agent pulls frames **on demand** and the camera is live **when relevant**, not as a dedicated
follow-me pipeline.

- **Pull-based frame lookup as a general tool**: the agent runtime gets a `frame_lookup` tool
  (`by time range / by turn / latest / marked`) backed by the same disk buffer + extraction
  API. Any turn can request frames (e.g. "what does this note say?", "check that wall against
  the drawing", "what changed since yesterday?"), with no ongoing streaming to the LLM. The
  20–30 min rolling buffer is therefore the general "recent past" store; pinned/marked frames
  become session artifacts.
- **Two consumers, two qualities**: deterministic sensing needs **metric-grade stills**
  (full-res 1280×720+ JPEG q≥0.9 or PNG, calibration/pose provenance); never take measurements
  from a 2.5 Mbps H.264 frame. The agent/VLM needs **context frames** (960×540 JPEG q0.7,
  60–120 KB EST) selected for the turn. Provide both: stills lane + on-demand `capture_still`
  (full-res "look now") and extraction from the buffer for past moments.
- **Extraction is local-first**: frames never travel phone→agent directly. Relay/bridge/agent
  host calls `/api/media/frames` (or reads pinned artifacts). Only when a cloud VLM provider is
  configured does the desktop attach selected frames, with explicit disclosure of exactly
  which frames/quality left the machine (security/honesty owner; media side records provenance).
- **Timing and deixis for arbitrary voice turns**: speech end → utterance finalized (ASR engine
  latency, not transport) → frames for that turn resolved via the A/V-synced timeline and
  deictic selector of §10 at ≤150 ms p95 EST after the final transcript → agent context.
  "Look at this here" is the general mechanism: the spoken moment anchors which frames show
  what the architect means (§10.4), for any turn type. For long-running incremental work
  (follow-me or any "keep watching" request) the desktop still-diff lane emits generic
  `change_events {from_us,to_us,bbox?,score}`; the agent decides whether to pull frames — no
  video is fed continuously to any model.
- **Turns, questions, streaming events**: provider token streams and agent status stay JSON
  (`state` snapshots / `proposal_update`); TTS speaks per turn over `SCV1` keyed by
  `turn_id`/epoch. A spoken answer to an agent question (or any barge-in) is a normal utterance
  with `answer_to:{question_id}` on `voice_start`; full duplex lets the architect interrupt
  and talk, stopping playback first. Camera stays on by default so "look now"/recent frames
  remain available while the Chat tab is open; mic works simultaneously with camera without a
  second prompt. Camera can be stopped for text-only turns; the agent must be told when no
  visual source is live (honest "I can't see the paper right now").
- **Honesty**: every agent-visible frame carries frame id, pts, source (still vs decoded chunk),
  resolution, extraction method, calibration state (`known`/`unclaimed`); gaps and fallback
  modes (stills-only, no encode, camera off) are published so the agent states what it could
  not see rather than inventing geometry or continuity.

## 10. A/V sync, canonical timeline and deictic frame selection ("look at this here")

Principal priority: audio and video must be synced well enough that **"look at this here / that
corner / right there"** resolves to the frame(s) at the spoken moment. This section is
authoritative where §6–§7 are brief.

### 10.1 Clock model and timeline

- **Three phone time bases, never `Date.now()`**: (a) audio capture = AudioWorklet sample
  counter (128-sample quanta at `ctx.sampleRate`), the most stable clock; (b) video capture =
  `requestVideoFrameCallback` `captureTime` (performance timeline, seconds) when present,
  else `VideoFrame.timestamp`/`mediaTime` anchored to the first callback, else callback time
  (record `ts_source` and `ts_unc_us`); (c) monotonic `performance.now()` for control and sync.
  Wall clock is display-only.
- **Canonical desktop timeline**: `session_epoch_us` = desktop monotonic time at first accepted
  media of a session; `session_t_ms = (capture_ts_us − session_epoch_us)/1000`, monotonic
  across reconnects within a session (new session = new epoch; buffer segments store the
  epoch). Every audio chunk/frame/chunk/utterance/word/frame record carries:
  `phone_ts_us` (raw phone time base), `capture_ts_us` (mapped to desktop clock, the instant
  the sample/frame was captured), `ingest_ts_us` (desktop arrival), `session_t_ms`,
  `ts_source`, `ts_unc_us`. `ingest_ts_us − capture_ts_us` is transport+encode latency, kept
  for budgets but **never** used for A/V alignment.
- **Offset + drift**: 4-timestamp exchange over the reliable WS: desktop `t0` → phone `t1`
  (receive), `t2` (send) → desktop `t3`; `offset = ((t1−t0)+(t2−t3))/2`,
  `rtt = (t3−t0)−(t2−t1)`. Keep a rolling window of samples; use the **low-RTT samples** (min
  RTT, e.g. best 3 of last 7) to reject queuing asymmetry; fit a line over the last ~60 s to
  estimate **drift** (`offset(t) = a + b·t`, ppm). Sync at connect, every 5–10 s, and after
  every gap/burst; typical phone crystal drift is 10–50 ppm EST = 18–90 ms over 30 min, so
  drift correction (or re-stamping after resync) is mandatory for a 30-min buffer.
  Publish `clock_state {offset_us, drift_ppm, rtt_ms, uncertainty_us, quality:
  synced|degraded|arrival, synced_at_us}` in `negotiate`/`status`/`state`.
- **Capture-time stamps**: phone converts worklet sample index and rVFC `captureTime` through
  the current `clock_state` (with drift term) into `capture_ts_us` at send time; desktop
  rejects impossible future/old stamps (±uncertainty margin), clips `session_t_ms`, and marks
  `quality: "arrival"` when sync is bad (RTT >150 ms, residual >50 ms, or no sample). Latency
  compensation: capture timestamps already exclude network/encoder queue; do **not** add
  `ingest_ts_us`; audio sample instant is inside the utterance (sample 0 of chunk at its
  capture time), video frame instant is exposure time. Jitter buffers reorder, they do not
  retime semantic timestamps.
- **Alignment tolerance targets (PROPOSED)**: sync residual ≤±5 ms p50 / ±15 ms p95 EST;
  A/V anchor error ≤ **1 frame period** (83 ms @12 fps; 41.7 ms @24 fps), design target ±40 ms
  at 12 fps; timestamp granularity: audio 20 ms chunks + sample-index interpolation (1/16 kHz
  = 62.5 µs), video per-frame (rVFC). Word/phrase anchor tolerance: ±150 ms EST from ASR
  word timing; widened to the whole utterance window when timing source is coarse.
- **No continuous raw-audio ring**: sync uses utterance/word timestamps + transcript + frames.
  Audio is retained only inside the active utterance (existing relay cap 60 s / 2 MiB,
  `interface.rs:48-60`); once ASR finalizes, PCM is dropped and only `{utterance_id, text,
  language, started_at_us, ended_at_us, words[{text, start_us, end_us, conf?}],
  timing_source, timing_unc_us}` persists. The 300–500 ms pre-roll is held only for the active
  utterance and discarded with it. Nothing on the phone or desktop keeps a rolling audio tape.

### 10.2 Word/phrase timing (grounded gap)

**FACT**: `Transcript` today carries only `text`, `language`, `duration_ms`
(`loop/speech/src/lib.rs:91-99`); neither `transcribe.cpp` nor the Whisper binding emits word
timings through the current API. Required work (speech/agent owners; media consumes it):
- Prefer engine word/token timestamps: whisper.cpp token timestamps and optional DTW word
  timestamps; transcribe.cpp segment/token output if its CLI/API exposes it (verify in a
  spike — do not assume). Mark `timing_source:"asr_word"` or `"asr_token"`.
- Fallback when only segments/utterance exist: deterministic **energy-VAD phrase boundaries**
  from the 20 ms frames (already available) + character-proportional interpolation inside a
  phrase, bounded by utterance start/end; mark `timing_source:"vad_interp"` with
  `timing_unc_us` (e.g. ±250 ms) and expose it honestly. No model-based forced alignment in
  the default loop.
- Deictic anchor extraction: lexicon/multilingual list of pointing words ("this, that, here,
  there, right here, this corner/wall/line/edge/point/spot, these, those, it") matched on
  timed tokens/phrases. `anchor = [phrase_start_us, phrase_end_us]`; multi-word phrases
  ("right there") unioned; corrections ("no — this one") prefer the latest deictic phrase but
  return earlier candidates; multiple deictics → one candidate set per phrase. If no word
  timing exists, anchor = utterance span minus trailing silence, plus VAD energy peak.

### 10.3 Pinning at `voice_start` (so the moment still exists when ASR finishes)

ASR + agent latency (hundreds of ms to seconds) can exceed what is left of a full 20–30 min
ring, and extraction must never race eviction.
- On `voice_start` (press, tap, or barge-in VAD), desktop **pins** the window
  `[voice_start_ts − 2.0 s, ∞)` on the buffer (reference-counted hold on segments + still index
  entries; TTL e.g. 10 min for the utterance turn) until its frames are extracted/persisted or
  the turn closes. Pin uses desktop receive time for `voice_start` minus clock uncertainty —
  hence the 2 s margin and the 500 ms audio pre-roll.
- Phone is told `keyframe_now` at `voice_start` (cheap; general) so H.264 has a fresh keyframe
  near the anchor; stills lane keeps ≥2 fps; desktop keeps a small **RAM anchor cache** of the
  last ~3 s of full stills (q0.85, ≤6 frames, <1 MB EST) + keyframe references so candidate
  extraction needs no disk decode.
- `voice_stop` closes the utterance window at last chunk `capture_ts_us`; text prompts and
  agent-initiated `look_at_now` pin the latest stable frame instead.

### 10.4 Deictic frame selection (deterministic, kernel-side; VLM only describes region)

Given utterance `U` (and its deictic anchor(s)), the relay/bridge resolver returns candidates:
1. **Window**: default `[anchor_start − 1000 ms, anchor_end + 250 ms]` (gesture leads speech;
   pencil may continue), capped to ±1.5 s and to the pinned/retained buffer. Candidates =
   stills-lane frames (2 fps grid) plus H.264-extracted frames at phrase start/end and every
   ~250 ms (only if stills are too coarse or absent).
2. **Rank (deterministic weights, versioned, exposed in provenance)**: temporal proximity to
   anchor centre scaled by `timing_unc_us`; sharpness/focus (Laplacian variance, paper quad);
   paper-quad detection confidence from the sensor/homography; stability (low motion across
   neighbours, less motion blur); ink/stroke novelty (pixel diff inside the paper quad vs the
   previous stable frame — captures "what I just drew"); calibration state (`known` >
   `unclaimed`); source penalty (still > H.264 decode; no-decode > decode-fallback). Return
   best + up to 3 alternates with score breakdown, always as a **contact sheet** candidate set.
3. **Pointing location**: a VLM may describe an approximate region (normalized bbox/word like
   "upper-left corner") as `PROPOSED`; coordinates/measurements come only from deterministic
   paper quad/sensor geometry, mapped to plan space by the kernel. Media never accepts metric
   values from a VLM.
4. **Ambiguity**: if the top candidates are within a score margin, or the anchor overlaps a
   gap/degraded clock/blur, return multiple candidates (contact sheet + timestamps) and the
   agent asks "which one?" — never silently substitute a later frame. Refusals carry a typed
   reason: `evicted`, `no_video`, `gap_at_moment`, `clock_degraded`, `too_blurry`,
   `camera_off`.
5. **Provenance**: frame id, `capture_ts_us`, `session_t_ms`, `utterance_id`, deictic phrase
   span + `timing_source`/`timing_unc_us`, extraction method, calibration state, gaps, score.
   Selected frames are copied to session artifacts before unpin; user-visible "frames used:
   t=…" in the relay window.

### 10.5 Agent interface (general, not follow-me-specific)

- Tool **`frames.resolve(ref, options)`**: `ref` = `{utterance_id}` (runs deictic selection),
  `{utterance_id, word_index|phrase}` (one phrase), `{time_us}` / `{session_t_ms}` (nearest
  window), `{moment: "latest"|"before"|"after"}`; options `{pre_ms, post_ms, count ≤4,
  quality: context|metric, contact_sheet: bool}`. Returns frames + provenance + refusal; any
  turn can call it (question, edit check, change review). `look_at_now` → `capture_still`.
  `ref` by utterance with no deictic phrase returns the utterance window's best stable frames
  (labelled `why:"utterance_window"`), not a guess.
- **Latency**: pins at `voice_start`; candidate extraction can start on ASR partials when a
  deictic word appears and is finalized when the final transcript commits, so frames are ready
  with the text (target ≤150 ms p95 EST after final transcript; extraction ≤150 ms).

### 10.6 Failure honesty

Evicted/gap-covered moment → typed refusal, never nearest-later substitution unless the agent
explicitly asked for `latest`. Degraded clock → widen window, lower rank confidence, mark
`clock:"degraded"`. Stills-only mode → 500 ms granularity stated. Camera off → `camera_off`.
Word timings unavailable → `vad_interp`/utterance-window with uncertainty stated, never
presented as word-accurate.

## 11. High-res/rectified frames, derived image artifacts and quality metrics

Addendum 4 (visual sensor toolbox + agent self-diagnosis) — media/artifact side only; the
sensor algorithms, OCR/vectorisation accuracy, and agent tool loop belong to the vision/sensor
and agent memos.

- **Source stills are the artifact parents.** High-res frames come only from the phone still
  lane / on-demand `capture_still`: native camera resolution (up to existing `SCF1` caps:
  4096 side, 8 MiB, `protocol.rs:30-34`), JPEG q≥0.9 or PNG when requested, with
  `frame_id, capture_ts_us, session_t_ms, ts_source, calibration, paper_quad?, mode`. The
  H.264 record lane is never a parent for metric work (context/preview only). Stills are
  persisted as session artifacts when pinned; otherwise they live in the ring.
- **Derived artifacts are pure desktop-side functions** (no phone processing, no ffmpeg shell,
  no LLM): `ops = [crop, rotate/deskew, perspective_rectify(paper_quad), grayscale/channel,
  contrast/gamma/threshold, illumination_flatten, denoise/sharpen, upscale, overlay]`
  executed deterministically in Rust on a source frame. Rectified paper view uses the
  kernel/sensor paper quad (only when quad confidence ≥ threshold) and emits px-per-mm /
  effective-dpi and calibration state; if the quad/calibration is missing the tool returns a
  typed refusal rather than a fake rectified view. Overlays are derived views (sensor
  detections drawn on top), never measurements. Crop coordinates are source pixels or
  normalized; a VLM's approximate region may be passed as a crop hint, but the kernel owns
  the mapping and records uncertainty.
- **Cache and provenance.** Artifact key = `sha256(source_frame_sha256 + ordered ops/params +
  sensor_version)`, content-addressed, manifest `scarpa.image-artifact/1`: source `frame_id`/
  `pts`/`session_t_ms`, ops+params, sensor version, output `w×h`, sha256, label
  `derived view`. Cache on desktop disk as a bounded LRU (PROPOSED: 128 MiB or 64 artifacts
  per session, configurable), never evicting marked/session artifacts; cleared with
  `DELETE /api/media/buffer`. Source frames remain the truth for re-derivation.
- **Delivery to the agent.** Extend `frames.resolve` and add `image.process {frame_ref, ops,
  format, max_side}` (local tool/API, same auth): returns artifact id + manifest + image
  bytes; agent layer downscales to provider/model image limits. Media caps (PROPOSED): output
  max side 2048 px, ≤8 ops/request, ≤4 artifacts per turn, ≤4 MiB/artifact, JPEG q80 default
  for context views, PNG/high-q only on request; CPU bounded (≤16 MP input, per-call timeout
  with typed error). Generated variants are cached so retries/re-renders are free.
- **Quality metrics from capture/ring.** Computed once at desktop ingest on stills (2 fps
  grid — cheap; never on H.264 bitstreams) and on high-res stills on demand; stored in the
  frame index so they are queryable by time (`GET /api/media/quality?from_us&to_us`,
  included in `frames.resolve` provenance): sharpness (Laplacian variance on paper quad),
  exposure/clipping %, glare/saturation %, motion (inter-frame diff), paper-quad confidence,
  effective dpi at quad, occlusion heuristic (hand/pencil — heuristic only, VLM may describe),
  calibration state, source lane/codec, gaps and clock quality. These feed deictic ranking
  (§10.4) and the agent's self-diagnosis (image quality vs sensor coverage vs calibration vs
  ambiguity vs model limitation), labelled as estimates/diagnostics, not facts.
- **Bounds and honesty.** Metrics are only computed for retained frames; refusals are typed
  (`evicted`, `frame_too_small`, `quad_missing`, `calibration_unknown`, `over_cap`). Images
  leave the machine only through the existing cloud-disclosure path (selected frames/derived
  views listed in provenance). Tests (offline): deterministic op fixtures on synthetic images
  (crop/rotate/gamma patches), stable content-address keys, cache hit/evict, cap/typed errors,
  sharpness/quality metric monotonicity on blurred vs sharp input, and refusal paths — real
  camera dpi/glare validation stays in M3.

## 12. Concrete protocol additions (PROPOSED)

- **Clock/sync**: JSON `time_sync {seq,t0_us}` ← phone `time_reply {seq,t0_us,t1_us,t2_us}`;
  server publishes `clock_state` (§10.1) in `negotiate`/`status`. Audio/video messages carry
  `phone_ts_us`, `capture_ts_us` (mapped, desktop clock), `ts_source`, `ts_unc_us`; desktop
  adds `ingest_ts_us` and derives `session_t_ms`.
- **`SCK1` video chunk** (header LE): `magic "SCK1" | codec u8 (0=H.264 avc) | flags u8
  (bit0 keyframe, bit1 config) | ts_source u8 | reserved u8 | seq u32 | phone_ts_us u64 |
  capture_ts_us u64 | ingest_ts_us u64 | dts_us u64 | width u16 | height u16 | payload_len
  u32` + bytes; config message carries avcC. `SCF1` stills keep their header but add a
  sidecar/extension for `capture_ts`/`session_t_ms`/`ts_source` in status or a v2 header when
  cut over. Caps: 2 MiB/chunk, ≤30 fps, width/height validated like `SCF1`; strict decode +
  fuzz tests.
- **Control**: phone JSON `video_start {codec,width,height,fps,bitrate,gop,stills_fps}`,
  desktop `video_param {bitrate,fps,keyframe_now}`, phone `media_gap {from_us,to_us,reason}`,
  phone `camera_switch {facing}`, desktop `capture_still {quality}`; media acks carry
  `ingest_seq` (existing ack shape).
- **Audio**: `SCA1` codec 0 only; chunk = 20 ms (640 B); header timestamp becomes
  `capture_ts_us` (desktop clock) plus `phone_ts_us`/`ts_source` in a v2 header; codec 1
  typed-unsupported. Utterance JSON adds `started_at_us`, `ended_at_us`, `clock_quality`,
  `barge_in`, `answer_to`, `timing_source`, `timing_unc_us`, and `words[{text,start_us,end_us,
  conf?}]`; audio PCM is discarded after finalization (no raw ring).
- **Media API** (control auth, loopback/token): `GET /api/media/buffer` (retention window,
  bytes, gaps, codec, segments, pins), `GET /api/media/frames?...` (JPEG + provenance JSON;
  accepts by-time/utterance/phrase/latest refs; also serves derived artifacts by `artifact_id`
  with manifest), `POST /api/media/resolve {ref, options}` (deictic selection + contact sheet
  for `frames.resolve`), `POST /api/media/process {frame_ref, ops}` (derived image artifact),
  `GET /api/media/quality?from_us&to_us` (per-frame metrics, §11), `POST /api/media/pin {from_us,
  ttl_ms}` / `POST /api/media/mark {pts_us, window_ms}` (utterance pin / session artifact),
  `DELETE /api/media/buffer` (privacy clear). `state.media {recording, oldest_us, newest_us,
  bytes, mode, clock_quality}` feeds the phone indicator and relay window.
- **Paths**: add `/ws/audio`, `/ws/video` (or one `/ws/media` with sub-lanes) beside `/ws` and
  `/ws/phone`, same token/TLS/roles; `/ws/phone` keeps state/intents/SCV1. Keep one camera
  role per device.
- Formats get independent version tags (`scarpa.video/1` for segments; `scarpa.phone/1` gains
  additive fields only).

## 13. Failure modes (designed, typed, counted)

Phone background/lock or camera error → tracks stopped, `media_gap`, resume re-acquires + forced
keyframe. Encoder unsupported or errors → fallback chain, visible notice, stills-only mode.
WiFi loss/reconnect → socket retry, new keyframe, gap event; no fabricated continuity. Send
queue/ack lag → bitrate/fps reduction, whole-GOP drop to next keyframe, counters + phone
indicator. Disk full/write error → evict oldest; if write fails stop recording with typed error
`scarpa-relay ...` and surface it; never silently drop. Clock unstable → `arrival` tags and
widened extraction. Decode failure → nearest keyframe + typed provenance. TTS backlog →
trim/drop to stay in sync, never block state. Echo → half-duplex fallback setting.

## 14. Testability strategy (default tests offline, no phone/models)

- **Rust unit/property**: `SCK1` encode/decode strictness (bounds, truncation, bad magic,
  fuzz/mutation as `SCF1`); clock-sync math under fixed/virtual clock and asymmetric delay;
  jitter buffer reorder/loss/dup/late with deterministic ticker; segment store eviction by
  time/bytes, index lookup, gap/crash recovery, path confinement; adaptive controller using
  injected queue/RTT; extraction using **openh264-encoded synthetic frames** (encode 10 known
  frames in-test, decode, assert pts/keyframe lookup and non-empty output) — no external ffmpeg,
  no network.
- **Loopback fake phone** (pure Rust client): sends `SCK1` from synthetic frames, `SCA1` PCM,
  receives `SCV1`, verifies acks/gaps/API. Real relay server, port 0, `--no-tls` loopback.
- **Browser E2E (no phone)**: extend `scripts/phone_e2e.mjs` headless Chrome + fake camera/mic
  (`--use-fake-device-for-media-stream`): AudioWorklet path, TTS scheduling/no gaps at the
  scheduling level, barge-in → interrupt, `VideoEncoder.isConfigSupported` feature-detect with
  skip/assert fallback (software H.264 in headless Chrome is not guaranteed), still lane, no
  external resources; `node --check`.
- **A/V sync & deixis tests (deterministic, virtual clock)**: inject known offset (+1 234 ms),
  drift (e.g. 50 ppm), asymmetric/jittery RTT; assert estimator residual ≤5 ms p50 / ≤15 ms p95,
  drift within ±5 ppm after 60 s, and mapping error ≤1 frame period across a simulated 30-min
  session. Synthetic pointing scenario: audio "utterance" with known word times + frames where a
  mark appears at a known `session_t_ms` (embedded in synthetic test pattern); assert
  `frames.resolve` picks the novelty frame within ±1 frame period (83 ms @12 fps), ranks
  deterministic, and returns typed refusals for evicted/gap/blurry/clock-degraded. Pin test:
  fill buffer to cap, `voice_start` + slow virtual ASR, assert anchor survives and extraction
  succeeds, then eviction resumes after unpin/TTL. Property tests: no raw PCM retained after
  finalization; selection bounds/monotonicity; no frame returned outside the requested window
  unless `latest`; clock quality never upgraded without fresh samples.
- **No-cloud invariant**: source scan — no STUN/TURN/cloud URLs, no STUN packets; if WebRTC is
  ever added, only LAN host candidates and no public ICE servers.
- **Must be validated on real devices (M3, not claimable before)**: iOS Safari and Android
  Chrome combined permission prompt, AudioWorklet 16 kHz behaviour and latency, AEC/barge-in
  with phone speaker, WebCodecs H.264 hardware vs software + battery/thermal over 30 min,
  measured phone↔desktop sync error with an audio-beep + visual-flash fixture (target A/V
  alignment ≤1 frame period; report p50/p95) and ASR word-timing error against known speech,
  WiFi jitter/loss/reconnect, camera switch, background/lock gaps, silent-switch TTS,
  self-signed cert acceptance, wake lock.

## 15. Open questions for the principal

1. Rolling-buffer default: 20 min vs 30 min, and hard byte cap (512 MB? 1 GB?)? Keep after
   session ends, or auto-delete except explicitly marked frames/clips?
2. Is 10–12 fps at 540p/720p acceptable, or is 24 fps required (roughly doubles bitrate)?
3. If a phone/browser cannot H.264-encode, is a stills-only ring (2 fps, 10–20 min) acceptable
   with an honest "no video buffer" indicator?
4. Autostart camera+mic on join (principal wants camera open by default) — accept battery/
   thermal cost of a 20–30 min sensing session, and auto-stop on tab hidden?
5. Is a later WebRTC spike worth extra Rust deps/binary size if M3 shows only minor WS jank?
6. Cloud-VLM frame disclosure: which frame quality (context 960×540 vs full-res still) may be
   sent, and is consent per request/turn, per session, or standing while a provider is enabled?
7. When camera is off, may the agent request "turn camera on" via phone state, or is that
   always a human tap on the phone (privacy indicator)?
8. Deictic lexicon scope: English-only pointing words first, or a language list now (the ASR
   language is configurable in `loop/speech`)? Word timestamps cost extra ASR time on CPU — is
   the latency acceptable for the default local engine, or is VAD+interpolation the default
   with word timing opt-in?

## 16. What must be measured before claiming "smooth" or "few hundred MB"

Phone encoder CPU/battery/thermal for JPEG vs H.264 at 540p/720p (iOS Safari, Android Chrome);
actual JPEG bytes/frame and H.264 bitrate on real paper scenes; glass-to-desktop and
mic-to-desktop latency distributions on 2.4/5 GHz and hotspot; WiFi loss/jitter and WS queue
behaviour; TTS gap/underrun count with look-ahead scheduling; barge-in false-positive rate and
echo leakage; segment-store bytes per minute and extraction decode time; recovery after
background/lock; **measured phone↔desktop offset/drift residual and A/V alignment error on
real devices**, deictic selection accuracy on a labelled set of real "look at this here"
utterances with a known target region, and real-camera effective dpi / glare / sharpness
thresholds for the quality metrics. Until these exist, every number above is an **estimate
or proposed target**.
