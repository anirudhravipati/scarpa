# Vision events and frame retrieval — what is said selects the moments

Design memo (ML/vision systems), 2027-01-01. Design-only: no product code/contract/test changes.
Read: `_brief.md`, `_addendum-agent-follow-me.md`, `_addendum-av-sync.md`, `docs/north-star.md`, `docs/paper-loop/{README,phone-interface,relay,agent-sdk,speech}.md`,
`docs/research/{speech,relay-build,relay-phone-build}.md`, `loop/sense/src/image.rs`, `loop/relay/src/{ring,state,protocol,interface}.rs`,
`loop/relay/assets/index.html`, `loop/agent/src/{context,provider,tools,proposals}.rs`, `loop/bridge/src/bridge.rs`.
Tags: **(measured)** = read from repo code/reports; **(E)** = estimate to measure before claiming.

## 1. Verdict

1. **Do not build a 20–30 minute full-rate video ring.** "A few hundred MB for 20–30 min" is off by
   ~5–10× for the current JPEG stream, and continuous video at rest conflicts with the relay's
   "no camera/mic data persisted unless `--out` requested" rule (`docs/paper-loop/relay.md` §Privacy;
   `docs/research/relay-build.md:231–232` already flags unbounded `--out` growth).
2. **Build a layered event store instead:** (a) the existing short in-memory frame ring in the relay,
   **pinned immediately when a speech/phone/trigger anchor opens** (pre-roll 3–5 s); (b) an always-on
   **low-cost temporal index** (1–2 fps 160×90 thumbnails + 64-bit perceptual hash + cheap scores)
   covering 20–30 min for ~8–16 MB (E); (c) **speech-anchored / tap-anchored / agent-requested
   moments** that promote a handful of full-resolution frames + metadata into a bounded moment store;
   (d) on-demand `camera.look` / `frames.resolve` retrieval by frame/moment/utterance/**word**/time-range/
   observation id; (e) **word-level utterance timing on one synced session clock** so deictic words
   ("look at **this** here") anchor the frames that show what the architect pointed at (§6).
3. **Retrieval is a general primitive, not a follow-me pipeline.** The addendum is explicit: "follow
   me" is a stress case of a general intern-level agent. Speech-highlighted moments, explicit phone
   taps, and explicit look requests all resolve through one timeline/index and one `frames.resolve`
   API; nothing is hard-coded to follow-me.
4. **The agent never receives continuous video.** It gets bounded metadata (timeline digest,
   utterance/moment/observation ids, calibration state, deterministic sensor results) and, only when
   needed, a few downscaled JPEG image parts (≤ 2–3 per turn; ≤ 6 per explicit look). Pixels are for
   naming/describing/proposing; coordinates, lengths, counts and intersections come from
   `scarpa-sense` + the Blood kernel only.
5. **Incremental paper observations are deterministic snapshots + diffs**, tied to a frame id and a
   calibration state; a VLM may describe them (`ESTIMATES`), never measure them.
6. **A/V sync is a first-class clock contract, not a heuristic:** capture-time timestamps (phone
   monotonic) mapped to one desktop session clock via measured offset/drift; target alignment error
   ≤ 1 frame period (83 ms at 12 fps; 33 ms at 30 fps). Deictic frame choice is deterministic and
   returns a best frame + contact sheet + explicit `ambiguous` flag; the agent asks rather than
   guessing, and VLM pointing regions are coarse words only — never coordinates (§6).
7. **The agent gets a deterministic visual sensor toolbox — views, not measurements.** Crop/zoom,
   paper rectification, enhancement presets, overlays, OCR and quality diagnostics run in local Rust
   on selected frames; every derived image has `scarpa.view/1` provenance and the label "derived
   view — not a measurement". OCR text is an observation/`ESTIMATES`; numbers still come only from
   `scarpa-sense`/`scarpa-trace`/Blood. Quality metrics are shared with deictic ranking, and agent
   sensor feedback + self-diagnosis are recorded locally (no telemetry) (§9).

## 2. The principal's rolling buffer: what is true, what to change

Current stream facts: default 1280×720 JPEG q0.8 (phone canvas `index.html:2277`) at 12 fps
(`loop/relay/src/protocol.rs:36–38`); relay ring defaults 8 frames / 64 MiB (`protocol.rs:41–42`,
`ring.rs:36–63`); frames are opaque bytes to the relay (no decode). Phone stamps `Date.now()*1000`
into `SCF1`/`SCA1` headers (`index.html:2292`, `:2343`); relay adds `received_at_ms`
(`ring.rs:17–19`) — the only common clock.

**Capacity math** (frame size is the unmeasured variable; relay tests used synthetic 120 KB and 1 MB
payloads, `relay-build.md:186–187`; a real plan-drawing frame must be measured):

| Material | Rate | Unit (E) | 30 s | 30 min |
|---|---|---:|---:|---:|
| Full 720p JPEG q0.8 ring | 12 fps | 200 KB (range 120–350 KB) | 72 MB (43–126) | **4.3 GB** (2.6–7.5) |
| 64 MiB ring at 200 KB/frame | 12 fps | — | **~27 s** | — |
| Index thumb 160×90 JPEG q0.5 | 1 fps | 4 KB (3–8 KB) | 0.12 MB | **7.2 MB** (5.4–14.4) |
| Index thumb | 2 fps | 4 KB | 0.24 MB | 14.4 MB |
| Signature per frame (dHash, luma, motion, scores) | 12 fps | ~80 B | 29 KB | 1.7 MB |
| Retained moment (4 full + 4 thumbs) | per utterance | ~1 MB | — | 50 moments = 50 MB (cap) |
| Encoded VP9/WebM 720p ~1 Mbps (optional) | — | — | 3.75 MB | 225 MB |

To fit 300 MB in 30 min you need 167 KB/s = **14 KB per frame at 12 fps** — a ~320×180 index, not
video. A coded video buffer (225 MB/30 min at 1 Mbps, E) is technically feasible on desktop disk but
requires continuous upload, a Rust demux/decode path for scrubbing, and is effectively 30 min of
continuous recording — an opt-in feature at most, not the default.

Where each piece could live, and why not:

- **Phone RAM/IndexedDB:** mobile browsers kill background tabs/camera when locked; hundreds of MB in
  JS memory is unreliable; 30 min of full-rate JPEG append is ~2.6–7.5 GB of flash writes and heat per
  session; IndexedDB quota/private-mode varies. The phone stays a sensor (one embedded page,
  `relay.md` §Protocol). The only phone-side buffer worth considering later is a small (≤ 10 s) encoded
  chunk cache for WiFi-drop recovery — defer.
- **Relay RAM:** right place for a **short** ring plus the long **thumbnail index**; both volatile and
  cleared on stop/revoke/session end. A 30-min full-rate ring in RAM is a large memory dump/privacy
  surface and breaks the relay's memory bounds (`relay-build.md:199–200`).
- **Desktop disk:** only for opt-in retained moments/captures with explicit consent, TTL and a bounded
  directory; never default. `--out` must not be reused for rolling capture.

**What to keep from the principal's idea:** the *ability to look back* and the *pre-roll before a
spoken highlight*. Both are satisfied by pinning early on `voice_start`/tap (Section 3) plus the
20–30 min thumbnail index; full-quality frames exist only for anchored moments.

## 3. Architecture (proposed)

```
PHONE page ──SCF1 frames──▶ RELAY (sensor edge)                     BRIDGE / AGENT HOST (desktop)
  camera + mic             frame ingest ─▶ short ring (RAM)            intents/events; ASR + word timing
  camera_mark {seq,roi} ─▶ thumbnail + dHash + scores (1–2 fps)       on voice_start: pin pre-roll
  capture_ts_us + ping ──▶ trigger events (dwell/scene/paper)          on voice_stop+ASR: anchor+rank
  ◀─ camera_mode/still ──  index (20–30 min) + moment store           context: digest + selected frames
  ◀─ clock_sync ─────────  /api/camera/{timeline,frames,moments,look}  frames.resolve/look_at → attach
```

- **Relay (or a new `loop/camera` module inside it):** receives frames, decodes a thumbnail with the
  pure-Rust `image` crate pin already used by `loop/trace` (`=0.25.10`, features png/jpeg/tiff; or
  shared kernels factored into one vision module, §9.1),
  computes deterministic signatures (dHash 64-bit on 9×8 luma, mean/variance, motion = Hamming vs
  previous, Laplacian variance sharpness, low-res paper-quad confidence via the `loop/sense` algorithm),
  keeps the short ring + index, emits trigger events, serves frame metadata and bytes on the loopback/
  token control API. Relay stays the source of frame truth; works even if the bridge/UI is slow.
- **Bridge:** owns speech/agent orchestration. On `voice_start` (already emitted at
  `loop/bridge/src/bridge.rs:1623`) it asks the relay to **pin** the last pre-roll (default 3 s,
  configurable 1–5 s) and accumulate candidates while the button is held; on `voice_stop`
  (`bridge.rs:1629`) it closes the window (+1.5–2 s post-roll, since people often bring the thing into
  view after saying "look at this") and holds it until ASR resolves. After ASR it requests ranked
  candidates, decides relevance, and promotes a moment. Pinning at `voice_start` makes the ring
  independent of ASR latency and the 60 s PTT cap (`interface.rs:52–54`): ring only needs
  pre-roll + event latency (~10–15 s at 200 KB/12 fps ≈ 24–36 MB, E).
- **Phone:** unchanged capture path; add JSON intents `camera_mark {frame_seq?, roi?}` (tap on
  viewfinder, optional normalized ROI as a user indication, not geometry), optional `camera_still`
  request/response for a full-resolution still, and an honest buffer indicator ("last 15 s in relay
  memory + 30 min low-res index" or a details sheet). Keep the asset minimal (`index.html` is ~136 KB
  now, `relay-phone-build.md:663`).
- **No video recording, no audio retention change.** Audio remains memory-only per `speech.md`; no
  continuous raw-audio ring exists for sync — sync uses utterance/word timestamps + transcript + frames
  (§6).

## 4. Timeline, clocks, and proposed schema

**Clock.** One canonical session clock: `t_ms: u64`, milliseconds since relay session start
(`Instant`-based), stamped at ingest on the desktop. Session id `s-<hex8>` + `started_unix_ms`
(desktop wall clock) identify a session; relay restart = new session, old ids refuse typed. Every
frame and audio chunk carries three times: **`capture_ts_us`** (phone monotonic capture time — video
grab / first audio sample; proposed header addition, today's phone `timestamp_us` is only
`Date.now()*1000` stamped at send, `index.html:1722`, `:2292`), **`ingest_ts_us`** (desktop relay clock) and
**`session_t_ms`** = capture time mapped to the session clock via measured phone↔desktop offset/drift
(§6.1). `client_ts_us` (old wall-clock field) stays for diagnostics only. `voice_start`/`voice_stop`
already carry desktop `at_ms` (`interface.rs` `InterfaceEvent`); `Utterance` today has `duration_ms`
and `created_seq` but **no start timestamp** (`interface.rs:679–688`) — add window bounds and
word-level timing (§6.2). ASR silence trimming (`loop/speech/src/dsp.rs` `trim_silence`) must
propagate trim offsets (start/end samples) so word times map back to capture time; today they are
lost.

**Ids.** `frame_id = "f-" + session_id + "-" + ingest_seq` (u64, 1-based like `ingest_seq` in
`ring.rs`); `content_sha256` stored for dedupe/integrity; id remains valid after eviction as a
tombstone. `utterance_id` (relay), `observation_id`, `moment_id`, `trigger_id` are session-scoped.

**Proposed schema `scarpa.camera.events/1`** (versioned independently; JSON snapshot + append log):

```
{ schema, session_id, session_started_unix_ms, clock:"relay_monotonic_ms",
  caps:{ring_ms, index_ms, moment_max_bytes, moment_ttl_ms},
  frame: { frame_id, device_id, session_t_ms, capture_ts_us, ingest_ts_us, client_ts_us,
           width, height, format, bytes, sha256,
           scores:{motion, sharpness, paper_conf} | null,
           calibration:{ state:"known"|"unclaimed", paper_mm?:[w,h], source? }, variant:"full"|"thumb" },
  window: { window_id, utterance_id?:u64, device_id, t_open_ms, t_close_ms, trigger:"voice"|"tap"|"agent"|"trigger",
            marker_terms?:[string], candidate_frame_ids:[frame_id], state:"open"|"closed"|"resolved" },
  utterance: { utterance_id, device_id, t_start_ms, t_end_ms, speech_from_ms?, speech_to_ms?,
               text_raw, text_clean, timing_source:"asr_words"|"asr_segments"|"estimated_linear"|"none",
               words?:[{text, from_ms, to_ms}], anchors?:[{phrase, from_ms, to_ms, word_from, word_to}] },
  observation: { observation_id, frame_id, t_ms, device_id,
                 calibration:{state, paper_mm?, note},   // paper pose/homography stays relay/kernel-side
                 sensed_ref?: {sha256, calibration, residual_um_max, entity_count}, // scarpa.sense drawing
                 diff_ref?: {prev_observation_id, added, moved, removed, residual_max_um},
                 stable_ms, note },
  moment: { moment_id, window_id?, observation_id?, t_from_ms, t_to_ms,
            frames:[frame_id], thumb_frame_id?, selected_by:"utterance"|"tap"|"look"|"trigger",
            evicted:false } }
```

Timeline event kinds: `camera_started/stopped`, `device_disconnected/reconnected`, `utterance_open`,
`utterance_close`, `utterance_text`, `camera_mark`, `dwell`, `scene_change`, `paper_found/lost`,
`calibration_change`, `observation`, `moment_promoted`, `frame_evicted`, `index_evicted`,
`agent_look`. Eviction writes a tombstone `{evicted_before_ms, kind}` so misses are typed.

**Retention/eviction.** Ring: bytes-capped (keep 64 MiB default), oldest-first, pinned frames exempt
until their window resolves or TTL. Index: 20–30 min or ~32 MiB cap (E: 2 fps × 30 min = 14.4 MB),
oldest-first; one thumbnail per second is enough for "what was on screen at t". Moments: default TTL
10 min after last reference, cap 64 MiB, LRU; cleared immediately on `camera_stop`, token/device
revoke, session end, project close. Requested moment evicted → typed refusal
`moment_evicted {requested_ms, horizon_start_ms, nearest_thumb?:frame_id}`; the agent may offer the
low-res index thumbnail labelled "thumbnail only — not measurement quality", or ask the architect to
point again. Never silently substitute a different time.

## 5. Triggers and ranking (deterministic, no LLM per frame)

- **Speech (primary):** utterance boundaries open/close windows before ASR; after ASR, deterministic
  marker lexicon scores the text (data-driven list, project vocabulary reusable from `speech.md`):
  deictic/pointing ("this", "here", "look", "see", "that corner", "over here", "spot"), drawing nouns
  (wall, corner, window, door, dimension, grid, level, note, line), corrections ("no", "actually",
  "wait"), question words. Markers are a **ranking/attachment hint**, not a hard semantic classifier;
  "set layer A" still produces an utterance window record but likely no image attachment.
- **Explicit phone:** tap viewfinder / capture button → `camera_mark` pinning nearest frame (prefer the
  page's `frame_seq` → ingest mapping) ±0.5 s and a short pre-roll; pinch-zoom ROI is a user hint.
- **Stability/dwell:** motion score (dHash Hamming on consecutive thumbs) below threshold for
  ≥ 0.4–0.8 s → steady-frame candidate (best measurement candidate; also avoids motion blur).
- **Scene change:** large dHash jump → keyframe; new paper/object in view.
- **Paper/calibration:** low-res paper-quad confidence transitions (`paper_found/lost`) and
  calibration state changes split provenance epochs; frames across an epoch boundary are never
  pooled into one measurement.
- **Content proxy:** sharpness = variance of Laplacian; stroke density on rectified low-res = hint only
  (trigger/ranking heuristic, never reported as a measurement). Full deterministic sensing happens
  only on a promoted full-res frame via `scarpa-sense image` (see §8).
- **Ranking a window** (weights are documented heuristic constants, not claims): stability 0.30,
  sharpness 0.25, paper-quad coverage/confidence 0.20, temporal alignment to the marker peak or
  `voice_stop` 0.15, novelty vs already selected 0.10. Select ≤ 4 frames per utterance (≤ 6 for
  explicit look) with diversity (temporal spacing ≥ 0.5 s or dHash Hamming ≥ 10 bits). Output is a
  deterministic ordering given identical inputs; tests pin it. When an utterance contains a deictic
  anchor, the anchor-window weights in §6.3 replace these for that anchor.

## 6. A/V sync and deictic frame selection ("look at this here")

This is the mechanism that makes "the camera just talks" understand pointing; it applies to every
request (question, edit, check, explanation), not a special mode.

### 6.1 Clock model and sync protocol

- **Three times, one canonical clock.** Each frame and audio chunk carries `capture_ts_us` (phone
  monotonic, at video-frame grab / first audio sample), `ingest_ts_us` (desktop relay monotonic at
  receive) and `session_t_ms` (capture time mapped onto the relay session clock). Today the phone
  stamps `Date.now()*1000` when it sends (`index.html:1722`, `:2292`) — a wall clock that can jump,
  and after async `canvas.toBlob` JPEG encode (est. 10–40 ms, E), so it is neither capture time nor
  monotonic. Proposal: phone sends `performance.now()`-based capture timestamps (video:
  `requestVideoFrameCallback` capture/presentation time, or `performance.now()` around `drawImage`
  before `toBlob`; audio: `AudioContext.currentTime` at the chunk's first sample →
  sample-accurate), plus a stable `clock_id` per page session. Wire change = protocol v2 header
  fields or a `clock_sync` JSON control (decision for the protocol owner, not fixed here).
- **Offset + drift estimation.** Extend existing `ping`/`pong` (`index.html:1005`) to a four-timestamp
  `clock_sync {t0 client send, t1 server recv, t2 server send, t3 client recv}` every 2–5 s; phone
  computes `offset = ((t1−t0)+(t2−t3))/2` in phone time, keeps a sliding median (last 9 samples) and
  drift slope over ~60 s, and attaches `{clock_id, offset_us, drift_ppm, jitter_us}` to chunks or
  periodically via control. Relay maps `session_t_ms = capture_ts_us + offset_us + drift_correction −
  session_start`. LAN paths are near-symmetric; residual bias ≤ ~half up/down asymmetry, likely
  < 30–50 ms (E). No phone clock is trusted for ordering or retention; relay `ingest_ts_us` is the
  backstop when a client has no capture time (pre-v2 page) and a sanity clamp (mapped time must lie
  in `[ingest − max_transit, ingest + max_skew]`, else fall back to ingest and flag `sync_degraded`).
- **Alignment target.** ≤ 1 frame period between mapped spoken-word time and the frame grid (83 ms at
  12 fps; 33 ms at 30 fps burst); ≥ 90 % of frames within band after warm-up (E, to measure). Word
  timestamps carry their own uncertainty (ASR token timestamps typically ±20–100 ms, E) — report it.
  Capture time (not ingest) removes JPEG-encode and WiFi-queue variance from the anchor.
- **Audio lifetime:** no continuous raw-audio ring. PTT audio lives only in the active utterance
  (relay `PartialUtterance` → bounded utterance ring 8 × 16 MiB, `interface.rs:61–64`), is
  transcribed, then discarded; sync persists only utterance/word timings + transcript + frame index.
  Audio chunks are PCM16 16 kHz; `trim_silence` offsets must be recorded on the utterance.

### 6.2 Word/phrase timing

- **Utterance record:** `t_start_ms`/`t_end_ms` = PTT press span mapped to session clock;
  `speech_from_ms`/`speech_to_ms` = active-speech span after trim; `words[] = {text, from_ms, to_ms}`
  in session time; `timing_source`.
- **Sources:** (1) ASR word/token timestamps — transcribe.cpp supports `--timestamps`
  (`docs/research/speech.md:161`), but the provider parses only the `text:` line today
  (`loop/speech/src/transcribe.rs`), so word timing is a provider addition (whisper-rs token/segment
  timestamps as fallback; streaming parakeet/nemotron can later give incremental timings). Verify
  per catalog model whether it returns word or segment timestamps. (2) **Deterministic fallback**
  when none: proportional alignment of raw tokens across `speech_from_ms..speech_to_ms` weighted by
  token length (optionally VAD/energy segments from the existing silence trim),
  `timing_source:"estimated_linear"` with wider stated uncertainty — never present estimated timing
  as word-accurate. (3) Cleanup must not break timing: time the **raw** tokens (fillers, notes
  commands, self-corrections included) and map cleaned text back by token index; add a
  token-alignment map to `cleanup` output (today it returns only strings, `loop/speech/src/cleanup.rs`).
- **Deictic anchor extraction (deterministic):** data-driven lexicon (extendable with project
  vocabulary as in `speech.md`): demonstratives/place ("this", "these", "that", "those", "here",
  "there", "right here/there", "over here"), attention verbs ("look", "see", "spot", "point"),
  phrases ("look at this", "here on the paper", "this corner/wall/line/dimension", "what about
  this"), corrections ("no, this one", "actually here"). Anchor interval per deictic = union of its
  word intervals (`anchor_from_ms..anchor_to_ms`); **"look at this here"** anchors on the deictic
  words ("this"…"here"), not the whole sentence. Multiple deictics ("this wall … and that window")
  yield multiple ordered anchors with word indices; the agent resolves each separately or asks.
  Adjacent drawing nouns are kept as `phrase` labels (no semantic guessing beyond the match).
- **Pre/post-roll and pinning:** anchor window = `[anchor_from − pre, anchor_to + post]` clamped to
  the pinned utterance window; defaults pre 1.2–1.5 s, post 1.0–1.5 s (gesture/hand often leads the
  word; camera settles just after it), configurable; fallback is the broader utterance window
  `[t_start − 3 s, t_end + 2 s]`. Frames are pinned at `voice_start`, so ASR latency never loses the
  anchor; if word timing arrives late, resolve with the fallback first and refine when timings land
  (provenance notes the refinement).

### 6.3 Frame selection for deixis (deterministic)

- **Candidates:** all frames in the anchor window (≈ 36 at 12 fps for ±1.5 s) from the pin buffer
  (full-res) with index signatures. Ranking weights (documented heuristics, not claims; tune after
  measurement): temporal proximity to the deictic anchor (falloff over ±1.5 s) **0.30**;
  stability/motion **0.20**; sharpness (Laplacian variance) **0.20**; paper-quad confidence/coverage
  **0.15**; ink/stroke novelty vs previous observation/selection (the just-drawn line is new)
  **0.10**; calibration known (boosts measurement candidacy only) **0.05**. Hand/pencil occlusion is
  not reliably detectable deterministically — motion approximates it and the VLM can note it in prose.
- **Output:** `best_frame_id` (top score) + `contact_sheet` = top K=3 (≤ 4) diverse frames (spacing
  ≥ 0.5 s or dHash Hamming ≥ 10 bits), always including the frame nearest the anchor peak (so the
  instant just after the word is never absent), each with time/scores/provenance.
- **Ambiguity → ask, never guess silently:** `ambiguous:true` + reasons when (a) top scores are within
  a margin (e.g. < 0.08) while top-2 frames differ in content (dHash distance), (b) multiple deictic
  anchors compete for one "it", (c) paper quad/calibration changes inside the anchor window, (d) the
  anchor-nearest frame is blurry/moving while a later steady frame is in view. On `ambiguous` the
  agent inspects the contact sheet (if vision is available and the description suffices) or asks a
  clarifying question referencing sheet/times ("the frame at 12.3 s or 13.0 s?" / "which corner —
  tap it on the phone"); if one frame is clearly steady/sharp and sensor/VLM agree, act without asking.
- **Pointing/pencil region (VLM only, never numbers):** the VLM may describe an approximate region in
  words/coarse categories ("pencil tip near the upper-left, beside the hatched wall"; structured
  field limited to a coarse enum `upper_left|upper_center|…|center|lower_right|unclear` or free
  text) — **no pixel coordinates, no normalized bbox, no mm/cm**. Tagged `ESTIMATES (visual
  description)`; never fed to the kernel or measurement. A phone tap/pinch ROI is
  `architect_indication (user hint)`, not geometry. Exact regions come from sensed entities: the
  observation at that moment gives entity ids; the agent correlates the coarse description with
  added/changed sensed entities and proposes over ids, or asks if correlation is unclear.

### 6.4 Interface: `frames.resolve` / `look_at`

- **Refs:** `{utterance_id, anchor?:"deictic"|word_index|[from,to], pre_ms?, post_ms?, k?}`,
  `{word_ref:{utterance_id, word_index}}`, `{range:{from_t_ms, to_t_ms}}`, `{moment_id}`,
  `{frame_id}`, `{observation_id}`, `{latest:true}`, `{query}` (deterministic transcript token match
  → utterance id; ambiguous lists candidates). "Show me 3 seconds before what I said about the south
  wall" resolves deterministically as `query` → utterance/word → `[word.from − 3000, word.from]`; the
  agent uses ids/offsets, never guessed clock times.
- **Returns:** `{resolved:{utterance_id?, anchor_phrase?, anchor_from_ms, anchor_to_ms, window_from_ms,
  window_to_ms, timing_source}, best_frame_id?, contact_sheet:[{frame_id, session_t_ms, scores,
  calibration, provenance}], ambiguous, reasons, evicted, thumbnails_only, quality}` + image parts
  for the chosen frames when the provider supports vision.
- **Honest refusals / quality flags (never silent substitution):** `moment_evicted {requested_ms,
  horizon_start_ms, nearest_thumb?}`; `no_frames {from_t_ms, to_t_ms, reason:"camera_inactive|
  disconnected|before_session_start"}` (if the anchor window has no frames, never quietly use a later
  frame — report the nearest frame time and let the agent/architect decide); `too_blurry
  {best_sharpness, threshold}` — still return the best frame labelled `quality:"poor",
  measurement_ok:false` and suggest holding steady/re-showing (sensor may also refuse or show high
  residual); `thumbnails_only` (index thumb only → description-only, not measurement). Every resolver
  result must prove all returned frames lie inside the resolved window (tested).

### 6.5 Tests and measurements for sync/deixis

- **Fake-clock sync fixtures:** scripted capture timestamps, offset (+137 ms), drift (40 ppm ≈
  2.4 ms/min), jitter (±80 ms), encode delay (20 ms video / 0 audio), loss/reorder; assert
  `|session_t_ms − true capture|` ≤ frame period, monotone mapping, drift compensation, no clock
  mixing, fallback when capture time is absent. Property tests (proptest): anchors ordered and
  within utterance bounds; word times inside speech span; returned frames always inside window;
  determinism.
- **Synthetic pointing scenario:** synthetic sheets (`scarpa-sense synthetic`) + synthetic
  "hand/pencil" blob entering + a new ink stroke at a known frame + scripted transcript word times
  where "this/here" falls at a known instant; assert top-1 is the steady post-stroke frame near the
  word, the novelty term surfaces the just-drawn stroke, multi-deictic/blurry fixtures set
  `ambiguous`/`too_blurry`, and the contact sheet is byte-deterministic.
- **Lab/field measurements (E → real):** real-phone audio/video sync residual distribution and drift
  over 10–30 min (clap/stopwatch or LED landmark); JPEG encode latency distribution; ASR word
  timestamp accuracy per catalog model (`--timestamps`) vs ground truth; deictic pointing hit rate —
  does top-1/top-3 contain the intended frame when an architect says "here" while pointing (field
  protocol needed); sharpness threshold; hand-occlusion effect on top-1.

## 7. Retrieval and how the agent sees frames

One resolver serves arbitrary requests (question, edit, check, explanation, follow-me):

- `frames.resolve` (tool aliases `camera.look` / `look_at`) — **one** general resolver with the full
  ref set in §6.4: utterance + deictic anchor, word ref, time range, moment/observation/frame id,
  `latest`, or deterministic transcript `query`; optional `pre_ms`/`post_ms`/`k` relative to an
  utterance. Returns `{resolved (window + anchor + timing_source), best_frame_id, contact_sheet[],
  ambiguous, reasons, evicted?, thumbnails_only?, quality?}` + image parts when the provider supports
  vision; agent pulls frames on demand, and the bridge receives utterance text + timing + ids in its
  context digest. The agent sees **frame ids, word anchors and times**, never raw video.
- **Turn attachments vs tool:** when a speech window resolves with visual markers, or the architect
  taps, the bridge may attach 1–3 context derivatives (long side ≤ 768 px, q0.7, ~40–80 KB E, not the
  original) to the user turn with a compact caption `[moment m-12: frames f-… at t=123.4 s; paper
  calibration known|unclaimed]` with `resolved.window`/`anchor` times when a deictic word anchored
  it. Everything else is pulled by `frames.resolve`. The agent sees no filesystem paths (sensor calls
  use confined internal refs, as `loop/agent/src/sensor.rs` already does for workspace paths).
- **Provider reality:** `ChatMessage` is text-only today (`loop/agent/src/provider.rs:47–95`; the
  OpenAI-compatible body sends string content, `provider.rs:388–395`), and `MockProvider` is
  scripted. Multimodal image content parts (OpenAI `image_url` data URI, Anthropic image blocks) and
  capability flags belong to the provider work in the agent/addendum memo; vision-events defines the
  frame-side contract. **v1 can ship without any VLM**: `camera.look` returns frame ids, metadata and
  deterministic sensor outputs; a text-only agent can still answer by running the sensor and reading
  its entities. Image attachments light up when the chosen provider supports vision.
- **Budgets/dedupe:** max 2–3 images per turn (default 1–2 when a deictic anchor resolves to a clear
  top frame; up to 3 when `ambiguous` asks for contact-sheet inspection), 6 per explicit look;
  `frames.resolve` result frame list capped at 12 metadata entries. Context builder (`loop/agent/src/context.rs:251`,
  `render_context_bounded`) adds a bounded **camera digest** (last N events, currently open/recent
  window ids). Duplicate suppression: frames whose dHash is within threshold of one already attached
  in this session are replaced by a caption + id; caption cache keyed by `frame_sha256 + model_id`
  (a frame is immutable) so later turns send text instead of re-sending pixels; when the context
  budget is tight, oldest image parts drop first (replaced by `[frame f-… shown earlier]`).
- **What the agent gets for a night of drawing vs a follow-me run is the same mechanism:** timeline
  digest + window/moment ids + selected frames on request. Nothing in the store assumes follow-me.

## 8. Sensor vs agent boundary, honesty register, audit

- **Deterministic only (Rust `loop/sense` + Blood kernel):** paper detection, homography, ink
  skeleton/line fit, `residual_um`, calibration state, coordinates/lengths/areas/intersections/diffs.
  `scarpa-sense image` today accepts PNG and requires declared paper size; `ImageOptions.paper_um =
  None` yields `calibration:"unclaimed"` and no mm claims (`loop/sense/src/image.rs:1–35`, `:76–83`).
  Proposal: make `scarpa-sense image` accept JPEG (share the relay decoder) so a captured frame is
  sensed directly, output `scarpa.sensed/1`, never an LLM estimate.
- **Agent/VLM may:** name and describe visible content, propose commands over exact entity ids,
  ask clarifying questions, draft options, explain sensor output.
- **Agent/VLM may not:** supply coordinates, lengths, angles, counts, intersections or diffs; state a
  measurement from pixels. Any number in a proposal must originate from sensor/kernel command output
  (preview), never from the image.
- **Honesty labels for visual material:** frame/moment/observation capture metadata = `FACTS`
  (provenance: device, `t_ms`, size, sha256, calibration state); deterministic sensor results =
  `DERIVED` with calibration + residual (and `not claimed` for any quantity the sensor did not
  compute, e.g. text/arc recognition absent in v0); VLM descriptions including a coarse pointing
  region ("pencil near upper-left") = `ESTIMATES` (visual description, not a measurement); phone
  tap/pinch ROI = `architect_indication` (user hint, not geometry); geometry/measurements from a
  description = `not claimed`; deferred/estimated word timing (`timing_source:"estimated_linear"`) =
  `ESTIMATES` provenance on the anchor; an architect's spoken answer ("scale is 1:100", "brick") =
  `FACTS` as *declared by the architect* at a named turn/moment (declaration provenance, not
  measured). `PROPOSED` stays for unaccepted plan changes; `PROPOSED` never prints on an issued sheet.
- **Anti-invention rules:** (1) calibration gate — when paper `unclaimed`, the agent must not state
  any dimension and should offer calibration (declare sheet size / tap corners) or run the sensor;
  (2) the observation payload gives the model labels/ids/state, not pixel coordinates or homography
  matrices; (3) measurement questions route to sensor/kernel commands, not to the image; (4) prompt
  instructions state the register; (5) post-check: proposal previews echo the sensor/kernel provenance
  and register line; (6) a VLM description is stored as an `ESTIMATES` observation note, never fed
  back as a fact.
- **Audit:** append to the agent audit JSONL (`agent-sdk.md` §Audit, `.scarpa-agent-log/`) and bridge
  audit: `frames_resolve {actor, turn, request_ref, resolved_window, anchor_phrase?, timing_source,
  frame_ids, times, ambiguous?, quality?, bytes_attached, model_id}`, `observation`,
  `moment_promoted`, `clarification {question, answer, moment_id?, frame_id?, word_index?}`.
  Audit records ids, hashes, times, calibration and register labels — **not raw pixels**; retained
  captures (opt-in) live in a separate bounded capture directory with a manifest, not in the audit log.

## 9. Deterministic visual sensor toolbox, agent feedback and self-diagnosis

Three output classes, kept separate so views never become measurements:

| class | tools | output | register |
|---|---|---|---|
| Measurement sensors (existing) | `scarpa-sense image` (paper quad → rectify → ink → skeleton → line/polyline, `residual_um`); `scarpa-trace fit/check` (ROI, ink threshold, curve fit/check, stats, overlay) | `scarpa.sensed/1`, `scarpa.trace.result/1` in paper µm with calibration + residual | **DERIVED measurement**; only numbers usable in proposals/import |
| Views & observations (new) | `crop`/`zoom`, `upscale`, `rectify`, `enhance` presets, `overlay`, `ocr` | derived image + `scarpa.view/1` / `scarpa.ocr/1` provenance; OCR tokens/boxes | **`derived view — not a measurement`**; OCR = observation/`ESTIMATES` |
| Quality / diagnostics (new; shared with ranking) | sharpness, motion blur, exposure/clipping, glare, paper-quad confidence, occlusion suspicion, effective px/mm (dpi), calibration state, pose drift | `scarpa.quality/1` metrics + `suggested_fix` enum | deterministic diagnostics; occlusion suspicion = `ESTIMATE` |

### 9.1 What exists and what to add

- **Reuse first.** `loop/sense/src/image.rs` already does paper quad detection, 3×3 homography
  rectification (default 1200 px wide, `max_res` ≤ 4000), Otsu ink, 3×3 pinhole close, thinning,
  skeleton→polyline fit with residual/confidence; `loop/trace/src/{image,calib,overlay,stats}.rs`
  already does ROI crop, PNG/JPEG/TIFF luma decode (`image =0.25.10`, features png/jpeg/tiff — the
  JPEG decode dependency already exists in the workspace), Otsu/fixed threshold, curve
  fit/check statistics and a deterministic overlay PNG with legend. Proposal: factor these shared
  kernels into one module/crate (`loop/vision` or `loop/sense` modules) so relay ranking, the
  deictic resolver and agent tools call identical code.
- **V1 tools (the minimal useful set; not a wishlist):** `crop`/`zoom` (ROI = normalized 0..1 rect
  or a coarse region label `upper_left…centre` + optional integer upscale ≤ 3× bilinear; ROI is a
  *look selector*, never geometry); `rectify` (paper flat view from the detected quad; `paper_mm`
  optional — without it the view is readable but `calibration:"unclaimed"` and no mm scale; typed
  `paper_not_found {quad_conf}` otherwise); `enhance` (named deterministic presets, chain ≤ 4:
  `grayscale`, `contrast_gamma`, `invert`, `binarize` Otsu/adaptive, `ink_only` (blue/pencil channel
  emphasis), `flatten_shadow` (divide by background illumination estimate), `denoise_median3`,
  `unsharp`, `deskew` (90° steps + paper-edge angle), `upscale` — model readability only, never a
  measurement input); `overlay` (reuse `loop/trace/src/overlay.rs` pattern: paper quad, sensed
  entity ids/residual labels, trace curve green/red, ROI frame, legend — only numbers the sensor
  computed); `quality` (diagnostics above + suggested fixes); `ocr`; and `sense`/`trace` wired to
  frame refs (full-res originals only).
- **OCR:** behind a trait like `AsrProvider` (`loop/speech` pattern), offline, AGPL-compatible,
  user-installed/verified engine (candidate: Tesseract Apache-2.0 via CLI/binding; licence review
  and a spike needed; no OpenCV/Python). **V1 = printed text only** with per-word confidence and
  boxes; handwriting is an honest limit (typed `handwriting_not_supported` / low confidence) —
  reading handwriting stays with the VLM as `ESTIMATES` or with the architect. Later: optional
  user-downloaded handwriting model following the speech model-catalog rules (user-chosen, SHA-256
  verified, no silent download, licence review).
- **Later, not v1:** arc/circle/text recognition in `sense` (v0 honest limits: none, upright-only,
  no 90/180° resolution, glare/shadow failures), pencil-vs-shadow separation beyond channel
  flattening, junction graph/cleanup, multi-crop tiling for very large sheets.

### 9.2 Calling the toolbox from the agent (frame refs, not paths)

- All tools take a **`frame_id`** (or a resolved anchor ref from `frames.resolve`) — the host
  materialises the retained full-res frame into a confined work file, runs the deterministic tool
  and returns bounded metadata + derived image refs; the agent never sees filesystem paths (same
  confinement as `loop/agent/src/sensor.rs`). Propose one `vision` tool surface added to the
  existing sensor allow-list (`loop/agent/src/tools.rs`, `sensor.rs` currently `dxf|image|trace`):
  `vision.crop`, `vision.rectify`, `vision.enhance`, `vision.ocr`, `vision.quality`,
  `vision.overlay`, `vision.sense`, `vision.trace`; permission-gated by `tools.sensors` in
  `scarpa.agent/1`, typed errors, audited.
- **Returns:** JSON result + provenance/view id + optional derived image part attached to the model
  turn (context derivative ≤ 768 px; full derived view only on request/UI). **Bounds:** ≤ 8 vision
  calls per turn, ≤ 2 preprocessing variants per question, per-call pixel/output/time caps (≤ 4096
  px side, ≤ 4 MiB output), cancel; derived files ephemeral under `.scarpa-agent/work/vision-*`
  with a hash manifest and session TTL, not evidence unless opt-in.
- **Typical chain:** `frames.resolve {utterance_id, anchor:"deictic"}` → best frame →
  `vision.quality` (if poor, try the next contact-sheet frame or request recapture) →
  `vision.rectify` + `vision.enhance {preset:"readable"}` → `vision.ocr` for a note →
  `vision.sense {paper_mm}` for geometry (numbers come only from here) → propose with ids.

### 9.3 Provenance and labelling

- **`scarpa.view/1`:** `{view_id, source_frame_id, source_sha256, ops:[{op, params}],
  engine:"scarpa-vision/1", output:{sha256, bytes, width, height, format}, calibration_state,
  created_t_ms, purpose, label:"derived_view_not_measurement"}`. Same input + params → byte-identical
  output (deterministic, tested).
- **`scarpa.ocr/1`:** `{ocr_id, source_frame_id|view_id, engine, model, version, language, text,
  words:[{text, confidence, box}], overall_confidence, handwriting:"not_attempted|low_confidence|
  unsupported", label:"observation_estimate"}`. **OCR text is an observation/`ESTIMATES`, never a
  `FACT` measurement; numbers OCR reads are never dimensions.** Importing recognised text into the
  plan is only a `PROPOSED` text entity carrying OCR provenance + confidence, accepted by the
  architect; OCR boxes are observation boxes, not geometry.
- **Derived views never feed measurement:** `vision.sense`/`vision.trace` accept only an original
  retained full-res frame id (rectification is recomputed deterministically inside the sensor so
  there is one provenance path); a derived view passed to them is refused typed
  `view_not_measurement_source`. Model captions state provenance: `[derived view crop+contrast of
  f-…; OCR observation — not a measurement]`. Audit records the chain `frame → view ops → OCR/
  quality → statement/proposal`, with hashes, never pixels.

### 9.4 Quality metrics feeding deictic selection

- The deictic ranking (§6.3) uses the **same deterministic `quality` code**: sharpness (Laplacian
  variance), motion/stability, paper-quad confidence/coverage, effective resolution `px/mm` across
  the detected paper (e.g. A4 filling ~800 px ≈ 2.7 px/mm ≈ 68 dpi, E — marginal for small notes;
  report and suggest moving closer), exposure/glare penalty, occlusion-suspicion penalty,
  calibration state. A frame's score is therefore explainable ("rejected: motion high, sharpness
  low; suggested: hold steady"), not a mystery number.
- When the best candidate is quality-poor, `frames.resolve` returns `quality` + `suggested_tools`
  (`rectify`, `crop`, `enhance`, `recapture`) alongside `too_blurry`, so the agent can retry
  deterministically or ask the architect to re-show — never silently pick a bad measurement frame.

### 9.5 Agent feedback and honest self-diagnosis

- **Feedback tool** `sensor_feedback {kind:"missing_tool"|"tool_limitation"|"quality_issue"|"wish",
  detail, wanted?, frame_id?, task_ref?}` — e.g. "I needed OCR for the handwritten note", "could
  not separate the pencil line from the shadow", "a high-contrast crop would help". Stored
  locally append-only (workspace `.scarpa-agent/sensor-feedback.jsonl` + audit, bounded, no
  pixels), aggregated in the Error Inbox / diagnostics ("sensor requests: handwritten OCR ×N"); no
  telemetry/cloud; no automatic installs or downloads. When a diagnosis cause is `sensor_coverage`
  the runtime prompts the agent once to record a feedback item.
- **Diagnosis when the architect says "not up to the mark / not what I'm drawing":** the agent
  inspects (1) `vision.quality` on the frames used, (2) calibration state (paper declared? quad?
  effective dpi, residual from `vision.sense`), (3) sensor coverage (entities found vs ink density;
  known v0 gaps: no text/arc/circle recognition, upright-only, glare/shadow), (4) ambiguity
  (deictic `ambiguous`, multiple anchors, occlusion suspicion), (5) model capability (provider/
  model id, vision on/off, whether images were actually attached — recorded per turn). It writes a
  diagnosis record `{diagnosis_id, turn_id, request_ref, frames:[frame_id], cause:"image_quality"|
  "sensor_coverage"|"calibration_scale"|"ambiguity"|"model_capability"|"not_determinable",
  evidence:{metric/provenance refs}, confidence, label:"estimate", suggested_action:"retry_crop"|
  "retry_enhance"|"retry_rectify"|"recalibrate"|"recapture:<instruction>"|"ask_user"|
  "none_supported"}`.
- The agent may run **one bounded better-sensor retry** (crop+enhance+OCR, or rectify+re-sense) and
  compare; if still insufficient it says honestly what it cannot determine and what would help
  ("handwriting OCR is not supported — please read the note or declare the scale"). Diagnosis is
  `ESTIMATES`, shown in Error Inbox/relay window, never a fact about the drawing, never overwrites
  the plan, never claims a match. **Model capability** is recorded with each turn so "this model
  was text-only / lacks handwriting OCR" is named as the cause instead of blaming the drawing;
  switching provider/model stays the architect's choice.

### 9.6 Tests and measurements for the toolbox

- Byte-determinism for each view preset/overlay/rectify on synthetic sheets; ROI/crop bounds;
  pixel/output caps; view id + hash chain; `view_not_measurement_source` refusal; mock OCR provider
  + small printed-text fixture (real engine gated offline, licence review); quality fixtures
  (synthetic blur, glare, low resolution, occlusion blob) with pinned thresholds; diagnosis record
  + feedback JSONL audit (no network, no pixels); bounded vision-call budget; one-retry limit.
- Measure: OCR accuracy/latency on real printed plan notes and handwritten notes (expect poor —
  state honestly); effective-dpi threshold for line/text readability; filter/rectify/overlay cost
  on this host; whether one better-sensor retry improves architect-rated results.

## 10. Addendum: "follow me", incremental paper observations, and arbitrary requests

"Follow me" is illustrative; the same machinery must serve questions, edits, checks, explanations and
options at any moment.

- **Incremental observations (deterministic, general):** while a camera is streaming, when a frame is
  steady and novel (dwell + dHash scene-change vs the last observation) the relay/bridge can run
  `scarpa-sense image` on the best full-res frame and store an `observation`: `frame_id`, `t_ms`,
  calibration state, sensed drawing ref (hash, entity count, max residual), and — if the paper is
  calibrated and the previous observation is compatible (same session, calibration known) — a
  deterministic diff of sensed primitives (`added/moved/removed`, residual). Uncalibrated paper still
  yields an observation but with no mm claims and no geometry diff beyond "ink changed" as a trigger
  hint (`ESTIMATES`). Text/arc recognition is absent in v0 (`image.rs` honesty notes) — an
  unrecognised note is "sensed as strokes" or missed; the agent asks rather than invents.
- **What the agent receives during a long drawing session:** a bounded digest of recent observations
  and utterance windows (ids, `t_ms`, calibration state, diff summary counts from sensor), plus the
  ability to call `camera.look`/sensor on any observation or moment. For a "follow me"-style run it
  can iterate: observe → import sensed geometry as `PROPOSED` via existing commands → ask the
  architect when scale/material/annotation is unknown → incorporate the answer (declared fact tied to
  a moment/turn) → next observation/diff. This is a stress case of the ordinary agent loop
  (tools = commands + queries + sensors + `frames.look` + `ask_user`), not a separate pipeline.
- **Questions/answers reference moments:** a clarification record carries `{question_id, turn,
  moment_id?, frame_id?, observation_id?, question, answer?, answer_provenance:"architect_voice|architect_chat",
  applied_as}`. Answers are stored as declared facts on the relevant moment/observation so later
  turns and audits can trace "scale 1:100 was declared at t=…, answering frame f-…". Ambiguous
  answers ("that one") resolve against the referenced frame/moment; if none, the agent asks again.
- **Paper pose/calibration state per observation:** the agent gets `calibration.state`,
  declared `paper_mm`, and whether the sheet was stably detected; the homography/quad stays inside
  the sensor/kernel. Continuous pose tracking for the View overlay remains a later slice
  (`phone-interface.md` phase 4); until then each observation is independently detected and
  compatibility is checked, never assumed.

## 11. Quality, transport, retention controls

- **Continuous stream:** default unchanged 1280×720 @ 12 fps JPEG (already negotiated). A "talk/camera"
  profile may lower to 960×540 @ 8–10 fps (proposal) to save WiFi/CPU/index cost; measure first.
- **Full-resolution still:** on tap/dwell/agent request while the phone is live, a `camera_still`
  intent can request one full-resolution frame (up to protocol cap 4096 px side, 8 MiB/frame) for
  promotion to a moment; the measurement candidate is always the best available full-res frame
  (original stream resolution or still), never the 768 px context derivative. Requesting a still only
  helps if the phone is still pointed at the paper; if it already moved, use the ring frame and say so.
- **Where persisted:** nothing by default (ring, index, moments are relay RAM). Opt-in "keep captures
  with project" (Preferences) writes selected moments' originals + `scarpa.camera.events/1` manifest
  to a bounded workspace capture directory with TTL/manual delete; phone shows the buffer/sensing
  indicator with a details view; `camera_stop`/unpair clears memory immediately.

## 12. Failure modes

- **Phone locked/backgrounded:** camera track stops (page already stops on hidden); timeline records
  gap + `camera_inactive`; never serve a stale frame as current — if shown, label age.
- **WiFi loss/reconnect:** gap in `t_ms`; pre-existing ring/index stay valid; a window spanning a gap
  returns `no_frames {from, to, reason:"disconnected"}`; incomplete pre-roll is honest, not padded.
- **Clock skew / phone clock change:** irrelevant to canonical `t_ms`; `client_ts_us` is diagnostic
  only. **Sync degraded** (no capture time from an old page, failed `clock_sync`, drift beyond bound,
  mapped time fails the sanity clamp): fall back to ingest time, set `sync_degraded`, widen the
  anchor window by the jitter estimate — never claim frame-period alignment. Multiple devices: every
  frame carries `device_id`; a window binds to one device; ambiguous look across devices returns a
  typed choice, never merges.
- **No word timing / ASR fallback:** `timing_source:"estimated_linear"`, wider anchor window,
  provenance says estimated; ASR failure keeps the pinned window and trigger/tap path.
- **Deictic ambiguity / blur:** `ambiguous` + contact sheet or a clarifying question (never a silent
  pick); `too_blurry` returns the best frame flagged `quality:"poor", measurement_ok:false` and asks
  to hold steady; a missed anchor-window frame never falls through to a later frame silently.
- **ASR slow/failed/unsupported codec:** window already pinned at `voice_start`; if ASR fails the
  window survives with no text (trigger/tap still works), typed Error Inbox row (`bridge.rs` codec-1
  refusal is already this pattern).
- **Ring/horizon eviction:** typed `moment_evicted` + nearest index thumb option; index miss →
  `not claimed (camera did not retain that time)`; agent asks the architect to show it again.
- **Relay restart:** new session id; old frame/moment references refused typed; persisted captures
  keep old session provenance.
- **Slow decode / oversize frame:** per-frame decode budget (e.g. 15 ms target at 12 fps, E); skip
  scoring and keep the frame (scores null) rather than drop the frame; 8 MiB cap already enforced
  (`protocol.rs:32`). Backpressure drops scoring before frames.
- **Toolbox limits:** `paper_not_found` → view/OCR refused or returned uncalibrated with no mm
  claim; OCR low confidence or handwriting → `handwriting_not_supported`/low-confidence observation
  (never a measurement); derived view passed to `sense`/`trace` → typed `view_not_measurement_source`;
  OCR engine missing/model absent → typed `sensor_unavailable` + Error Inbox row (no silent weaker
  fallback); retries bounded to one better-sensor retry, then honest `not_determinable`.

## 13. Tests and measurements before claiming

- **Deterministic synthetic video + fake clock:** reuse `scarpa-sense synthetic` sheets; script
  sequences (static dwell, pan, blur, paper appears/lost, calibration change) with scripted timestamps
  and a fake `Clock` injected into the camera module; feed frames over the existing localhost relay
  test harness (no real phone/model). Property tests (proptest): monotonic `t_ms`, unique frame ids,
  bytes ≤ caps, eviction order, deterministic ranking, window bounds, clock skew never changes `t_ms`.
- **Behaviour tests:** pin-on-voice_start precedes ASR; ranking prefers steady/sharp over blurred (and
  is byte-deterministic); dedupe/caption cache; budget caps on images per turn; `frames.resolve` by
  utterance id, word ref, deictic anchor, query and time range; anchor frames always inside the
  resolved window; typed eviction; `too_blurry`; clear-on-stop/revoke; audit has ids not pixels; no
  outbound network; mock provider returns scripted observation/diff text. Sync/deixis fixtures are
  specified in §6.5 (fake offset/drift/jitter, synthetic pointing scenario, contact-sheet determinism);
  visual-toolbox/OCR/quality/diagnosis fixtures are specified in §9.6.
- **Must measure (E → real):** 1280×720 JPEG q0.8 bytes for real plan drawings on a real phone;
  relay decode+thumb+dHash+sharpness+paper-score ms/frame on this host; ASR latency end-to-end for
  the chosen model (measured moonshine-tiny: 0.32–0.52 s for 11 s, `research/speech.md:203–215`) plus
  word-timestamp accuracy; real-phone audio/video sync residual and drift; deictic top-1/top-3 hit
  rate; real-phone pin/pre-roll completeness over WiFi; memory/thermal over 30 min streaming; JPEG
  decode licence/performance for the chosen crate.

## 14. Phases

- **Slice 0 (measure):** frame sizes, decode/scoring cost, paper-quad on JPEG, ASR latency + word
  timestamp support, real-phone A/V sync offset/drift (lab). No product change.
- **Slice 1 (timeline + moments, no VLM):** session clock/ids, `capture_ts_us` + `clock_sync`
  offset/drift, word timings (transcribe `--timestamps` or deterministic fallback) + deictic anchor
  extraction, `scarpa.camera.events/1`, relay ring pinning + `camera_mark`, bridge windows on
  voice_start/stop, deterministic anchor-window ranking (best frame + contact sheet + ambiguity
  flag), ranked full-frame promotion, audit, `frames.resolve` metadata + deterministic sensor
  result, synthetic-video/audio/fake-clock/drift tests.
- **Slice 2 (index + triggers + toolbox):** 20–30 min thumbnail/signature index, dwell/scene/paper
  triggers, eviction tombstones, digest in agent context; shared vision kernels factored; V1
  `vision.*` tools (`crop`, `rectify`, `enhance`, `overlay`, `quality`, `sense`/`trace` on frame
  refs) with `scarpa.view/1` provenance and derived-view guard; `sensor_feedback` + diagnosis
  records; OCR spike (engine/licence/handwriting limits) — shipped only if the spike passes.
- **Slice 3 (vision model):** provider image content parts (per agent/addendum memo), turn
  attachments + contact sheets + derived views from `frames.resolve`/`vision.*`, coarse
  pointing-region description (words only), caption cache, token budgets, mock vision tests,
  ambiguity ask-vs-act tests, bounded better-sensor retry.
- **Slice 4 (observations + persistence):** steady-frame deterministic observations and diffs (serves
  follow-me and any "what changed on the paper" question), opt-in persisted captures with consent/TTL
  UI. Optional encoded rolling clip only if Slice 0–2 measurements show a real unmet need.

## 15. Open questions for the principal

1. Is the real need "don't miss what I pointed at while talking" (short ring + index + moments answers
   it) or genuinely "replay 20–30 min at video quality"? If the latter, is an opt-in continuous
   recording acceptable given the local-first/no-persistence default?
2. Should retained moments/captures persist as project evidence after the session (disk, TTL, delete
   controls), or stay memory-only by default?
3. When a full frame is evicted but the low-res index thumbnail exists, may the agent use the
   thumbnail for description (labelled "thumbnail only") or should it always ask the architect to
   re-show?
4. What vision model(s) will be used — local VLM (download/RAM/GPU cost) or opt-in cloud (client
   drawing pixels leave the machine; explicit consent needed per addendum)? Slice 1 works with no VLM.
5. Defaults: utterance pre-roll 3 s / post-roll 2 s, deictic anchor pre 1.2–1.5 s / post 1.0–1.5 s,
   ambiguity score margin 0.08, ring 64 MiB, moment TTL 10 min, index 30 min — confirm or tune after
   field measurement.
6. When the deictic candidates are ambiguous, is a phone "tap the frame/contact sheet" answer
   acceptable, or should Scarpa only ask verbally? (Default proposal: ask verbally + offer phone tap.)
7. OCR scope: is printed-text-only in v1 acceptable (handwriting left to VLM description or the
   architect), and which engine/model choice do you want to evaluate? May derived views (crop/
   enhance/overlay) be shown back to the architect on phone/desktop for confirmation?
8. Are the local `sensor_feedback`/diagnosis records surfaced only in the Error Inbox/diagnostics
   pane, or should they also appear in a periodic local summary? (No telemetry either way.)
