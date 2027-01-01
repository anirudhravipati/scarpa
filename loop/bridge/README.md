# scarpa-bridge — desktop bridge for the phone interface, agent and speech

`loop/bridge` (package `scarpa-bridge`, lib `scarpa_bridge` + bin `scarpa-bridge`) connects the
`scarpa-relay` phone interface (`scarpa.phone/1`) with the agent SDK (`scarpa-agent`
proposals/audit) and the local speech pipeline (`scarpa-speech` ASR/TTS).

Normative contracts: [`docs/paper-loop/phase2-bridge.md`](../../docs/paper-loop/phase2-bridge.md),
[`phone-interface.md`](../../docs/paper-loop/phone-interface.md),
[`relay.md`](../../docs/paper-loop/relay.md),
[`speech.md`](../../docs/paper-loop/speech.md),
[`agent-sdk.md`](../../docs/paper-loop/agent-sdk.md), and
[`install-update.md`](../../docs/paper-loop/install-update.md) for cross-platform
paths/version/binary conventions. Build report and test evidence:
[`docs/research/phase2-bridge-build.md`](../../docs/research/phase2-bridge-build.md).

## Build and test

Prerequisites: Rust 1.101, the Blood authority `build/scarpa-loop` (`.exe` on Windows), and
the built `scarpa-relay` binary for the relay integration tests (`cargo build` in
`loop/relay`, or set `SCARPA_RELAY_EXE`).

```powershell
. .\scripts\env.ps1   # Windows dev helper; other platforms use cargo directly
cd loop\bridge
cargo test --offline
cargo build --release --offline
```

`scarpa-loop` is located via `SCARPA_LOOP_EXE`, beside the current executable, repo
`build/`, or cargo target dirs, using the platform executable suffix. The integration tests
spawn the real `scarpa-relay` server (`serve --bind 127.0.0.1 --port 0 --no-tls --token …`),
a fake plain HTTP/WS phone, the real `scarpa-loop`, and mock agent/speech/TTS providers on
temporary plan copies.

## CLI

```
scarpa-bridge run  --plan PLAN.scarpa --agent ID --relay-url http://127.0.0.1:PORT
                   [--relay-token TOKEN] [--agents-dir DIR]... [--provider mock|openai]
                   [--mock-scenario FILE] [--speech mock|real] [--tts on|off|auto]
                   [--models-dir DIR] [--settings PATH] [--workspace DIR]
                   [--approver human:phone] [--max-intents N] [--poll-ms 100]
                   [--audit PATH] [--audit-transcripts] [--json-events] [--dry-run]
scarpa-bridge once ...
scarpa-bridge --help | --version
```

- `--version` / `version` prints `scarpa-bridge <version> (<target-triple>)`; the version
  comes from the repository-root `VERSION` file (fallback `0.1.0`).
- Exit codes: 0 clean stop, 1 typed failure (`scarpa-bridge for <path>: <Code>: <reason>`),
  2 usage (`scarpa-bridge for usage: <reason>`).
- `once` publishes the initial state, polls events and audio once, waits for the resulting
  agent/ASR/TTS-synthesis work and publishes the final state; `--dry-run` validates
  settings/plan/agent and prints a JSON summary without contacting the relay.

## Cross-platform paths and HTTP

- Settings path precedence: `--settings`, `SCARPA_SETTINGS_PATH`, then the platform config
  location:
  - Windows: `%APPDATA%\Scarpa\settings.json` (fallback `%USERPROFILE%\AppData\Roaming\Scarpa\settings.json`)
  - macOS: `~/Library/Application Support/Scarpa/settings.json`
  - Linux: `$XDG_CONFIG_HOME/scarpa/settings.json` (fallback `~/.config/scarpa/settings.json`)
  - `.scarpa-settings.json` when the platform environment variables are unavailable.
- Models directory precedence: `--models-dir`, settings `models_dir`, `SCARPA_MODEL_DIR`, then
  the `scarpa-speech` platform default (`%LOCALAPPDATA%\Scarpa\models`,
  `~/Library/Application Support/Scarpa/models`, `$XDG_DATA_HOME/scarpa/models` or
  `~/.local/share/scarpa/models`).
- Corrupt/missing settings fall back to defaults and add a typed `SettingsFallback` warning
  row; no secrets are stored in settings.
- HTTP uses `ureq` with `rustls` + webpki roots (ring provider) and no native-tls/OpenSSL;
  bounded timeouts, bounded response bodies, no redirects.
- Real TTS uses `WindowsTts` on Windows and `SystemTts` (macOS `say`, Linux `espeak-ng`)
  elsewhere; real ASR uses `TranscribeCppAsr` with the selected model, language, vocabulary
  and `SCARPA_TRANSCRIBE_BIN` (or `transcribe-cli` in the models dir).

## Behaviour summary

- Publishes validated `scarpa.phone/1` state initially and after every transition, retries
  409 `stale_seq`, coalesces updates, and detects relay restarts (including silent state/seq
  loss) by republishing state and resetting cursors.
- Consumes `GET /api/interface/events` intents (`prompt`, `proposal_accept|reject|edit`,
  `interrupt`/`cancel_run`, informational `voice_start`/`voice_stop`/`tab`/`camera_*`) and
  `GET /api/interface/audio` push-to-talk utterances.
- Agent turns run in worker threads through `scarpa-agent`; proposals stay pending until a
  human accept via `ProposalStore::accept` with the configured `--approver`, atomic plan
  write and audit (the plan is never changed on reject or failure; stale bases error typed).
- PTT codec 0 PCM16 is decoded, transcribed (mock or real ASR), cleaned with the configured
  cleanup style and sent to the agent; codec 1 (WebM/Opus) produces a typed unsupported
  notice and no fake transcript.
- TTS prepares reply text, synthesizes via MockTts or the platform provider, chunks into
  `SCV1`-sized payloads and posts them to `/api/interface/say`; speaking is held for the
  audio duration (or stopped on interrupt/cancel via `/api/interface/say` stop).
- Writes its own append-only JSONL audit (`.scarpa-bridge/audit.jsonl` or `--audit`);
  transcript text is included only with `--audit-transcripts`, never audio bytes.

## Layout

| File | Contents |
|---|---|
| `build.rs` | bakes `SCARPA_VERSION` from root `VERSION` (fallback `0.1.0`) and `SCARPA_TARGET` |
| `src/bridge.rs` | bridge engine, worker threads, intents, proposals, audio, TTS, state loop |
| `src/relay.rs` | blocking relay control-API client (rustls, bounded timeouts) |
| `src/settings.rs` | platform settings paths + `scarpa.settings/1` loader, models dir precedence |
| `src/speech.rs` | PTT decode, mock/real ASR, cleanup, MockTts/WindowsTts/SystemTts |
| `src/state.rs` | `scarpa.phone/1` state types/validation, plan/register/proposal builders |
| `src/audit.rs` | append-only bridge audit JSONL |
| `src/cli.rs`, `src/main.rs` | CLI parsing, exit codes, `--version` |
| `tests/` | CLI and localhost relay integration tests |

## Honest limits

No real LLM network call, real ASR model run, or real TTS audio test runs in the default
suite (mock providers cover the loop; missing model/binary errors are tested with real speech
mode). Streaming partial transcripts, gpui UI hosting/preferences, real phone hardware,
multi-bridge/multi-document and UI start/stop remain deferred by the contract. TTS natural
completion is estimated from the synthesized audio duration because the relay/phone protocol
has no playback-complete acknowledgement. Register sections are bounded to the relay's
32-item size cap.
