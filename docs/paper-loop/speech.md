# Speech — local speech-to-text and text-to-speech for the phone agent interface

Goal: the architect holds the phone, presses talk, says what they want, the agent answers in
voice. Local-first by default (drawings and voice are client-confidential); no cloud required.
Audio is never persisted unless explicitly requested. The phone page only captures/plays audio;
all recognition/synthesis happens on the desktop in Rust.

## Chosen approach (v0)

| Role | Choice | Why | Licence / size | Fallback / later |
|---|---|---|---|---|
| **ASR (speech→text)** | **whisper.cpp via `whisper-rs`** with a multilingual GGML model (`base` default for speed, `small` option), Chinese-English-friendly; push-to-talk segment + simple VAD/energy gate | Best accuracy-per-effort offline, pure local CPU/GPU, Rust bindings, multilingual; excellent for short utterances sent on talk-button release | whisper.cpp MIT; Whisper model weights MIT; `base` ~142 MB, `tiny` ~75 MB, `small` ~466 MB | True low-latency streaming later via **sherpa-onnx** (Apache-2.0) streaming Zipformer/Paraformer; cloud opt-in provider behind the same trait |
| **TTS (text→speech)** | **Windows SAPI / OneCore voices** behind a `TtsProvider` trait (`tts` crate or `windows` SpeechSynthesis); output PCM16 16 kHz | Zero model download, offline, good enough for short replies, Windows-first product; streams small chunks right away | OS-provided voices (no redistribution); code MIT/Apache | **Piper** (MIT, ONNX voices; note espeak-ng GPL phonemiser licensing) or **Kokoro-82M** (Apache-2.0) via sherpa-onnx for cross-platform/better voices — licence/voice review required |

- No cloud default. An optional cloud ASR/TTS provider can be added later behind the same trait
  (explicit per-project opt-in, DPA/no-training, audio minimisation), never the default.
- Rejected: browser `SpeechRecognition` (often cloud-backed, uncontrolled), eSpeak-only (poor
  quality), cloud-only APIs (confidentiality), Vosk-only (lower accuracy/multilingual than
  Whisper with little integration savings).

## Audio format and flow

- **Phone → desktop (input):** Talk-tab push-to-talk records **PCM16 mono 16 kHz** (WebAudio
  ScriptProcessor/AudioWorklet) and streams it as `SCA1` frames while held; on release sends
  `voice_stop` (optional `voice_start`/`voice_stop` sequence). Keep WebM/Opus as spare; do not
  require Opus decode for PTT. Simple energy VAD trims silence; cap utterance length (e.g. 60 s).
- **Desktop pipeline:** `voice_start` → `AgentSession` status `listening`; frames buffered in
  memory; `voice_stop` → `AsrProvider::transcribe(pcm16_16k)` → final transcript text → user
  turn on the agent session → agent streams reply text → `TtsProvider::synthesize(text)` →
  PCM16 16 kHz chunks → relay forwards as `SCV1` frames → phone plays via WebAudio queue;
  `interrupt`/barge-in stops playback + cancels run. Transcript in state (`scarpa.phone/1`)
  updates at turn boundaries (partial transcripts optional later).
- **Bounded:** audio buffers/chunks capped (e.g. 60 s PTT, 256 KiB frames, 2 MiB reply audio).
  Audio is never persisted by default. Exception (documented): the transcribe.cpp CLI needs a
  file, so a transient random-named private temp WAV is written per call (exclusive
  `create_new`, guarded) and removed on success, error, timeout or cancel; a hard crash may
  leave one such random temp file — never in the workspace/audit. Optional `--debug-audio DIR`
  only for development.
- **Latency targets:** ASR of a 5 s utterance with `base` on modern CPU ≈ ≤ 1.5 s (measure);
  TTS first audio ≤ 0.5 s; phone latency dominated by WiFi (~50–150 ms).

## Rust crate `loop/speech` (`scarpa-speech`)

- Traits:
  - `AsrProvider { fn transcribe(&self, pcm16_16k: &[i16]) -> Result<Transcript, SpeechError>; }`
    (`Transcript { text, language: Option<str>, duration_ms }`), scoring helpers.
  - `TtsProvider { fn synthesize(&self, text: &str) -> Result<AudioPcm, SpeechError>; }`
    (`AudioPcm { sample_rate: u32, channels: u8, pcm16: Vec<i16> }`).
- Implementations:
  - `MockAsr` (deterministic scripted transcripts for tests/eval), `MockTts` (deterministic
    sine/zero PCM proving playback/barge-in flow).
  - `WhisperAsr` (feature-gated or always if builds cleanly): model path from
    `SCARPA_WHISPER_MODEL` or `--model`, language auto/en/zh; validates file exists; typed
    errors; no model bundled in repo (download instructions + SHA/licence note in docs).
  - `WindowsTts` (Windows SAPI/OneCore via `windows` crate SpeechSynthesis or `tts` crate;
    enumerates/default voice; outputs PCM16 16 kHz; typed errors); non-Windows returns
    `Unsupported` until Piper/Kokoro.
- Helpers: WAV read/write (16-bit PCM 16 kHz mono) for CLI/tests, resampling to 16 kHz,
  trimming/caps, chunking into `SCV1` frames.
- CLI: `scarpa-speech tts --text "…" --out out.wav [--pcm]`, `scarpa-speech asr --file in.wav
  [--model PATH] [--language en]`, `scarpa-speech info` (providers/voices/model status); exit
  codes 0/1/2 with typed stderr `scarpa-speech for <path>: <reason>`.
- Tests: mock provider pipelines, WAV roundtrip, chunking/SCV1 frame encoding, caps/errors,
  Whisper integration with a tiny model if obtainable (else documented honest skip),
  Windows TTS synthesises non-empty valid PCM with real voice (test can be gated if headless
  audio unavailable; synthesis usually works without audio device). Property tests (chunk/size
  bounds, sample-rate conversion).
- Integration: relay forwards `SCA1` PTT PCM (already supports codec 0) and `SCV1` TTS audio
  (already defined); agent host/UI wires phone intents → `scarpa-speech` → `AgentSession` →
  state updates; docs `docs/research/speech.md` with measured timings on this host.

## Engine + cleanup review (Hex / Voxtype, 2027-01-01)

Hex (Anomaly, MIT, local dictation) and Voxtype (push-to-talk) have already solved "good
speech, minimal friction" on the same local-first terms. We adopt their engine stack and their
cleanup philosophy rather than starting from Whisper `base`:

**ASR engine: `transcribe.cpp` (Anomaly, GGUF/ggml, MIT; C/C++ lib + CLI, CPU/GPU) — the
engine both tools use.** It supports 16 model families / 60+ variants incl. Parakeet (TDT v2,
v3, Ultra, Unified English streaming), Cohere Transcribe v1/v2 (`clean`/`verbatim` modes),
Qwen3-ASR 0.6B/1.7B (30 languages), Whisper (tiny…large-v3-turbo), Nemotron 3.5 ASR streaming
(27 languages), SenseVoice, Moonshine, Canary. Model choice by language and need:

- **Default English / 25 European languages:** `parakeet-tdt-0.6b-v3` or `parakeet-ultra`
  GGUF (Q8_0) — accurate, punctuation + inverse text normalisation, fast CPU.
- **English push-to-talk streaming (text ready while speaking):** `parakeet-unified-en-0.6b`
  or `nemotron-speech-streaming-en-0.6b`.
- **CJK / 30-language / broad coverage:** `qwen3-asr-0.6b` (or 1.7B) or
  `whisper-large-v3-turbo`; lowest-WER batch for 14 languages: `cohere-transcribe-2.0`
  (`clean` transcript mode).
- **VAD/denoise:** Silero VAD (energy/voice gate) and optional GTCRN denoise, like Voxtype —
  push-to-talk segments, trim silence, cap duration.
- Whisper via `whisper-rs` remains a fallback if transcribe.cpp integration is deferred; the
  `AsrProvider` trait hides the engine so the choice can change without touching the agent.

**Transcript cleanup (deterministic first, no LLM by default)** — Voxtype's lesson: speech is
not writing; clean conservatively and deterministically. Hex's lesson: styles + optional
delete-only tagger + vocabulary list; never add, reorder or change words.

- **Styles** (same family as Hex): `polished` (default: trim standalone hesitation sounds
  "um/uh/erm", fix spacing/capitals, close sentences), `casual`, `notes` ("new line", "bullet
  point", "next bullet" → breaks/lists), `verbatim` (recognizer words only). The **raw
  transcript is always retained** in the audit/log; the state/UI shows the cleaned text
  (with "show raw" available).
- **Deterministic rules** (Voxtype defaults, conservative): filler-word removal only for a
  small single-syllable list per language; repair premature sentence breaks/missing question
  marks; **number/unit formatting configurable** — time/units may be normalised, but spoken
  dimensions (e.g. "two point four metres", "offset two forty") must never be silently
  rewritten into a different value; self-correction resolution ("three p.m., actually four" →
  "four") only as an opt-in rule with language lists; restart/stutter collapsing **off by
  default** (false positives delete real words); optional punctuation/casing model for
  lowercase engines (Voxtype XLM-R) later.
- **Vocabulary / names:** one project list (architectural terms: archivolt, girih, soffit,
  mullion, room/building names, units) passed to the engine (Whisper/Qwen prompt; Parakeet
  vocabulary/help) so the recognizer hears them correctly — same idea as Hex Vocabulary.
- **Optional cleanup tagger (later):** Hex's 32 MB on-device tagger labels words KEEP/DELETE
  (`P(DELETE) > 0.98`, delete-only, punctuation/capital reconstruction next to deletions,
  never adds/reorders/changes words, language-limited). Could adopt/borrow MIT code once its
  licence/model is verified; start with deterministic rules.
- **Optional LLM rewrite:** explicit opt-in only (Hex's OpenCode rewrite / Voxtype
  post-process); **never the default** and never allowed to alter numbers, IDs or units. For
  Scarpa the agent itself already interprets messy language, so cleanup stays minimal.
- **TTS text prep (before synthesis):** strip markdown/code formatting, expand units and
  abbreviations, split long replies into sentence chunks, SSML for SAPI/Piper; keep numbers
  spoken consistently; cap length; no raw transcript read aloud.

**Hex specifics worth copying:** hold-key/tap-to-start toggle, history retained for a short
window (Scarpa: audit log memory only by default/opt-in), per-app/per-context output steps
(later: different cleanup per project/agent), vocabulary shared across engines.

## Model choice + download from Preferences (principal decision)

The user chooses and downloads whatever speech model they want from **Preferences**; models are
never bundled in the repo/installer and never downloaded silently. The speech crate owns a
curated catalog + download manager; the UI preferences screen and the agent share the same
commands/API (agent parity).

- **Catalog** (`models.json` embedded in `scarpa-speech`, updatable list):
  `id`, display `name`, engine (`transcribe.cpp` GGUF; whisper fallback), `filename`, `url`
  (Hugging Face `handy-computer/*` GGUF repos used by Hex/Voxtype, pinned revision where
  possible), `sha256` (recorded/verified when available; else pinned size+etag and verified
  after download), `size_bytes`, `languages`, `streaming`, `punctuation`/`itn`, `speed_note`,
  model `licence`/attribution, `recommended` flags. Curated starting set:
  `parakeet-unified-en-0.6b` (English streaming), `parakeet-tdt-0.6b-v3` (25 European langs),
  `parakeet-ultra` (higher-accuracy 25 langs), `qwen3-asr-0.6b` (CJK + 30 langs),
  `cohere-transcribe-2.0` or `03-2026` (lowest WER 14 langs), `nemotron-3.5-asr-streaming-0.6b`
  (27 langs streaming), `whisper-large-v3-turbo`/`whisper-small` (99+ langs fallback),
  `moonshine-tiny` (small/low-end). Exact file URLs/filenames/hashes verified at build time by
  the downloader's tests/fixtures; entries are data, easy to add more.
- **Storage:** `%LOCALAPPDATA%\Scarpa\models\` (override `SCARPA_MODEL_DIR`); installed manifest
  `installed.json` (id, file, sha256, size, date); downloads stream to `.part` sibling with
  progress events, resume-if-supported, cancel, atomic rename, checksum verification, usage
  disk size, remove/uninstall; no partial files on failure; no writes outside the models dir.
- **CLI/library contract for UI/agent:** `scarpa-speech models list [--json]` (catalog +
  installed/active/size/languages/licence), `models status --json`, `models download <id>
  [--json-progress]`, `models cancel <id>`, `models remove <id>`, `models set-active <id>`
  (prefs selection can live in settings; active model means installed + selected), `info`.
  Library API: `ModelCatalog::load()`, `download(id, dir, progress_cb, cancel) -> Installed`,
  `verify/remove/list_installed`.
- **Preferences UI (gpui shell):** a Preferences surface (opened from the status-bar gear /
  command `PREFERENCES`/`PREF` or Ctrl+,) with sections:
  - **Appearance:** Theme Tokyonight dark / Catppuccin light.
  - **Speech recognition:** model list from the catalog (name, languages, streaming, size,
    licence link, status installed/downloading/missing), Download / Cancel / Remove / Set
    active buttons, progress bar + downloaded MB/total, active model, language auto/en/zh,
    cleanup style (polished default / casual / notes / verbatim), vocabulary file/note.
  - **Voice output:** TTS engine + voice (SAPI voice list once available), speaking on/off.
  - **Storage:** models folder path + total disk used + open folder.
  - **Agent/relay (later):** agents dir, relay devices; only real controls, honest "not yet"
    where pending.
  Preferences stored in `%APPDATA%\Scarpa\settings.json` (override `SCARPA_SETTINGS_PATH`,
  schema `scarpa.settings/1`: theme, speech {model_id, language, cleanup_style, vocabulary},
  voice {engine, voice_id, enabled}, models_dir?) written atomically; missing/corrupt settings
  fall back with a typed Error Inbox row; no secret/API keys stored in settings (env only).
  Every preference action is a command for agent parity later (`prefs.get/set`, `models.*`).
- **Honesty:** before/while downloading show size, source URL, licence/attribution and that it
  is a one-time download stored locally; no telemetry; user can cancel/delete; if the selected
  model is missing, ASR is unavailable with a clear Error Inbox/typed message (no silent
  fallback to a weaker model unless the user picks one).

## Honest limits

Big Whisper models are not bundled (download separately; sizes noted); accuracy depends on
model/background noise/mic; ASR is non-streaming turn-based in v0 (partial transcripts later);
TTS voice quality is OS voices in v0; no voice activity detection beyond energy gate; cloud
providers not implemented; model licences/voice licences recorded in docs.
