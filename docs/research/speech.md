# scarpa-speech — build report (local ASR/TTS, cleanup, model catalog + downloads)

Date: 2027-01-01. Host: Windows, worktree on C:. cargo/rustc 1.101.0
(`scripts/env.ps1`). Crate: `loop/speech` (`scarpa-speech`, lib `scarpa_speech` + bin
`scarpa-speech`). Normative contract: [docs/paper-loop/speech.md](../paper-loop/speech.md)
(including "Engine + cleanup review (Hex / Voxtype)" and "Model choice + download from
Preferences"). User guide: [loop/speech/README.md](../../loop/speech/README.md).

## Outcome

Implemented, tested and built in release on this host:

- **Traits + data types** `AsrProvider` / `TtsProvider`, `Transcript`, `AudioPcm`, typed
  `SpeechError` (Unsupported / Config / Io / Model / Audio / Recognition / Synthesis /
  Limit / Cancelled / Http / Usage), scoring helpers (WER / CER).
- **Providers:** `MockAsr`, `MockTts`, **`TranscribeCppAsr`** (transcribe.cpp CLI
  subprocess — the preferred engine; built from source and run on this host),
  `WhisperAsr` (whisper-rs, optional `--features whisper`, real model run documented
  below), **`WindowsTts`** (real WinRT `Windows.Media.SpeechSynthesis` / OneCore voices,
  real non-silent PCM16 16 kHz mono synthesis measured on this host).
- **Helpers:** WAV 16-bit PCM read/write, downmix + linear resample to 16 kHz mono,
  energy trim, PTT/reply caps, `SCV1` frame encode/decode + PCM16 chunking (byte-identical
  to the relay's protocol, cross-tested through `scarpa_relay::protocol`), TTS text prep.
- **Deterministic transcript cleanup** (`cleanup.rs`): styles `polished` / `casual` /
  `notes` / `verbatim`, conservative English filler list, question/premature-break/capitals
  repair, notes voice commands, opt-in safe clock-time formatting (numbers off by default;
  dimensions never rewritten), opt-in self-correction and restart collapsing; raw transcript
  always preserved.
- **Curated model catalog + download manager** (`models.json` embedded, 10 verified
  transcribe.cpp GGUF entries from `handy-computer/*`), installed manifest, streaming
  downloads with progress, cancel token + cancel marker + Ctrl+C, Range resume, SHA-256
  (or pinned ETag) verification, atomic rename, remove, active selection, disk usage, path
  confinement; CLI `models list|status|download|cancel|remove|set-active`; one real online
  download (moonshine-tiny, 35 466 912 bytes) verified against its pinned SHA-256.
- **CLI** `scarpa-speech tts|asr|cleanup|models|info|--help`, exit codes 0/1/2, typed
  stderr `scarpa-speech for <path>: <reason>` / `scarpa-speech for usage: <reason>`.

Default build: **120 integration tests pass, 0 failed, 0 warnings** (debug, ~3.7 s of test
execution). Optional `--features whisper`: builds in 74 s on this host and the same 120
tests pass (0 failed, 0 warnings), including a real whisper.cpp transcription with
`ggml-base.bin` (see [Whisper real-model run](#whisper-real-model-run)). Release build
succeeds: 21.16 s, binary 1,760,768 bytes (`scarpa-speech.exe`), real TTS and ASR smoke
runs measured below.

Not verified / deferred: real-phone WiFi push-to-talk loop (relay + phone page integration
is out of this crate's paths), streaming ASR (turn-based only), Piper/Kokoro, cloud
providers, LLM rewrite, punctuation/casing model, delete-only tagger, vocabulary UI,
accuracy/WER benchmarks of the catalog models on this host (only moonshine-tiny was run),
GPU builds of transcribe.cpp/whisper.cpp. See [What is tested vs deferred](#what-is-tested-vs-deferred).

## Dependencies (pinned in `loop/speech/Cargo.toml` + `Cargo.lock`)

| crate | version | role |
|---|---|---|
| `serde` / `serde_json` | `=1.0.230` / `=1.0.157` | catalog, manifest, progress/info JSON (cached) |
| `sha2` | `=0.10.9` | SHA-256 verification and streaming file hashing (cached) |
| `ureq` (`native-tls`; default features off) | `=3.6.1` | model downloads only (HTTP in tests + HTTPS to Hugging Face via Windows SChannel; no C toolchain). ureq's default TLS provider is Rustls, so the agent explicitly selects `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier`. |
| `ctrlc` | `=3.5.4` | Ctrl+C during `models download` sets the cooperative cancel token (fetched online) |
| `windows` (`Media_SpeechSynthesis`, `Media_Core`, `Foundation`, `Foundation_Collections`, `Storage_Streams`, `Win32_System_WinRT`, `Win32_Foundation`) | `=0.62.2` | WinRT `SpeechSynthesizer` + `RoInitialize` (cached) |
| optional: `whisper-rs` | `=0.16.0` | whisper.cpp bindings, behind `--features whisper` (fetched online; builds `whisper-rs-sys 0.15.0`) |
| dev: `proptest` | `=1.12.0` | invariants (cached) |
| dev: `tempfile` | `=3.27.0` | test temp dirs (cached) |
| dev: `scarpa-relay` | path `../relay` | read-only cross-check of `SCV1` encoder/decoder against the relay protocol (no relay file changed) |

Fetched online at first build: `ureq 3.6.1`, `ureq-proto 0.7.3`, `ctrlc 3.5.4`,
`native-tls 0.2.18`, `schannel 0.1.31`, `der 0.8.3`, `webpki-root-certs 1.0.12` (cached
transitives otherwise). `Cargo.lock` is committed.

## ASR engines

### transcribe.cpp (preferred; built and run as a subprocess on this host)

`TranscribeCppAsr` (`src/transcribe.rs`) runs `transcribe-cli` from
[anomalyco/transcribe.cpp](https://github.com/anomalyco/transcribe.cpp) (MIT; GGUF/ggml;
the engine Hex and Voxtype use for Parakeet/Cohere/Qwen/Nemotron/Whisper GGUF/etc.). The
crate itself stays pure Rust (no C++ build needed to compile `scarpa-speech`); the engine
binary and `.gguf` model are runtime configuration:

| env var | meaning |
|---|---|
| `SCARPA_TRANSCRIBE_BIN` | path to `transcribe-cli` |
| `SCARPA_TRANSCRIBE_MODEL` | path to a `.gguf` model (or `--model PATH`) |
| `SCARPA_TRANSCRIBE_VOCABULARY` | optional comma-separated custom terms → `--vocabulary` |

**Built on this host (measured 2027-01-01):** shallow clone of
`https://github.com/anomalyco/transcribe.cpp` at commit `5700f127e38dd53c4735ea23ef743b4b538eacd4`
(2026-10-27), with the host's MSVC Build Tools 2022 (14.44) and CMake from the Build Tools
install:

```powershell
cmake -B build
cmake --build build --target transcribe-cli --config Release   # -> build\bin\Release\transcribe-cli.exe (3,652,096 bytes)
```

CPU backend only (no Vulkan/CUDA SDK used). `transcribe-cli --help` confirms options used:
`-m/--model`, `-l/--language ISO`, `--vocabulary TERMS`, `--vocabulary-file`, `--prompt`,
`-q/--quiet`, `-o/--output`, `--threads N`, `--stream-chunk-ms N` (streaming models),
`--batch`, `--timestamps`, etc.

Provider behaviour (`TranscribeCppAsr`):

- Validates that the binary and model are files (`SpeechError::Model` naming the missing
  path); checks input bounds (non-empty, ≤ 60 s) before spawning anything.
- Writes the 16 kHz mono PCM16 input as a transient WAV in the OS temp directory
  (`scarpa-speech-asr-<pid>-<n>.wav`), runs
  `transcribe-cli -q -m <model> [-l en|zh] [--vocabulary a,b] [--threads N] <temp.wav>`,
  removes the WAV immediately (RAII guard), and parses the CLI's `text: …` line
  (`text: (empty)` → empty string). No audio is retained; `-q` does not silence the CLI's
  model-load log lines, so only the `text:` line is used.
- `--language auto` passes no `-l` and reports `Transcript.language = None` because the
  CLI output has no language line (honest: not reported, not guessed); `en`/`zh` pass `-l`
  and report the configured code. A model that does not support the hint fails typed:
  `moonshine-tiny` + `-l zh` → `Recognition("transcribe-cli failed (exit code 1): … run:
  unsupported language")`.
- Non-zero exit / missing `text:` line → typed `Recognition` error including output tail.
- Transient temp WAV is the one exception to "no temp files": the CLI only reads a WAV
  file. Library helpers and other providers never write audio.

**Real run measured on this host** (debug provider test + CLI test, 2027-01-01):
model `handy-computer/moonshine-tiny-gguf` `moonshine-tiny-Q8_0.gguf` (35,466,912 bytes,
SHA-256 `2fd348d7…3a1`), input `samples/jfk.wav` from transcribe.cpp (11.0 s, 176,000
samples, 16 kHz mono):

```
text: "And so my fellow Americans ask not what your country can do for you, ask what you can do for your country."
CLI raw runs (transcribe-cli -q): 321.3 ms (34x realtime), 403.8 ms (27x realtime) for 11.0 s
provider test (temp WAV + spawn + parse): 400 ms and 521 ms for 11.0 s (21–28x realtime)
model load per call: 33–38 ms (CLI timings line), CPU backend, all cores default
```

The transcript lacks the commas of the reference sentence (Moonshine Tiny is an uncased
tiny English model); moonshine-tiny's maximum input is ~48.5 s per call. Only this model
was transcribed for real here — the larger catalog models' accuracy on this host is
**not claimed**; their metadata was verified against Hugging Face (see catalog below).
`models download moonshine-tiny` was run end-to-end through the CLI with real HTTPS
(see downloads).

**FFI path (deferred):** transcribe.cpp ships an official Rust binding
(`bindings/rust/transcribe-cpp` in the repository, wrapping the C API `include/transcribe.h`)
and CMake targets for a static/shared library. A future in-process provider can reuse this
crate's `AsrProvider` trait and map the same GGUF catalog; the subprocess provider stays
as a fallback. Streaming (`--stream-chunk-ms`, `--stream-att-right`, `--stream-buf-*`) and
the model's vocabulary flags are not wired beyond `--vocabulary`; partial transcripts are
deferred.

### Model choices (per the contract's "Engine + cleanup review")

| need | model | engine / file | licence | notes |
|---|---|---|---|---|
| English push-to-talk, text ready while speaking | `parakeet-unified-en-0.6b` | transcribe.cpp GGUF, Q8_0, 731,357,568 B | NVIDIA Open Model License (base `nvidia/parakeet-unified-en-0.6b`, commit d4ac992) | streaming model (buffered streaming flags in transcribe-cli); Hex's default English model |
| Default English / 25 European languages | `parakeet-tdt-0.6b-v3` (or `parakeet-ultra`) | transcribe.cpp GGUF, Q8_0, 739,508,576 B / 740,363,168 B | CC-BY-4.0 | punctuated, cased, ITN; batch. Ultra is Moondream's post-trained v3 (lower error, same size/languages); transcribe.cpp calls Ultra the default pick over v3 |
| CJK / 30 languages / broad coverage | `qwen3-asr-0.6b` | transcribe.cpp GGUF Q8_0, 850,423,456 B | Apache-2.0 | 30 languages incl. zh/ja/ko; batch autoregressive (slower than Parakeet) |
| Lowest-WER batch for 14 languages | `cohere-transcribe-2.0` / `cohere-transcribe-03-2026` | transcribe.cpp GGUF Q4_K_M, 1,404,711,296 B / 1,558,162,944 B | Apache-2.0 (repo metadata) | clean / verbatim transcript modes in transcribe.cpp; large (4 GB-class); Voxtype's Cohere GGUF default is `cohere-transcribe-03-2026-Q4_K_M.gguf` |
| Multilingual streaming | `nemotron-3.5-asr-streaming-0.6b` | transcribe.cpp GGUF Q8_0, 751,094,240 B | NVIDIA Open Model License (base `nvidia/nemotron-3.5-asr-streaming-0.6b`, commit 24b151a) | **Verified model card: 32 transcription-ready language-locales out of the box (19 transcription-ready + 13 broad-coverage; 28 distinct languages) plus 8 adaptation-ready locales that need fine-tuning (40 in the tokenizer).** The contract's "27 languages" wording is superseded by this verified count and is recorded in the catalog entry; streaming + token timestamps |
| 99+ language fallback | `whisper-large-v3-turbo` / `whisper-small` | handy-computer **transcribe.cpp GGUF** Q8_0, 886,381,728 B / 269,751,136 B | repo metadata: `mit` for turbo, `apache-2.0` for small (OpenAI Whisper weights are MIT) | these GGUFs are **not loadable by whisper.cpp/whisper-rs** (different container); for whisper-rs use `ggerganov/whisper.cpp` GGML files such as `ggml-base.bin` |
| Small / low-end / fixtures | `moonshine-tiny` | transcribe.cpp GGUF Q8_0, 35,466,912 B | MIT | English; ~48.5 s max audio; measured 0.32–0.52 s for 11.0 s on this host |

**VAD/denoise:** push-to-talk energy gate (`dsp::trim_silence`, 10 ms frames, RMS
threshold) trims silence and caps the utterance at 60 s; Silero VAD / GTCRN denoise from
Voxtype are **not implemented** (only the simple energy gate exists, as the contract's
honest limits say).

### Other ASR options compared

| option | licence | model size | fit / verdict |
|---|---|---|---|
| **transcribe.cpp** (chosen, subprocess) | MIT engine; model weights per model (MIT / Apache-2.0 / CC-BY-4.0 / NVIDIA Open Model License) | 35 MB – 4.3 GB per model | 16 families, 60+ variants, streaming + batch, CPU/GPU, built and run here; chosen as preferred engine |
| **whisper.cpp / whisper-rs** (fallback, feature-gated) | MIT (engine + OpenAI weights) | GGML tiny 75 MB, base 148 MB, small 466 MB, large-v3-turbo ~1.5 GB | works; fewer model families, no Parakeet/Cohere/Qwen; kept as fallback and real-model-tested |
| sherpa-onnx | Apache-2.0 | streaming Zipformer/Paraformer tens of MB – hundreds MB | true low-latency streaming; not integrated (deferred) |
| Vosk | Apache-2.0 | small (tens of MB) | lower accuracy/multilingual than Whisper; rejected |
| cloud (OpenAI, Azure, Google, Deepgram, ElevenLabs, …) | proprietary | none | not implemented; optional opt-in provider can be added behind `AsrProvider` later, never default; no cloud host appears in code (invariant test) |

### Whisper fallback (feature `whisper`)

`WhisperAsr` (`src/whisper.rs`) uses `whisper-rs =0.16.0` (which builds `whisper-rs-sys
0.15.0` and vendored whisper.cpp). It is **not** in the default build: `default = []`,
`whisper = ["dep:whisper-rs"]`. Without the feature the type still exists, validates the
model path (missing file → typed `SpeechError::Model`; existing file → typed
`SpeechError::Unsupported` explaining the feature), and `WhisperAsr::feature_compiled()`
is `false`. Model path: `SCARPA_WHISPER_MODEL` or `--model PATH`; no model is bundled;
whisper.cpp expects GGML files from <https://huggingface.co/ggerganov/whisper.cpp> (e.g.
`ggml-base.bin`), not the handy-computer `*-gguf` files. Language: `auto` (whisper
auto-detect; whisper-rs 0.16 exposes no detected-language accessor in the API used, so
`Transcript.language = None` for auto), `en`, `zh`.

Build on this host:

```powershell
$cmake = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
$env:Path = "$cmake;$env:Path"
$env:CMAKE_GENERATOR = "Visual Studio 17 2022"
cargo test --features whisper
```

Honest build note: the first probe build failed inside `whisper-rs-sys`'s `cmake` crate
because no CMake generator was selected (`CMAKE_GENERATOR = None` → `command did not
execute successfully, got: exit code: 1`). Setting `CMAKE_GENERATOR="Visual Studio 17
2022"` (and having CMake + MSVC Build Tools + LLVM/clang for bindgen on `PATH`) made
whisper-rs 0.16.0 compile cleanly: `cargo test --features whisper --no-run` → exit 0, 74 s
(debug, first build of `whisper-rs-sys 0.15.0` / vendored whisper.cpp). The default build
is unaffected because the feature is opt-in.

#### Whisper real-model run

Measured on this host 2027-01-01 with `--features whisper`, `SCARPA_WHISPER_MODEL` =
`ggerganov/whisper.cpp` `ggml-base.bin` (147,951,465 bytes; downloaded to a temp dir, not
in the repo; Hugging Face ETag sha256 `2f62d18b50c3f3feafbf990eec23a93d319660b1efbdd3fff55e52b7cde2e374`,
not added to the catalog), input `samples/jfk.wav` (11.0 s, 16 kHz mono):

```
And so my fellow Americans, ask not what your country can do for you, ask what you can do for your country.
in 1444 ms (7.6x realtime), debug build, CPU, up to 8 threads, includes model load
```

The transcript includes the commas of the reference sentence (unlike moonshine-tiny). The
test binary also ran the missing-model typed error and junk-model load failure tests; full
`cargo test --features whisper --no-fail-fast` with all env-gated real tests enabled
(transcribe.cpp, whisper.cpp, online download) passed 120/120 with exit 0 and no warnings.
Whisper was not built in release mode (debug measured only); Whisper `auto` language is
reported as `None` (no detected-language accessor used); streaming/partial Whisper output
is not implemented.

## TTS — Windows SAPI / OneCore (`WindowsTts`)

`WindowsTts` (`src/tts.rs`) uses WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`
and `SpeechSynthesizer::AllVoices` / `DefaultVoice` / `SetVoice` / `SynthesizeTextToStreamAsync`
through the `windows =0.62.2` crate (features `Media_SpeechSynthesis`, `Media_Core`,
`Storage_Streams`, `Win32_System_WinRT` for `RoInitialize(MTA)`), reads the returned WAV
stream with `DataReader::CreateDataReader` + `LoadAsync` (`.join()`, the windows-future
0.3 blocking wait; `.get()` does not exist in this version), decodes it as 16-bit PCM WAV
and downmixes/linearly resamples to **16 kHz mono PCM16** if the voice's stream differs.
Plain text only (`SynthesizeTextToStreamAsync`); SSML (`SynthesizeSsmlToStreamAsync`) is
available in WinRT but not wired (the prepared SSML from `tts_prep` is for SAPI/Piper
providers).

**Measured on this host (2027-01-01):**

```
default voice: Microsoft George [en-GB] (male)
installed voices (6):
  Microsoft Hortense [fr-FR] (female)
  Microsoft George [en-GB] (male) [default]
  Microsoft Susan [en-GB] (female)
  Microsoft Hazel [en-GB] (female)
  Microsoft Julie [fr-FR] (female)
  Microsoft Paul [fr-FR] (male)
CLI text: "Hello, architect. The soffit is four metres." -> WAV PCM16 16000 Hz mono, 69520 samples (4.34 s), 139084 bytes; synthesis 375 ms (debug build)
```

Release binary (`scarpa-speech.exe`, 1,760,768 bytes) measurements, same default voice,
each a fresh CLI process (synthesis time is printed by the CLI; wall = whole process):

| text | output PCM | synthesis (provider) | process wall |
|---|---|---:|---:|
| `Yes.` | 20,080 samples (1.25 s), 40,204 B WAV | 66 ms | 370 ms (cold first run) |
| `Hello architect. The soffit is two point four metres.` | 73,280 samples (4.58 s), 146,604 B WAV | 60 ms | 106 ms |
| `The north wall is selected. It is two point four metres high and spans three bays.` | 95,040 samples (5.94 s), 190,124 B WAV | 86 ms | 136 ms |

All release outputs were verified as 16 kHz mono PCM16 WAV by the CLI itself
(`check_reply_pcm`). The debug/release gap (375 ms vs 60–86 ms for similar text) is debug
codegen in the provider's WAV read/convert/encode path and WinRT glue; both are included
for honesty.

- Synthesis works headless (no audio output device needed). The real-voice tests require
  non-empty, non-silent (>50 % non-zero samples, RMS > 200) 16 kHz mono PCM and > 0.5 s of
  audio for the long sentence; they are not mocked or gated on this host.
- `TtsProvider::synthesize` caps input at 4000 characters and output at 2 MiB / 1,048,576
  samples (≈65.5 s). Empty/whitespace text → typed `Config` error. Unknown or ambiguous
  voice selector → typed `Config` error listing/matching voices; a voice that disappeared
  after selection → typed `Config` error at synthesis. WinRT failures → typed `Synthesis`.
- "First audio ≤ 0.5 s" streaming target is **not measured**: the WinRT call returns the
  complete stream for a whole utterance; the measured 375 ms is full-clip synthesis time
  for a 4.34 s clip on this machine, not time-to-first-audio. Chunked/streaming synthesis
  is deferred (callers can chunk reply text with `prepare_tts_text` and synthesise chunk
  by chunk for an approximated pipeline, but `WindowsTts` itself is one call per text).
- Non-Windows builds compile the same API and return `SpeechError::Unsupported` for
  `new`/`with_voice`/`voices`/`default_voice`/`synthesize` (not run on a non-Windows host
  here).

**TTS options compared:**

| option | licence | size / download | verdict |
|---|---|---|---|
| **Windows SAPI / OneCore voices** (chosen) | OS-provided voices, no redistribution; code MIT/Apache-2.0 | zero download; 6 voices on this host (en-GB + fr-FR) | works offline and headless here, 16 kHz mono PCM; quality is OS voices; no zh voice on this host (Chinese test skips typed) |
| Piper (ONNX voices) | Piper MIT; voices vary; espeak-ng phonemiser GPL (licence review needed) | tens of MB per voice | cross-platform/better voices; not implemented; would sit behind `TtsProvider` |
| Kokoro-82M (via sherpa-onnx) | Apache-2.0 (model); sherpa-onnx Apache-2.0 | ~80M params + ONNX runtime | not implemented; licence/voice review required per contract |
| eSpeak NG | GPL-3.0 | small | rejected (poor quality, GPL) |
| cloud TTS | proprietary | none | not implemented, never default |

## Audio helpers, WAV, DSP and SCV1

- **WAV (`wav.rs`):** canonical 44-byte RIFF/WAVE writer for 16-bit PCM (`encode_wav` /
  `write_wav`, channels 1–8, rates 1–384 kHz); strict reader (`decode_wav` / `read_wav`)
  that walks RIFF chunks with word alignment, skips unknown chunks, accepts only format tag
  1 (PCM) with 16 bits, refuses odd data lengths, truncated chunks, bad magics, missing
  fmt/data, zero channels/rate, and files over 64 MiB (`Limit`); `read_wav_16k_mono`
  combines read + downmix + resample. IO errors name the path.
- **DSP (`dsp.rs`):** `pcm16_to_f32` (/32768), `downmix_to_mono` (rounded channel average),
  `resample_linear` (mono linear interpolation; output length
  `round(len * to / from)` clamped to ≥ 1 for non-empty; identity for equal rates),
  `to_16k_mono`, energy trim (`trim_silence`: 10 ms / 160-sample frames at 16 kHz, RMS ≥
  threshold, returns the contiguous subslice; default threshold 200 ≈ −44 dBFS),
  `prepare_pcm16_16k` (convert → cap 60 s → optional trim; empty/no-speech typed `Audio`),
  `check_ptt_cap`, `check_reply_pcm` (16 kHz mono, non-empty, ≤ 2 MiB).
- **SCV1 (`scv1.rs`):** exact relay layout (25-byte header little-endian): `"SCV1" |
  seq u32 | timestamp_us u64 | codec u8 (0=PCM16, 1=Opus) | sample_rate u32 |
  payload_len u32 | payload`. Mirrors relay caps: payload 1 B..1 MiB, sample rate
  8000..48000 Hz, PCM16 payload even-length, codec 0/1, strict length checks. Chunker:
  `chunk_pcm16_16k(samples, chunk_samples, start_seq, start_timestamp_us)` → `Scv1Frame`s;
  default 3200 samples = 200 ms (6400 B), chunk cap 256 KiB (≤ relay 1 MiB); `seq`
  increments per chunk (checked overflow), `timestamp_us` = start + offset × 1 000 000 /
  16 000 (floored 0.5 µs for odd offsets), last chunk may be shorter, no empty chunks.
  Tests cross-check every chunk against the relay crate's `decode_scv1` / `encode_scv1`
  (byte-identical; max-size payload accepted by both, one byte over refused by both).
- **Caps:** PTT 60 s = 960,000 samples (1.92 MB); reply audio 2 MiB = 1,048,576 samples
  (65.536 s); TTS text 4000 chars; SCV1 payload ≤ 1 MiB (relay), chunk ≤ 256 KiB (ours);
  WAV read ≤ 64 MiB.

## Transcript cleanup (`cleanup.rs`, deterministic, no LLM)

`cleanup(raw, &CleanupOptions) -> CleanupResult { raw, cleaned, style, removed_fillers,
removed_restarts, resolved_self_corrections, formatted_times, rules }`. `raw` is always the
input byte-for-byte; `rules` lists which rules changed the text. `verbatim` returns
`cleaned == raw` without touching anything.

**Styles** (default `polished`, language `en`):

| style | fillers | whitespace/spacing | sentence repair | notes commands | closes last open sentence |
|---|---|---|---|---|---|
| `polished` | removed | yes | premature breaks, question marks, capitals | kept as words | `.` (or `?` when repaired) |
| `casual` | kept | yes | capitals only | kept as words | no |
| `notes` | removed | yes | premature breaks, question marks, capitals per line | `new line`, `new paragraph`, `bullet point`, `next bullet` | no |
| `verbatim` | no | no | no | no | no |

- **Fillers (English only):** standalone tokens `um`, `uh`, `erm`, `uhh`, `umm`, `hmm`,
  `er` (outer punctuation ignored: `Um,` removed; `um-hm`, `humid`, `her` kept). Other
  languages have an empty list (`filler_words(Some("zh")) == []`), so nothing is removed.
  Multi-word discourse fillers (`like`, `you know`, `so`, `actually`) are kept.
- **Spacing/capitals:** collapses whitespace, removes spaces before `, . ; : ! ? % ) ] }`
  (plus CJK equivalents), capitalises the first letter of each sentence and the English
  pronoun `i` / `i'm`, `i'll` etc. Tokens starting with digits are untouched.
- **Premature sentence breaks:** a `.` followed by a lowercase continuation word (`and`,
  `or`, `but`, `so`, `because`, `which`, `that`, `with`, `for`, `to`, `of`, `in`, `on`,
  `at`, `from`, `by`, `then`, `while`, `when`, `where`) becomes a comma (`we measured. but
  the wall was out` → `We measured, but the wall was out.`). Capitalised next words are
  real boundaries. Ellipses are left alone.
- **Question-mark repair (English, conservative):** a sentence ending in `.` or left open
  becomes `?` when it starts with a wh-word (`what, why, how, when, where, who, which,
  whose`) whose next word is not a pronoun (`What time is it.` → `?`; `What I need is a
  plan.` stays `.`), or starts with an auxiliary + subject pronoun (`is/are/was/were`,
  `can/could/should/would/will`, `have/has/had`, `do/does/did` with restricted pronoun
  sets: `Do it now.` and `Have it checked.` stay statements; `Can you send me the plan` →
  `?`, `Is it ready.` → `?`). `!` and existing `?` are untouched.
- **Abbreviations** (`p.m.`, `a.m.`, `e.g.`, `i.e.`, `etc.`, `vs.`, `mr.`, `mrs.`, `ms.`,
  `dr.`, `prof.`, `st.`, and formatted clock tokens like `3 p.m.`) are never sentence
  terminators and never get a doubled period.
- **Notes commands** (notes style only): `new line`/`newline` → line break, `new
  paragraph`/`new para` → blank line, `bullet point`/`next bullet` → new `- ` bullet line.
  Command words are removed; commands with recognizer punctuation (`New line.`) match;
  multiple blank lines collapse; leading/trailing blanks drop. In polished/casual they
  remain ordinary words.
- **Opt-in `format_numbers` (default OFF):** only safe English clock times:
  `<one..twelve> <ten|fifteen|twenty|thirty|forty|fifty|forty-five> <am|pm|a.m.|p.m.>` →
  `3:30 p.m.`, `<one..twelve> <am|pm|a.m.|p.m.>` → `3 p.m.`, `<one..twelve> o'clock` →
  `3 o'clock`. **Everything else is untouched**, in particular spoken dimensions and
  ambiguous durations (`two point four metres`, `offset two forty`, `3.5 m`, `three
  thirty`, `ten past three`, `two by four`, `one twenty`, `twelve thirty`, `two forty
  five`) — tested with a proptest over prefixes/suffixes and both flag values.
- **Opt-in `resolve_self_corrections` (default OFF, English):** markers `actually`,
  `no wait`, `wait no`, `i mean`, `i meant`, `sorry` replace the preceding clause (back to
  the last sentence terminator, not crossing `. ! ?`) plus the marker with the following
  words: `three p.m., actually four` → `Four.`; `we met. three p.m., actually four.` →
  `We met. Four.`; `send it monday no wait tuesday` → `Tuesday.` A marker with nothing
  before it in its sentence (`actually the wall is thick.`) or nothing after it is left
  alone. Known limit: because it only stops at sentence terminators, a self-correction
  after a comma mid-sentence replaces from the sentence start (`book it for three,
  actually four, people` → `Four, people.`) — opt-in and documented.
- **Opt-in `collapse_restarts` (default OFF):** drops an immediately repeated identical
  plain alphabetic word (case-insensitive): `the the wall` → `The wall.`; `no no no` →
  `No.` (2 removed). Off by default because `that that is wrong` → `That is wrong.`
  deletes a grammatical word; punctuation breaks adjacency (`the, the` and `the the.` are
  not collapsed).
- **Never add/reorder/change words:** outside the opt-in time rule (which rewrites only
  clock times), every output word is an input word in input order — deletions only, plus
  punctuation/case changes. Proptest checks this over random token/punctuation sequences,
  all styles, language en/zh, self-correction on/off, restart collapse on/off, and checks
  the output has no doubled spaces, no leading/trailing whitespace, no duplicate rules,
  `raw` preserved, and verbatim identity for arbitrary Unicode. A second proptest runs
  arbitrary Unicode through every style/flags combination without panics.
- **Not implemented (deferred):** optional punctuation/casing model (Voxtype XLM-R),
  optional delete-only tagger (Hex's 32 MB tagger; licence/model verification pending),
  optional LLM rewrite (explicit opt-in only, never default), vocabulary prompt to the
  engine (transcribe.cpp `--vocabulary` is passed; Whisper prompt/vocabulary not wired),
  non-English filler/sentence lists.

## TTS text preparation (`tts_prep.rs`)

`prepare_tts_text(reply_text, &TtsPrepOptions) -> PreparedTts { spoken, chunks: [{text,
ssml}], stripped_markdown, expanded_abbreviations, truncated }`. Runs on agent reply text,
never on the raw ASR transcript.

- **Markdown/code/HTML strip:** fenced code blocks (``` or ~~~) are dropped entirely (not
  read aloud); inline code ticks, emphasis markers `*`/`_`/`~` and table pipes are
  removed/replaced by spaces; headings (`#`), blockquotes (`>`), unordered (`- `, `* `,
  `+ `) and ordered (`12. `, `12) `) list markers stripped; `[label](url)` / `![alt](url)`
  keep the label; HTML comments/tags removed; table separator rows dropped; bare
  `http(s)://` / `www.` URLs dropped; whitespace collapsed.
- **Unit/abbreviation expansion (default on, never changes numbers):** `3.5m` → `3.5
  metres`, `250mm` → `250 millimetres`, `10 km` → `10 kilometres`, `5 kg` → `5 kilograms`,
  `5 kg,` → `kilograms,`, `20°C` → `20 degrees Celsius`, `50%` → `50 percent`, `12m²` →
  `12 square metres`, `ft` → `feet`, `ml` → `millilitres`, `e.g.` → `for example`, `i.e.`
  → `that is`, `etc.` → `et cetera` (sentence-final `etc.` keeps `.`), `vs.` → `versus`,
  `&` → `and`, `→` → `to`, `≈` → `approximately`, including surrounding punctuation
  (`(e.g.` → `for example`, `etc.)` → `et cetera)`). Numbers stay numeric (`3.5`, `50`);
  the unit table is intentionally short and documented; standalone units expand only
  directly after a numeric token. Expansion off leaves the text unchanged.
- **Sentence chunking:** splits at `. ! ? …` on tokens (abbreviations `p.m.`, `e.g.`,
  `etc.`, … do not split); packs sentences into chunks ≤ `max_chars_per_chunk` (default
  220), never splitting a sentence if it fits; over-long sentences split at word
  boundaries; a single token longer than the limit is hard-split at UTF-8 char boundaries.
  `max_total_chars` (default 2000) truncates at a word boundary and sets `truncated`.
  Rejoining chunk texts with spaces equals `spoken`.
- **SSML:** `text_to_ssml` wraps each chunk in `<speak version="1.0"
  xmlns="http://www.w3.org/2001/10/synthesis" xml:lang="en-US">…</speak>` with XML escaping
  (`& < > " '`). For SAPI/Piper-style providers; v0 `WindowsTts` consumes plain `text`.
- **Not implemented:** SSML `<break>`/prosody tuning per sentence, SSML synthesis in
  `WindowsTts`, language-specific SSML `xml:lang`, number-to-words for TTS (left to the
  voice, consistent because digits are preserved).

## Model catalog (`loop/speech/models.json`, schema `scarpa.models/1`)

Embedded with `include_str!`; parsed and validated by `ModelCatalog::load()` (unique ids,
safe filenames, https or loopback URL, size > 0, SHA-256 pinned or ETag pinned — an entry
with neither is refused typed). Every entry below was verified on **2027-01-01** against
the Hugging Face API (`/api/models/<repo>?blobs=true`: repo revision sha, filename, LFS
size, LFS sha256) and a `HEAD` request on the pinned `/resolve/<revision>/<filename>` URL
(HTTP 200 through the CDN redirect). All are `engine: transcribe.cpp`, `verified: true`;
`verified` means URL/filename/size/hash/source metadata were checked — it does **not**
claim accuracy measurements on this host (only moonshine-tiny was transcribed here).

| id | file (Q) | size (bytes) | SHA-256 | languages | streaming / punct / ITN | licence | repo revision |
|---|---|---:|---|---|---|---|---|
| `parakeet-unified-en-0.6b` | `parakeet-unified-en-0.6b-Q8_0.gguf` | 731,357,568 | `4b50b6dd862bf6e346929aaf4f5eaacec003bfa3f56462d6c874b41ef2f38795` | en | yes / yes / yes | NVIDIA Open Model License (base nvidia/parakeet-unified-en-0.6b) | `843b1b175ace04f5a89d379c79e2518c0d065b25` |
| `parakeet-tdt-0.6b-v3` | `parakeet-tdt-0.6b-v3-Q8_0.gguf` | 739,508,576 | `5859f77944efcd8eafa23a6350731960b2b55b2203df51f319665c807d802cc7` | 25 European languages | no / yes / yes | CC-BY-4.0 | `d8d8c32cb2017c57e5307767343e97870f8a7f53` |
| `parakeet-ultra` | `parakeet-ultra-Q8_0.gguf` | 740,363,168 | `007a59761e9258779f189df396b50d12b83bb5b79e66df4b955c230d2f2a0a59` | 25 European languages | no / yes / yes | CC-BY-4.0 | `a1539be1b849ea7463b88343e5277b373d0c4ea9` |
| `qwen3-asr-0.6b` | `Qwen3-ASR-0.6B-Q8_0.gguf` | 850,423,456 | `f081b2d5e23bd669d92cc331d722a8a0681943b8e6f34b48996fd5c319b5acd8` | 30 (zh/ja/ko + …) | no / yes / yes | Apache-2.0 | `7e7c69a577fa2725dfedbe34b5e999336e30a19b` |
| `cohere-transcribe-2.0` | `cohere-transcribe-2.0-Q4_K_M.gguf` | 1,404,711,296 | `27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890` | 14 | no / yes / yes | Apache-2.0 (repo metadata) | `c5ee570b152bafdede71a08da15a10526d889209` |
| `cohere-transcribe-03-2026` | `cohere-transcribe-03-2026-Q4_K_M.gguf` | 1,558,162,944 | `0ea56826d8bd5d74b7143a4a04e022dc1bb75452cfae49d98b6acb0c1d16a1fb` | 14 | no / yes / yes | Apache-2.0 | `7353b6040bdc1be9e5a3823d99d5fe12afe88264` |
| `nemotron-3.5-asr-streaming-0.6b` | `nemotron-3.5-asr-streaming-0.6b-Q8_0.gguf` | 751,094,240 | `b94545b313b3223fda7b2857a52681da813935c2127643d1e9ff0c23d988089c` | 32 locales (28 languages) + 8 adaptation-ready | yes / yes / yes | NVIDIA Open Model License (base nvidia/nemotron-3.5-asr-streaming-0.6b) | `53ce288f69326b415aeef030cfcb02a08a8096dd` |
| `whisper-large-v3-turbo` | `whisper-large-v3-turbo-Q8_0.gguf` | 886,381,728 | `257aa7ec9121c22c167d5e2c49e3e76b4ba0e6e27ebc13074eba0a80f8190220` | multilingual (99+) | no / yes / no | repo metadata `mit` (Whisper weights MIT) | `18ada752005f5fddef499256f9a458d0b37a203a` |
| `whisper-small` | `whisper-small-Q8_0.gguf` | 269,751,136 | `9b9c8811bbcc82a7766f0fb0925614bdacb0923b2cc630daeac17108b655b860` | multilingual (99+) | no / yes / no | repo metadata `apache-2.0` (OpenAI Whisper weights MIT) | `4afdc7942ecf1997f359deae48a63506b062eac4` |
| `moonshine-tiny` | `moonshine-tiny-Q8_0.gguf` | 35,466,912 | `2fd348d7b38f97d309cc3ec6848f3f57f537b80244950f07d2637e463f95a3a1` | en | no / yes / no | MIT | `c71a93b8f1cb2b7f7336f31bb54bc96960c16f41` |

URL pattern (pinned revision, no `main` floating):
`https://huggingface.co/handy-computer/<repo>/resolve/<revision>/<filename>`; `licence_url`
points at the repository `LICENSE` (or README for cohere-transcribe-2.0, which has no
`LICENSE`/`NOTICE` file in the repo). Licence/attribution notes recorded per entry:

- parakeet-unified-en-0.6b and nemotron-3.5-asr-streaming-0.6b: repo card licence
  `other`; `NOTICE` states "Licensed by NVIDIA Corporation under the NVIDIA Open Model
  License" / conversion by handy-computer (quantised, not retrained).
- parakeet-tdt-0.6b-v3 / parakeet-ultra: CC-BY-4.0, attribution NVIDIA (v3) / Moondream
  (ultra) + handy-computer GGUF conversion.
- qwen3-asr-0.6b, cohere-transcribe-2.0 / 03-2026: Apache-2.0.
- whisper-large-v3-turbo / whisper-small: handy-computer repo metadata says `mit` /
  `apache-2.0`; OpenAI Whisper weights are MIT — attribution recorded in every entry.
- moonshine-tiny: MIT (Useful Sensors Moonshine Tiny, converted by handy-computer).
- "Other quantisations exist" (Q4_K_M/Q5_K_M/Q6_K/Q8_0/F16/F32/BF16 depending on repo) and
  were not added; cohere entries use Q4_K_M (smallest curated quant), others Q8_0.
- No model was downloaded silently during tests except the explicit opt-in online test
  (`SCARPA_TEST_ONLINE_DOWNLOAD=1`) and manual real-model runs.

## Download manager (`src/models/`)

- **Directory:** `default_models_dir()` = `%LOCALAPPDATA%\Scarpa\models` on Windows (fallback
  `%USERPROFILE%\AppData\Local\Scarpa\models`, then temp), `$XDG_DATA_HOME/scarpa/models`
  or `~/.local/share/scarpa/models` elsewhere; `models_dir_from_env()` honours
  `SCARPA_MODEL_DIR`; CLI `--models-dir DIR` overrides.
- **Manifest:** `<dir>/installed.json`, schema `scarpa.models/1`:
  `{ schema, active: Option<id>, models: { id: { id, file, sha256, size_bytes,
  installed_at (UTC YYYY-MM-DDTHH:MM:SSZ), engine, name, source_url } } }`. Loaded strictly:
  corrupt JSON or wrong schema → typed `Model` error naming the manifest (never silently
  reset); missing file → empty manifest. Saved atomically (temp + rename, Windows fallback).
- **Path confinement:** catalog filenames and installed `file` fields must pass
  `validate_filename` (ASCII alnum plus `. _ - +`, starts alphanumeric, ≤128 bytes, no
  `..`, no separators/colons, no leading/trailing dot, no Windows reserved device names);
  everything is `<models_dir>/<validated filename>` or `.part`/`.cancel` siblings. Nothing
  is written outside the models directory.
- **`download(id, dir, progress_cb, cancel)` / `download_entry(entry, …)`:**
  1. Validate entry (safe filename, URL https or loopback http, SHA-256 or ETag pinned;
     unpinned refused). Load manifest (corrupt fails before any network call).
  2. If already installed with the same file/size and matching pinned SHA-256 → return the
     existing manifest entry without touching the network (progress: one `Started` event at
     100 %).
  3. Stream to `<file>.part` with a 64 KiB read loop using `ureq` (20 s connect timeout,
     30 s response-header timeout, no total body timeout, ≤10 redirects, User-Agent
     `scarpa-speech/0.1`, HTTPS via native-tls/SChannel platform trust). Leftover `.part`
     from a killed process → `Range: bytes=<n>-`; 206 appends, 200 restarts from zero,
     416 accepted only when the part is already the full pinned size; a part larger than
     the pinned size is discarded. Content-Length must equal remaining pinned bytes;
     more bytes than pinned aborts.
  4. Progress events: `Started` (with resume offset), `Downloading` after every 64 KiB
     written (`downloaded_bytes`, `total_bytes`, `percent`, `bytes_per_sec`, `elapsed_ms`),
     `Verifying` before hashing.
  5. Verify byte count and SHA-256; if no SHA-256 is pinned, the server ETag must match the
     pinned ETag (quotes/weak prefix/case normalised) before streaming, and the actual
     SHA-256 is still computed and recorded. Mismatch → typed `Http` error.
  6. Atomic rename `.part` → `<file>` (replaces a stale file), update manifest with actual
     SHA-256/size/UTC timestamp, remove marker. Downloads **do not** auto-activate a model;
     `set-active <id>` (requires installed + file present with recorded size). `resolve_model`
     checks manifest + file existence + size (cheap); `verify_installed` does the full
     SHA-256 check. `remove` deletes the file + manifest entry, clears `active` if it was
     active, and removes `.part`/`.cancel` siblings.
  7. Any failure/cancel removes `.part` and the cancel marker (no partial files left).
  8. Cancellation: library `CancelToken` (Clone, `cancel()`, `is_cancelled()`, `reset()`)
     polled each chunk; CLI installs a `ctrlc` handler that cancels the token; or
     `models cancel <id>` / `cancel_download(id, dir)` writes `<file>.cancel` when a
     `.part` exists (typed error if no download is in progress), which the running
     downloader polls each chunk and removes with the `.part`. Ctrl+C after a kill -9
     leaves only `.part`, which the next download resumes or restarts.
  9. `disk_usage(dir)` sums regular file sizes in the directory; `status` also reports
     `.part` files (`in_progress`) and files not referenced by the manifest
     (`orphan_files`).
- **CLI:** `models list [--json]` (catalog + installed/file_present/active/paths),
  `models status [--json]` (schema `scarpa.models.status/1`, installed, active/active_path,
  disk_used_bytes, in_progress, orphan_files), `models download <id> [--json-progress]`
  (human mode prints source URL, licence, attribution, size, storage note and says to
  cancel with `models cancel <id>` or Ctrl+C before downloading; `--json-progress` emits
  one JSON object per line: `start` with id/name/filename/url/size/sha256/licence/
  licence_url/attribution/models_dir, `started`, `progress` (throttled 150 ms or final),
  `verifying`, `done` with path/sha256/size/installed_at; errors are typed stderr + exit 1),
  `models cancel <id>`, `models remove <id>`, `models set-active <id>`. `info` shows models
  dir, catalog count/generation, installed count, active, disk used and ASR/whisper/TTS
  voice status.
- **Tests (no large downloads):** a local loopback HTTP fixture server in
  `tests/download_tests.rs` serves a 200 KB generated fixture with optional Range/ETag/404;
  fake `ModelEntry`s point at it. 21 tests cover: full download with progress ordering/
  bounds, manifest/resolve/verify/list/disk/active/remove/idempotent-no-network; SHA-256
  mismatch; size disagreements (both directions + truncated body); HTTP 404; unreachable
  server; unpinned entry refused before network; unsafe filename/bad URL refused;
  corrupt/wrong-schema manifest typed; cancel token, cancel marker, pre-cancelled token;
  `cancel_download` no-part error + marker write; Range resume appending from a leftover
  `.part`; server ignoring Range restarting from zero; oversized `.part` discarded; ETag
  match/mismatch/missing; `set_active`/`resolve_model`/`verify_installed` missing file and
  tampered manifest size/hash; SHA-256 known vector; UTC timestamp conversion (epoch,
  leap day). Catalog tests: embedded catalog parses, 10 entries, required ids, unique
  ids/filenames, pinned metadata, raw JSON fields, duplicate/unsafe/unverifiable entries
  refused, filename confinement matrix. CLI tests cover list/status JSON+human,
  set-active, remove, cancel (marker + no-part error), in-progress reporting, corrupt
  manifest typed error and unknown ids, using `--models-dir` temp dirs.
- **Real online download measured (opt-in test `SCARPA_TEST_ONLINE_DOWNLOAD=1`, run
  2027-01-01):** `scarpa-speech models download moonshine-tiny --json-progress` from
  `https://huggingface.co/handy-computer/moonshine-tiny-gguf/resolve/c71a93b8…/moonshine-tiny-Q8_0.gguf`
  via HTTPS (native-tls/SChannel): 35,466,912 bytes, SHA-256 matched
  `2fd348d7…3a1`, 13 JSON progress lines (`start`, `started`, `progress`…, `verifying`,
  `done`), then `set-active`, `status --json` (installed/active/in_place), `remove`;
  whole test 2.89 s including four CLI process launches. Raw `curl` of the same file
  took 1.2 s (~30 MB/s); `ggerganov/whisper.cpp` `ggml-base.bin` (147,951,465 bytes) took
  4.2 s (~35 MB/s). HF LFS metadata reports sha256; pinned URLs return HTTP 200 through a
  CDN redirect. The local HTTP fixture tests need no network; default `cargo test` makes
  no external network call.

## Build and test results (measured 2027-01-01)

Default build (`cargo test`, debug, target dir from `scripts/env.ps1`): **120 passed,
0 failed, 0 ignored, 0 warnings**.

| test target | tests | time (debug) | coverage |
|---|---:|---:|---|
| `tests/catalog_tests.rs` | 6 | 0.00 s | embedded catalog parse/validate, required ids, pinned metadata, raw fields, duplicate/unsafe/unverifiable entries, filename confinement |
| `tests/cleanup_tests.rs` | 17 | 0.13 s | styles, verbatim identity, fillers, question/premature-break/capitals, notes commands, opt-in time/self-correction/restart, language-aware fillers, JSON; proptests: word-order preservation, verbatim identity (Unicode), arbitrary-Unicode no-panic, dimension-number preservation |
| `tests/cli_tests.rs` | 11 | 0.66 s | help, 27 usage-error cases exit 2, tts mock WAV/PCM, real Windows TTS WAV/PCM, typed exit-1 errors, asr mock/errors, real transcribe CLI (skipped unless env), cleanup CLI, info human+JSON, models list/status/remove/set-active/cancel/errors, opt-in online download (skipped unless env) |
| `tests/download_tests.rs` | 21 | 2.09 s | local HTTP fixture: progress/verify/install, SHA mismatch, size errors, 404, unreachable, unpinned, unsafe filename, corrupt manifest, cancel token/marker/pre-cancel, cancel_download, Range resume, ignore-Range restart, oversized part, ETag match/mismatch/missing, set-active/resolve/verify tampering, disk usage, timestamps |
| `tests/dsp_tests.rs` | 10 | 0.40 s | downmix rounding, linear resample ratios/identity, to_16k_mono stereo 48k, trim frames, prepare/caps, reply validation, f32 scaling; proptests: resample length/range, to_16k_mono length, trim subslice |
| `tests/invariant_tests.rs` | 5 | 0.05 s | no bundled models/audio/binaries and crate < 2 MiB, only download.rs uses ureq, no cloud endpoints, catalog URLs only handy-computer HTTPS, whisper optional feature, only transcribe.rs spawns a subprocess, no telemetry crates, no env mutation in src, manifest/README identity |
| `tests/mock_tests.rs` | 10 | 0.00 s | MockAsr default/script/exhaustion/bounds, MockTts deterministic sine/silence/config/caps, mock turn pipeline → SCV1 chunks, WER/CER helpers |
| `tests/scv1_tests.rs` | 6 | 0.03 s | exact 25-byte layout, relay cross-check (encode/decode both ways, max payload, byte-identical), chunk bounds/seq/timestamps/overflow, validation caps, Opus frame helpers |
| `tests/transcribe_tests.rs` | 5 | 0.07 s | stdout parsing, path validation, args contract, input bounds + fake-binary Io, optional real model (skipped unless env) |
| `tests/tts_prep_tests.rs` | 11 | 0.08 s | markdown/headings/links/lists/code fences/HTML/URLs/tables, unit+abbreviation expansion, sentence chunking, long word split, cap, SSML escaping; proptests: chunk limits/word preservation, arbitrary-Unicode no panic |
| `tests/tts_tests.rs` | 7 | 0.15 s | voice selector logic, real Windows voice enumeration + default, real synthesis PCM16 16 kHz mono non-silent, selected-voice synthesis, typed empty/overlong errors, Chinese voice if installed (skipped on this host: no zh voice) |
| `tests/wav_tests.rs` | 7 | 0.02 s | canonical header bytes, roundtrip rates/channels, file + 16k mono conversion, unknown chunks/word alignment, all typed rejects, oversize refusal |
| `tests/whisper_tests.rs` | 4 | 0.00 s | missing-model typed error, existing junk file (Model load error or Unsupported per feature), feature flag reporting, optional real model |
| lib + bin unit tests | 0 | — | (all tests are integration tests) |

Measured real-host results:

- **Windows TTS** (real default voice `Microsoft George [en-GB]`): test
  `windows_tts_synthesizes_non_empty_valid_pcm` passes in 0.15 s test time (see printed
  `MEASURED` line); debug CLI measured 375 ms synthesis for 69,520 samples / 4.34 s audio;
  release CLI measurement is below.
- **transcribe.cpp + moonshine-tiny** (built from source, opt-in env test): real
  transcription of 11.0 s `jfk.wav` in 400–521 ms (debug provider test, includes temp WAV
  + process spawn + model load); release CLI `scarpa-speech asr --file jfk.wav` (auto
  provider): 358 ms whole process, output `And so my fellow Americans ask not what your
  country can do for you, ask what you can do for your country.`; CLI auto-provider test
  passes; no temp WAV left behind (0 files matching `scarpa-speech-asr-*` after tests).
- **whisper.cpp + ggml-base.bin** (`--features whisper`, opt-in env test): real
  transcription of 11.0 s `jfk.wav` in 1444 ms (debug, includes model load); full feature
  test run 120/120 passed (all real tests enabled).
- **Online catalog download** (opt-in test): moonshine-tiny via CLI HTTPS download, SHA-256
  matched, installed/active/status/remove verified (2.89 s total test).
- **Release build:** `cargo build --release` → 21.16 s, `scarpa-speech.exe` 1,760,768 bytes.
  Release CLI TTS measurements in the TTS table above; release ASR CLI 358 ms for 11.0 s.
- Default `cargo test` env-gated tests print `SKIP …` honestly when env vars are absent
  (real transcribe model, real whisper model, online download, zh TTS voice).

## What is tested vs deferred

**Tested here (real, not mocked):** Windows WinRT voice enumeration, default-voice
selection and synthesis (non-empty, non-silent, 16 kHz mono PCM16); transcribe.cpp build +
real moonshine-tiny transcription of 11 s speech through the subprocess provider and CLI;
real HTTPS catalog download of moonshine-tiny with pinned SHA-256 via the CLI; relay
protocol byte-compatibility of `SCV1`; all deterministic cleanup/TTS-prep/WAV/DSP/download
logic including proptest invariants; CLI exit codes/stderr formats; structural invariants.

**Tested only against fakes / skipped on this host:** all catalog models except
moonshine-tiny (accuracy/speed not measured); Chinese Windows voice synthesis (no zh voice
installed; test skips typed); non-Windows `Unsupported` TTS path (not run); whisper-rs
with a real model (see Whisper real-model run); local-HTTP download fixtures are fake
entries (real HF path covered only by moonshine-tiny online test); transcribe.cpp GPU
backends; transcribe.cpp streaming flags (`--stream-chunk-ms`).

**Deferred / not implemented:** phone-to-agent push-to-talk wiring (relay `SCA1` →
buffer → `AsrProvider` → `AgentSession` → `TtsProvider` → `SCV1` forwarding; relay already
supports codec 0 and `SCV1`, but the desktop agent host/UI is a separate slice); streaming
or partial ASR; Silero VAD / GTCRN denoise; in-process transcribe.cpp FFI binding;
Piper/Kokoro TTS; SSML synthesis in WinRT; first-audio latency measurement/chunked
streaming TTS; cleanup punctuation/casing model, delete-only tagger, LLM rewrite,
non-English fillers/sentence repair; vocabulary UI/settings (`scarpa.settings/1` lives in
the UI slice; this crate exposes model catalog/download + `resolve_model` /
`resolve_active_model`); Preferences gpui screen; Whisper vocabulary prompt; edge cases of
Windows paths longer than 260 chars; resumable download across app restarts after a hard
kill is opportunistic (leftover `.part` + Range) and has no locked single-downloader
mutex (two concurrent downloads of the same id would race on `.part`; not tested, not
claimed); the Ctrl+C handler is installed with `ctrlc` and sets the same `CancelToken`
that automated tests exercise, but sending a real console Ctrl+C event is not automated
(covered by token + marker-file tests instead); `models cancel <id>` is CLI-tested by
creating a `.part` and checking the marker, not against a live cross-process download.

Known honest limits: model licence metadata is taken from the Hugging Face repo cards /
LICENSE / NOTICE files as of 2027-01-01 and is not legal advice; `whisper-large-v3-turbo`
/ `whisper-small` catalog files are transcribe.cpp GGUFs (not usable with whisper-rs);
the contract's "Nemotron 27 languages" was corrected in the catalog to the verified model
card count (32 transcription-ready locales / 40 in tokenizer); transcribe.cpp
`--language auto` language is unreported (`None`); the transcribe provider relies on a
transient temp WAV removed after each call; the downloader's JSON progress events and
human progress lines are throttled (13 events for a 35 MB download).

North-star: consulted — catalog entries record verified facts vs. the contract's unverified
"27 languages" claim (an output never claims more than was measured), `auto` language is
reported as `None` rather than guessed, "verified" is defined as URL/size/hash/metadata
verification and explicitly does not claim accuracy, cleanup keeps the raw transcript and
never silently rewrites spoken dimensions, and download/licensing/capability boundaries are
stated in `info`, `models list` and typed errors (what an output claims; defaults that could
overstate knowledge; capability boundaries).
