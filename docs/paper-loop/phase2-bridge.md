# Phase 2 — desktop bridge wiring the phone interface, agent SDK and speech

Goal: a real running loop: phone Talk/Review ↔ relay ↔ desktop bridge ↔ agent host/proposals
↔ plan + speech (push-to-talk → ASR → agent → TTS → phone). Headless Rust bridge first
(`loop/bridge`, crate `scarpa-bridge`); the gpui UI attaches to the same bridge/bus later.

## Relay addition — deliver phone push-to-talk audio to the desktop

The relay currently counts interface `SCA1` audio but does not hand it to the desktop. Add:

- On an `interface` WS: `voice_start` opens an utterance; following `SCA1` chunks with codec 0
  (PCM16 mono 16 kHz) are appended (caps: ≤60 s / ≤2 MiB per utterance); `voice_stop` finalizes
  it as `Utterance { id (monotonic u64), device, codec, sample_rate: u32, duration_ms,
  pcm16: bytes, created_seq }`; disconnect/error discards the partial utterance (counted).
  Codec 1 (WebM/Opus) is stored/typed as unsupported for the bridge (reported, not decoded);
  audio without an open voice_start is ignored/dropped counted. Bounded utterance ring (e.g.
  8 utterances / 16 MiB total; oldest evicted, drops counted; codec 0 only retained).
- Control API (same loopback-or-token auth): `GET /api/interface/audio?after=<id>&limit=<n>`
  returns JSON `{schema:"scarpa.phone.audio/1", utterances:[{id, device, codec, sample_rate,
  duration_ms, pcm16_base64}], dropped, next_after}` non-consuming; desktop advances `after`.
  Optional `GET /api/interface/audio/latest`. Status endpoint includes audio queue counts.
- Tests: voice_start/chunks/voice_stop utterance framing/caps/eviction; after/limit; auth;
  codec 1 reported unsupported; disconnect drops partial; non-interface roles refused; page
  already streams PCM16 for PTT (verify).

## Bridge crate `loop/bridge` (`scarpa-bridge`, Rust lib + bin)

CLI: `scarpa-bridge run --plan PLAN.scarpa --agent <id> --relay-url http://127.0.0.1:PORT
[--relay-token TOKEN] [--agents-dir DIR] [--provider mock|openai] [--mock-scenario FILE]
[--speech mock|real] [--models-dir DIR] [--settings PATH] [--workspace DIR]
[--approver human:phone] [--max-intents N] [--poll-ms 100] [--json-events] [--dry-run]`,
`scarpa-bridge once ...` (single poll/process cycle for tests), `--help`. Exit 0 on clean stop,
1 typed error, 2 usage; typed stderr `scarpa-bridge for <path>: <reason>`.

Loop:
1. Read settings `scarpa.settings/1` (`%APPDATA%\Scarpa\settings.json` or `--settings`,
   `SCARPA_SETTINGS_PATH`): speech.model_id/language/cleanup_style/vocabulary, voice.enabled/
   engine/voice_id, models_dir; corrupt/missing → defaults + typed warning in error list (no
   crash). No secrets in settings.
2. Read plane state: plan name, sheets/active space, register counts from `scarpa-loop report`
   (or export-json + report), proposals from agent proposal store, agent status, transcript,
   error counts; build `scarpa.phone/1` state exactly matching relay validation (read relay
   `state.rs`/phone-interface.md; bounded fields/lengths) and `POST /api/interface/state`
   initially and whenever changed (monotonic seq; coalesce rapid updates; retry typed on 409).
3. Poll `GET /api/interface/events?after=seq` and `GET /api/interface/audio?after=last_audio`
   every `--poll-ms` (bounded HTTP timeouts; relay down → typed status/echo, retry backoff, no
   crash, no stale commit).
4. Intents:
   - `prompt {text}` → user turn in transcript; agent turn (`scarpa-agent` library/CLI,
     provider mock/openai per flags, agent spec from registry) → assistant reply text added to
     transcript; proposals created via agent permission gate (confirm → pending proposals);
     plan never committed without accept. `interrupt`/`cancel_run` cancels running agent (and
     TTS); status events streaming via `--json-events` optional.
   - `proposal_accept {id}` → accept via agent proposals store with approver (e.g.
     `--approver human:phone`/`human:phone:<device>`), atomic plan write, audit; update
     state proposal accepted + register; errors typed (stale/failed → proposal stays + Inbox
     error). `proposal_reject {id}` → reject; state updated. Duplicate/terminal → ack/ignore
     honestly (relay already first-wins). `proposal_edit {id,text?}` → start agent turn with a
     prompt referencing the proposal id/summary and edit text (or queue prompt if no text),
     reply as assistant turn.
   - `voice_start`/`voice_stop` intents are informational; actual audio arrives via relay
     utterance queue.
5. PTT utterance (`codec 0`): decode `pcm16_base64` → ASR via `scarpa-speech` (real:
     TranscribeCppAsr with selected model from models dir/settings + language + vocabulary
     if available; test/mock mode `--speech mock` deterministic transcript; missing model/
     binary → typed error in error list + system transcript message, no crash) → apply cleanup
     rules/style from settings → user transcript turn → run agent as in prompt. Codec 1 → typed
     unsupported notice (no fake transcript).
6. TTS: when `voice.enabled` (default? settings; CLI `--tts on|off|auto`, mock/real) and agent
     reply exists: `prepare_tts_text` + `TtsProvider` (WindowsTts real, MockTts in mock mode
     producing PCM16 16k), chunk into `SCV1` frames (≤ chunk size), POST relay
     `/api/interface/say`, set state tts.speaking true; when synthesis ends after last chunk
     or on interrupt/cancel, stop (`POST /api/interface/say/stop` or state tts.speaking false
     + relay stop). TTS failure → typed error row, transcript still shown.
7. State fields: plan{name,sheets,active_space}, agent{id,name,status}, transcript (bounded
     last N turns), proposals (pending + recent decided, bounded), register, errors counts
     (bridge error list + agent), camera (from relay status or honest unknown), tts{speaking};
     `software`/`seq` as relay schema requires. Publish after every transition (coalesced).
8. Audit: bridge writes its own append-only JSONL (`.scarpa-bridge/audit.jsonl` or
     `--audit`) for intents processed, agent turns, proposal decisions (id/approver), ASR/TTS
     errors, never audio bytes/transcript secrets unless configured; agent audit remains.

Tests (independent pod will add more):
- Integration on localhost without real phone: start `scarpa-relay` server (`--no-tls`, port
  0, token), start bridge against a temp plan copy with mock provider (scenario producing a
  drawing command proposal via mock tool call/code mode) + `--speech mock` + MockTts; connect a
  fake interface WS as the phone:
  * initial state published before/after join, schema valid;
  * prompt intent → transcript user/assistant + pending proposal card; state seq grows;
  * accept intent → plan file changed once, proposal accepted, register updates, audit entry
    with approver; duplicate accept ignored; reject path leaves plan unchanged;
  * PTT: voice_start + SCA1 PCM16 chunks + voice_stop → bridge picks utterance → mock ASR
    transcript → agent turn; codec 1 unsupported notice; partial/disconnect dropped;
  * TTS: agent reply → MockTts SCV1 frames arrive at phone; interrupt/stop closes state;
  * relay down/restart: typed error, no crash, no stale accept; stale base proposal error;
  * missing model/realspeech binary → clear typed error, text prompts still work;
  * CLI usage/exit codes; settings corrupt fallback.
- Keep runtime bounded; no network/models required for default tests (mock); real Windows TTS /
  transcribe optional env tests.

Deferred: gpui UI hosting the bridge/connecting Preferences; real phone hardware; streaming
partial transcripts; real model downloads in tests; multi-bridge/multi-document; UI commands
for bridge start/stop.
