# A/V sync, clock model, and deictic frame selection — "look at this here on the paper"

Role: audio/video sync + multimodal deixis specialist. Date: 2027-01-01. **Design only** (only this
memo written). Read: `_brief.md`, `_addendum-av-sync.md`, `_addendum-agent-follow-me.md`,
`_addendum-visual-sensors.md`, sibling memos (`media-streaming`, `vision-events`, `speech-agent`,
`follow-me`, `security-honesty`, `phone-ux`, `qa-oracle`, `field-workflow`),
`loop/relay/src/{protocol,ring,state,interface}.rs`,
`loop/relay/assets/index.html`, `loop/speech/src/{transcribe,whisper,dsp,lib}.rs`,
`loop/bridge/src/{bridge,speech}.rs`, `loop/sense/src/image.rs`, `loop/agent/src/{tools,session}.rs`,
`docs/paper-loop/{relay,speech,phone-interface}.md`, `docs/research/speech.md`, plus web sources (§11).

Labels: **FACT** = read in repo/cited source; **PROVEN** = measured in repo reports; **EST** =
estimate to measure before claiming; **PROPOSED** = design decision/target; **UNVERIFIED** = not
confirmed against the pinned build/device.

## 0. Decisions at a glance

| Question | Recommendation | Rejected / deferred |
|---|---|---|
| Sync authority | Desktop relay **session monotonic clock** (`session_t_us`, µs since relay session start); phone clock mapped by affine offset+drift; wall clock only for display | Phone `Date.now()` alignment (today's `timestamp_us`); trusting phone wall clock |
| Clock domain | One phone clock per **page instance** (`clock_id` = `performance.now()` domain shared by AudioWorklet and video rVFC) + `stream_epoch` for capture discontinuities | Separate audio/video phone clocks; comparing WebCodecs/MediaRecorder timestamps directly to audio |
| Header | New `SCF2` (40 B) / `SCA2` (36 B) with `capture_ts_us`, `sent_ts_us`, `clock_id`, `stream_epoch`, flags; `SCF1`/`SCA1` still accepted but labelled `capture_basis:"arrival"` | Extending `SCF1` in place; treating arrival as capture |
| Sync protocol | 4-timestamp exchange on `/ws/phone` (burst at connect, every 5 s, on reconnect); min-RTT filter; robust affine fit over 120 s; explicit per-lookup uncertainty; passive samples on acks later | Single ping; assuming zero offset; audio ring for sync |
| Audio timing | Audio kept only in the active utterance; word/token timings from `transcribe-cli --timestamps word` (Parakeet family, 80 ms token frames); deterministic energy-VAD + character-proportional fallback labelled `estimated` | Raw-audio ring; invented confidence; Moonshine/Qwen3 timings (engine reports none) |
| Deictic anchor | Lexicon on the **engine word list** (before cleanup) → phrase span → `anchor_t` = span midpoint; window `[anchor−800, anchor+500] ms`; pin frames at **`voice_start`** with 1.5 s pre-roll | Anchoring at utterance end/last frame; pinning at ASR commit; a "pointing mode" button |
| Frame selection | ≤ 24 candidates inside the anchor window; deterministic rank (proximity, sharpness, stability, paper-quad/calibration, exposure, ink novelty); quality/diagnostic block (`verdict`, `measurement_ok`, `suggested_fix`) on every frame; blur/paper gates for paper deictics; top-1 + alternate(s) when close | Model choosing frame numbers; nearest-later-frame substitution; VLM supplying coordinates |
| Poor anchor frame (Addendum 4) | Anchor frame feeds the visual sensor toolbox: **derived views** (enhance/contrast/binarise/channel, crop/zoom, rectify, overlay, OCR) get ids + provenance; enhancement only for fixable defects (glare/shadow/contrast/rotation/size); motion blur or missing paper → sharp in-window alternate or `no_clear_frame` + ask. Original always referenced; **never silently substituted**; derived views are never measurement sources | Sharpening a blurred frame and calling it clear; replacing the anchor with a later/enhanced image without provenance |
| Agent contract | One read-only idempotent tool `frames.resolve` (frame ids + metadata + provenance, no coordinates) and `look_at` (only image path, consented, vision provider); canonical typed outcomes; audit ids only | `frame_request`/`camera.look`/`frames.look` as separate APIs; images pushed every turn |
| Buffer | Short in-memory ring (bytes/time-bounded, pins exempt) + 20–30 min thumbnail/signature index + moment store + optional opt-in disk rewind (media-streaming M2) | Default 20–30 min full-rate video buffer; recording audio |
| Alignment target | Word-mode anchor error **≤ 83 ms p95** (1 frame @12 fps; 42 ms @24 fps); segment-mode ≤ 170 ms; estimated-mode ≤ 350 ms; class reported on every result | Claiming "the frame at 14:03:12" from coarse timing |

## 1. What exists today (FACT, with gaps that matter)

- **Headers** (`protocol.rs:6-23,36-42`): `SCF1` 26 B, `SCA1` 21 B, `SCV1` 25 B; defaults 12 fps, max width 1280, ring 8 frames / 64 MiB.
- **"Timestamp" is send-time phone wall clock**: `BigInt(Date.now())*1000n` into `SCF1` at send (`index.html:2292`), `SCA1` at send (`:1722`, camera lane `:2343`). Not capture time, not monotonic. Relay stores `StoredFrame { ingest_seq, timestamp_us, received_at_ms, … }` (`ring.rs:10-25`), exposed by `LatestFrameInfo` (`state.rs:643-654`); no session monotonic time on frames.
- **Two sockets per phone**: camera frames/audio on `/ws` (`camera` role, `index.html:2409`), voice on `/ws/phone` (`:1823-1858`); nothing joins them into one device/clock.
- **Audio capture** (`index.html:1752-1789`): `AudioContext({sampleRate:16000})` + deprecated `ScriptProcessor(4096)` (≈256 ms/callback at 16 kHz, ≈85 ms at 48 kHz) → PCM16; `MediaRecorder` WebM/Opus fallback (codec 1 refused by bridge, `bridge.rs:2070-2112`). Camera lane **prefers** MediaRecorder (`index.html:2352-2373`) — camera-tab audio is not transcribable. No AudioWorklet.
- **Utterance framing** (`interface.rs:52-59,679-728,846-966`): `voice_start` opens, `SCA1` appends, `voice_stop` finalizes into 8 utterances / 16 MiB; caps 60 s / 2 MiB. `Utterance { id, device, codec, sample_rate, duration_ms, pcm16, created_seq }` has **no start/end/commit timestamps**; `AudioUtteranceJson` publishes only `duration_ms` + base64 PCM. `InterfaceEvent.at_ms` is desktop wall-clock ms (`interface.rs:609-624`, `state.rs:324`).
- **Bridge** emits local `voice_start`/`voice_stop` (`bridge.rs:1623-1634`), polls audio, decodes PCM (`bridge/src/speech.rs:271-354`, no trim on this path), one ASR worker.
- **ASR carries no timing**: `Transcript { text, language, duration_ms }` (`speech/src/lib.rs:93-98`). `TranscribeCppAsr` runs `transcribe-cli -q -m <model> [-l] [--vocabulary] [--threads] <temp.wav>` (`transcribe.rs:226-245`) and parses only the first `text:` line (`:272-276`, `:438-451`). `WhisperAsr` sets `set_print_timestamps(false)` and concatenates segment text (`whisper.rs:268,274-289`). `dsp::trim_silence` (10 ms RMS frames, `dsp.rs:186-215`) exists but is not applied on the bridge path.
- **ASR latency** (PROVEN, `docs/research/speech.md:204-215`): moonshine-tiny 35 MB 0.39–0.52 s provider end-to-end for 11.0 s audio (0.32–0.40 s raw CLI), load 33–38 ms/call; 0.6B-class unmeasured. Pinned CLI exposes `--timestamps` (`speech.md:159-162`); streaming/VAD not wired.
- **Sensor** (`sense/src/image.rs:1-33`): PNG → bright-paper mask → hull → quad → homography → rectified raster → skeleton → lines/polylines; `calibration:"known"` only with declared paper size **and** detected quad; roughly upright only; no text/arc recognition. Frame scores are not built.
- **Agent** (`agent/src/tools.rs:151-326`, `session.rs:416-528`): command tools + `report`/`export-json`/`sensor_image`; text-only, non-streaming; no frame or timing tools. Image content parts and egress consent are owned by `agent-providers.md` / `speech-agent.md`.

**Gap in one sentence:** there is no common capture-time timeline and no word-level speech timing,
so today "look at this here" can only mean "frames that arrived around the utterance".

## 2. Clock model and sync protocol (PROPOSED)

### 2.1 Clocks

| Clock | Source API | Behaviour | Role |
|---|---|---|---|
| **Phone page clock** `P` | `performance.now()` (window + AudioWorklet share the time origin per MDN) | monotonic per page load; suspends when hidden; resets on reload | only phone clock mapped to desktop; `clock_id` = random 128-bit id minted at page load, **same across interface/camera sockets** |
| **Phone audio clock** | AudioWorklet `currentTime`/`currentFrame`; `getOutputTimestamp()` for output | sample clock; device/OS input latency λ_a (AEC/ADC) not in `currentTime` | `capture_ts_us(k) = P_anchor + (currentTime_k − anchor_ctx_time)·1e6` (chunk start, 20 ms granularity) |
| **Phone video clock** | rVFC `captureTime` on local `<video>`; fallback `performance.now()` at delivery; WebCodecs `VideoFrame.timestamp` only if paired to rVFC | rVFC `captureTime` = capture instant on `performance.now()` timeline (WICG rVFC, MDN); may be absent/imprecise on some platforms (UNVERIFIED on iOS Safari) | frame `capture_ts_us`; fallback `capture_basis:"present_proxy"` (up to +1 camera frame + pipeline latency) |
| **Desktop session clock** `S` | `tokio::time::Instant` since session start, µs; epoch anchored once to `SystemTime` | monotonic; immune to NTP/user clock steps | canonical `session_t_us`; display = `session_epoch_unix_ms + session_t_ms` |
| **Phone wall clock** | `Date.now()` | jumps with NTP/timezone/manual changes | provenance only; never alignment |

- WebCodecs `VideoFrame.timestamp`/`EncodedVideoChunk.timestamp` and MediaRecorder have **media-defined**
  origins, not wall-clock and not guaranteed shared across tracks (W3C WebCodecs). MediaRecorder
  chunks have no reliable per-chunk capture time (MDN warns against deriving elapsed from `timeslice`)
  → honest `arrival` fallback only.
- rVFC is supported in modern Safari/Chrome (Safari 15.4+ per media memo); `captureTime` presence and
  accuracy must be tested on both phones. `MediaStreamTrackProcessor` = Chrome 94+ (Window only,
  partial) and Safari 18+ (MDN BCD) — optional later, not required.
- Audio and video are stamped in the **same** `P` domain, so one affine per `clock_id` aligns both to
  `S`; the remaining A/V difference is the systematic λ_a vs rVFC capture time.

### 2.2 Mapping and estimator

For each `clock_id`, estimate `S(t) ≈ a + b·(t − t_ref)` (offset `a` µs, skew `b` ppm) from
4-timestamp exchanges on `/ws/phone`:

```
server → phone  {type:"time_sync", id, t0_us = S just before send}
phone  → server {type:"clock_sample", id, clock_id, t0_us, t1_us = P at receipt, t2_us = P before reply}
server (t3_us = S at receipt):
  rtt_us    = (t3 − t0) − (t2 − t1)
  offset_us = ((t1 − t0) + (t2 − t3)) / 2        // phone − server
  S_mid     = t0 + rtt_us / 2                     // S at P=(t1+t2)/2 ; error ≤ rtt/2 if symmetric
  reply {type:"clock_report", id, t3_us, rtt_us, offset_us, skew_ppm, residual_us, quality, samples}
```

- **Cadence:** burst of 5 exchanges (~1 s) on connect/reconnect/reload; every 5 s while streaming
  (15 s idle); on any discontinuity. Later, passive samples from frame `Ack` (phone echoes
  `{ack_srv_us, t1, t2}`) add zero-traffic samples.
- **Filter:** 120 s sliding window; drop `rtt_us > 500 ms`; keep `rtt_us ≤ max(rtt_min·1.5,
  rtt_min + 20 ms)` (lowest-delay selection; main-thread event-loop lag inflates RTT and is rejected).
- **Fit:** ≥ 3 accepted samples spanning ≥ 20 s → robust line fit (Theil–Sen or LS after MAD
  rejection); clamp `|skew_ppm| ≤ 500`; span < 20 s → skew = 0, offset from lowest-RTT sample;
  `residual_us` = RMS fit residual. 5 s re-sync makes drift small (tens of ppm → 1–3 ms/min, EST,
  0.3 ms per 10 s).
- **Per-lookup uncertainty** (age = s since last accepted sample): `u_us = max(residual_us,
  rtt_min_us/2) + age_s·50 ppm + extrap_us`; never extrapolate beyond 30 s (→ `arrival`).
- **Quality tiers:** `calibrated` (≥ 3 samples, `rtt_min ≤ 40 ms`, `u ≤ 20 ms` — claims "at" a time);
  `coarse` (`u ≤ 100 ms` — claims "around", window widened by `u`); `arrival` (no usable samples;
  `session_t_us` = ingest − median transport delay from acks; `u` = jitter p95 clamped 50–300 ms).
  Targets (EST, measure): calibrated p95 on LAN; residual + RTT/2 ≤ 15 ms p50, ≤ 25 ms p95.
- **Discontinuities/backgrounding:** page bumps `stream_epoch` on capture start, track re-acquire,
  resume from hidden, AudioContext interruption; relay independently flags a jump > 250 ms between
  consecutive mapped chunk times vs payload duration, or backwards time. Discontinuity closes pin
  validity, writes `media_gap {from_session_t_us, to_session_t_us, reason}`; a window touching the
  gap resolves `no_clear_frame`/`camera_not_buffering`; frames across epochs are never pooled.
- **Multiple devices:** estimator per `clock_id`; an utterance binds only its device's frames/pin.

### 2.3 Envelope and record additions

- **`SCF2` frame header (40 B, LE):** `magic "SCF2"(4) | seq u32 | capture_ts_us u64 | sent_ts_us u64 | clock_id u32 | stream_epoch u16 | width u16 | height u16 | format u8 | flags u8 | payload_len u32`; flags: bit0 keyframe, bits1-2 `capture_basis` (0 rVFC captureTime, 1 present_proxy, 2 decoder-pts paired, 3 arrival), bit3 clock extrapolated. Strict bounds/zero checks like `SCF1`; legacy `SCF1` stored with `capture_basis:"arrival"`, `capture_ts_us:null`.
- **`SCA2` audio header (36 B):** `magic "SCA2"(4) | seq u32 | capture_ts_us u64 | sent_ts_us u64 | clock_id u32 | stream_epoch u16 | codec u8 (0 only) | flags u8 | payload_len u32`; chunk = 20 ms = 320 samples = 640 B PCM16 (start instant); seq per `stream_epoch`.
- **Stored frame record (`scarpa.avsync/1`, additive):** `{frame_id, ingest_seq, device_id, page_id, seq, stream_epoch, capture_ts_us, sent_ts_us, ingest_ts_us (=recv), session_t_us (=map(capture_ts_us)), ingest_jitter_us (=ingest − map(sent)), sync:{quality, residual_us, rtt_min_us, extrapolated}, capture_basis, width, height, format, bytes, sha256, scores, calibration}`; `session_t_ms = session_t_us/1000` is canonical aligned capture time; **`ingest_ts_us` is arrival, never used for alignment**.
- **Utterance timing (`scarpa.phone.audio/2`, additive over speech-agent §2):** `{utterance_id, device_id, page_id, mode, voice_start_srv_us, voice_stop_srv_us, audio_start_us (mapped capture of first chunk), audio_end_us (last chunk capture + 20 ms), commit_us (ASR start), asr_done_us, lead_trim_ms, sync, chunks_received, chunks_missing, capture_gaps[]}`; existing `pcm16_base64`/`duration_ms` unchanged.
- **Audio retention:** active utterance only (already ≤ 60 s in relay RAM, `interface.rs:52-59`); bridge sends `asr_ack {utterance_id}` → relay drops PCM bytes immediately, keeps the timing record. No continuous raw-audio ring, ever.
- **Ingest jitter ≠ capture error.** `ingest_jitter_us` = transport + queueing + relay scheduling; it does not move the frame in time. Its only effect is availability: the frame must arrive before `frames.resolve` runs (§4.2 `frame_wait_ms`).

### 2.4 Error budget and target (PROPOSED; measure in Slice A0)

| Term | Word-mode (Parakeet) | Segment-mode (Whisper) | Estimated (VAD + fraction) |
|---|---|---|---|
| Clock mapping `u` (p95, LAN) | 15–25 ms | 15–25 ms | 50–100 ms (`arrival`) |
| Video capture basis | rVFC ~±5 ms (verify) / proxy +33–100 ms | same | same |
| Audio input latency λ_a (systematic) | 20–80 ms (EST, unknown) | 20–80 ms | 20–80 ms |
| ASR quantization | 80 ms token frame → ±40 ms | segment 100–500 ms | 150–300 ms |
| **Combined anchor uncertainty (p95)** | **≤ 83 ms (1 frame @12 fps)** | ≤ 170 ms (2 frames) | ≤ 350 ms (4 frames) |

Rules: (1) entity binding uses word-mode class when `u_total ≤ 83 ms`, otherwise widen the window by
`u_total − 83 ms` and label `coarse`/`estimated`; (2) a deictic anchor returns top-1 **plus**
alternates when the class is coarser than one frame period or the runner-up is within margin (§5);
(3) displayed times are `session_epoch_unix_ms + session_t_ms`, never phone wall clock; (4) λ_a and
rVFC accuracy are the two unknowns to measure first.

## 3. Audio timing and deictic anchoring (PROPOSED)

### 3.1 Utterance timeline

`voice_start` intent opens the utterance at relay (`voice_start_srv_us`) and opens the pin (§4).
First `SCA2` chunk gives `audio_start_us` (mapped capture). `voice_stop` carries phone `at_us` (P at
tap) → mapped `voice_stop_capture_us`; relay closes at `max(mapped stop, audio_end_us)`. `commit_us` =
ASR start; `asr_done_us` = text returned. Chunk 20 ms, VAD frames 10 ms → audio timeline granularity
20 ms. Missing chunk seq inside an epoch is recorded (`chunks_missing`), becomes silence in the WAV;
word offsets after a gap shift by the gap duration (offsets are relative to the WAV actually sent).

### 3.2 What engines can actually give (FACT from docs/source; confirm at pinned CLI)

| Engine / model family | Timing through transcribe.cpp | Notes |
|---|---|---|
| **Parakeet** (`parakeet-unified-en-0.6b`, `parakeet-tdt-0.6b-v3`, `parakeet-ultra`, …) | **token timestamps** at 80 ms encoder frames (TDT duration gives end); **word timestamps** derived host-side: `transcribe-cli --timestamps word` → JSON `t0_ms`/`t1_ms`, validated equal to NeMo (0 ms) in transcribe.cpp checks | token rows carry `p`; 80 ms = 8 × 10 ms mel frames → ±40–80 ms quantization. **Best timing for the voice-first English path** |
| Nemotron 3.5 streaming 0.6b, Multitalker Parakeet streaming, GigaAM, MedASR | token timestamps (Nemotrons also streaming) | token timestamps only |
| Granite Speech | word timestamps | large models |
| **Whisper** (transcribe.cpp family) | **segment timestamps** only (centisecond bounds) | no engine word timing; upstream `-ml 1`/`--dtw` not in this family |
| **Moonshine (incl. tiny), Qwen3-ASR 0.6b/1.7b, SenseVoice, Cohere Transcribe, Fun-ASR** | **none** (`-`) | Moonshine upstream has its own word timestamps, but transcribe.cpp's Moonshine doc says timestamps unsupported — not available without changing engines |
| **whisper-rs fallback** | `WhisperSegment::start_timestamp()/end_timestamp()` (centiseconds), token t0/t1 via token data; `--dtw`/`-ml 1` for token/word | current code discards all of it (`whisper.rs:268,274-289`) |

Mechanics: `transcribe_run_params.timestamps` defaults to `AUTO` (richest supported);
`transcribe_returned_timestamp_kind()` reports NONE/AUTO/SEGMENT/WORD/TOKEN; requesting finer than
supported fails `UNSUPPORTED_TIMESTAMPS`. CLI has `--timestamps`, `--batch-jsonl`; single-file stdout
prints `segments:`/`words:`/`tokens:` with `t0_ms`, `t1_ms`, token `p` (`examples/cli/asr.cpp`).
Whether the pinned commit (`5700f12`, `docs/research/speech.md:150`) prints the same single-file
layout / has a single-file JSON flag: **UNVERIFIED — confirm in Slice A0** (fallback: `--batch-jsonl`
with a one-file list, or parse the line format).

### 3.3 `Transcript` extension and mapping to session time

```
AsrTimings { kind: "word"|"token"|"segment"|"none", source: "engine"|"estimated",
             t0_ref: "utterance_wav_start", words?: [{text, t0_ms, t1_ms, conf?}],
             segments?: [{t0_ms, t1_ms, text}], uncertainty_ms }
Transcript { text, language, duration_ms, timings: Option<AsrTimings> }      // additive
word_session_t0_us = audio_start_us + lead_trim_ms*1000 + word.t0_ms*1000    (+ preceding gap_ms)
```

Offsets are relative to the exact WAV sent. The bridge sends untrimmed PCM (`decode_utterance_pcm`),
so `lead_trim_ms = 0`; if `trim_silence` is ever applied pre-ASR, `lead_trim_ms` must be recorded or
offsets break. Cleanup is delete-only (`research/speech.md:500-563`), so **extract deictics from the
raw engine word list first**, then map surviving indices to cleaned tokens; never search cleaned text
without index mapping.

### 3.4 Fallback when the engine gives no word timing (deterministic, before PCM is dropped)

1. 10 ms RMS frames (`dsp.rs` style), threshold `max(noise_p90·3, rms_p95·0.12)`; speech region
   `[s0, s1]` = first..last active run; bridge silence gaps ≥ 250 ms preserved.
2. Engine `segment` timings exist → distribute words inside each segment by character-weighted
   duration snapped to VAD runs. No engine timing → distribute over `[s0, s1]` proportional to
   `chars(word)+1`, snapping to nearby VAD onsets/offsets, skipping silences ≥ 250 ms; punctuation
   has zero weight.
3. Label `source:"estimated"`; `uncertainty_ms = clamp(0.25·(s1−s0), 150, 600)` + 8 ms/char drift;
   anchor class becomes `estimated`.

### 3.5 Deictic extraction (deterministic, on the engine word/token list)

- **Lexicon (versioned, data-driven; English v1, en+zh later):** demonstratives `this, that, these,
  those`; locatives `here, there, right here, right there, over here, over there, here on`; frames
  `look at, look here, look there, see this, check this, have a look`; `DET + noun` with noun ∈
  {corner, wall, line, edge, point, spot, junction, room, door, window, note, label, part, bit, side,
  end, one} + project vocabulary; corrections `no, actually, wait, I mean, other one`; end anchors
  `now, latest, right now`.
- **Span/anchor:** maximal deictic phrase spans ("this here", "right there", "this wall", "that
  corner", "look at this"); `anchor_t` = midpoint of primary span `[t0(first token), t1(last token)]`.
  Primary by priority: explicit "look/check at X" frame > locative adverb > demonstrative+noun >
  demonstrative pronoun; ties → latest. Corrections ("no, the other one — this") mark earlier spans
  `superseded` and anchor the last; all spans stay in `deictic[]` so the agent sees there were two.
- **Basis:** `deictic_word` (engine), `deictic_vad_estimate`, `utterance_window` (no deictic found:
  speech region ± rolls, labelled coarse), `explicit` (tap marker, "now", human-typed time).
  "Now/latest" anchors utterance end **only** when the words say so.
- **Window (defaults, tune in field):** `[anchor_t − 800 ms, anchor_t + 500 ms]`; asymmetric because
  pointing/pencilling starts ~0.3–0.8 s before the word and lingers ~0.3–0.6 s after (EST). If
  `u_total > 83 ms`, expand both sides by `u_total − 83 ms`. Example: `look 41.10–41.40, at
  41.40–41.55, this 41.55–41.80, here 41.80–42.10, on 42.10–42.20, the 42.20–42.30, paper 42.30–42.70`
  → span "this here" [41.55, 42.10] → anchor 41.825 s → window [41.025, 42.325] → 16 frames @12 fps.
- **No raw-audio ring:** anchors use word offsets + active-utterance PCM only; timings/transcript are
  metadata; PCM is dropped on `asr_ack`.

## 4. Frame availability: pinning at `voice_start` (PROPOSED)

### 4.1 Pin lifecycle (relay-owned, deterministic, independent of ASR latency)

```
voice_start (intent, page_id) ─▶ pin open: start = min(voice_start_srv_us, mapped_first_chunk) − 1.5 s
                                  adopt existing ring frames with session_t ≥ start; mark evict-exempt
SCA2/frames while open         ─▶ append frames with session_t ≥ start (capture ts preserved)
voice_stop (+ mapped at_us)    ─▶ end = mapped_stop + 1.2 s ; state = closing
late frames with capture ≤ end ─▶ still appended while closing
ASR done → deictic anchor      ─▶ resolve window = anchor_window ∩ pin window ; rank
resolve emitted / TTL 45 s     ─▶ promote selected frames to moment store; release remaining pin frames
no camera at open / no frames  ─▶ camera_not_buffering (typed); never a later frame
```

- **Why at `voice_start`:** ASR commit is 0.3–1.5 s (EST) after `voice_stop` plus poll ≤ 100 ms and
  provider/turn time; pinning at intent arrival makes retention independent of ASR speed and of the
  60 s cap. The ring holds ~27 s at 200 KB/12 fps (EST, vision-events §2), so 1.5 s pre-roll is ~18
  frames ≈ 3.6 MB (EST) — enough for short utterances; pins solve the 60 s cap and eviction.
- **Memory (EST; real bytes 120–350 KB/frame must be measured):** 12 fps × 200 KB = 2.4 MB/s. Pin full-res budget **48 MiB per talker** ≈ 20 s (14–40 s across 120–350 KB); typical PTT (≤ 15 s) fits.
- **Long utterances (up to 60 s):** 60 s × 12 fps × 200 KB ≈ **144 MB** full-res — does not fit. Keep the newest 48 MiB full-res; older pinned frames are **demoted** to signatures (dHash, sharpness, quad, exposure, motion) + 1–2 fps index thumbnail, recorded. Anchor in a demoted region → `anchor_evicted {reason:"full_frame_demoted", nearest_thumb, region}`; the agent may offer the thumb explicitly as "thumbnail only — not measurement quality" or ask to re-point. Optional later (A4): demote to half-res JPEG (~30–40 KB EST, ~25 MB for 60 s; new encoder dep, licence review) → usable for description/pointing, never measurement. Cap per talker, max two talkers; pins are evict-exempt only inside their own budget.
- **Ring shape:** today 8 frames / 64 MiB, no pin concept (`ring.rs:52-105`). Rework to bytes/time bounded with a pin-exempt set and hard total cap (e.g. 64 MiB normal + 2 × 48 MiB pinned); overflow evicts oldest unpinned first, then oldest pinned with typed tombstones.
- **Gaps / movement / backgrounding:** gaps recorded as `media_gap`; ranking never interpolates. No candidate in window or window touches a gap → `no_clear_frame` (`gap`) or `anchor_evicted`. Page hidden/lock tears capture down (`index.html:1876-1894`); the open pin closes with `camera_not_buffering` for the missing part.
- **Multi-utterance overlap:** one open utterance per device (restarting `voice_start` replaces the old, counted). A later utterance while an earlier pin still resolves → pins keyed by `utterance_id`, both coexist within budget; ASR queue FIFO. Different devices → separate pins; never merged.
- **Derived views & moments (Addendum 4):** selected originals and any derived views (enhanced, crop, rectified, overlay, OCR input) are promoted together; a `view_id` is valid only while its source frame/moment lives — evicting/clearing the source invalidates the views (typed `anchor_evicted`); views never enter the measurement path.
- **Optional opt-in rewind** (media-streaming M2 / vision-events tier d): H.264 disk ring 20–30 min;
  `frames.resolve` may use `origin:"rewind"` for older moments if opted in. Not required for sync.

### 4.2 Latency: speech end → frames ready (EST; measure in lab)

| Step | Estimate |
|---|---|
| `voice_stop` → utterance closed, bridge notified | ≤ 50 ms (push) / ≤ 100 ms (poll) |
| ASR warm 0.6B-class on 5 s utterance | 0.3–1.0 s (moonshine 0.15–0.25 s derived from PROVEN 0.39–0.52 s/11 s; 0.6B unmeasured) |
| Deictic extraction + pin lookup + ranking (scores precomputed at ingest) | ≤ 10 ms |
| Wait for in-flight tail frames (`frame_wait_ms`, default 400 ms, deadline-bounded) | 0–400 ms (only under high `ingest_jitter`) |
| **Utterance stop → `frames.resolve` result** | **0.4–1.5 s**, ASR-dominated; frames already in relay RAM since `voice_start` |

## 5. Frame selection for pointing (deterministic ranking; PROPOSED)

**Candidates:** frames of the utterance's `page_id`/device with `session_t_ms` inside the resolve window, from pin/ring/moment; cap 24; never another device or epoch.

**Per-frame quality metrics = ranking terms + diagnostics** (relay, on downscaled luma, async; if scoring misses its budget scores are `null` and the frame ranks on proximity only). Each metric feeds the rank and the diagnostic block returned to the agent — `quality:{verdict:"good"|"degraded"|"poor", measurement_ok, sharpness{value,threshold}, motion_blur, exposure{clipped_hi,clipped_lo}, glare_fraction, paper_quad, occlusion{fraction,kind:"hand"|"pencil"|"other"}, effective_dpi?, calibration, reasons[], suggested_fix[]}` — which is also the diagnostics layer of the visual-sensors memo:
- `prox`: Gaussian on capture time, **peaked 150 ms before the anchor** (pointing precedes the word): `exp(−((t − (anchor − 150 ms)) / 350 ms)²)` — rank only.
- `sharp` / `motion_blur`: variance of Laplacian (or Tenengrad) normalised by session p90, absolute `blur_abs` floor; motion blur = low sharp combined with high neighbour difference (`stable` low).
- `stable`: 1 − normalised mean absolute luma difference to previous and next frame; 1.0 if none.
- `quad` / `glare_fraction` / `exposure`: low-res paper-quad confidence from the `sense/image.rs` Otsu→hull→quad path; clipped highlight/shadow fractions at luma > 0.97 / < 0.03, plus local saturation fraction inside the quad (glare); `calib`: 1.0 if calibration `known`, 0.5 paper detected but unclaimed, 0 else.
- `occlusion`: fraction of the paper quad covered by a large non-paper (skin-tone / dark elongated) component — a hand/pencil hint used to flag "hand covers the area you pointed at", never geometry.
- `effective_dpi`: only when calibration is `known` (paper pixel width / declared paper width); otherwise `null` ("not claimed") — used for "too small to read, move closer".
- `novel`: new-ink fraction in rectified low-res vs the previous resolved utterance's frame (or dHash Hamming vs previous moment); 0 if no previous.

**Score:** `S = 0.30·prox + 0.20·sharp + 0.15·stable + 0.15·(0.6·quad + 0.4·calib) + 0.10·expo + 0.10·novel` — heuristic constants (vision-events §5 family, proximity raised for deictic windows), pinned by tests, tuned in A4; ties by `frame_id` ascending.

**Hard gates before ranking** (`mode:"paper"` default for "on the paper" phrases; `mode:"any"` for general object questions): `sharp ≥ 0.35 × session_p90` and `≥ blur_abs`; `quad ≥ 0.5`; frame decodes. `calib == known` is **not** a gate — it is required only for measured claims (sensor refuses mm values on `unclaimed`, `image.rs:24-25`). All candidates failing → `no_clear_frame {reason:"blur"|"no_paper"|"undecodable"|"gap"|"occluded", best_rejected:[{frame_id, score, reasons}], attempts:[…]}`; agent asks to hold steady/re-point; no image attached as evidence; never a frame outside the window.

**Degraded anchor frame → sensor toolbox, never silent substitution (Addendum 4).** After ranking, each selected frame's `quality` decides the path; attempts are deterministic, bounded, and recorded in `attempts:[{step, frame_id?, view_id?, outcome}]`:
1. `verdict:"good"` → use the original anchor frame as-is.
2. `degraded` with a **fixable** defect (glare/shadow/uneven light, low contrast, blue-pencil channel confusion, off-angle/rotated paper, region too small/low effective dpi, overlay needed to explain a detection) → the anchor frame (full-res original) feeds the visual-sensor toolbox **derived views**: illumination flattening/CLAHE-style contrast, gamma/binarise, channel selection, denoise/sharpen, perspective rectification, crop/zoom to the pointed region, and overlays (show what the sensor detected). Each view gets `view_id = "v-"+frame_id+"-"+ops_hash8`, `from_frame_id`, `ops[]`, `sha256`, `purpose`, `measurement_ok:false`, optional `bounds_norm` for crops. The original is always retained and referenced; the result reports `selected:{frame_id, view_id?, original_view:true|false}` — a derived view is never presented as the original and is **never** a measurement source (measurement always runs `scarpa-sense` on the original full-res frame; OCR on a crop/enhanced view is an `observation`/`ESTIMATE`, and OCR numbers are never measurements).
3. `poor` or **unfixable** defect (motion blur, no paper quad, undecodable, occlusion hiding the target region) → enhancement cannot fix it; choose a **sharp in-window alternate** (already ranked; returned as `selected` only when it passes gates, with `primary_rejected` recorded and the final frame's own timestamps) — never a frame outside the anchor window. If no in-window frame passes → `no_clear_frame` with `suggested_fix` and the best-rejected metadata; ask to hold steady/re-point.

**Output:** `primary` = top-1. `alternates` (1–2) when `S1 − S2 < 0.08`, candidate `stable < 0.6` (pointing motion may show different objects pre/post anchor), or class coarser than 83 ms. Default `max_frames = 2` for deictic paper asks, ≤ 4 explicit look, ≤ 2 images attached per turn; when a derived view is attached, the caption names both ids (`frame f-104, view v-… (contrast+rectified); original unchanged`). Dedupe candidates within 0.5 s and dHash Hamming < 8 bits (derived views deduped by `from_frame_id + ops`). Clarification asks use numbered **crops** (`view_id`s) from `look_at mode:"region"` labelled 1..4 (phone choice chips).

**Pointing/pencil/finger location:** never geometry in the model. `look_at mode:"region"` asks the VLM for text plus an optional approximate **normalised region** of the attached image (`[x0,y0,x1,y1] ∈ [0,1]²`, `ESTIMATE`). The host maps it deterministically through the sensor homography to rectified paper space and overlaps it with sensed primitives. The VLM never emits pixel/paper coordinates, lengths, scale or entity ids; a crop is a derived view (`view_id`, `bounds_norm`), a picture region, not a measurement. "Near the upper-left around a line junction" is `ESTIMATES`; any length/area/intersection from it is `not claimed`.

**Mapping "here/this" to sensed primitives / plan entities (host + kernel):**
1. Sense the primary frame's **full-res original** with `scarpa-sense image` (needs JPEG input or a relay decode step; sensor is PNG-only today) → `sensed_id`s + `residual_um` + calibration; reuse an existing observation with the same `artifact_sha256`. Derived views are never sensed for geometry.
2. Binding candidates: primitives (a) **new/changed** vs the previous resolved utterance's observation (deterministic diff; priority for "look at what I just drew", "this line"), (b) nearest ink to the VLM region hint in rectified paper space, (c) overlapping the region.
3. 1 → bind `ref_id`→`sensed_id` (and plan entity via track table/bbox match); 0 → `ambiguous_reference {reason:"no_sensed_match"}` → agent asks ("which stroke do you mean? point again or say what is near it"); ≥ 2 → numbered `ask_user` choice with crop views. "The other one" rebinds to the next candidate. Calibration `unclaimed` still binds by ink position but no mm claims; dimensional requests refuse/ask scale.

**What the agent may conclude:** frame/moment metadata and sensor output = `FACTS`/`DERIVED` (with calibration/residual); VLM description = `ESTIMATES`; any number from the VLM, any OCR text/number (an observation/`ESTIMATE`), and anything read from a derived view = `not claimed` as a measurement. Derived views are **views for understanding** (model/OCR/overlay), never replacements for the measurement source: geometry always comes from `scarpa-sense` on the original full-res frame with `calibration:"known"` + `residual_um`. Vision-grounded proposals carry `basis:[{kind:"vision", frame_id, view_id?, ref_id, provider}]` plus sensed ids for all geometry (follow-me §8b).

## 6. Agent tool and context contract (PROPOSED)

### 6.1 `frames.resolve` (read-only, idempotent; host/relay resolver behind a `FrameResolver` trait in `loop/agent`)

```
ref: { utterance_id }                                  // deictic auto (default)
   | { utterance_id, phrase | word_index | anchor_t_ms }
   | { moment_id } | { frame_id } | { ref_id }
   | { latest: true }                                  // only for explicit "now/latest"; labelled latest
   | { session_t_ms }                                  // only host-surfaced or human-entered values
opt: { window_ms?: {pre, post}, max_frames?: 1..4, mode?: "paper"|"any", include_sensed?: bool,
       views?: "auto"|"none", view_ops?: ["rectify","contrast","crop",…] }   // auto = derive on fixable defects

→ { ok, ref_id, basis: "deictic_word"|"deictic_vad_estimate"|"utterance_window"|"explicit"|"latest",
    utterance_id?, phrase?, anchor:{session_t_ms, uncertainty_ms, sync_quality},
    window:{from_ms, to_ms, widened_by_ms},
    sync:{quality, residual_ms, rtt_min_ms, extrapolated, audio_input_latency_unaccounted:true},
    calibration:{state, paper_mm?},
    selected:{frame_id, view_id?, original_view:bool, primary_rejected?:{frame_id, reasons[]}},
    frames:[{frame_id, session_t_ms, capture_ts_us, sent_ts_us, ingest_ts_us, ingest_jitter_ms,
             capture_basis, width, height, bytes, sha256, origin:"ring"|"pin"|"moment"|"rewind"|"index_thumb",
             score, score_terms:{prox,sharp,stable,quad,calib,expo,novel}, calibration,
             quality:{verdict, measurement_ok, sharpness, motion_blur, exposure, glare_fraction,
                      paper_quad, occlusion, effective_dpi?, reasons[], suggested_fix[]},
             derived_views:[{view_id, from_frame_id, ops[], kind:"enhanced"|"crop"|"rectified"|"overlay"|"ocr_input",
                             sha256, bounds_norm?, purpose, measurement_ok:false, bytes}],
             observation_id?, sensed_ids?, attached?, variant_attached?}],
    attempts:[{step, frame_id?, view_id?, outcome}],
    contact_sheet?: {candidates:[{label, frame_id, view_id?, session_t_ms, crop_ref}]},
    ambiguity?: {reason, candidates}, unavailable?: {code, detail, nearest?:{…}, suggested_fix?}, note }
```

`frames.resolve` is the single resolver (vision-events §6.4 aliases `camera.look`/`look_at`/`frame_request` map onto it). Derived views are produced by the visual-sensor toolbox (`view.derive` / `sensor.views`, exact tool names owned by the visual-sensors memo; the agent may also request a crop/filter directly for a `frame_id` it already holds, same `view_id` scheme and provenance). When a sensor the agent needed does not exist, the agent logs a local `sensor_request` row (speech-agent §13 / visual-sensors memo) — the wishlist/diagnosis path shares this audit trail, never telemetry.

**Canonical typed outcomes** (unify names across memos; aliases in parentheses):
- `frame_not_buffered` (`no_frame_near_anchor`; reason `camera_off` | `not_streaming` |
  `outside_buffer`) — no frames existed for that time;
- `anchor_evicted` (`frame_evicted`; reason `ring_evicted` | `full_frame_demoted` | `moment_evicted`,
  optional `nearest.thumb_only`) — frames existed but were lost;
- `no_clear_frame` (`frame_unusable`, `too_blurry`; `blur` | `no_paper` | `undecodable` | `gap` |
  `occluded`) — returned only after `attempts` shows in-window alternates and (for fixable defects)
  derived views were tried and none passed; `best_rejected` + `suggested_fix` explain why;
- `ambiguous_reference` — ≥ 2 devices, ≥ 2 separated temporal clusters with close scores, or ≥ 2
  sensed bindings;
- `sync_uncalibrated` (`anchor_outside_tolerance`) — uncertainty > tolerance; returned as a warning
  with the widened set, alone if even that is empty.
- **No silent substitution:** `nearest` (outside-window frame) is informational only; using it needs
  an explicit human "yes, use the nearest" (or an agent `ask_user`); never returned as the selected
  frame (`selected.frame_id`) for a deictic. Switching to an in-window alternate or a derived view is
  allowed only when recorded (`primary_rejected`, `selected.view_id`, `attempts`) and the original
  `frame_id` stays in the result. Every frame carries `quality.measurement_ok`: false for any
  derived view, any `degraded`/`poor` original, and anything with `calibration != known`.

### 6.2 `look_at` (the only image path; consent-gated)

`look_at { ref_id | frame_ids[] | view_ids[] (from frames.resolve), question, mode:"describe"|"region"|"ocr" }`
— host re-validates epoch/frame/view ids, loads the original frame and/or the named derived view(s),
downscales to the context variant (long side ≤ 768 px, or ≤ 1024 px for region/crops; JPEG q0.7,
~60–150 KB EST), strips EXIF, attaches image parts only when `ProviderCaps.vision &&
egress_consented`, returns text (`ESTIMATES`) + optional normalised region + `observation_id`. When a
derived view is attached the caption names both ids (`frame f-104 → view v-… (contrast+rectified;
original unchanged)`), and the original is available to the agent on request. OCR results (text,
confidence, boxes normalised to the view) are stored as an `observation` labelled `ESTIMATES`, never
as measurements; numbers read by OCR are not claimed dimensions. Text-only provider → metadata +
deterministic sensor caption (incl. quality diagnostics), says it cannot see images.
Consent/disclosure per `speech-agent.md` §4 (per-session first-use consent, per-turn `agent.egress`
chip, audit `frame_egress {ref_id, frame_ids, view_ids[], sha256, provider_host, bytes}`).

### 6.3 How a turn flows (general agent, not follow-me-specific)

1. Utterance commits → host builds `Turn { utterance:{id, text_cleaned, t_start, t_end,
   voice_start_ms, deictic[], sync}, attachments? }`.
2. If `deictic[]` non-empty (or legacy marker wording), host calls `frames.resolve {utterance_id,
   views:"auto"}` once before the model turn. With vision+consent: attach ≤ 1 image — the selected
   original, or, when `attempts` shows a fixable defect was repaired, the selected derived view with
   the original named in the caption — caption `[frame f-104 at 00:41.18 s (session 14:03:12.18);
   view v-104-3a9f (rectified+contrast; original unchanged, not a measurement source); phrase "this
   here" anchored 00:41.83 s ± 0.06 s; paper calibration known; sync calibrated; quality degraded →
   fixed]`. Without vision/consent: attach the structured `deictic`+provenance record (incl.
   `derived_views[]` ids and `suggested_fix`) only; the agent knows a frame exists but cannot see it;
   `look_at` refuses truthfully.
3. The model may call `frames.resolve`/`look_at`/sensor toolbox tools (`view.derive` crop/enhance/
   OCR/overlay on a resolved `view_id`/`frame_id`)/`plan.query {ref}` for any request ("what's this
   note?", "move that wall", "is this corner square?"); it says *what* it wants, never which
   timestamp. `session_t_ms` refs only from host tools or the human; crops/filters operate on an
   existing `frame_id`/`view_id`, never on model-invented pixels or coordinates.
4. Memory: `Reference {ref_id, utterance_id, phrase, anchor_t_ms, basis, window,
   candidate_frame_ids, selected_frame_ids, original_frame_id, selected_view_ids[], attempts[],
   bound_sensed_ids, bound_entity_ids, sync_quality, resolved_by:"host"|"user"}` in host memory
   (bounded, session-scoped); caption cache keyed by `frame_sha256`/`view_sha256 + model_id`;
   answers carry `refs[]` → phone/desktop provenance chip "Looked at frame · 14:03:12" (phone-ux
   §4b; the chip stays the original capture time); audit `frame_selected`, `view_derived`,
   `view_attached`, `reference_resolved`, `reference_asked`, `sensor_diagnosis`, `sensor_request`.
   Stored selections re-validate `{epoch, frame_id, view_id?, sha256}` before reuse; cleared/revoked
   source → never returned later.
5. Answer honesty: if `unavailable`, the agent's reply must say no frame backed the reference;
   context exposes `frames_used: []` so the runtime can enforce this on final text. If the user says
   the result is "not up to the mark", the agent runs the bounded sensor diagnosis (quality block,
   attempted views, calibration) and records the cause class (image quality / sensor coverage /
   calibration / ambiguity / model limitation) as a labelled estimate or a local `sensor_request`.

## 7. Failure, honesty, privacy (binding)

| Condition | `frames.resolve` outcome | Agent / user-visible behaviour |
|---|---|---|
| Camera off / not streaming at the moment | `frame_not_buffered` (`camera_off`/`not_streaming`) | "Camera was off at 14:03:10"; no frame; never a later frame |
| Anchor older than pin/moment/ring retention | `anchor_evicted` (+ `nearest_thumb` if index has 1–2 fps thumb) | Offer thumb explicitly as "thumbnail only", or ask to re-point |
| Anchor frame degraded but fixable (glare/shadow/low contrast/rotation/small region) | `ok`; `attempts` records contrast/rectify/crop view(s); `selected.view_id` set, `selected.original_view:false`, original `frame_id` retained | Agent sees the derived view (caption names both ids) when vision+consent; answer says "frame at 14:03:12 (enhanced view; original unchanged)"; measurement still on the original only |
| Anchor frame poor: motion blur / no paper / undecodable / occluded target | In-window sharp alternate returned as `selected` with `primary_rejected` (never outside-window) else `no_clear_frame` (`best_rejected`, `suggested_fix`, `attempts`) | "Couldn't get a clear frame — hold steady and try again"; sharpening is never claimed to fix blur; rejected list in audit only |
| Gap (background/lock/Wi-Fi) overlaps anchor window | `no_clear_frame` (`gap`) / `anchor_evicted` | Says so; gap bounds disclosed |
| User says result is "not up to the mark" / sensor missing for the task | Diagnosis turn: `quality` + `attempts` + `calibration` inspected; no retry succeeds → `sensor_request` row (local) | Agent states what it saw and why it likely failed (estimate), suggests crop/rectify/re-capture or says the sensor/model cannot tell; no silent re-read with a different frame |
| Clock offset unknown/unstable | `sync_uncalibrated`; window widened, `sync_quality:"arrival"` | Anchor labelled `estimated`; no "the frame at that instant" claim |
| Two phones / two clusters / ≥ 2 bindings | `ambiguous_reference` + candidates | `ask_user` numbered choice; never a silent pick |
| Provider lacks vision or egress declined | `ok` metadata; `look_at` returns no image | "Image not sent (egress not permitted)"; sensor-only answer or honest refusal |
| Relay restarted / session ended / device revoked | old ids refused typed (`frame_not_buffered`, `detail:"session_ended"`) | Re-pair / re-point |

- **No continuous watching claim:** context states buffer coverage (`media {buffering, oldest_session_t_ms, newest_session_t_ms, gaps}`); the agent must not imply it saw anything between resolved moments; no frame attached unless resolved + consented.
- **Audio:** never persisted, replayed or logged; active-utterance PCM only, dropped on `asr_ack`; the transient private temp WAV for `transcribe-cli` is the single documented exception (`speech.md:33-38`); timings/transcripts are metadata (transcript audit only with `--audit-transcripts`).
- **Frames:** memory-only by default (ring/pin/moments, cleared on stop/revoke/session end); disk only via opt-in moments or opt-in rewind with visible indicator; never in snapshots/state bytes; the phone stores nothing.
- **Cloud vision:** explicit per-session consent before the first image leaves the machine; each egress audited (ids/sha256/host/bytes) and shown per turn ("1 frame sent to <host>"); cloud LLM transcript egress is disclosed in the same consent row.
- **Displayed times** = `session_epoch_unix_ms + session_t_ms` (desktop session clock), echoed to the phone marker; never the phone wall clock; `arrival` mapping displays "around".
- **Audit:** ids, timestamps, scores, rank terms, sync quality, sha256, egress bytes — never audio bytes or pixels.

## 8. Tests and measurements

### 8.1 Deterministic offline tests (no phone, network, or real model)

- **Virtual clocks:** `FakeServerClock` + `FakePhoneClock {offset_us, rate_ppm, epoch_jumps}` with scripted round-trips: symmetric/asymmetric RTT (bias ≤ rtt/2), latency spikes, reordering, lost replies, main-thread lag inflation, page reload (new `clock_id`), background suspension (epoch bump), drift ±500 ppm. Assert: estimate error within declared `u` on every lookup (calibration property), min-RTT rejection, skew clamp, no extrapolation > 30 s, tier thresholds, monotone map.
- **Synthetic A/V pointing fixture:** frames from `scarpa-sense synthetic` sheets (static; new stroke at `t_ink`; blur burst at `t_blur`; paper removed at `t_gone`; pan) stamped with a drifting phone clock and jittered arrival; PCM energy bursts + fake ASR for "look at this here on the paper" in word-mode, segment-only and no-timing variants; fake `transcribe-cli` printing transcribe.cpp `words:`/`tokens:` lines. Assert: selected frame ∈ anchor window; new-ink sharp frame wins; blur at anchor → sharp pre/post alternate; all blurred → `no_clear_frame`; camera off → `frame_not_buffered` with zero frames and no later frame; pin eviction → `anchor_evicted`; 60 s overflow → demotion + typed outcome; two devices → `ambiguous_reference`.
- **Quality / derived-view path (Addendum 4):** scripted glare/shadow/off-angle/low-dpi frame → `frames.resolve {views:"auto"}` yields `degraded` + deterministic `derived_views` (unique `view_id`, `from_frame_id`, `ops`, `sha256`, `measurement_ok:false`), `selected.view_id` set and original retained; scripted motion-blur frame → no "sharpened" fix, sharp in-window alternate selected with `primary_rejected`, or `no_clear_frame` with `attempts`; a blur/sharpen view can never pass the sharpness gate; measurement/sensor tools reject a `view_id` as input (typed `derived_view_not_measurement_source`); OCR output stored as `ESTIMATES` observation, never a measurement; clearing/evicting the source frame invalidates its views; `view_id` is stable and deterministic for the same source bytes + ops; repeated diagnosis/retry bounded (≤ 3 views, ≤ 2 alternates); audit has `view_derived`/`view_attached` with ids and never pixels.
- **Property tests (proptest):** every returned frame inside `[anchor−pre−u, anchor+post+u]` unless explicit `latest`/`nearest`; never other epoch/device; ids unique/sorted; resolve idempotent (byte-identical for same inputs/index); ranking deterministic and insertion-order invariant after tie-break; pin bytes ≤ caps; eviction order; `lead_trim_ms` round-trip; deictic extractor never anchors on fillers, corrections pick the last span, phrase union contiguous; every derived view has a parent `frame_id` present in the same result and `measurement_ok:false`.
- **Scenario/E2E (loopback relay + bridge + mock agent/speech, fake provider):** `voice_start` → pin; `voice_stop` → mock ASR with timings → `frames.resolve` provenance; egress declined → fake provider records zero image parts; audit has ids/sha not pixels/audio; legacy `SCF1`/`SCA1` → `capture_basis:"arrival"` and coarse labels; headless Chrome fake camera/mic checks AudioWorklet + rVFC feature detection and SCF2/SCA2 encoding (rVFC `captureTime` not asserted in headless).

### 8.2 Must measure on real phones (iOS Safari + Android Chrome; A0/A4) before claiming

1. **A/V sync error:** LED/stopwatch flash in view + click/beep at known instants, 30 repetitions;
   error = mapped `capture_ts(audio onset)` − mapped `capture_ts(video flash)`; target ≤ 40 ms p95
   (0.5 frame @12 fps).
2. **λ_a input latency** per device (loopback click/acoustic round-trip) and within-session stability;
   rVFC `captureTime` presence/accuracy vs LED truth; AudioWorklet `currentTime`↔`performance.now()`
   pairing; sample-rate honoured (16 kHz vs 48 kHz) and resample drift.
3. **Clock estimator:** `rtt_min`/residual on 2.4/5 GHz WiFi and hotspot; affine error vs truth over
   10 min; behaviour across background/lock/resume, audio interruptions, page reload.
4. **Latency:** `voice_stop` → ASR done → resolve → attach p50/p95 per model (Parakeet unified-en-0.6b,
   tdt-0.6b-v3, moonshine baseline); `ingest_jitter` p50/p95/p99; desktop frame-scoring cost.
5. **Selection accuracy:** ≥ 30 scripted pointings at marked targets (hand, pencil tip, finger) —
   top-1, top-3, abstain rate, wrong-silent rate (must be ~0 by gate); blur rejection precision/
   recall; word-mode vs VAD-estimate anchor error.
6. **Frame bytes** for real paper scenes (960×540 and 1280×720 JPEG q0.8) to finalise pin budgets.

## 9. Phasing (each slice shippable and tested offline)

- **A0 — measure/instrument (no behaviour change):** relay session clock + `ingest_ts_us`/`session_t_us` on stored frames; probe script for rVFC `captureTime`, AudioWorklet timing, λ_a; confirm pinned `transcribe-cli --timestamps word` output on Parakeet; real frame sizes.
- **A1 — capture-accurate timestamps + clock sync:** `SCF2`/`SCA2` + `clock_id`/`stream_epoch`; `time_sync`/`clock_sample`/`clock_report` on `/ws/phone`; estimator, tiers, uncertainty in state/API; page stamping via AudioWorklet 20 ms (shared `getUserMedia` audio) and rVFC `captureTime` with honest proxy fallback; camera lane stops MediaRecorder; legacy → `arrival`. Speech: `Transcript.timings` (`--timestamps word`; whisper-rs segment timestamps; VAD+char fallback `estimated`); `scarpa.phone.audio/2` timing fields; `asr_ack` purge.
- **A2 — pin + deictic anchor + quality diagnostics + `frames.resolve` (text-only agent):** ring pin-exempt/time-bounded rework; pin on `voice_start` (1.5 s pre / 1.2 s post, 48 MiB/talker, demotion for long utterances); deictic extractor on raw word list + cleanup index mapping; ranking, gates and the `quality` diagnostic block (`verdict`, `measurement_ok`, `suggested_fix`; occlusion/glare/effective-dpi metrics); in-window alternate selection; `frames.resolve` (metadata, provenance, typed outcomes, `attempts`, audit); no images yet, no derived views yet.
- **A3 — vision + sensor-toolbox views + consent + provenance UI:** provider image parts (agent-providers memo), `look_at`, sensor-toolbox derived views on anchor frames (rectify/crop/contrast/binarise/channel/overlay/OCR input; depends on visual-sensors memo; `view_id` scheme, `measurement_ok:false`, `view_derived`/`view_attached` audit), `frames.resolve {views:"auto"}`, per-session egress consent, `ask_user` candidate crops, phone/desktop provenance chip and "moment pinned" marker, caption cache, `Reference` memory across turns, local `sensor_diagnosis`/`sensor_request` rows.
- **A4 — field tuning + optional tiers:** thresholds/rolls from lab data (incl. enhancement/OCR value vs false confidence, blur rejection), half-res demotion tier (if needed), opt-in rewind `origin:"rewind"`, en+zh lexicon, passive clock samples on acks.

## 10. Open questions for the principal

1. **Alignment vs frame rate:** 12 fps = 83 ms period and that is our word-mode target; is 24 fps while talking worth ~2× bitrate (~42 ms), or is 1–3 frames around the phrase enough for pointing?
2. **Timing-capable default model:** word timing exists for Parakeet (English) but not Moonshine/Qwen3/Cohere. May the voice-first default prefer a timing-capable model (Parakeet unified-en-0.6b / tdt-0.6b-v3), with other models labelled coarse?
3. **Pin budget for long utterances:** accept 48 MiB/talker full-res (~20 s, oldest demoted → `anchor_evicted` + thumbnail), or add the half-res demotion tier (relay JPEG encode, ~25 MB for 60 s)?
4. **Blurry moment:** only ask to re-point, or may the agent offer the nearest sharp frame *outside* the window as an explicit labelled "that's 1.2 s later — use it?" choice (never auto-selected)?
5. **Deictic image count:** default 2 frames (primary + alternate) per deictic phrase, or 1 to minimise cloud egress/tokens?
6. **Vision provider for `look_at`:** local VLM vs opt-in cloud; consent per session or per turn?
7. **Lexicon scope:** English-only deictic lexicon in v1 (with project vocabulary), or must Chinese/CJK demonstratives ship in the first slice?
8. **Opt-in rewind:** is the 20–30 min H.264 disk rewind needed for "look back at what I said 10 minutes ago", or is pin + moments + thumbnail index enough for v1?
9. **Derived views by default:** when the anchor frame is fixably degraded (glare/shadow/off-angle), should the default turn attach the enhanced/cropped view (with the original always named and retrievable), or always attach the original and let the agent call the sensor toolbox for a view? Cap on views per turn (suggest ≤ 2) and whether overlays/OCR crops may be auto-attached to a vision model or only on explicit agent request?

## 11. Sources (web facts checked 2027-01-01; UNVERIFIED items flagged above)

- transcribe.cpp: https://github.com/anomalyco/transcribe.cpp (family capability table), `include/transcribe.h` (timestamp kinds, AUTO, `returned_timestamp_kind`), `examples/cli/asr.cpp` (segments/words/tokens `t0_ms`/`t1_ms`, token `p`, `--batch-jsonl`), `docs/models/parakeet.md` (token timestamps at encoder frame rate), `docs/models/moonshine.md` (no timestamps); `--timestamps word` JSON validated vs NeMo: https://github.com/handy-computer/transcribe.cpp/blob/main/docs/porting/families/parakeet.md ; 80 ms encoder-frame explainer: https://gist.github.com/ArturWierzbicki/3a5e21740703103e0a89a51428a862a6 .
- Whisper: `-ml 1`/`--dtw` https://github.com/ggml-org/whisper.cpp/blob/master/examples/cli/README.md ; token t0/t1 https://github.com/ggml-org/whisper.cpp/blob/master/include/whisper.h ; whisper-rs segment timestamps https://docs.rs/whisper-rs/latest/whisper_rs/struct.WhisperSegment.html .
- Browsers: WebCodecs presentation timestamp origin https://www.w3.org/TR/webcodecs ; `VideoFrame.timestamp` https://developer.mozilla.org/en-US/docs/Web/API/VideoFrame ; rVFC `captureTime` https://wicg.github.io/video-rvfc and https://developer.mozilla.org/en-US/docs/Web/API/HTMLVideoElement/requestVideoFrameCallback ; `getOutputTimestamp` https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/getOutputTimestamp ; AudioWorklet `performance.now()` https://developer.mozilla.org/en-US/docs/Web/API/AudioWorkletGlobalScope/performance ; MediaRecorder timing https://developer.mozilla.org/en-US/docs/Web/API/MediaRecorder/dataavailable_event ; `MediaStreamTrackProcessor` support https://github.com/mdn/browser-compat-data/blob/main/api/MediaStreamTrackProcessor.json ; Moonshine upstream word timestamps (not via transcribe.cpp today) https://github.com/moonshine-ai/moonshine/blob/main/docs/word-level-timestamps.md .
