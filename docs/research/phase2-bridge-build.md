# Phase 2 bridge build report — `scarpa-bridge`

Normative contract: [`docs/paper-loop/phase2-bridge.md`](../paper-loop/phase2-bridge.md) (with
[`phone-interface.md`](../paper-loop/phone-interface.md), [`relay.md`](../paper-loop/relay.md),
[`speech.md`](../paper-loop/speech.md) and [`agent-sdk.md`](../paper-loop/agent-sdk.md) as the
linked contracts). New crate: `loop/bridge/` (package `scarpa-bridge`, lib `scarpa_bridge` +
bin `scarpa-bridge`). No other crate or existing test was edited.

North-star: consulted — honest defaults and refusals for codec 1 / missing speech
model-binary / TTS preparation failure, `not claimed` register items and camera calibration
`unclaimed` when the relay reports no calibration, no fake transcripts, no plan change without
an accepted proposal, explicit typed errors + audit rather than silent fallbacks (north-star
"what an output claims", "a default that could overstate knowledge", "a capability boundary").

## Layout

| File | Contents |
|---|---|
| `loop/bridge/Cargo.toml` | `scarpa-bridge` crate; path deps on `scarpa-agent` and `scarpa-speech`; `ureq 3.6.1` (`rustls-no-provider`, `rustls-webpki-roots`) + `rustls 0.23.48` (ring provider; no `native-tls`/OpenSSL); dev deps `tokio`, `tokio-tungstenite`, `futures-util` for tests |
| `build.rs` | bakes `SCARPA_VERSION` from repository-root `VERSION` (fallback `0.1.0`) and `SCARPA_TARGET` for `--version` |
| `src/error.rs` | typed `BridgeError` (`code`, `message`, CLI `subject`) + stable error codes |
| `src/settings.rs` | `scarpa.settings/1` loader (same path/fields as UI Preferences; BOM/size caps; corrupt/missing → defaults + typed warning; `speech.vocabulary_note` and `speech.vocabulary` alias) |
| `src/state.rs` | `scarpa.phone/1` state structs mirroring relay validation bounds + local `validate()`, plan snapshot from `scarpa-loop export-json` + `report`, register builder, proposal cards/summaries/register-delta |
| `src/relay.rs` | blocking relay control-API client (`POST /api/interface/state`, `GET /api/interface/events`, `GET /api/interface/audio`, `POST/DELETE /api/interface/say`, `GET /api/status`, `GET /api/interface/status`), bounded timeouts, no redirects, `X-Scarpa-Token` when `--relay-token` is given, 409 `stale_seq` result type |
| `src/audit.rs` | append-only bridge JSONL (`scarpa.bridge.audit/1`, `.scarpa-bridge/audit.jsonl` or `--audit`), sequence continues after reopen, transcript text only with `--audit-transcripts` |
| `src/speech.rs` | PTT base64 decode/caps/resample, mock/real ASR (`MockAsr` / `TranscribeCppAsr` with selected model + language + vocabulary + `SCARPA_TRANSCRIBE_BIN` or `transcribe-cli` in the models dir, platform `EXE_SUFFIX`), deterministic cleanup (`CleanupStyle` from settings), TTS synthesis (`MockTts` / `WindowsTts` on Windows / `SystemTts` on macOS and Linux) via `prepare_tts_text` + `synthesize_reply` |
| `src/bridge.rs` | the bridge engine: settings/plan/agent setup, state publication with 409 retry and restart detection, intent dispatch, agent turn workers, proposal accept/reject/edit, ASR/TTS workers, audio polling, interrupt/cancel, audit/events |
| `src/cli.rs`, `src/main.rs` | `run` / `once` / `--help` / `--version`; exit codes 0/1/2; typed stderr |
| `tests/cli_tests.rs` | CLI usage/exit codes, missing plan/agent, relay-down `once`, `--dry-run`, settings fallback, mock scenario errors |
| `tests/integration_tests.rs` | end-to-end tests on localhost: real `scarpa-relay` server binary (`serve --bind 127.0.0.1 --port 0 --no-tls --token …`), fake plain HTTP/WS phone, real `scarpa-loop` authority, mock provider/speech/TTS, temp plan copies |

## CLI

```
scarpa-bridge run  --plan PLAN.scarpa --agent ID --relay-url http://127.0.0.1:PORT
                   [--relay-token TOKEN] [--agents-dir DIR]... [--provider mock|openai]
                   [--mock-scenario FILE] [--speech mock|real] [--tts on|off|auto]
                   [--models-dir DIR] [--settings PATH] [--workspace DIR]
                   [--approver human:phone] [--max-intents N] [--poll-ms 100]
                   [--audit PATH] [--audit-transcripts] [--json-events] [--dry-run]
scarpa-bridge once ...            single publish + poll/process cycle (waits for its work)
scarpa-bridge --help | --version
```

- `--plan`, `--agent`, `--relay-url` are required; defaults: `--speech mock`, `--tts auto`,
  `--approver human:phone`, `--poll-ms 100`, `--workspace` = plan folder.
- Settings path precedence: `--settings` → `SCARPA_SETTINGS_PATH` → platform config path
  (Windows `%APPDATA%\Scarpa\settings.json`, fallback USERPROFILE; macOS
  `~/Library/Application Support/Scarpa/settings.json`; Linux
  `$XDG_CONFIG_HOME/scarpa/settings.json`, fallback `~/.config/scarpa/settings.json`;
  deterministic fallback `.scarpa-settings.json`). Models dir precedence: `--models-dir` →
  settings `models_dir` → `SCARPA_MODEL_DIR` → `scarpa-speech` platform default (Windows
  `%LOCALAPPDATA%\Scarpa\models`, macOS `~/Library/Application Support/Scarpa/models`, Linux
  `$XDG_DATA_HOME/scarpa/models` / `~/.local/share/scarpa/models`).
- `--version` / `version` prints `scarpa-bridge <version> (<target-triple>)`, reading the
  repository-root `VERSION` file via `build.rs` (fallback `0.1.0`).
- Exit 0 clean stop; 1 typed error `scarpa-bridge for <path>: <Code>: <reason>`; 2 usage
  `scarpa-bridge for usage: <reason>`. `--help`/`--version` exit 0.
- `once`: publishes the initial state, polls events and audio once, processes the batch and
  waits for its agent/ASR/TTS-synthesis work to finish (queued turns from that batch included),
  publishes the final state, exits 0. If the relay is unreachable at the initial publish or
  poll it exits 1 typed (`RelayUnavailable` / `RelayHttp` / `RelayProtocol`), no crash.
- `run`: polls every `--poll-ms` until `--max-intents N` intents have been processed (then
  stops accepting new work, waits for the active turn/ASR/TTS synthesis, publishes final
  state, exits 0). `--max-intents 0` stops after the initial publish.
- `--dry-run`: validates settings/plan/agent/scenario, builds the initial state, prints a
  `scarpa.bridge.dry-run/1` JSON summary (including the full state and error rows) and exits
  0 without contacting the relay or writing the audit file.
- `--json-events`: lifecycle/status events as JSON lines on stdout (`state_published`,
  `agent_turn_started`, `agent_turn_done`, `proposal_accepted`, `tts_started`/`tts_stopped`,
  `asr_error`, `relay_down`/`relay_up`/`relay_restarted`, `error`, …).

## Behaviour implemented

### Settings (contract item 1)
- Same non-secret `scarpa.settings/1` schema as UI Preferences; unknown keys (`theme`) are
  tolerated, known fields are type-checked and length-capped (64 KiB file cap, 1024-char
  fields, 8192-char vocabulary note).
- Missing or corrupt files → default settings + one typed `warn` row `SettingsFallback` in
  the bridge error list (state `errors.warn` = 1) + `settings_warning` audit record; the
  bridge keeps running. No secret is read from settings (provider keys are env-only via the
  agent spec's `api_key_env`).
- Cross-platform path resolution is a pure `Platform::{Windows,MacOs,Linux}::settings_path`
  rule matching `docs/paper-loop/install-update.md` and the UI `platform` module; env
  overrides (`SCARPA_SETTINGS_PATH`, `SCARPA_MODEL_DIR`) stay authoritative. Unit tests cover
  every platform branch and the models-dir precedence including the speech default fallback.

### State (contract item 2/7)
- `scarpa.phone/1` snapshot schema mirrored field-for-field from the relay contract; every
  bounded field is clamped before publishing and locally validated before POST.
- Plan name/sheets come from `scarpa-loop export-json`; register counts and derived scalar
  lines from `scarpa-loop report`; active space is `model` (no active-space concept is
  exposed by `scarpa-loop report`). `not_claimed` items come from the report's `not claimed:`
  list. `register.proposed` lists pending proposal cards (plus generic items if the plan
  itself reports proposed entities) so accepting/rejecting updates it. `register.derived`
  uses parsed report lines (`length_um`, `area_um2`, …) padded to the reported DERIVED count
  where the report lists fewer lines; sections are capped at the relay's 32-item/200-char
  bounds (a count above 32 is therefore shown as 32 items — relay schema limit).
- `seq` starts at 1 and increases every publish; rapid transitions in one loop cycle coalesce
  into one snapshot. A 409 `stale_seq` is retried up to 3 times adopting
  `last_state_seq + 1`. State is published initially and after every transition, even with
  no phone connected (the relay stores the latest snapshot for late joiners).
- Proposals: pending first (store order) then recent decided (newest first), capped at 40;
  card summary is built from grouped command names (`Propose drawing.line.create (1 command)`),
  `affected_ids` and `register_delta` (`DERIVED +1`, …) come from the stored preview.
- Transcript: last 60 turns (relay max 100), text clamped to 2000 chars, roles
  user/agent/system; ids `t-<n>`.
- Agent status: `speaking` while TTS synthesizing/speaking, `thinking` while a turn/ASR is
  active or queued, `listening` between `voice_start` and `voice_stop`, `proposing` when
  pending proposals exist, else `idle`.
- Camera: best-effort from relay `/api/status` (`sensing`/device/last frame from camera-role
  devices or latest frame); calibration always `unclaimed` (the relay reports none); if the
  status call fails the honest default `{sensing:false, calibration:"unclaimed", device:"",
  last_frame_ms:null}` remains. There is no `software` field in the relay's
  `InterfaceState`/phone schema in the current contract, so none is emitted.

### Relay polling and failure handling (contract item 3)
- Event and audio polls are non-consuming `after=` queries; the bridge advances
  `last_event_seq` and `last_audio_id` (`next_after`) after processing.
- Bounded HTTP timeouts (4 s global/recv body, 1 s connect, no redirects); relay down in
  `run` → one typed `RelayUnavailable` error row + `relay_down` status/JSON event/audit, no
  crash, retries with exponential backoff up to 2 s. On recovery a `RelayReachable` info row
  is added and the state is republished.
- Restart detection: in addition to the down/up transition, a periodic continuity check
  compares the relay's `/api/interface/status` `last_state_seq`/`last_intent_seq` with the
  local published seq/cursor. A relay restart that happens while a connect attempt was in
  flight (so no error was observed) is detected this way: typed `RelayStateLost` error row,
  full state republished, and event/audio cursors reset to 0 so new events with seq 1.. are
  processed (verified by the restart integration test). When the relay is swapped and phone
  events arrived during the outage, a stale accept cannot execute because the relay never
  delivered it; an external plan change surfaces as `StaleBase`.
- Absent audio endpoint (older relay returning 404): one `info` row
  `AudioEndpointUnavailable` and the bridge keeps working for text; current relay has the
  endpoint.

### Intents (contract item 4)
- `prompt {text, context?}`: validates non-empty/4000-char bound, adds a user transcript
  turn, runs an agent turn (queued if another turn is active, queue bounded to 16) with the
  agent spec from the registry and provider per flag/spec, adds the joined assistant reply
  text (all `Text` events) as an agent turn, refreshes proposals/register from the proposal
  store and plan report, and publishes (proposals are pending; the plan is never written
  without accept). Agent errors become typed `error` rows + system transcript messages.
- `interrupt` / `cancel_run`: cancels the active agent session via its cancel handle,
  clears queued turns/ASR/utterances, cancels TTS synthesis, stops TTS (relay
  `DELETE /api/interface/say` when speaking) and sets `tts.speaking=false`; a cancelled turn
  records a system "Run cancelled." message and no error row.
- `proposal_accept {id}`: opens the agent proposal store, refuses unknown ids typed
  (`ProposalNotFound`), ignores terminal proposals honestly (`proposal_duplicate_ignored`
  audit, no error count, no state mutation), and accepts pending ones through
  `ProposalStore::accept(id, Some(plan), approver, loop_cli, agent_audit)` — the same
  atomic write, base-hash/stale check, fresh-preview check and rollback path as the agent
  SDK, with the bridge's plan as explicit override. Success: bridge audit `proposal_accept`
  (`proposal_id`, `approver`, `device`, before/after sha256), refresh plan snapshot +
  proposals (accepted card, register derived/proposed updates). Failure (e.g. `StaleBase`,
  `ProposalInvalid`, `ProposalNotFound`): typed error row with the agent error code, system
  transcript message, bridge audit `proposal_accept_failed`, proposal stays pending and the
  plan is untouched. Approver is the `--approver` value verbatim (device is recorded in the
  audit rows; pass e.g. `human:phone:<device>` if you want the device in the approver).
- `proposal_reject {id}`: `ProposalStore::reject` with approver; plan untouched; state card
  rejected; audit `proposal_reject` / `proposal_reject_failed`; duplicate/terminal ignored
  like accept.
- `proposal_edit {id, text?}`: checks the proposal exists and is pending; builds a prompt
  referencing the proposal id and summary plus the edit text (without text: asks the agent
  to propose an edited version referencing the id/summary), adds a user turn
  (`Edit proposal <id>: <text>` / `Edit proposal <id> (<summary>)`), queues/starts a turn
  and returns the assistant reply as an agent turn. Audit `proposal_edit` records id,
  device, `has_text`, and text only with `--audit-transcripts`.
- `voice_start`/`voice_stop`: informational only (listening status + audit); audio arrives
  through the relay utterance queue. `tab` / `camera_start` / `camera_stop` / `ping` are
  audited and ignored (acknowledged honestly via `intent_ignored` JSON event).

### Push-to-talk utterance pipeline (contract item 5)
- Poll `GET /api/interface/audio?after=<last_audio_id>&limit=4`.
- `codec 1` (WebM/Opus) and any non-0 codec: typed `warn` `AudioUnsupported` row + system
  transcript notice + `asr_unsupported` audit; no user transcript and no agent turn (no fake
  transcript).
- `codec 0`: decode `pcm16_base64` (standard/no-pad base64), enforce 2 MiB / non-empty /
  even-length / sample-rate > 0, resample to 16 kHz mono if needed and enforce the 60 s cap
  (`AudioInvalid` typed error + system message on malformed audio).
- ASR runs in a worker thread (one active, queue bounded to 4): `--speech mock` uses
  `MockAsr::new()` (deterministic `mock transcript (<duration> ms)`); `--speech real`
  resolves language (`auto|en|zh`), vocabulary terms from settings, model from
  `speech.model_id` + models dir manifest (`resolve_model`) or the active installed model
  (`resolve_active_model`) or `SCARPA_TRANSCRIBE_MODEL`, and the binary from
  `SCARPA_TRANSCRIBE_BIN` or `transcribe-cli(.exe)` in the models dir, then uses
  `TranscribeCppAsr` with the shared cancel token. Missing model/binary/engine failure →
  typed error row (`SpeechUnavailable` / `SpeechFailed`), system transcript
  ("Speech recognition failed (…): …"), `asr_error` audit; process stays alive and text
  prompts keep working.
- Cleanup: `scarpa_speech::cleanup` with the settings style (`polished` default, `casual`,
  `notes`, `verbatim`) and language; raw transcript preserved in memory and optionally in
  audit (`--audit-transcripts`), cleaned text becomes the user transcript turn and the
  agent prompt. Empty transcript → `warn` + system message, no agent turn.
- `voice_start`/`voice_stop`/partial disconnect: the relay discards partial utterances on
  disconnect (verified via relay interface status `audio.partial_discarded`); the bridge
  never sees a partial and adds no transcript/proposal for it.

### TTS (contract item 6)
- `--tts on|off|auto` (default `auto`): on = always synthesize; off = never; auto = on when
  settings `voice.enabled` is true, or when `--speech mock` (so the offline demo/tests use
  `MockTts` without Windows voices).
- After a successful, non-cancelled turn with reply text and TTS enabled:
  `synthesize_reply(provider, reply, TtsPrepOptions::default())` runs in a TTS worker
  (`prepare_tts_text`, chunking, 2 MiB cap); `MockTts` in mock mode, `WindowsTts` on Windows
  or `SystemTts` (macOS `say`, Linux `espeak-ng`) on other targets in real mode (voice
  id/selector from settings when set, typed error if unavailable). Synthesis
  failures (e.g. reply becomes empty after markdown stripping, provider error, limit) →
  typed `TtsFailed` error row + `tts_error` audit/event, transcript still shown, no speaking
  state.
- Synthesized 16 kHz mono PCM is chunked with `chunk_pcm16_16k` (200 ms chunks, ≤256 KiB),
  sent to `POST /api/interface/say` as JSON `chunks` batches of ≤8 (`codec:"pcm16"`,
  `sample_rate:16000`, `timestamp_us`, `audio_base64` payload) so the relay wraps each in a
  `SCV1` frame (relay assigns SCV1 seqs). On success: `tts.speaking=true`, `tts.seq` bumps,
  `tts_started` audit/event. If the relay drops all chunks (no phone/backpressure) or a say
  call fails → typed `TtsFailed` error + `tts_error` audit, speaking stays false; partial
  drops add a `warn`.
- `tts.speaking` is held for the synthesized audio duration + 150 ms, then set false
  (bumping `tts.seq`, `tts_stopped reason=completed`), which also makes the relay stop the
  session after playback. Rationale: the relay/phone protocol has no playback-complete ack,
  and setting `speaking=false`/`DELETE /say` immediately after posting makes the relay's stop
  gate discard the queued frames before the phone plays them. Interrupt/cancel (and a new
  reply superseding old speech) cancels synthesis, calls `DELETE /api/interface/say` when
  speaking, sets `tts.speaking=false`, and audits `tts_stopped reason=interrupt|cancel_run|new_reply`.
  A `once` cycle and `--max-intents` stop exit after posting the chunks (the relay continues
  forwarding queued frames); no stop is sent on clean exit.

### Audit (contract item 8)
- Append-only JSONL `scarpa.bridge.audit/1` at `<workspace>/.scarpa-bridge/audit.jsonl` or
  `--audit PATH`; `seq` continues across reopens; each line has `ts`, `seq`, `event` plus
  fields. Events: `intent` (kind, intent_seq, device, id/has_text...), `agent_turn_started`,
  `agent_turn`, `proposal_accept`/`proposal_accept_failed`/`proposal_reject`/
  `proposal_reject_failed`/`proposal_edit`/`proposal_duplicate_ignored`, `asr_transcript`
  (metadata + raw/cleaned chars), `asr_error`, `asr_unsupported`, `asr_empty`,
  `tts_started`/`tts_stopped`/`tts_error`, `interrupt`, `relay_down`/`relay_up`/
  `relay_restarted`/`relay_error`, `settings_warning`, `notice`.
- Audio bytes are never written. Prompt/reply/raw/cleaned transcript text is written only
  when `--audit-transcripts` is passed (otherwise `*_chars` counts only). The agent's own
  `.scarpa-agent/audit.jsonl` / `proposals.json` remain authoritative for agent turns and
  proposal acceptance provenance (approver recorded there too).

## Build and test results (this host, 2027-01-01)

Environment: `. .\scripts\env.ps1` (Rust 1.101 stable-x86_64-pc-windows-msvc). The relay
integration tests spawn the real `scarpa-relay` binary (found via `SCARPA_RELAY_EXE`,
`$CARGO_TARGET_DIR/debug`, `build/`, or `loop/relay/target/debug`); it was built from the
current `loop/relay` tree with `cargo build --offline` (includes the committed
`scarpa.phone.audio/1` endpoint, commit `c6b97c3`). `build/scarpa-loop.exe` was already
present and is the real Blood authority.

```powershell
cd loop\relay  ; cargo build --offline     # rebuild relay binary for the audio endpoint tests
cd ..\bridge   ; cargo build --offline     # ok (debug binary scarpa-bridge.exe)
cargo test --offline                       # 38 tests passed, 0 failed
cargo build --release --offline            # ok (release binary scarpa-bridge.exe)
```

`cargo test --offline` exact breakdown:

- `src/lib.rs` unit tests: **16 passed, 0 failed** — CLI parsing/usage, settings
  parse/fallback/corrupt, platform settings paths + models-dir precedence, rustls/no-native-tls
  guard, state bounds/register/report parsing, audit append/reopen, speech
  vocabulary/cleanup styles/mock ASR/TTS/missing model/empty-after-prep TTS error.
- `tests/cli_tests.rs`: **5 passed, 0 failed** — help/version/usage exit codes (including
  exact `scarpa-bridge <version> (<target>)` for `version` and `--version`), missing
  plan/unknown agent typed errors, `once` against down relay (`RelayUnavailable`, exit 1),
  `--dry-run` valid/missing/corrupt settings (no audit file written), mock scenario
  parse/provider conflict.
- `tests/integration_tests.rs`: **17 passed, 0 failed** —
  1. initial state published (phone joined before bridge) schema/plan/agent/register/seq,
     late joiner receives latest stored snapshot;
  2. prompt intent → user+assistant transcript, pending proposal card, state seq grows,
     plan file unchanged, audit metadata without transcript text;
  3. accept intent → plan changed once (entities 12 → 13, register derived 11 → 12), card
     accepted, register proposed cleared, bridge audit `proposal_accept` with approver
     `human:phone`, agent audit `proposal_accepted` with approver, duplicate accept relay
     `already_decided` ignored with no further change;
  4. reject intent → card rejected, register proposed cleared, plan bytes unchanged,
     audit entries, duplicate reject `already_decided`;
  5. stale-base accept (plan modified externally) → typed `StaleBase` error row + system
     transcript, proposal stays pending, plan unchanged, audit failure entry;
  6. `proposal_edit` with text → user edit turn + assistant reply + new pending proposal,
     audit `proposal_edit` id/has_text/text_chars;
  7. PTT `voice_start` + SCA1 PCM16 (100 ms) + `voice_stop` → relay utterance → mock ASR
     `Mock transcript (100 ms).` (polished cleanup) → user turn + agent reply + proposal;
     codec 1 SCA1 → `AudioUnsupported` warn + system notice, no fake user transcript; partial
     utterance + disconnect discarded by relay, no transcript/proposal;
  8. TTS auto in mock mode → MockTts SCV1 frame arrives at phone (codec 0 PCM16 16 kHz,
     seq 1, 3200 bytes for "Done."), `tts.speaking=true` then closes to false with
     `tts_stopped reason=completed` and agent status proposing;
  9. TTS interrupt → speaking false, relay TTS speaking false, audit `tts_stopped
     reason=interrupt` and `interrupt`;
  10. relay killed and restarted on the same port → bridge stays alive, typed error row,
      no plan change, recovers and republishes state on new relay, processes new event seq 1
      accept, plan changes once;
  11. real speech with missing model (`settings.model_id` not installed) → typed
      `SpeechUnavailable` error row + system transcript, no user transcript, text prompt
      still works;
  12. real speech with installed model manifest but missing transcribe binary → typed
      `SpeechUnavailable` (binary not configured), text prompt still works;
  13. TTS preparation failure (reply is only a fenced code block) → typed `TtsFailed` error
      row + `tts_error` audit, assistant transcript still shown, no TTS started;
  14. corrupt settings with `once` → exits 0, state `errors.warn=1`, plan valid, audit
      `settings_warning` status corrupt;
  15. external state seq 5 → bridge initial publish gets 409 and retries adopting seq ≥ 6;
  16. `--audit-transcripts` opt-in → audit includes prompt/reply text;
  17. `once` with a prompt and a PCM16 PTT utterance queued before the bridge starts →
      exits 0 and publishes both transcript turns, both assistant replies and 2 pending
      proposals.

Not run / honest deferrals:
- No real LLM network call (mock provider only in tests; `--provider openai` builds the
  agent's `OpenAiCompatibleProvider` from the spec `base_url`/`api_key_env`, missing key is a
  typed turn error; no live API test).
- No real ASR model/binary execution and no real platform TTS audio test in the default
  suite (mock providers cover the loop; missing model/binary paths are tested with real
  speech mode). Real platform TTS (`WindowsTts` / `SystemTts`) and `transcribe.cpp` remain
  optional environment tests, not run here. `cargo fmt` component is not installed on this
  toolchain (formatting done by hand; debug/release builds emitted no warnings).
- Cross-platform portability follow-up: HTTP uses rustls + webpki roots (no
  `native-tls`/OpenSSL in `Cargo.lock`, guarded by a unit test); settings paths follow
  `docs/paper-loop/install-update.md` (Windows APPDATA, macOS Application Support, Linux XDG
  config, env overrides authoritative) and models dir uses the `scarpa-speech` platform
  default; `--version` prints `scarpa-bridge <version> (<target>)` from root `VERSION` via
  `build.rs`; tests use `std::env::consts::EXE_SUFFIX` and search env/beside-exe/bundle/repo
  build/target dirs instead of hard-coded `.exe` names, with no PowerShell requirement. Tests
  ran on Windows only in this session; macOS/Linux path branches are covered by pure unit
  tests and real TTS selects `WindowsTts` on Windows / `SystemTts` elsewhere.
- Relay integration tests need a built `scarpa-relay` binary (the crate pins rustls
  `=0.23.46` while agent/speech now pin `=0.23.48`, so the test crate intentionally spawns
  the relay process rather than linking its library).
- No gpui UI hosting / Preferences bridge controls; no real phone hardware; no streaming
  partial transcripts; no model downloads in tests; no multi-bridge/multi-document; no UI
  commands for bridge start/stop (all deferred by the contract).
- TTS natural completion has no phone playback ack; speaking is held by audio-duration
  estimate as described above. Register sections are bounded/capped at 32 items by the relay
  schema (counts above 32 display as 32 items). Camera calibration is always `unclaimed`
  because the relay status carries none.
- Sync proposal accept/reject in the main loop may pause event polling for the duration of
  one `scarpa-loop` preview/commit (~hundreds of ms); agent turns/ASR/TTS run in worker
  threads. Queues are bounded (16 prompts / 4 utterances / 200 error rows / 60 transcript
  turns / 40 proposal cards).
