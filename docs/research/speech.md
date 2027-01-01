# scarpa-speech — build report (local ASR/TTS, cleanup, model catalog + downloads)

Date: 2027-01-01. Host: Windows, worktree on C:. cargo/rustc 1.101.0
(`scripts/env.ps1`). Crate: `loop/speech` (`scarpa-speech`, lib `scarpa_speech` + bin
`scarpa-speech`). Normative contract: [docs/paper-loop/speech.md](../paper-loop/speech.md)
(including "Engine + cleanup review (Hex / Voxtype)" and "Model choice + download from
Preferences"). User guide: [loop/speech/README.md](../../loop/speech/README.md).

**Review 008a fixes:** all `loop/speech` P1 findings (P1-1 low-rate resample allocation,
P1-2 unbounded subprocess/WinRT/whisper waits, P1-3 stalled download body / cancel
responsiveness) and the speech P2 items (P2-S1 TTS-prep operator collapse / chunk cap,
P2-S2 private temp WAV, P2-S3 ETag-only re-verification / exact-loopback URL check /
atomic manifest save + remove ordering / TTS-prep wiring, P2-S4 test gaps and the `er`
filler-list decision) are addressed below and covered by tests. The normative contract
`docs/paper-loop/speech.md` was amended by the manager to carve out the transient private
temp-WAV exception and its lifetime (the same exception and limits are recorded here and in
`loop/speech/README.md`).

**Portability pass (2027-01-01, `docs/paper-loop/install-update.md`):** `loop/speech` now
has a `SystemTts` provider for macOS (`say`) and Linux (`espeak-ng`) alongside
`WindowsTts`; the models-dir default adds the macOS
`~/Library/Application Support/Scarpa/models` branch before XDG; model downloads use
`ureq` + `rustls` (ring provider, Mozilla webpki roots) instead of `native-tls`, so Linux
builds need no OpenSSL (bounded redirects/timeouts kept, HTTPS URLs refuse redirects to
plain HTTP); and the binary accepts `--version` and prints
`scarpa-speech <version> (<target-triple>)` from repository-root `VERSION` (fallback
`0.1.0`). Test fixtures in crate-owned test files use platform-aware executable names
(`EXE_SUFFIX`, no `.cmd` outside `cfg(windows)`, fake engines as Unix scripts where
possible; real system engines are cfg-gated per OS).

**Independent relay/prefs + agent/speech pod follow-ups (also fixed here):**
`models status [--json]` no longer aborts when the manifest's `active` model file is
missing, size-mismatched or the active id is absent from the manifest — it exits 0 and
reports `active`, `active_path: null`, a typed `active_problem` string and
`installed[].file_present: false` (human output says "NOT usable"/"MISSING/size
mismatch"); `installed.json` tolerates one leading UTF-8 BOM (strictness otherwise
unchanged; `save` writes no BOM); `decode_wav` refuses data chunks that are not a whole
number of frames (`channels × 2` bytes) with a typed `Audio` error at decode instead of
returning PCM that `encode_wav`/`to_16k_mono` later reject; `tts_prep` now drops the `!`
image marker together with the URL (`![alt](url)` → `alt`, no leaked `!`). Tests for these
live in the crate's own test files; the `tests/independent_*` files are read-only
independent-pod tests and were not edited.

## Outcome

Implemented, tested and built in release on this host:

- **Traits + data types** `AsrProvider` / `TtsProvider`, `Transcript`, `AudioPcm`, typed
  `SpeechError` (Unsupported / Config / Io / Model / Audio / Recognition / Synthesis /
  Limit / Cancelled / Timeout / Http / Usage), scoring helpers (WER / CER).
- **Providers:** `MockAsr`, `MockTts`, **`TranscribeCppAsr`** (transcribe.cpp CLI
  subprocess — the preferred engine; built from source and run on this host; bounded
  wall-clock timeout, cooperative cancellation, killed+reaped child, 64 KiB-capped
  drained stdout/stderr, private exclusive temp WAV), `WhisperAsr` (whisper-rs, optional
  `--features whisper`, real model run documented below; bounded wait/cancel with a
  detached worker on timeout), **`WindowsTts`** (real WinRT
  `Windows.Media.SpeechSynthesis` / OneCore voices, real non-silent PCM16 16 kHz mono
  synthesis measured on this host; bounded status polling with timeout/cancel), and
  **`SystemTts`** (macOS `say` / Linux `espeak-ng`, PCM16 16 kHz mono via
  `decode_wav` + `to_16k_mono`, private exclusive temp WAV removed on every path, typed
  missing-binary/voice errors; non-Windows `voices`/TTS CLI use it automatically; parsers
  and argv builders are tested on every platform, fake-engine scripts and real engine
  tests are cfg-gated for macOS/Linux).
- **Helpers:** WAV 16-bit PCM read/write (rates 8–192 kHz; 1 Hz and other implausible
  rates refused from the header before any PCM/resample allocation), downmix + linear
  resample to 16 kHz mono (duration checked before resampling; hard input/output sample
  caps before allocation), energy trim, PTT/reply caps, `SCV1` frame encode/decode +
  PCM16 chunking (byte-identical to the relay's documented 25-byte format; cross-tested
  against an independent in-test reference codec so this crate builds independently of
  `loop/relay`), TTS text prep wired into CLI synthesis (`synthesize_reply`).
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
- **CLI** `scarpa-speech tts|asr|cleanup|models|info|--version|--help`, exit codes 0/1/2,
  typed stderr `scarpa-speech for <path>: <reason>` / `scarpa-speech for usage: <reason>`;
  `--version`/`-V` print `scarpa-speech <version> (<target-triple>)` (`VERSION` at repo
  root when present, fallback `0.1.0`).

Current suite (`cargo test --offline --no-fail-fast`, debug, no engine env set):
**197 passed, 0 failed, 0 ignored, 0 warnings** — 165 crate-owned tests (5 unit tests + 160
integration tests across 13 targets) plus 32 independent-pod tests
(`independent_models_tests` 7/7, `independent_tests` 14/14, `independent_property_tests`
11/11). Exact per-target results are in
[Build and test results](#build-and-test-results-measured-2027-01-01). Optional
`--features whisper` built and passed 152/152 with all env-gated real tests before the pod
follow-ups (real whisper.cpp transcription + timeout checks with `ggml-base.bin`; see
[Whisper real-model run](#whisper-real-model-run)); it was not re-run in the review-009a
cleanup round. Release build succeeds (`cargo build --release --offline`; binary size and
TTS/ASR smoke runs measured below).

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
| `ureq` (`rustls-no-provider`, `rustls-webpki-roots`; default features off) | `=3.6.1` | model downloads only (HTTP in tests + HTTPS to Hugging Face via rustls + Mozilla webpki roots; no OpenSSL). The agent explicitly selects `TlsProvider::Rustls`, `RootCerts::WebPki` and the ring `CryptoProvider`. |
| `rustls` (`ring`, `std`, `tls12`, `logging`; default features off) | `=0.23.48` | TLS backend for model downloads (same ring provider family as `loop/relay`) |
| `ctrlc` | `=3.5.4` | Ctrl+C during `models download` and `asr` sets the cooperative cancel token (fetched online) |
| `windows-future` | `=0.3.2` | explicit `IAsyncOperation`/`AsyncStatus` for bounded WinRT polling (same version `windows 0.62.2` uses; cached) |
| `windows` (`Media_SpeechSynthesis`, `Media_Core`, `Foundation`, `Foundation_Collections`, `Storage_Streams`, `Win32_System_WinRT`, `Win32_Foundation`) | `=0.62.2` | WinRT `SpeechSynthesizer` + `RoInitialize` (cached) |
| optional: `whisper-rs` | `=0.16.0` | whisper.cpp bindings, behind `--features whisper` (fetched online; builds `whisper-rs-sys 0.15.0`) |
| dev: `proptest` | `=1.12.0` | invariants (cached) |
| dev: `tempfile` | `=3.27.0` | test temp dirs (cached) |

No `scarpa-relay` dependency: the SCV1 cross-check uses an independent mirror of the
relay's documented 25-byte wire format inside `tests/scv1_tests.rs` (the earlier path
dev-dependency was removed after review because it coupled this crate's test build to
another crate under concurrent edit). The relay's own `loop/relay/src/protocol.rs` remains
the normative wire format and the explicit byte-layout tests pin it here.

Fetched online at first build: `ureq 3.6.1`, `ureq-proto 0.7.3`, `ctrlc 3.5.4` (cached
transitives otherwise). The portability pass removed `native-tls`/`schannel`/`openssl` from
the lockfile and resolved `rustls 0.23.48`, `ring 0.17.14`, `webpki-roots 1.0.12`,
`rustls-webpki 0.103.17`, `subtle 2.6.1`, `untrusted 0.9.0`, `getrandom 0.2.17` and
`windows-targets 0.52` offline from the local cargo cache. `Cargo.lock` is committed.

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
| `SCARPA_TRANSCRIBE_TIMEOUT_MS` | optional positive integer wall-clock timeout per call (default `DEFAULT_TRANSCRIBE_TIMEOUT_MS` = 120000 ms; CLI `--timeout-ms N` overrides; invalid/zero is a typed Config error) |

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

Provider behaviour (`TranscribeCppAsr`, hardened per review 008a P1-2 / P2-S2):

- Validates that the binary and model are files (`SpeechError::Model` naming the missing
  path); checks input bounds (non-empty, ≤ 60 s) before spawning anything. A pre-cancelled
  token returns `Cancelled` without spawning.
- **Private transient WAV:** the 16 kHz mono PCM16 input is written to
  `<OS temp>/scarpa-speech-asr-<32 random hex>.wav` via `OpenOptions::create_new(true)`
  (exclusive create; never follows or overwrites an existing file/symlink; 0600 mode on
  Unix, inherited user temp ACL on Windows) and written through that handle only. A
  `TempWav` RAII guard removes it on success, spawn error, non-zero exit, timeout and
  cancellation; a hard process crash can leave one randomly named `.wav` in the OS temp
  directory. This is the documented exception to "no temp files" for the CLI subprocess
  (the CLI reads only a WAV file); library helpers and other providers never write audio.
- **Bounded subprocess:** `Command` spawns `transcribe-cli -q -m <model> [-l en|zh]
  [--vocabulary a,b] [--threads N] <temp.wav>` with piped stdout/stderr, drained by two
  reader threads into buffers capped at `MAX_CAPTURED_STREAM_BYTES` = 64 KiB each (excess
  bytes are discarded while still draining, so a chatty child cannot block on a full pipe
  or exhaust memory). The parent polls `try_wait` every 10 ms against a wall-clock
  deadline (`with_timeout_ms` / `with_timeout` / `SCARPA_TRANSCRIBE_TIMEOUT_MS` / CLI
  `--timeout-ms`, default 120 s, never unbounded) and a `CancelToken`
  (`with_cancel_token`; the CLI installs a Ctrl+C handler that sets it). On timeout the
  child is killed and reaped (`kill` + `wait`) and the call returns `SpeechError::Timeout`;
  on cancel the same happens and it returns `SpeechError::Cancelled`; reader threads are
  detached after a kill so a grandchild holding inherited pipes cannot delay the typed
  return. On a normal exit, readers are joined with a 2 s grace (a reader still blocked
  after that is detached and its stream reported truncated). Arguments are passed as an
  argument vector, never through a shell (tested with spaces, parentheses, quotes, `&` and
  an `echo PWNED` injection payload in paths and vocabulary).
- Parses the CLI's `text: …` line (`text: (empty)` → empty string). `-q` does not silence
  the CLI's model-load log lines, so only the `text:` line is used.
- `--language auto` passes no `-l` and reports `Transcript.language = None` because the
  CLI output has no language line (honest: not reported, not guessed); `en`/`zh` pass `-l`
  and report the configured code. A model that does not support the hint fails typed:
  `moonshine-tiny` + `-l zh` → `Recognition("transcribe-cli failed (exit code 1): … run:
  unsupported language")`.
- Non-zero exit / missing `text:` line → typed `Recognition` error with a bounded output
  tail (≤ ~400 chars; notes when stdout was truncated at the 64 KiB cap).
- Vocabulary terms are joined with commas for `--vocabulary`; a term must not itself
  contain a comma (documented on `with_vocabulary`).

**Real run measured on this host** (debug provider test + CLI test, 2027-01-01):
model `handy-computer/moonshine-tiny-gguf` `moonshine-tiny-Q8_0.gguf` (35,466,912 bytes,
SHA-256 `2fd348d7…3a1`), input `samples/jfk.wav` from transcribe.cpp (11.0 s, 176,000
samples, 16 kHz mono):

```
text: "And so my fellow Americans ask not what your country can do for you, ask what you can do for your country."
CLI raw runs (transcribe-cli -q): 321.3 ms (34x realtime), 403.8 ms (27x realtime) for 11.0 s
provider test (temp WAV + spawn + parse): 400 ms and 521 ms for 11.0 s (21–28x realtime);
  re-measured after the review 008a subprocess hardening: 389 ms (debug), release CLI 431 ms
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

**Bounded wait (review 008a P1-2):** inference runs on a worker thread holding an
`Arc<WhisperContext>`; the caller waits on an `mpsc` channel with a 10 ms tick against
`with_timeout_ms` / `with_timeout` / `SCARPA_WHISPER_TIMEOUT_MS` (default
`DEFAULT_WHISPER_TIMEOUT_MS` = 120 s) and a `CancelToken` (`with_cancel_token`; CLI Ctrl+C
sets it). Timeout → typed `SpeechError::Timeout`; cancel (or a pre-cancelled token before
any worker spawns) → typed `SpeechError::Cancelled`. **Honest limit:** whisper.cpp's FFI
call cannot be interrupted mid-inference, so on timeout/cancel the worker thread is
detached and finishes its current C call in the background while still holding the shared
model context; do not start overlapping calls on the same provider after a timeout.
Model loading (`from_model_path`) is synchronous and has no timeout.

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
test binary also ran the missing-model typed error and junk-model load failure tests plus
the bounded-wait checks (1 ms timeout → typed `Timeout` promptly with the detached-worker
note; pre-cancelled token → typed `Cancelled` before spawning); full
`cargo test --features whisper --no-fail-fast` with all env-gated real tests enabled
(transcribe.cpp, whisper.cpp, online download) passed with exit 0 and no warnings at the
time (the suite then had 152 tests; it is 197 tests now — see the test-results section). Whisper was not built in release mode
(debug measured only); Whisper `auto` language is reported as `None` (no
detected-language accessor used); streaming/partial Whisper output is not implemented.

## TTS — Windows SAPI / OneCore (`WindowsTts`)

`WindowsTts` (`src/tts.rs`) uses WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`
and `SpeechSynthesizer::AllVoices` / `DefaultVoice` / `SetVoice` / `SynthesizeTextToStreamAsync`
through the `windows =0.62.2` crate (features `Media_SpeechSynthesis`, `Media_Core`,
`Storage_Streams`, `Win32_System_WinRT` for `RoInitialize(MTA)`), reads the returned WAV
stream with `DataReader::CreateDataReader` + `LoadAsync`, decodes it as 16-bit PCM WAV and
downmixes/linearly resamples to **16 kHz mono PCM16** if the voice's stream differs.
Plain text only (`SynthesizeTextToStreamAsync`); SSML (`SynthesizeSsmlToStreamAsync`) is
available in WinRT but not wired (the prepared SSML from `tts_prep` is for SAPI/Piper
providers).

**Bounded WinRT waits (review 008a P1-2):** instead of an unbounded `.join()`, both the
`synthesize` operation and each `LoadAsync` read are awaited by polling
`IAsyncOperation::Status()` every 10 ms (`windows-future` explicit dependency) against a
wall-clock timeout (`with_timeout_ms`, default `DEFAULT_TTS_TIMEOUT_MS` = 30 s, zero resets
the default) and a `CancelToken` (`with_cancel_token`; pre-cancelled tokens return
`Cancelled` before any synthesis). On timeout or cancel the pending operation is cancelled
via `IAsyncInfo::Cancel()` and the call returns typed `Timeout` / `Cancelled`; the
synthesizer is not left poisoned (a fresh call succeeds after a timeout). WinRT
`Status() == Error/Canceled` map to typed `Synthesis` / `Cancelled`. The first real test
with a 1 ms timeout returns `Timeout` promptly and a cancel 25 ms into a 1800-character
synthesis returns `Cancelled` within the test bound.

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

Release binary (`scarpa-speech.exe`, 1,859,072 bytes, re-built after review 008a fixes)
measurements, same default voice, each a fresh CLI process (synthesis time is printed by
the CLI; wall = whole process; text now goes through `synthesize_reply` preparation, which
leaves these texts unchanged as 1 chunk):

| text | output PCM | synthesis (provider) | process wall |
|---|---|---:|---:|
| `Yes.` | 20,080 samples (1.25 s), 40,204 B WAV | 80 ms | 297 ms (cold first run) |
| `Hello architect. The soffit is two point four metres.` | 73,280 samples (4.58 s), 146,604 B WAV | 73 ms | 125 ms |
| `The north wall is selected. It is two point four metres high and spans three bays.` | 95,040 samples (5.94 s), 190,124 B WAV | 80 ms | 128 ms |

All release outputs were verified as 16 kHz mono PCM16 WAV by the CLI itself
(`check_reply_pcm`). Debug CLI measurements were slower (375 ms pre-review; 91–101 ms in
the post-review test runs) because of debug codegen in the provider's WAV read/convert/
encode path and WinRT glue; both are included for honesty.

- Synthesis works headless (no audio output device needed). The real-voice tests require
  non-empty, non-silent (>50 % non-zero samples, RMS > 200) 16 kHz mono PCM and > 0.5 s of
  audio for the long sentence; they are not mocked or gated on this host.
- `TtsProvider::synthesize` caps input at 4000 characters and output at 2 MiB / 1,048,576
  samples (≈65.5 s). Empty/whitespace text → typed `Config` error. Unknown or ambiguous
  voice selector → typed `Config` error listing/matching voices; a voice that disappeared
  after selection → typed `Config` error at synthesis. WinRT failures → typed `Synthesis`.
- "First audio ≤ 0.5 s" streaming target is **not measured**: the WinRT call returns the
  complete stream for a whole utterance; the measured times are full-clip synthesis times,
  not time-to-first-audio. Chunked synthesis is implemented at the reply level: the CLI
  `tts` command (and `synthesize_reply`) prepares reply text into sentence chunks and
  synthesises each chunk sequentially, concatenating the PCM under the 2 MiB cap, so a
  caller can start playing chunk 1 while later chunks synthesise; `WindowsTts` itself
  remains one call per chunk.
- Non-Windows builds compile the same `WindowsTts` API and return
  `SpeechError::Unsupported` for `new`/`with_voice`/`voices`/`default_voice`/`synthesize`;
  macOS/Linux use `SystemTts` below.

## TTS — macOS `say` / Linux `espeak-ng` (`SystemTts`)

`SystemTts` (`src/tts.rs`) implements the same `TtsProvider` trait and output contract on
non-Windows platforms:

- **macOS:** arguments `-v <voice> -o <tmp.wav> --data-format=LEI16@16000 <text>` (`--`
  separates text that starts with `-`); voices parsed from `say -v ?`
  (`<name> <locale> # comment`, names with spaces/qualifiers like `(Premium)`, leading `*`
  default marker; locale `en_US` → `en-US`). Voice id = voice name.
- **Linux:** arguments `-w <tmp.wav> -v <voice> -s 165` with the text written to stdin;
  voices parsed from `espeak-ng --voices` (`Pty Language Age/Gender VoiceName File …`,
  header/malformed rows skipped, M/F → male/female). Voice id = language code (e.g.
  `en-us`), display name = engine voice name (e.g. `english-us`). A missing `espeak-ng`
  (or `say`) process is a typed `SpeechError::Model` naming the binary and installation
  hint; a missing/ambiguous voice selector is a typed `Config` error (`select_voice`), and
  a voice that disappeared after selection is checked again at synthesis.
- **Output:** the engine WAV is read (bounded by `MAX_WAV_BYTES`), decoded with
  `decode_wav`, converted with `to_16k_mono`, and checked non-empty/under
  `MAX_REPLY_SAMPLES_16K` (espeak-ng's 22.05 kHz WAV is resampled; `say` already emits
  16 kHz mono). Non-zero engine exit returns typed `Synthesis` with a bounded stderr tail.
- **Private temp WAV:** reserved with exclusive `create_new` (0600 on Unix) as
  `<temp>/scarpa-speech-tts-<32 random hex>.wav` and removed by an RAII guard on success,
  failure, timeout, cancellation and decode errors; a hard crash can leave one random-named
  `.wav` in the OS temp directory.
- **Bounded waits:** synthesis spawns the engine with piped stdout/stderr (64 KiB bounded
  capture), polls `try_wait` every 10 ms against `with_timeout_ms` (default 30 s) and a
  cancel token; timeout/cancel kills and reaps the direct child (a grandchild, if any, is
  not killed) and returns typed `Timeout`/`Cancelled`. Pre-cancelled tokens return
  `Cancelled` before spawning.
- **Wiring:** `scarpa-speech tts` defaults to `system` on macOS/Linux (`windows` on
  Windows), `--provider native` selects the OS default, `--provider windows|system|mock`
  chooses explicitly, and `--voice` applies to the native provider in use. `info` /
  `info --json` report both `tts.windows` and `tts.system`.
- **Tests on this Windows host:** voice parsers, argv builders and `SystemTts` unsupported
  on Windows run cross-platform; fake-engine script tests (synthesis resample, args/stdin,
  private temp cleanup, missing binary, unknown voice, timeout/cancel) and the real-engine
  test are `cfg`-gated to macOS/Linux and were **not executed on this Windows host** (no
  claim of real `say`/`espeak-ng` synthesis measured here). CI on `macos-15` and
  `ubuntu-24.04` runs them; on Linux without espeak-ng the real-engine test asserts the
  typed missing-binary error and skips synthesis explicitly.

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
  `write_wav`, channels 1–8, rates **8–192 kHz**); strict reader (`decode_wav` /
  `read_wav`) that walks RIFF chunks with word alignment, skips unknown chunks, accepts
  only format tag 1 (PCM) with 16 bits, refuses odd data lengths, **data chunks that are
  not frame-aligned** (`data.len() % (channels × 2) != 0`, e.g. a stereo header with a
  2-byte data chunk — typed `Audio("WAV data chunk length … is not frame-aligned for N
  channels (N*2 bytes per frame)")` at decode, so decoded PCM always round-trips through
  `encode_wav` and `to_16k_mono`), truncated chunks, bad magics, missing fmt/data,
  channels outside 1–8, **sample rates outside 8000..=192000 from the header before any
  PCM/allocation**, and files over 64 MiB (`Limit`); `read_wav_16k_mono` combines read +
  downmix + resample. IO errors name the path. Tests cover the stereo-2-byte / 3-channel /
  8-channel unaligned cases, aligned roundtrips, and a decode proptest asserting every
  decoded buffer is frame-aligned.
  Review 008a P1-1 regression: a 1 Hz WAV (small or multi-MB) is refused typed as
  `Audio("unsupported sample rate 1 …")` in bounded time, never resampled to 16 kHz.
- **DSP (`dsp.rs`):** `pcm16_to_f32` (/32768), `downmix_to_mono` (rounded channel average),
  `resample_linear` (mono linear interpolation; rates must be in 8–192 kHz; output length
  `round(input * to / from)` clamped to ≥ 1 for non-empty; identity for equal rates;
  checks input size `MAX_RESAMPLE_INPUT_SAMPLES` = 32,000,000 and computed output size
  `MAX_RESAMPLE_OUTPUT_SAMPLES` = 4 × 60 s PTT = 3,840,000 samples **before any
  allocation** — typed `Limit` beyond), `to_16k_mono` (validates channels, rate 8–192 kHz,
  whole frames, and that `round(frames × 16000 / rate) ≤ MAX_PTT_SAMPLES` before downmix or
  resample allocation; typed `Audio`/`Limit`), energy trim (`trim_silence`: 10 ms /
  160-sample frames at 16 kHz, RMS ≥ threshold, returns the contiguous subslice; default
  threshold 200 ≈ −44 dBFS), `prepare_pcm16_16k` (convert with pre-checks → 60 s cap →
  optional trim; empty/no-speech typed `Audio`), `check_ptt_cap`, `check_reply_pcm`
  (16 kHz mono, non-empty, ≤ 2 MiB). Tests cover 1 Hz/8 kHz/192 kHz/192,001 Hz, stereo and
  8-channel inputs, 60 s+ inputs at 8/48 kHz, output-expansion cap, and proptests.
  **Known limit:** linear resampling still has no anti-alias filter.
- **SCV1 (`scv1.rs`):** exact relay layout (25-byte header little-endian): `"SCV1" |
  seq u32 | timestamp_us u64 | codec u8 (0=PCM16, 1=Opus) | sample_rate u32 |
  payload_len u32 | payload`. Mirrors relay caps: payload 1 B..1 MiB, sample rate
  8000..48000 Hz, PCM16 payload even-length, codec 0/1, strict length checks. Chunker:
  `chunk_pcm16_16k(samples, chunk_samples, start_seq, start_timestamp_us)` → `Scv1Frame`s;
  default 3200 samples = 200 ms (6400 B), chunk cap 256 KiB (≤ relay 1 MiB); `seq`
  increments per chunk (checked overflow), `timestamp_us` = start + offset × 1 000 000 /
  16 000 (floored 0.5 µs for odd offsets), last chunk may be shorter, no empty chunks.
  Tests cross-check every chunk against an independent in-test mirror of the relay's
  documented codec (byte-identical; max-size payload accepted by both, one byte over
  refused by both), plus a proptest over random PCM/chunk sizes/start seq/timestamps
  checking chunk count, payload bounds, seq/timestamp monotonicity, encode/decode
  roundtrip and reconstructed samples.
- **Caps:** PTT 60 s = 960,000 samples (1.92 MB); reply audio 2 MiB = 1,048,576 samples
  (65.536 s); TTS text 4000 chars (prep clamps chunk and total limits to it); audio sample
  rate 8–192 kHz; resample input ≤ 32,000,000 / output ≤ 3,840,000 samples; SCV1 payload
  ≤ 1 MiB (relay), chunk ≤ 256 KiB (ours); WAV read ≤ 64 MiB.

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

- **Fillers (English only):** standalone tokens `um`, `uh`, `erm`, `uhh`, `umm`, `hmm`
  (outer punctuation ignored: `Um,` removed; `um-hm`, `humid`, `her` kept). **`er` was
  removed from the list after review 008a** because "ER" is a real acronym/word (emergency
  room, entity-relationship): `er hello` → `Er hello.` and `um the ER is full` → `The ER
  is full.` Other languages have an empty list (`filler_words(Some("zh")) == []`), so
  nothing is removed. Multi-word discourse fillers (`like`, `you know`, `so`, `actually`)
  are kept.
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

**Wired into the shipped synthesis path (review 008a P2-S3):**
`synthesize_reply(provider, reply_text, &TtsPrepOptions)` prepares the text, synthesises
each prepared chunk through any `TtsProvider` (checking each chunk's 16 kHz mono reply
PCM), and concatenates the chunks under the 2 MiB reply cap. The `scarpa-speech tts` CLI
uses it by default (`--text` goes through markdown strip / unit expansion / sentence
chunking before reaching `WindowsTts` or `MockTts`); `--raw-text` bypasses preparation and
sends `--text` to the provider as-is. `WindowsTts::synthesize` itself remains a plain-text
provider; direct library callers should call `prepare_tts_text` or `synthesize_reply`.
Empty/whitespace text → `Config("text is empty")`; text that becomes empty after
preparation (e.g. only a fenced code block) → `Config("text is empty after TTS
preparation (only markdown/code formatting)")`; provider errors (timeout/cancel) propagate
typed; invalid provider audio (not 16 kHz mono) → `Audio`; combined audio above the cap →
`Limit`.

- **Markdown/code/HTML strip:** fenced code blocks (``` or ~~~) are dropped entirely (not
  read aloud); inline code ticks, emphasis markers `*`/`_`/`~` and table pipes are
  **replaced by spaces, never deleted**, so operators and digits are never collapsed
  (`2*3` → `2 3`, not `23`; `4.5*2` → `4.5 2`; `1~2` → `1 2`; `2**3` → `2 3`;
  `**Walls**` → `Walls`; `` `thick`. `` → `thick.` after space-before-punctuation tidy).
  Other operators (`2+3`, `1-2`, `1/2`, `2^3`, `2×3m`) pass through untouched. Headings
  (`#`), blockquotes (`>`), unordered (`- `, `* `, `+ `) and ordered (`12. `, `12) `) list
  markers stripped; `[label](url)` / `![alt](url)` keep the label and drop the URL (image
  syntax also drops its `!` marker, so `see ![img](https://x/y.png) here` → `see img
  here`; a real exclamation not followed by `[` is kept); HTML comments/tags
  removed; table separator rows dropped; bare `http(s)://` / `www.` URLs dropped;
  whitespace collapsed (with no space left before sentence punctuation).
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
  **Both limits are clamped to 1..=4000 (`MAX_TTS_TEXT_CHARS`)** so a configured value can
  never create a chunk (or total) that providers reject for length (review 008a P2-S1).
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
  `%USERPROFILE%\AppData\Local\Scarpa\models`, then temp),
  `~/Library/Application Support/Scarpa/models` on macOS (branch before XDG; fallback
  XDG/temp when `HOME` is unset), `$XDG_DATA_HOME/scarpa/models` or
  `~/.local/share/scarpa/models` on Linux/other; `models_dir_from_env()` honours
  `SCARPA_MODEL_DIR`; CLI `--models-dir DIR` overrides. Unit tests cover the Windows,
  macOS and Linux branches platform-independently.
- **Manifest:** `<dir>/installed.json`, schema `scarpa.models/1`:
  `{ schema, active: Option<id>, models: { id: { id, file, sha256, size_bytes,
  installed_at (UTC YYYY-MM-DDTHH:MM:SSZ), engine, name, source_url } } }`. Loaded strictly:
  corrupt JSON or wrong schema → typed `Model` error naming the manifest (never silently
  reset); missing file → empty manifest. **UTF-8 BOM:** one leading UTF-8 byte-order mark
  (`U+FEFF`, bytes `EF BB BF`, common from Windows editors) is stripped before parsing;
  this is the only leniency — double BOMs, BOM + trailing garbage, BOM + wrong schema,
  stray text before `{` and non-UTF-8 bytes stay typed errors. `save` never writes a BOM.
  **Atomic save (review 008a P2-S3):** writes a
  uniquely named temp sibling `installed.json.<32 random hex>.tmp`, then renames it over
  the destination (`rename(2)` on Unix; `std::fs::rename` → `MoveFileExW` with
  `MOVEFILE_REPLACE_EXISTING` on Windows); there is no delete-destination fallback, so the
  old manifest stays intact if the rename fails and the temp sibling is removed on every
  failure. Single-writer assumption documented (no cross-process lock).
- **Path confinement:** catalog filenames and installed `file` fields must pass
  `validate_filename` (ASCII alnum plus `. _ - +`, starts alphanumeric, ≤128 bytes, no
  `..`, no separators/colons, no leading/trailing dot, no Windows reserved device names);
  everything is `<models_dir>/<validated filename>` or `.part`/`.cancel` siblings. Nothing
  is written outside the models directory.
- **URL trust (review 008a P2-S3):** `validate_model_url` requires `https://<host>…` with
  a host and no userinfo (`@`), or — for local fixtures only — `http://` with an authority
  that is **exactly** `127.0.0.1`, `localhost` or `[::1]` (optional numeric `:port`
  1..=65535, then path/end). Prefix lookalikes (`http://localhost.evil.com/…`,
  `http://127.0.0.1.evil.com/…`, `http://127.0.0.1@evil.com/…`,
  `http://localhost:80@evil.com/…`, `http://[::1].evil.com/…`) are refused typed and
  covered by catalog tests.
- **`DownloadOptions` / timeout bounds (review 008a P1-3):** `connect_timeout` 20 s,
  `response_timeout` 30 s, `idle_timeout` 30 s, `poll_interval` 200 ms,
  `max_total_duration` 30 min (all configurable via `download_with_options` /
  `download_entry_with_options`; CLI `models download --idle-timeout-ms N` sets idle timeout
  and a tighter poll interval, library tests use short values). The ureq agent sets
  `timeout_connect`, `timeout_recv_response` and **`timeout_per_read(poll_interval)`**
  (each blocking socket read returns a timeout error within the poll interval; ureq's
  `timeout_per_read` verified to surface as an io timeout that the loop recognises via
  `ureq::Error::Timeout` downcast). Request-level timeouts map to typed `Timeout`.
- **`download(id, dir, progress_cb, cancel)` / `download_entry(entry, …)`** (+
  `*_with_options`):
  1. Validate entry (safe filename, URL rule above, SHA-256 or ETag pinned; unpinned
     refused). Load manifest (corrupt fails before any network call).
  2. If already installed with the same file/size and matching pinned **SHA-256** → return
     the existing manifest entry without touching the network (progress: one `Started`
     event at 100 %). **ETag-only entries never take this shortcut** (no pinned hash to
     verify locally): they always re-download, re-check the pinned ETag + byte count and
     recompute/record the SHA-256 (tested: second call re-fetches, tampered installed file
     is repaired). ETag-only entries also never resume a leftover `.part` (fresh request so
     the ETag is verified).
  3. Stream to `<file>.part` with a 64 KiB read loop using `ureq` (bounded timeouts above,
     ≤10 redirects, User-Agent `scarpa-speech/0.1`, HTTPS via rustls + ring with Mozilla
     webpki roots — no OpenSSL/platform TLS; HTTPS catalog URLs set `https_only(true)` so a
     redirect cannot downgrade to plain HTTP, while exact-loopback HTTP fixtures remain
     allowed). Leftover `.part` from a killed process (SHA-256-pinned entries) →
     `Range: bytes=<n>-`; 206 appends, 200 restarts from zero, 416 accepted only when the
     part is already the full pinned size; a part larger than the pinned size is
     discarded. Content-Length must equal remaining pinned bytes; more bytes than pinned
     aborts. **Stall/cancel handling:** loop checks cancel token, `.cancel` marker, idle
     deadline (`last_data.elapsed() >= idle_timeout` → typed `Timeout("download stalled: no
     data for …")`) and optional total body budget (`Timeout("… total body budget …")`)
     at the top of every iteration; a read timeout (`is_read_timeout`) is treated as a
     poll tick and the loop retries. A stalled server therefore times out typed after
     ~`idle_timeout` (+ one poll), and cancel token/marker during a stalled body returns
     `Cancelled` within ~one poll interval (default ≤200 ms) — verified by fixture tests
     with a server that sends headers + 1,000 bytes then stalls, and one that trickles
     40 bytes every 40 ms against a 250 ms total budget.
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
     SHA-256 check. **`remove` order (review 008a P2-S3):** the manifest is saved first
     (entry removed, active cleared), then the model file is deleted; if deleting the file
     fails the function returns a typed Io error saying the entry was removed and the file
     left as an orphan (status reports orphan files); the manifest is never left pointing
     at a file that was already deleted. `.part`/`.cancel` siblings are cleaned best-effort.
  7. Any failure/cancel/timeout removes `.part` and the cancel marker (no partial files
     left).
  8. Cancellation: library `CancelToken` (Clone, `cancel()`, `is_cancelled()`, `reset()`)
     polled at least every `poll_interval`; CLI installs a `ctrlc` handler that cancels the
     token; or `models cancel <id>` / `cancel_download(id, dir)` writes `<file>.cancel` when
     a `.part` exists (typed error if no download is in progress), which the running
     downloader polls and removes with the `.part`. Ctrl+C after a kill -9 leaves only
     `.part`, which the next download resumes or restarts.
  9. `disk_usage(dir)` sums regular file sizes in the directory; `status` also reports
     `.part` files (`in_progress`) and files not referenced by the manifest
     (`orphan_files`).
- **CLI:** `models list [--json]` (catalog + installed/file_present/active/paths),
  `models status [--json]` (schema `scarpa.models.status/1`, installed, active/active_path/
  active_problem, disk_used_bytes, in_progress, orphan_files). **Status is non-fatal for an
  unusable active model:** if the manifest is valid but the active model's file is missing,
  size-mismatched or its id is not in `models`, `models status` exits 0 and reports
  `active: <id>`, `active_path: null`, `active_problem: "<typed reason>"` and
  `installed[].file_present: false` (consistent with `models list --json`, which also
  exits 0 with `active: true` + `file_present: false`); human output prints `active: <id>
  (file missing/size mismatch — not usable)`, a `active model <id>: NOT usable — <reason>`
  line and `file MISSING/size mismatch` on the installed row. `set-active` remains the
  strict command that refuses missing/size-mismatched files. A corrupt manifest or wrong
  schema still fails status typed (exit 1). `models download <id> [--json-progress]
  [--idle-timeout-ms N]` (human mode prints source URL, licence, attribution, size,
  storage note and says to cancel with `models cancel <id>` or Ctrl+C before downloading;
  `--json-progress` emits one JSON object per line: `start` with
  id/name/filename/url/size/sha256/licence/licence_url/attribution/models_dir, `started`,
  `progress` (throttled 150 ms or final), `verifying`, `done` with
  path/sha256/size/installed_at; errors are typed stderr + exit 1), `models cancel <id>`,
  `models remove <id>`, `models set-active <id>`. `info` shows models dir, catalog
  count/generation, installed count, active, disk used, ASR/whisper/TTS voice status, caps
  and timeouts (JSON `timeouts` object: transcribe/whisper/tts default timeouts, download
  response/idle/poll).
- **Tests (no large downloads):** a local loopback HTTP fixture server in
  `tests/download_tests.rs` serves generated fixtures on ephemeral ports with optional
  Range / ETag / 404 / stall / trickle / close-without-response; fake `ModelEntry`s point
  at it. **29 tests** cover the previous 21 plus: stalled
  body idle timeout typed + `.part` cleanup, cancel token during stalled body within <1 s
  (30 s idle timeout, proving cancel not timeout), cancel marker during stalled body,
  trickling body total-budget timeout, ETag-only re-verification + file repair, atomic
  manifest saves (unique temp siblings removed, replacement works, failure when a
  directory blocks the rename leaves no temp file), and remove failure leaving a
  consistent manifest + orphan path. Catalog tests (**7**) add URL trust cases
  (exact-loopback vs lookalike/userinfo/oversized cases). CLI tests cover
  list/status/set-active/remove/cancel/in-progress/corrupt manifest/unknown ids/timeout
  flag usage.
- **Real online download measured (opt-in test `SCARPA_TEST_ONLINE_DOWNLOAD=1`):**
  `scarpa-speech models download moonshine-tiny --json-progress` from
  `https://huggingface.co/handy-computer/moonshine-tiny-gguf/resolve/c71a93b8…/moonshine-tiny-Q8_0.gguf`
  via HTTPS (measured before the rustls switch, when the download path used
  native-tls/SChannel; the portability pass ran only local loopback HTTP tests offline and
  did not re-run this online test): 35,466,912 bytes, SHA-256 matched
  `2fd348d7…3a1`, JSON progress lines (`start`, `started`, `progress`…, `verifying`,
  `done`), then `set-active`, `status --json`, `remove` (re-run results in the test
  results section). Raw `curl` of the same file took 1.2 s (~30 MB/s);
  `ggerganov/whisper.cpp` `ggml-base.bin` (147,951,465 bytes) took 4.2 s (~35 MB/s). HF LFS
  metadata reports sha256; pinned URLs return HTTP 200 through a CDN redirect. The local
  HTTP fixture tests need no network; default `cargo test` makes no external network call.

## Build and test results (measured 2027-01-01)

Current build after the portability pass (`cargo test --offline --no-fail-fast`, debug,
from `loop/speech`, no engine env set): **exit 0 — 197 passed, 0 failed, 0 ignored, 0
warnings** (165 crate-owned: 5 unit + 160 integration across 13 targets; 32 independent-pod
tests: `independent_models_tests` 7, `independent_tests` 14, `independent_property_tests`
11). Incremental build + suite: `Finished test profile ... in 19.33s` (includes rebuild after
the repo-root `VERSION` file appeared). The independent files remain pod-owned and were not
edited here (brief history under "Independent pod oracle update" below). Changed targets:
unit tests 5 (2 transcribe + 3 models-dir platform branches), `cli_tests` 17 on Windows
(17 on macOS/Linux too: the Windows real-voice test and the Unix fake-engine system test
are each cfg-gated in its place), `tts_tests` 12 on Windows (11 on
macOS/Linux; parser/argv tests run everywhere, fake-engine/real-engine tests are
`cfg(any(target_os = "macos", target_os = "linux"))`), `invariant_tests` 5 (subprocess use
is transcribe.rs + tts.rs; Cargo.toml must not contain `native-tls`).

Optional feature build with every env-gated real test enabled ran green (152/152) before
the pod follow-up changes; it was not re-run in the review-009a cleanup round.

| test target | tests | time (debug) | coverage |
|---|---:|---:|---|
| unit tests (`src/transcribe.rs` 2 + `src/models/store.rs` 3) | 5 | 0.01 s | unique exclusive random-suffix temp WAV + removal on drop; bounded reader truncation/draining; models-dir Windows/macOS/Linux branch rules (macOS Application Support before XDG, env overrides/fallbacks) |
| `tests/catalog_tests.rs` | 7 | 0.00 s | embedded catalog parse/validate, required ids, pinned metadata, raw fields, duplicate/unsafe/unverifiable entries, filename confinement, URL trust (exact loopback vs lookalike/userinfo/oversized) |
| `tests/cleanup_tests.rs` | 17 | 0.13 s | styles, verbatim identity, fillers (6-item list, `er`/`ER` kept), question/premature-break/capitals, notes commands, opt-in time/self-correction/restart, language-aware fillers, JSON; proptests: word-order preservation, verbatim identity, arbitrary-Unicode no-panic, dimension-number preservation |
| `tests/cli_tests.rs` | 17 (also 17 on macOS/Linux) | 2.05 s | help, **`--version`/`-V` exact `scarpa-speech <version> (<target-triple>)`**, 32 usage-error cases exit 2 (incl. `--timeout-ms`/`--idle-timeout-ms` validation), tts mock WAV/PCM, real Windows TTS WAV/PCM, TTS prep default (`synthesize_reply`) + `--raw-text`, typed exit-1 errors, asr mock/errors, 1 Hz WAV regression, slow-helper timeout via `--timeout-ms` + invalid env timeout, real transcribe CLI (skipped unless env), cleanup CLI, info human+JSON (incl. timeouts, `tts.system`, version/target), models list/status/remove/set-active/cancel/errors, **models status non-fatal for missing/size-mismatched/absent active model (`active_problem`, `active_path: null`, `file_present: false`, human "NOT usable"/"MISSING/size mismatch", consistent with list)**, **UTF-8 BOM manifest accepted (status/list/info; set-active rewrites without BOM) with double-BOM/corrupt/wrong-schema/stray-prefix still typed errors**, opt-in online download (skipped unless env); `cfg(any(macos,linux))`: fake `say`/`espeak-ng` on PATH proves the default CLI provider is system and `--voice` selects, with no leaked temp WAV (not compiled/run on this Windows host) |
| `tests/download_tests.rs` | 29 | 2.15 s | local HTTP fixture: earlier 21 + stalled body idle timeout typed + cleanup, cancel token during stalled body (<1 s, 30 s idle timeout), cancel marker during stalled body, trickling body total-budget timeout, ETag-only re-verification/file repair, atomic manifest saves (unique temp siblings, rename failure cleanup), remove failure → consistent manifest + orphan, **manifest load tolerates one leading UTF-8 BOM only (double BOM/wrong schema/trailing garbage/BOM-only refused; save writes no BOM)**; plus Range resume/ignore-Range, SHA/size/HTTP errors, path confinement; **transport failure is exercised by an always-bound ephemeral-port fixture that accepts the request and closes without responding (request reached the server, typed `Http` error, SHA/size/HTTP error, `.part` cleanup) — no bind-then-drop port-reuse race under parallel runs** |
| `tests/dsp_tests.rs` | 12 | 0.34 s | downmix rounding, linear resample ratios/identity, resample rate bounds + output cap before allocation, to_16k_mono 48 kHz stereo + low-rate/over-duration pre-checks (8/48/192 kHz, 60 s bound), trim frames, prepare/caps, reply validation, f32 scaling; proptests: resample length/range, to_16k_mono length, trim subslice + idempotence |
| `tests/invariant_tests.rs` | 5 | 1.61 s | no bundled models/audio/binaries and crate < 2 MiB, only download.rs uses ureq (with rustls-no-provider + rustls-webpki-roots and no `native-tls`), no cloud endpoints, catalog URLs only handy-computer HTTPS, whisper optional feature, only transcribe.rs and tts.rs spawn subprocesses, SystemTts present, no telemetry crates, no env mutation in src, manifest/README identity |
| `tests/mock_tests.rs` | 10 | 0.00 s | MockAsr default/script/exhaustion/bounds, MockTts deterministic sine/silence/config/caps, mock turn pipeline → SCV1 chunks, WER/CER helpers |
| `tests/scv1_tests.rs` | 7 | 0.88 s | exact 25-byte layout, independent reference codec cross-check (encode/decode both ways, max payload, byte-identical), chunk bounds/seq/timestamps/overflow, validation caps, Opus frame helpers, proptest chunk roundtrip/bounds/monotonicity |
| `tests/transcribe_tests.rs` | 12 | 2.92 s | stdout parsing, path validation, args contract, input bounds, timeout configuration, slow-helper timeout kills/reaps + marker absent + no leaked temp WAV + repeatable, cancel token prompt kill + cleanup, pre-cancelled token never spawns, chatty child 300 KB+300 KB streams capped/drained, failing child typed + no leftovers, argv safety (spaces/parens/quotes/`&`/`echo PWNED` payload), optional real model (skipped unless env); tests isolate their temp dir (`TMP`/`TEMP`/`TMPDIR`) so their transient WAVs never pollute the shared OS temp snapshot |
| `tests/tts_prep_tests.rs` | 16 | 0.08 s | markdown/headings/links/lists/code fences/HTML/URLs/tables, **image `![alt](url)` drops URL and `!` marker (`see ![img](…) here` → `see img here`; real `!` kept)**, unit+abbreviation expansion, operator/digit preservation (`2*3` → `2 3`, not `23`), sentence chunking, long word split, cap, limit clamp to 4000, SSML escaping, `synthesize_reply` wiring/chunk concat/typed caps/errors; proptests: chunk limits/word preservation, arbitrary-Unicode no panic |
| `tests/tts_tests.rs` | 12 (Windows; 11 on macOS/Linux) | 0.18 s | voice selector logic, real Windows voice enumeration + default, real synthesis PCM16 16 kHz mono non-silent, selected-voice synthesis, typed empty/overlong errors, real 1 ms timeout → typed `Timeout` promptly + fresh synthesis works after, pre-cancelled token, cancel 25 ms into a long real synthesis → typed `Cancelled` promptly, Chinese voice if installed (skipped on this host: no zh voice), **SystemTts `say -v ?` / `espeak-ng --voices` parsers and `say`/`espeak-ng` argv contract on every platform**, SystemTts unsupported on the opposite OS; `cfg(any(macos,linux))` (not compiled/run on this Windows host): fake-engine synthesis through `decode_wav`/`to_16k_mono` (22.05 kHz fixture) with exact args/stdin and temp WAV cleanup, missing binary typed `Model` naming binary, unknown voice typed `Config`, timeout/cancel kill child + temp cleanup, real engine test (on Linux without `espeak-ng`, asserts the typed missing-binary error and skips synthesis) |
| `tests/wav_tests.rs` | 12 | 0.19 s | canonical header bytes, roundtrip rates/channels, file + 16k mono conversion, unknown chunks/word alignment, all typed rejects, oversize refusal, **non-frame-aligned data refused typed at decode (stereo 2-byte chunk, 3-channel 4-byte, 8-channel 14-byte; aligned multi-channel roundtrips)**, 1 Hz small + 2 MB WAV refused from header in bounded time, rate boundaries 7999/8000/192000/192001, 8-channel + over-duration pre-checks, decode proptests (arbitrary bytes and mutated valid WAV never panic, decoded buffers frame-aligned) |
| `tests/whisper_tests.rs` | 4 | 0.01 s | missing-model typed error, existing junk file (Model load error or Unsupported per feature), feature flag reporting, optional real model (+ timeout/cancel checks when feature+model env set) |
| `tests/independent_models_tests.rs` (independent pod, not edited) | 7 | 0.41 s | CLI contract for UI Preferences: list/status JSON, set-active/remove, manifest errors, info; **all 7 pass, including `models_status_json_reports_missing_active_file_without_failing`** |
| `tests/independent_tests.rs` (independent pod, not edited) | 14 | 0.31 s | independent unit/property-style contract checks (cleanup, TTS prep, WAV, DSP, catalog, URL validation, downloads, manifest, SCV1, transcribe); **all 14 pass** (includes `tts_prep_strips_markdown_image_bang_prefix`) |
| `tests/independent_property_tests.rs` (independent pod, not edited) | 11 | 0.05 s | independent proptests; **all 11 pass** — pod updated `structured_wav_headers_are_accepted_exactly_when_well_formed` to `data_len % (channels × 2) == 0` plus frame-count assertions (WAV frame alignment, decode/encode, resample/to_16k bounds, cleanup/TTS-prep properties) |

Measured real-host results (re-run after review 008a fixes):

- **Windows TTS** (real default voice `Microsoft George [en-GB]`): test
  `windows_tts_synthesizes_non_empty_valid_pcm` printed
  `text=53 chars -> 73280 samples (4.58 s), 146560 bytes, synthesis 91 ms, rms 1376`
  (debug); debug CLI measured 101 ms synthesis for the same 73,280-sample clip; the real
  timeout/cancel test passed in sibling tests. Release measurements are in the TTS table
  above (73–80 ms synthesis; 125–297 ms process wall).
- **transcribe.cpp + moonshine-tiny** (built from source, opt-in env test): real
  transcription of 11.0 s `jfk.wav` in **389 ms** (debug provider, includes private temp
  WAV + spawn + model load + bounded reader threads); CLI auto-provider test passes;
  release CLI `scarpa-speech asr --file jfk.wav` (auto provider): **431 ms** whole process,
  same transcript; every timeout/cancel/failing test confirmed 0 leaked
  `scarpa-speech-asr-*.wav` files in the OS temp dir.
- **whisper.cpp + ggml-base.bin** (`--features whisper`, opt-in env test, run before the
  pod follow-up changes): real transcription of 11.0 s `jfk.wav` in **1445 ms** (debug,
  includes model load), plus bounded-wait checks (1 ms timeout → typed `Timeout` promptly;
  pre-cancelled token → typed `Cancelled`); that full feature run passed 152/152, exit 0
  (suite size then; current full offline suite is 197/197 green on this host — see the results table).
- **Online catalog download** (opt-in test): moonshine-tiny via CLI HTTPS download,
  35,466,912 bytes, SHA-256 matched, **14 progress lines**, installed/active/status/remove
  verified (2.60 s total test).
- **Release build (portability pass):** `cargo build --release --offline` → clean release
  compile **1m 11s (72.13 s)**, `exit 0`; final incremental rebuild after a message-only
  edit **29.25 s**, `exit 0`; `scarpa-speech.exe` **3,262,464 bytes** (larger because
  rustls + ring are statically linked instead of native-tls/SChannel). Release smoke:
  `--version`
  prints `scarpa-speech 0.1.0 (x86_64-pc-windows-msvc)`; `info --json` has `version 0.1.0`,
  `target x86_64-pc-windows-msvc`, `tts.windows.available true`,
  `tts.system.available false` with the typed unsupported reason. Earlier release build
  (pre-portability, after pod follow-up) was 9.87 s / 1,860,096 bytes; release CLI TTS
  smoke (3 texts) and ASR CLI 431 ms for 11.0 s were measured then.
- **Stall/cancel test timings** (debug, local fixture): stalled body with 250 ms idle
  timeout returned typed `Timeout` well under the 3 s bound; cancel token and marker
  during a stalled body (30 s idle timeout) returned typed `Cancelled` in <1 s (actual
  ~poll interval 40 ms); trickling server hit the 250 ms total budget under 2 s; all
  removed `.part` and marker files.
- Default `cargo test` env-gated tests print `SKIP …` honestly when env vars are absent
  (real transcribe model, real whisper model, online download, zh TTS voice).
- Build-environment gotcha found while re-running: under `--features whisper`, Cargo
  prepends whisper-rs-sys's CMake build directories to the test process `PATH` (>10 KB),
  which exceeds cmd.exe's PATH limit; test helper scripts therefore invoke
  `%SystemRoot%\System32\ping.exe` by full path (product code is unaffected).

### Independent pod oracle update (brief history)

When the WAV frame-alignment rule was added at the agent/speech pod's request,
`tests/independent_property_tests.rs` briefly still had the pre-alignment oracle
(`data_len % 2 == 0`); that file is owned read-only by the independent pod and was not
edited here. The pod then updated its own oracle (2027-01-01 13:06:59) to
`data_len % (channels as usize * 2) == 0` with frame-count assertions, and the test now
passes. Current final state after the portability pass:
**`cargo test --offline --no-fail-fast` → 197 passed, 0 failed, 0 ignored, 0 warnings**
(165 crate-owned + `independent_models_tests` 7/7 + `independent_tests` 14/14 +
`independent_property_tests` 11/11).

## What is tested vs deferred

**Tested here (real, not mocked):** Windows WinRT voice enumeration, default-voice
selection and synthesis (non-empty, non-silent, 16 kHz mono PCM16), real WinRT timeout
(1 ms → typed `Timeout`) and cancel-during-synthesis (→ typed `Cancelled`); transcribe.cpp
build + real moonshine-tiny transcription of 11 s speech through the subprocess provider
and CLI; real HTTPS catalog download of moonshine-tiny with pinned SHA-256 via the CLI;
whisper.cpp + `ggml-base.bin` real transcription, timeout and pre-cancel (feature build);
SCV1 byte compatibility with the documented relay codec (independent reference mirror);
all deterministic cleanup/TTS-prep/WAV/DSP/download logic including proptest invariants
(cleanup word-order/dimension/Unicode, resample/WAV decode, SCV1 chunking, TTS-prep);
subprocess timeout/cancel/bounded-pipe/argv-safety with fake helper scripts; stalled/
trickling download timeout/cancel with the local fixture server; CLI exit codes/stderr
formats; structural invariants.

**Tested only against fakes / skipped on this host:** all catalog models except
moonshine-tiny (accuracy/speed not measured); Chinese Windows voice synthesis (no zh voice
installed; test skips typed); SystemTts real `say`/`espeak-ng` synthesis and the Unix
fake-engine/timeout/cancel tests (all `cfg`-gated to macOS/Linux; not compiled or run on
this Windows host — only the parsers, argv builders and Windows-side `Unsupported` paths
ran here); local-HTTP download fixtures are fake entries (real HF path covered only by the
earlier moonshine-tiny online test, not re-run after the rustls switch); transcribe.cpp
GPU backends; transcribe.cpp streaming flags (`--stream-chunk-ms`);
Whisper cancel-while-running with a real model (only timeout + pre-cancel are exercised;
worker detachment is the same path for both); Ctrl+C console events (token/marker paths
are tested instead).

**Deferred / not implemented:** phone-to-agent push-to-talk wiring (relay `SCA1` →
buffer → `AsrProvider` → `AgentSession` → `TtsProvider` → `SCV1` forwarding; relay already
supports codec 0 and `SCV1`, but the desktop agent host/UI is a separate slice); streaming
or partial ASR; Silero VAD / GTCRN denoise; in-process transcribe.cpp FFI binding;
Piper/Kokoro TTS; SSML synthesis in WinRT; first-audio latency measurement / streaming
delivery while later chunks synthesise; cleanup punctuation/casing model, delete-only
tagger, LLM rewrite, non-English fillers/sentence repair; vocabulary UI/settings
(`scarpa.settings/1` lives in the UI slice; this crate exposes model catalog/download +
`resolve_model` / `resolve_active_model`); Preferences gpui screen; Whisper vocabulary
prompt; edge cases of Windows paths longer than 260 chars; resumable download across app
restarts after a hard kill is opportunistic (leftover `.part` + Range) and has no locked
single-downloader mutex (two concurrent downloads of the same id would race on `.part`;
not tested, not claimed); `models cancel <id>` is CLI-tested by creating a `.part` and
checking the marker, not against a live cross-process download; the real `asr --timeout-ms`
CLI test uses the fake helper script (the real transcribe.cpp run is env-gated separately).

Known honest limits (after review 008a):

- **transcribe.cpp subprocess:** only the direct child is killed (a grandchild it might
  spawn is not killed; the real CLI spawns none); on timeout/cancel reader threads are
  detached so an inherited pipe cannot delay the typed return; a hard process crash can
  leave one random-named `scarpa-speech-asr-<32 hex>.wav` in the OS temp directory. The
  normative contract `docs/paper-loop/speech.md` was amended by the manager to record this
  transient private temp-WAV exception and its lifetime.
- **Whisper:** timeout/cancel returns typed promptly, but whisper.cpp's FFI call finishes
  in a detached worker holding the shared model context; do not overlap calls after a
  timeout. Model load is synchronous with no timeout. Feature build requires CMake/MSVC
  and `CMAKE_GENERATOR="Visual Studio 17 2022"` on this host.
- **Windows TTS:** bounded polling timeout/cancel is tested with real synthesis; plain
  text only (SSML unused by WinRT), full-clip synthesis per chunk (time-to-first-audio not
  measured).
- **SystemTts (macOS/Linux):** OS engines only (`say` / `espeak-ng`); real synthesis was
  not measured on this Windows host, and on Linux `espeak-ng` must be installed (typed
  missing-binary error otherwise). The text is passed to `say` as the last argument and to
  `espeak-ng` on stdin; each synthesis validates the voice against the engine's voice list
  first, so a provider with a missing voice returns typed `Config`, and timeout/cancel kills
  the direct child (a grandchild is not killed). Private temp WAVs use
  `scarpa-speech-tts-<32 hex>.wav`, exclusive `create_new` (0600 Unix), removed on every
  path; a hard crash can leave one random-named `.wav` in the OS temp directory.
- **Audio bounds:** rates are restricted to 8–192 kHz; linear resampling has no
  anti-alias filter; 60 s/PTT and resample caps are enforced before allocation.
- **Cleanup:** deterministic heuristics, English-only filler list (six items; `er`
  excluded) and sentence repair; opt-in self-correction replaces from the last sentence
  terminator.
- **Downloads:** ureq per-read polling timeout (`timeout_per_read`) is what makes stalled
  bodies cancellable/timeout-able; TLS is rustls + ring + Mozilla webpki roots (no OS trust
  store / OpenSSL; HTTPS URLs refuse downgrade redirects, max 10 redirects); the
  single-writer manifest has no cross-process lock;
  provenance/sha256 is verified before install and re-verified on every ETag-only install;
  model licence metadata is taken from the Hugging Face repo cards / LICENSE / NOTICE files
  as of 2027-01-01 and is not legal advice; `whisper-large-v3-turbo` / `whisper-small`
  catalog files are transcribe.cpp GGUFs (not usable with whisper-rs); the contract's
  "Nemotron 27 languages" was corrected in the catalog to the verified model card count
  (32 transcription-ready locales / 40 in tokenizer); transcribe.cpp `--language auto`
  language is unreported (`None`); download JSON progress lines are throttled (14 events
  for the 35 MB moonshine-tiny download).

North-star: consulted — catalog entries record verified facts vs. the contract's unverified
"27 languages" claim (an output never claims more than was measured), `auto` language is
reported as `None` rather than guessed, "verified" is defined as URL/size/hash/metadata
verification and explicitly does not claim accuracy, cleanup keeps the raw transcript and
never silently rewrites spoken dimensions or digits, timeout/cancel/cap responses are typed
rather than silent truncation, and download/licensing/capability boundaries are stated in
`info`, `models list` and typed errors (what an output claims; defaults that could
overstate knowledge; capability boundaries).
