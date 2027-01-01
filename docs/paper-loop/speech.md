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
- **Bounded:** audio buffers/chunks capped (e.g. 60 s PTT, 256 KiB frames, 2 MiB reply audio);
  no temp files by default; optional `--debug-audio DIR` only for development.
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

## Honest limits

Big Whisper models are not bundled (download separately; sizes noted); accuracy depends on
model/background noise/mic; ASR is non-streaming turn-based in v0 (partial transcripts later);
TTS voice quality is OS voices in v0; no voice activity detection beyond energy gate; cloud
providers not implemented; model licences/voice licences recorded in docs.
