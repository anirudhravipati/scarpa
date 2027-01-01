# Addendum 3 (principal, same day) — audio/video sync and “look at this here”

The principal emphasized this is **really important**:

- Recorded/streamed video and audio must be **properly synced** so that when the architect says
  something like **“look at this here on the paper”**, the system knows which moment/frame of
  the video the words refer to, and picks up the **right frame**.
- The reference can be **deduced from the audio**: the words (“look at this”, “here”, “that
  corner”, “right there”, “this wall”, …) occur at a specific moment while the architect is
  pointing/pencilling on the paper; the frame(s) at/just around that spoken moment (the deictic
  anchor) are the ones that show what they mean. The agent must then look at those frames,
  correlate with the deterministic sensed geometry/paper state, answer/act, or ask a clarifying
  question if the reference is ambiguous.
- This must work for the general architecture-intern agent — not only "follow me" — and is the
  mechanism that makes “the camera just talks” actually understand pointing/deixis.

Design requirements to cover in the relevant memos:

1. **Clock model & sync protocol** — phone audio and video capture clocks, phone↔desktop offset
   and drift estimation, canonical session timeline, per-chunk/per-frame `capture_ts_us` +
   `ingest_ts_us` + `session_t_ms`, jitter/latency compensation, timestamp granularity and
   alignment tolerance target (frame period, word-level ASR timing). No continuous raw-audio
   ring: sync uses utterance/word timestamps + transcript + frames, audio is discarded after ASR
   (or held only within the active utterance).
2. **Word/phrase-level timing** — utterance start/end/commit; word/phrase timestamps or
   alignment from ASR (what transcribe.cpp/Whisper can provide; fallback deterministic
   alignment/estimation); how “this/here” timing is extracted; pre/post-roll around the spoken
   anchor; multi-word phrases and corrections; latency from speech end to ASR text vs frame
   availability (pinning at `voice_start`, pre-roll).
3. **Frame selection for deixis** — given an utterance (and optionally word anchor), select
   candidate frames across the spoken window ± pre/post-roll; rank deterministically (temporal
   proximity, sharpness, paper-quad confidence, stability/motion, ink/stroke novelty, calibration
   state); pick best frame or a small contact sheet; how pointing/pencil/finger is located
   (VLM may describe approximate region only; no coordinates/measurements; deterministic
   geometry remains sensor/kernel); ambiguity handling (multiple candidates → ask “which one?”,
   never guess silently); provenance shown (which frames/times were used).
4. **Agent interface** — general tool (`frame_request`/`look_at`/`frames.resolve`) that accepts
   utterance/word/time/moment/“latest” references and returns frames + provenance; agent
   receives utterance text + timing, pulls frames on demand; how “this” maps to candidates and
   to sensed entities; honest refusal when the moment was evicted/not buffered/too blurry; no
   silent substitution of a later frame.
5. **Tests/measurements** — deterministic fake clock/drift/jitter fixtures, synthetic
   video+audio pointing scenarios, alignment tolerance invariants, property tests; real-phone
   sync error measurement in the lab.
