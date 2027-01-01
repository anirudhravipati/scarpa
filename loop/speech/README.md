# scarpa-speech

Local speech-to-text and text-to-speech for the Scarpa phone agent interface.
Local-first, no cloud, no telemetry, no bundled models. Normative contract:
[docs/paper-loop/speech.md](../../docs/paper-loop/speech.md). Build report, measurements,
licences and honest limits: [docs/research/speech.md](../../docs/research/speech.md).

```
loop/speech/
  Cargo.toml           crate scarpa-speech (lib scarpa_speech + bin scarpa-speech)
  models.json          embedded curated model catalog (schema scarpa.models/1)
  src/
    lib.rs             traits AsrProvider / TtsProvider, Transcript, AudioPcm, caps
    error.rs           SpeechError (Unsupported/Config/Io/Model/Audio/Recognition/
                       Synthesis/Limit/Cancelled/Http/Usage) + CLI error lines
    mock.rs            MockAsr (scripted transcripts), MockTts (deterministic sine/zero)
    transcribe.rs      TranscribeCppAsr — transcribe.cpp CLI subprocess (preferred ASR)
    whisper.rs         WhisperAsr — whisper-rs, behind `--features whisper` (fallback)
    tts.rs             WindowsTts — Windows SAPI/OneCore via Windows.Media.SpeechSynthesis
    cleanup.rs         deterministic transcript cleanup (styles + opt-in rules)
    tts_prep.rs        TTS text prep (markdown strip, unit/abbrev expansion, chunks, SSML)
    wav.rs             WAV read/write, 16-bit PCM
    dsp.rs             downmix, linear resample to 16 kHz mono, energy trim, caps
    scv1.rs            SCV1 TTS frame encode/decode + PCM16 chunking (matches relay)
    score.rs           word/character error rate helpers
    models/            catalog, installed manifest, download manager (models.json embedded)
    main.rs            CLI
```

## Build and test

```powershell
. .\scripts\env.ps1
cd loop\speech
cargo test                 # default build: every provider except whisper
cargo build --release      # binary in $env:CARGO_TARGET_DIR\release\scarpa-speech.exe
```

Optional Whisper fallback (compiles whisper.cpp through `whisper-rs`):

```powershell
$cmake = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin"
$env:Path = "$cmake;$env:Path"
$env:CMAKE_GENERATOR = "Visual Studio 17 2022"   # required on the 2027-01-01 host
cargo test --features whisper
```

## ASR (speech → text)

| provider | engine | how to enable | notes |
|---|---|---|---|
| `transcribe` (preferred) | transcribe.cpp CLI subprocess, GGUF models | `SCARPA_TRANSCRIBE_BIN` + `SCARPA_TRANSCRIBE_MODEL` (or `--model`) | MIT engine; Parakeet TDT v3 / Ultra / Unified English, Qwen3-ASR 0.6B, Cohere Transcribe, Nemotron 3.5, Whisper GGUF, Moonshine. Optional `SCARPA_TRANSCRIBE_VOCABULARY` (comma-separated terms → `--vocabulary`). |
| `whisper` (fallback) | whisper.cpp via `whisper-rs` 0.16 | build with `--features whisper`; `SCARPA_WHISPER_MODEL` (GGML, e.g. `ggml-base.bin`) | no model bundled; without the feature the provider validates the model path then returns `Unsupported`. |
| `mock` | in-process | `--provider mock` | tests/dev only. |

`--provider auto` (default) picks transcribe.cpp when both `SCARPA_TRANSCRIBE_BIN` and
`SCARPA_TRANSCRIBE_MODEL` are set, else whisper when `--model` or `SCARPA_WHISPER_MODEL` is
set, else a typed error (`scarpa-speech for asr: no ASR engine configured…`), never a silent
fallback to a different model. `--language auto|en|zh`; `auto` returns
`Transcript.language = None` because the transcribe CLI does not report the detected
language. Input is any 16-bit PCM WAV (resampled to 16 kHz mono, capped at 60 s); output on
stdout is the transcript text only. The transcribe.cpp provider writes a transient temp WAV
(removed as soon as `transcribe-cli` exits) because the CLI reads a file.

## TTS (text → speech)

`WindowsTts` uses `Windows.Media.SpeechSynthesis` (SAPI / OneCore voices): enumerates voices
and the default voice, synthesises text to **PCM16 16 kHz mono** (converted from the WinRT
WAV stream if the voice uses another rate/channels), typed errors. Non-Windows builds return
`Unsupported` (Piper/Kokoro not implemented). `MockTts` is the deterministic test/dev
provider (sine or silence). Cap: 4000 input characters, 2 MiB / ≈65.5 s output.

```powershell
scarpa-speech tts --text "Hello architect." --out reply.wav       # WAV 16-bit PCM 16 kHz mono
scarpa-speech tts --text "Hello architect." --out reply.pcm --pcm # raw PCM16 LE
scarpa-speech tts --voice "George" --text "Yes." --out yes.wav
```

## Transcript cleanup (`cleanup.rs`, no LLM)

`cleanup(raw, &CleanupOptions)` returns `CleanupResult { raw, cleaned, style, counters, rules }`
— the raw transcript is always preserved. Never adds, reorders or changes words outside the
explicit opt-in rules.

| style | fillers (en list) | spacing/caps | sentence repair | notes commands | closes last open sentence |
|---|---|---|---|---|---|
| `polished` (default) | removed | yes | premature breaks, questions, capitals | kept as words | `.` |
| `casual` | kept | yes | capitals only | kept as words | no |
| `notes` | removed | yes | premature breaks, questions, capitals per line | `new line`, `new paragraph`, `bullet point`, `next bullet` | no |
| `verbatim` | no | no | no | no | no — equals raw byte-for-byte |

Opt-in rules (all **off** by default):

- `format_numbers` — only safe English clock times: `three p.m.` → `3 p.m.`,
  `three thirty p.m.` → `3:30 p.m.`, `three o'clock` → `3 o'clock`. Spoken dimensions
  (`two point four metres`, `offset two forty`, `3.5 m`) are never rewritten, with or
  without this flag.
- `resolve_self_corrections` — English markers `actually`, `no wait`, `wait no`, `i mean`,
  `i meant`, `sorry` replace the preceding clause (back to the last sentence terminator):
  `three p.m., actually four` → `Four.`; a marker with nothing before it in the sentence is
  left alone.
- `collapse_restarts` — drops an immediately repeated plain alphabetic word (`the the` →
  `the`); off by default because it can delete real words (`that that`).

Filler list (English only; other languages have none): `um`, `uh`, `erm`, `uhh`, `umm`,
`hmm`, `er` as standalone tokens. Question repair is conservative and English-only (`Can
you …?`, `Is it …?`; `Do it now.` and `Have it checked.` stay statements). Abbreviations
(`p.m.`, `e.g.`, `etc.`, …) are not sentence terminators.

## TTS text preparation (`tts_prep.rs`)

`prepare_tts_text(reply_text, &TtsPrepOptions)` strips markdown/code/HTML (fenced code
blocks are not read aloud, links keep their label, bare URLs are dropped), expands common
units/abbreviations without touching numbers (`3.5m` → `3.5 metres`, `50%` → `50 percent`,
`e.g.` → `for example`), splits into sentence chunks (default ≤220 chars, `max_total_chars`
2000), and emits a plain chunk plus escaped SSML. Numbers stay numeric; SSML is for
SAPI/Piper-style providers (v0 `WindowsTts` uses plain text). Never runs on the raw ASR
transcript.

## Models catalog and downloads

Models are never bundled and never downloaded silently. The embedded `models.json` lists 10
verified `handy-computer/*` transcribe.cpp GGUF models (pinned revision, filename, byte
size, SHA-256, languages, streaming, punctuation/ITN, licence/attribution): Parakeet Unified
English 0.6B, Parakeet TDT 0.6B v3, Parakeet Ultra, Qwen3-ASR 0.6B, Cohere Transcribe 2.0
and 03-2026, Nemotron 3.5 ASR Streaming 0.6B, Whisper Large v3 Turbo / Small (transcribe.cpp
GGUF), Moonshine Tiny.

```powershell
scarpa-speech models list [--json]                     # catalog + installed/active/licence
scarpa-speech models status [--json]                   # installed, active, disk usage, .part files
scarpa-speech models download moonshine-tiny [--json-progress]
scarpa-speech models cancel moonshine-tiny             # marker file for a running download
scarpa-speech models remove moonshine-tiny
scarpa-speech models set-active moonshine-tiny
```

Storage: `%LOCALAPPDATA%\Scarpa\models` (override `SCARPA_MODEL_DIR`, or `--models-dir DIR`),
`installed.json` (schema `scarpa.models/1`: id, file, sha256, size, date, engine, name,
source_url, active id). Downloads stream to `<file>.part` with progress (`--json-progress`
prints `start`, `started`, `progress`, `verifying`, `done` JSON lines), resume with HTTP
Range when a leftover `.part` exists, verify SHA-256 (or pinned ETag for catalog entries
without a hash; unpinned entries are refused), rename atomically, and remove `.part`/marker
on any failure or cancel (Ctrl+C sets the cooperative cancel token). Downloading does **not**
auto-activate a model; run `models set-active <id>`. Library API:
`ModelCatalog::load()`, `download(id, dir, progress_cb, cancel)`, `download_entry`,
`verify_installed`, `remove_installed`, `set_active`, `resolve_model`,
`resolve_active_model`, `list_installed`, `disk_usage`.

## CLI

```
scarpa-speech tts --text "TEXT" --out FILE [--pcm] [--provider windows|mock] [--voice SELECTOR]
scarpa-speech asr --file in.wav [--model PATH] [--language auto|en|zh] [--provider auto|transcribe|whisper|mock]
scarpa-speech cleanup --text "TEXT" [--style polished|casual|notes|verbatim] [--json] ...
scarpa-speech models list|status|download|cancel|remove|set-active ...
scarpa-speech info [--json]
scarpa-speech --help
```

Exit codes: `0` success; `1` typed failure (`scarpa-speech for <path>: <reason>` on stderr);
`2` usage error (`scarpa-speech for usage: <reason>`). `info` reports providers, Windows
voices/default voice, ASR engine and model status, models directory/installed/active/disk
usage, and caps.

## Environment variables

| variable | purpose |
|---|---|
| `SCARPA_TRANSCRIBE_BIN` | path to `transcribe-cli` (transcribe.cpp) |
| `SCARPA_TRANSCRIBE_MODEL` | path to a transcribe.cpp `.gguf` model |
| `SCARPA_TRANSCRIBE_VOCABULARY` | optional comma-separated custom terms (`--vocabulary`) |
| `SCARPA_WHISPER_MODEL` | path to a whisper.cpp GGML model (with `--features whisper`) |
| `SCARPA_MODEL_DIR` | override models directory |
| `SCARPA_TEST_ONLINE_DOWNLOAD=1` | opt-in real download test (moonshine-tiny, 35 MB) |
| `SCARPA_TEST_AUDIO_WAV` | WAV used by optional real-model tests when engine env is set |

## Honest limits

No model is bundled; no cloud provider; ASR is turn-based (no streaming in this crate);
transcribe.cpp runs as a subprocess with a transient temp WAV; Whisper is feature-gated;
Windows TTS is OS voices only; cleanup is deterministic (no punctuation model, no LLM
rewrite, no optional delete-only tagger yet; filler list and sentence repair are English
only); TTS text prep is heuristic (unit/abbreviation table limited to the documented list);
hidden/unverified catalog entries would be marked `verified: false` (none in the current
catalog — every URL/size/SHA-256 was checked against Hugging Face on 2027-01-01). See
`docs/research/speech.md` for what was measured and what was deferred.
