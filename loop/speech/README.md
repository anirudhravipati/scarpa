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
    tts.rs             WindowsTts — Windows SAPI/OneCore via Windows.Media.SpeechSynthesis;
                       SystemTts — macOS say / Linux espeak-ng (PCM16 16 kHz mono)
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

On macOS/Linux the same commands work from `loop/speech` (`cargo test --offline`,
`cargo build --release`); downloads use rustls with Mozilla webpki roots + ring, so no
OpenSSL is needed. `espeak-ng` (Linux) is required only for real system TTS synthesis, not
for building. `scarpa-speech --version` prints `scarpa-speech <version> (<target-triple>)`
(version read from repository-root `VERSION`, fallback `0.1.0`).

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
| `transcribe` (preferred) | transcribe.cpp CLI subprocess, GGUF models | `SCARPA_TRANSCRIBE_BIN` + `SCARPA_TRANSCRIBE_MODEL` (or `--model`) | MIT engine; Parakeet TDT v3 / Ultra / Unified English, Qwen3-ASR 0.6B, Cohere Transcribe, Nemotron 3.5, Whisper GGUF, Moonshine. Optional `SCARPA_TRANSCRIBE_VOCABULARY` (comma-separated terms → `--vocabulary`; a term must not contain a comma). Default timeout 120 s (`--timeout-ms N` / `SCARPA_TRANSCRIBE_TIMEOUT_MS`), Ctrl+C cancels: the child is killed and reaped, stdout/stderr are drained and capped at 64 KiB each, typed `Timeout` / `Cancelled`. |
| `whisper` (fallback) | whisper.cpp via `whisper-rs` 0.16 | build with `--features whisper`; `SCARPA_WHISPER_MODEL` (GGML, e.g. `ggml-base.bin`) | no model bundled; without the feature the provider validates the model path then returns `Unsupported`. Default timeout 120 s (`--timeout-ms N` / `SCARPA_WHISPER_TIMEOUT_MS`); timeout/cancel returns typed promptly while the detachable worker finishes whisper.cpp's non-interruptible C call in the background. |
| `mock` | in-process | `--provider mock` | tests/dev only. |

`--provider auto` (default) picks transcribe.cpp when both `SCARPA_TRANSCRIBE_BIN` and
`SCARPA_TRANSCRIBE_MODEL` are set, else whisper when `--model` or `SCARPA_WHISPER_MODEL` is
set, else a typed error (`scarpa-speech for asr: no ASR engine configured…`), never a silent
fallback to a different model. `--language auto|en|zh`; `auto` returns
`Transcript.language = None` because the transcribe CLI does not report the detected
language. Input is any 16-bit PCM WAV at 8–192 kHz with 1–8 channels, **frame-aligned**
(data chunk length a multiple of `channels × 2`; non-aligned data such as a stereo header
with 2 bytes is refused typed at decode, as are implausible rates such as 1 Hz before any
resampling/allocation; the 60 s cap is checked before downmix/resample); output on stdout
is the **raw** transcript text only (run
`cleanup` or call `cleanup()` to clean it). The transcribe.cpp provider writes the PCM to a
private transient WAV (`<temp>/scarpa-speech-asr-<32 random hex>.wav`, exclusive
`create_new`, 0600 on Unix) because the CLI reads a file; it is removed on success, failure,
timeout and cancel (a hard crash can leave one random-named `.wav` in the OS temp dir).

## TTS (text → speech)

Two native OS-voice providers share the `TtsProvider` trait and both output **PCM16 16 kHz
mono** (engine WAV decoded with `decode_wav`, converted with `to_16k_mono` when the engine
uses another rate/channels), with typed errors and bounded timeouts/cancellation:

- `WindowsTts` (Windows, default) uses `Windows.Media.SpeechSynthesis` (SAPI / OneCore
  voices): enumerates voices and the default voice; WinRT async waits use bounded 10 ms
  status polling with a 30 s default timeout (`with_timeout_ms`) and cooperative cancel
  (`with_cancel_token` → `IAsyncInfo::Cancel()`). Non-Windows builds return `Unsupported`.
- `SystemTts` (macOS and Linux, default there) runs the system engine:
  - macOS: `say -v <voice> -o <tmp.wav> --data-format=LEI16@16000 <text>`; voices from
    `say -v ?`.
  - Linux: `espeak-ng -w <tmp.wav> -v <voice> -s 165` (text on stdin); voices from
    `espeak-ng --voices`. A missing `espeak-ng` is a typed `Model` error naming the binary.
  - Both reserve a private, unpredictable temp WAV with exclusive `create_new` (0600 on
    Unix) and remove it on success, failure, timeout and cancellation (a hard crash can
    leave one random-named `scarpa-speech-tts-*.wav` in the OS temp directory). Voice
    selection uses the same id / display-name / unique-substring rules; missing voice is a
    typed `Config` error. Synthesis waits use the same 30 s default timeout and a cancel
    token kills the engine child. On unsupported platforms (`Windows` for `SystemTts`)
    constructors return `Unsupported`.

`MockTts` is the deterministic test/dev provider (sine or silence). Cap: 4000 input
characters per provider call, 2 MiB / ≈65.5 s output.

**CLI provider choice:** `scarpa-speech tts` defaults to `windows` on Windows and `system`
on macOS/Linux; `--provider native` picks the OS default explicitly, `--provider
windows|system` selects a native provider, and `--provider mock` is test/dev only.
`--voice SELECTOR` applies to the native provider in use. `scarpa-speech info` reports
both providers (`tts.windows` and `tts.system` in `--json`) and their voices.

**TTS text preparation is wired into the shipped CLI path:** `scarpa-speech tts` runs
`synthesize_reply` (prepare_tts_text → markdown/code strip, unit/abbrev expansion, sentence
chunking → synthesise each chunk → concatenate under the 2 MiB cap) by default;
`--raw-text` bypasses preparation and sends `--text` to the provider as-is. Direct library
callers of `WindowsTts::synthesize` / `SystemTts::synthesize` get plain text (call
`prepare_tts_text` or `synthesize_reply` first).

```powershell
scarpa-speech tts --text "Hello architect." --out reply.wav       # prepared reply, WAV 16-bit PCM 16 kHz mono
scarpa-speech tts --text "Hello architect." --out reply.pcm --pcm # raw PCM16 LE
scarpa-speech tts --voice "George" --text "Yes." --out yes.wav    # Windows voice
scarpa-speech tts --provider system --voice Samantha --text "Yes." --out yes.wav  # macOS say
scarpa-speech tts --raw-text --text "**as-is**" --out raw.wav     # skip text preparation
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
`hmm` as standalone tokens. `er` is deliberately **not** in the list (review 008a: "ER" is a
real acronym/word, so it is kept). Question repair is conservative and English-only (`Can
you …?`, `Is it …?`; `Do it now.` and `Have it checked.` stay statements). Abbreviations
(`p.m.`, `e.g.`, `etc.`, …) are not sentence terminators.

## TTS text preparation (`tts_prep.rs`)

`prepare_tts_text(reply_text, &TtsPrepOptions)` strips markdown/code/HTML (fenced code
blocks are not read aloud, links/images keep their label and drop the URL — `![alt](url)`
also drops the `!` marker, bare URLs are dropped), expands common
units/abbreviations without touching numbers (`3.5m` → `3.5 metres`, `50%` → `50 percent`,
`e.g.` → `for example`), splits into sentence chunks (default ≤220 chars, `max_total_chars`
2000; both limits clamped to 4000 = provider cap), and emits a plain chunk plus escaped
SSML. Inline markers are replaced by spaces, never deleted: `2*3` → `2 3` (never `23`),
`4.5*2` → `4.5 2`, `1~2` → `1 2`; other operators (`+ - / ^ ×`) pass through untouched.
Numbers stay numeric; SSML is for SAPI/Piper-style providers (v0 `WindowsTts` uses plain
text). `synthesize_reply(provider, text, &options)` is the shipped synthesis helper (used by
the CLI `tts` command): it prepares text, synthesises each chunk and concatenates the PCM
under the 2 MiB reply cap. Never runs on the raw ASR transcript.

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
scarpa-speech models download moonshine-tiny [--json-progress] [--idle-timeout-ms N]
scarpa-speech models cancel moonshine-tiny             # marker file for a running download
scarpa-speech models remove moonshine-tiny
scarpa-speech models set-active moonshine-tiny
```

Storage: `%LOCALAPPDATA%\Scarpa\models` on Windows, `~/Library/Application Support/Scarpa/models`
on macOS, `$XDG_DATA_HOME/scarpa/models` or `~/.local/share/scarpa/models` on Linux (override
`SCARPA_MODEL_DIR`, or `--models-dir DIR`), `installed.json` (schema `scarpa.models/1`: id, file, sha256, size, date, engine, name,
source_url, active id), saved atomically via a uniquely named temp sibling + rename (old
manifest stays intact if save fails; single-writer assumption). `installed.json` may carry
one leading UTF-8 BOM (Windows editors); it is ignored before parsing and strictness is
otherwise unchanged (double BOM, trailing garbage, wrong schema, corrupt JSON stay typed
errors; `save` writes no BOM). `models status [--json]` never aborts on an unusable active
model: a valid manifest whose active file is missing, size-mismatched or whose active id
is absent reports `active`, `active_path: null`, `active_problem` (typed reason),
`installed[].file_present: false` and exits 0 (human text says "NOT usable" / "MISSING/size
mismatch"), consistent with `models list --json`; `set-active` remains strict. Downloads stream to
`<file>.part` with progress (`--json-progress` prints `start`, `started`, `progress`,
`verifying`, `done` JSON lines), resume with HTTP Range when a leftover `.part` exists
(SHA-256-pinned entries only), verify SHA-256, rename atomically, and remove `.part`/marker
on any failure, cancel or timeout. **Bounded network waits** (`DownloadOptions`): connect
20 s, response 30 s, idle 30 s, per-read poll 200 ms, total body budget 30 min. A server
that sends headers then stalls fails typed `Timeout` after the idle timeout; cancel
(Ctrl+C / `CancelToken` / `models cancel <id>` marker) is noticed within ~one poll interval
even while a body read is stalled. ETag-only catalog entries (no pinned SHA-256) are never
shortcut as already-installed and never resumed: they re-download, verify the pinned ETag
+ byte count and recompute/record the SHA-256. Model URLs must be `https://` (host, no
userinfo); plain `http://` is allowed only for the exact loopback hosts `127.0.0.1`,
`localhost`, `[::1]` (optional port) — lookalikes like `http://localhost.evil.com/` are
refused. Downloads use HTTP/HTTPS through `ureq` with `rustls` + Mozilla webpki roots and
the ring provider (no OpenSSL native stack); HTTPS catalog URLs may redirect only to HTTPS
(`https_only`), redirects stay capped at 10. `remove` saves the manifest first, then deletes
the file; if deletion fails the error reports the file as an orphan while the manifest
stays consistent. Downloading does
**not** auto-activate a model; run `models set-active <id>`. Library API:
`ModelCatalog::load()`, `download(id, dir, progress_cb, cancel)`, `download_with_options`,
`download_entry`, `download_entry_with_options`, `DownloadOptions`, `verify_installed`,
`remove_installed`, `set_active`, `resolve_model`, `resolve_active_model`,
`list_installed`, `disk_usage`.

## CLI

```
scarpa-speech tts --text "TEXT" --out FILE [--pcm] [--provider native|windows|system|mock] [--voice SELECTOR] [--raw-text]
scarpa-speech asr --file in.wav [--model PATH] [--language auto|en|zh] [--provider auto|transcribe|whisper|mock] [--timeout-ms N]
scarpa-speech cleanup --text "TEXT" [--style polished|casual|notes|verbatim] [--json] ...
scarpa-speech models list|status|download|cancel|remove|set-active ...
scarpa-speech info [--json]
scarpa-speech --version
scarpa-speech --help
```

Exit codes: `0` success; `1` typed failure (`scarpa-speech for <path>: <reason>` on stderr);
`2` usage error (`scarpa-speech for usage: <reason>`). `--version` prints
`scarpa-speech <version> (<target-triple>)` (version from repository-root `VERSION`,
fallback `0.1.0`). `info` reports providers, native voices/default voice (Windows and
SystemTts), ASR engine and model status, models directory/installed/active/disk usage, caps
and timeouts.

## Environment variables

| variable | purpose |
|---|---|
| `SCARPA_TRANSCRIBE_BIN` | path to `transcribe-cli` (transcribe.cpp) |
| `SCARPA_TRANSCRIBE_MODEL` | path to a transcribe.cpp `.gguf` model |
| `SCARPA_TRANSCRIBE_VOCABULARY` | optional comma-separated custom terms (`--vocabulary`) |
| `SCARPA_TRANSCRIBE_TIMEOUT_MS` | optional positive per-call timeout for transcribe.cpp (default 120000 ms) |
| `SCARPA_WHISPER_MODEL` | path to a whisper.cpp GGML model (with `--features whisper`) |
| `SCARPA_WHISPER_TIMEOUT_MS` | optional positive per-call timeout for whisper.cpp (default 120000 ms) |
| `SCARPA_MODEL_DIR` | override models directory |
| `SCARPA_TEST_ONLINE_DOWNLOAD=1` | opt-in real download test (moonshine-tiny, 35 MB) |
| `SCARPA_TEST_AUDIO_WAV` | WAV used by optional real-model tests when engine env is set |

## Honest limits

No model is bundled; no cloud provider; ASR is turn-based (no streaming in this crate);
transcribe.cpp runs as a subprocess on a private, randomly named transient temp WAV that is
removed on success, failure, timeout and cancel (a hard process crash can leave one
random-named `.wav` in the OS temp directory — this transient private temp-WAV exception
is recorded in the normative contract `docs/paper-loop/speech.md`, amended by the manager);
transcribe timeout/cancel kills only the direct `transcribe-cli` child (a grandchild
process it might spawn is not killed; the real CLI spawns none); Whisper is feature-gated
and its timeout/cancel returns typed promptly while the non-interruptible whisper.cpp C
call finishes in a detached worker thread; TTS is OS voices only (Windows SAPI/OneCore;
macOS `say`; Linux `espeak-ng` — no Piper/Kokoro/neural provider) and waits are bounded by a
30 s timeout; Linux needs `espeak-ng` installed for system TTS (typed error naming the
binary otherwise); cleanup is deterministic (no punctuation model, no LLM rewrite,
no optional delete-only tagger yet; filler list and sentence repair are English only; `er`
is not removed); TTS text prep is heuristic (unit/abbreviation table limited to the
documented list; markdown markers become spaces); downloader is single-writer with no
cross-process lock; hidden/unverified catalog entries would be marked `verified: false`
(none in the current catalog — every URL/size/SHA-256 was checked against Hugging Face on
2027-01-01). See `docs/research/speech.md` for what was measured and what was deferred.
