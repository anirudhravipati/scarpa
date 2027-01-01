# Review 008a — Agent SDK + code mode + speech (transcribe.cpp / Windows TTS / cleanup / model catalog)

Reviewer: independent reviewer (did not write this code). Range `e27cbc0` (HEAD, worktree
`scarpa-paper-loop`, clean). Only this review file was written.

**Verdict: CHANGES REQUESTED.** The agent SDK, code mode and speech crate are substantial and
mostly careful; 88 + 120 tests pass and the sandbox, proposal gate, catalogue metadata and
SCV1/relay compatibility held up under inspection and probes. Three P1 robustness defects in
`loop/speech` need fixing (one is a reproduced input-triggered memory blow-up, two are blocking
paths with no timeout/cancel); a set of P2 correctness/honesty items and the test-ownership /
property-suite process gap remain. No bypass of the agent permission gate or Rhai escape was
found.

## Run vs inspected

**Run** in a detached temp worktree at `e27cbc0` (removed afterwards; private temp workspace,
repo left clean):

- `cargo test --offline` in `loop/agent` → **88 passed, 0 failed** (29 lib unit, 7 cli, 16
  codemode, 3 context, 1 env_dir, 11 mock_loop, 4 openai_provider, 7 proposals, 5 registry, 5
  sensor_tools). Uses real `build/scarpa-loop.exe`/`scarpa-sense.exe`.
- `cargo test --offline` in `loop/speech` → **120 passed, 0 failed** (6 catalog, 17 cleanup, 11
  cli, 21 download, 10 dsp, 5 invariant, 10 mock, 6 scv1, 5 transcribe, 11 tts_prep, 7 tts, 7
  wav, 4 whisper). Real Windows WinRT TTS tests executed and passed on this host; whisper
  feature, real transcribe model and online-download tests are env-gated and skipped.
- CLI probes with the debug `scarpa-agent.exe` on a temp plan (via `script --preview`): `import`
  is a parse error; `sleep(0.1)`, `exit()`, `timestamp()`, `rand()`, `Fn("sleep")` all fail
  typed; `eval("commit(\"drawing.erase\", …)")` reaches the host function but is refused
  `PermissionDenied` under policy `never`; plan hash unchanged.
- CLI probe of `scarpa-speech asr --file` with a 2,044-byte 1 Hz mono WAV: accepted and resampled
  to 16,000,000 samples (32 MB, 745 ms) before the 60 s cap returned `Limit` (see P1-1).
- CLI probe of `scarpa-agent run --allow-commit` with a spec `max_tool_calls: 1` and a two-turn
  scenario: run ended `BudgetExceeded` (exit 1, `[done] failed … plan_changed=no`) yet the
  proposal created in turn 1 was accepted and the plan changed (see P2-A).
- `python scripts/oracle-guard.py --base origin/main --head HEAD` → **CLEAN (0 oracle files)**.
- Online spot-check of the model catalog (2027-01-01 HF API): `moonshine-tiny` (35,466,912 B,
  sha256 `2fd348d7…3a1`) and `parakeet-ultra` (740,363,168 B, sha256 `007a5976…a59`) match
  pinned revision/size/LFS sha256 exactly and return HEAD 200; repository revision and licence
  tags matched the catalog for 7 of 10 repos (`mit`, `cc-by-4.0`, `other`,
  `apache-2.0`). The remaining 3 entries' file hashes were not fetched.

**Inspected** (not run): every source file in `loop/agent/src` and `loop/speech/src`,
`models.json`, `loop/agent/agents/*.json`, test files (names + key bodies), the contracts
`agent-sdk.md`, `speech.md`, relay/phone audio sections, `team-process.md`, and both build
reports. Not run: `--features whisper` build/real-model tests, real transcribe.cpp/online
download tests, phone/relay integration, UI Preferences, the full `scripts/loop-build.ps1` gate.

## P1 findings

**P1-1 — Unbounded resample allocation on low-sample-rate WAV input (reproduced).**
`loop/speech/src/wav.rs:175-180` accepts sample rates from 1 Hz; `loop/speech/src/dsp.rs:69-75`
computes `out_len = round(len * to_rate / from_rate)` and calls `Vec::with_capacity(out_len)`;
`prepare_pcm16_16k` (`dsp.rs:163-172`) enforces the 60 s cap only **after** `to_16k_mono`.
Repro above: 2 KB file → 32 MB/745 ms before `Limit`. A 64 MiB WAV (allowed by `MAX_WAV_BYTES`)
at 1 Hz asks for ~512e9 samples (~1 TB) → allocation abort/OOM. Fix: reject/limit input
duration before resampling (duration = frames / sample_rate) and cap `out_len` before
allocation (e.g. `MAX_PTT_SAMPLES` + margin), or bound sample rate to a sane ASR range in the
WAV/ASR path; add a regression test.

**P1-2 — ASR/TTS blocking calls have no timeout or cancellation; unbounded pipe capture.**
`loop/speech/src/transcribe.rs:168-210` uses `Command::output()`: blocks forever if
`transcribe-cli` hangs, cannot be cancelled from the session, and buffers all stdout/stderr in
memory (a chatty binary can OOM). `WhisperAsr::transcribe_whisper`
(`whisper.rs:134-173`) is synchronous with no timeout/cancel; `WindowsTts::synthesize`
`operation.join()` (`tts.rs:311-314`) has no timeout. The contract's `timeout_ms` cannot reach
any of these. Fix: configurable timeout + cancel flag on the provider; spawn with bounded pipe
readers, kill+wait on expiry/cancel, return typed `Timeout`/`Cancelled`, cap captured
stdout/stderr; test with a sleeping/fake binary.

**P1-3 — Download body read can block forever; cancel cannot interrupt it.**
`loop/speech/src/models/download.rs:119-127` configures `timeout_global(None)`,
`timeout_recv_body(None)`; the read loop (`:362-407`) polls the cancel token and `.cancel`
marker only between `reader.read()` calls. A server that sends headers and then stalls or
trickles mid-body hangs `models download` indefinitely, and neither Ctrl+C nor
`models cancel <id>` helps — contradicting `main.rs:90-93` help and the research report. Fix:
set a body/idle read timeout so a stalled read returns typed `Http`/`Timeout` (cancel polling
then runs), and add a fixture-server stall test.

## P2 findings — speech

**P2-S1 TTS prep silently changes numbers (`tts_prep.rs:219-239`).** Inline markdown stripping
drops `*`, `` ` ``, `~` without inserting space or checking neighbours: `"2*3"` → `"23"`,
`"4.5*2"` → `"4.52"`, `"1~2"` → `"12"` before synthesis, violating "numbers stay / are never
changed". Fix: replace those markers with a space (or strip only emphasis pairs not flanked by
alphanumerics); add `prepare_tts_text("2*3 3.5m 50%")` number-preservation test. Also
`max_chars_per_chunk` is unbounded (`tts_prep.rs:56`) while providers cap text at 4000 chars
(`tts.rs:19,188-201`): clamp/validate so a chunk cannot exceed the provider cap.

**P2-S2 Transient WAV always written to predictable temp path (`transcribe.rs:260-277,169-185`).**
`scarpa-speech-asr-<pid>-<n>.wav` is created with `fs::write` (not exclusive; follows a
pre-existing symlink/reparse point) in `%TEMP%`, removed only on drop (left on crash), and
written for **every** call — `speech.md:33-34` still says "no temp files by default; optional
`--debug-audio DIR` only for development". Research report acknowledges the deviation but the
normative contract was not amended. Fix: unpredictable exclusive-create temp (random suffix /
`create_new`, restrictive ACL) and update `speech.md` with the carved-out exception and
lifetime; add an automated assertion that no `scarpa-speech-asr-*` remains after success and
failure.

**P2-S3 Model manager edge cases.**
- `download.rs:160-186`: `already_installed` for an entry with `sha256: None` (ETag-pinned)
  returns the manifest entry after a size check only — no re-hash/verification. Latent today
  (all 10 catalog entries pin sha256); fix by skipping the shortcut when sha256 is absent.
- `catalog.rs:87-90`: URL validation uses string prefixes `http://127.0.0.1` /
  `http://localhost`; `http://localhost.evil.com/…` passes. Parse the host (or require `https`
  except exact loopback authority).
- `store.rs:89-108,370-394`: manifest temp name is fixed (`installed.json.tmp`) and the Windows
  fallback deletes the destination before rename (window with no manifest); `remove_installed`
  deletes the file before saving the manifest. Use unique temp + replace-atomically, and save
  manifest before/with rollback so failure leaves consistent state; document the single-writer
  assumption (already noted as no mutex in research report).
- TTS prep is not wired into any shipped synthesis path: `prepare_tts_text` has no caller
  outside its module/tests; CLI `tts` (`main.rs:288-359`) passes raw `--text` to `WindowsTts`
  (plain text, `tts.rs:311-313`). Either call it in the CLI/host pipeline or state explicitly in
  `speech.md`/README that callers must invoke it; likewise `asr` prints the raw transcript and
  does not apply `cleanup` (separate command).

**P2-S4 Speech test gaps.** No automated temp-WAV-cleanup test; no argv-safety test that runs a
fake binary with paths containing spaces/quotes/leading dashes or vocabulary with commas;
no resample low-rate regression; no tts_prep number-preservation test; SCV1 chunking is
deterministic-only (no proptest); WAV decode has no fuzz/proptest; `cleanup` filler list
includes `"er"` so polished removes the word "ER" by default (quality risk; decide/document).
Tests and proptests were authored by the implementer; the independent test/property pod
required by `team-process.md` has not run for this slice.

## P2 findings — agent

**P2-A `--allow-commit` accepts proposals from failed runs (reproduced; `main.rs:810-886`).**
Acceptance runs regardless of `report.ok`. With a run that ended `BudgetExceeded` (exit 1) the
CLI printed `[done] failed … plan_changed=no` and then `[accepted] …` and rewrote the plan.
Fix: only auto-accept when `report.ok` (otherwise leave pending and tell the user to accept
explicitly), or make the failure path explicit in output and exit semantics; update the `done`
summary accordingly and test.

**P2-B `read: false` still leaks plan context (`context.rs:246-254,315-327`,
`session.rs:380-404`).** `build_context` always inserts the plan summary and, with default
`context.report: true`, the report, and the session unconditionally runs `export-json`/`report`
— even when `permissions.read` is false. Spec validation only blocks queries/sensors/code
mode/preview. Gate context sections on `read` (omit with an honest note) or refuse
`read:false` with plan-reading context flags; add a test.

**P2-C Provider/robustness bounds.**
- `provider.rs:539-542`: `read_to_string()` reads the whole HTTP response unbounded; cap body
  size (typed `ProviderError`). `parse_openai_response` does not bound tool-call names, which
  are echoed in unknown-tool errors.
- `spec.rs:601-606` + `main.rs:663-671`: `model.model` allows `../x.json`; for mock provider the
  CLI joins it to the workspace and reads it if present (workspace-external file read attempt).
  Confine the scenario path to the workspace / reject separators and `..`.
- `sensor.rs:171-209,456-495`: `confined_output` calls `create_dir_all(parent)` before
  canonicalizing the parent, and returns `parent_c.join(file_name)` without checking the final
  component; a pre-existing symlink/junction inside the workspace can create dirs or write
  files outside before/without refusal (`sensor_trace` `out` dir same). `context.rs:592-604`
  notes read likewise follows a workspace symlink. Walk/canonicalize before create and reject
  reparse points for the final component; test with a junction.

**P2-D Proposal accept atomicity edge (`proposals.rs:365-535`).** The batch executes and the
plan is replaced at `:461`; then state is re-checked (`:492`) and `after_sha256` compared
(`:463-474`). A concurrent state change or hash mismatch returns `Err` **after** the plan was
replaced (no audit; proposal stays pending; retry then fails `StaleBase`). Two processes
accepting the same proposal concurrently can both pass the initial pending hash/state check
(the lock is process-local; no file lock). `accept` also trusts the stored commands and
`actor_kind`/`agent_id` (tampered `proposals.json` can execute destructive commands or forge
actor kind if a human accepts). Fix: lock store across accept (or atomic claim), re-validate
state/hash before rename and audit post-write errors, validate actor kind/token and
commands against catalog/spec on load/accept.

**P2-E Code-mode nits.** (1) Confirm-mode sequential dependency: each `commit()` previews
against the unchanged base plan, so `commit("layer.create", …)` then `commit("drawing.line.create",
{layer:new})` rejects the second preview although the final batch would succeed — document or
preview per-command against the queued batch prefix. (2) `codemode.rs:299-310,404-419,588-604`
audits queued commits with a `proposal_id` even when the script later fails and no proposal
exists; omit the id until creation (or mark provisional). (3) `host_catalog()` returns the
unfiltered catalog (info only; preview/commit enforce the allowlist — fine, note it).

**P2-F Agent test/process gap.** No proptest/property suite in `loop/agent` (build report is
honest); 88 tests are implementer-authored and the independent test/property pod has not run
(`team-process.md` binding, property tests required per slice). Missing tests: read=false
context; `--allow-commit` on failed run; confirm-mode final batch-preview failure discards the
queue (two individually valid but batch-conflicting commits); tampered proposal accept;
concurrent accept; adversarial Rhai corpus/fuzz (`eval` of host calls under confirm/auto,
nested eval/depth, near-limit string/map/array, `FnPtr`/method-call tricks, 10k-command
`commit_batch`); OpenAI huge body/redirects/malformed content; SDK property loops for the
permission matrix/glob/context bound/proposal state machine.

## Residual risks

- Agent: real LLM behaviour is unverified (local fake server only); HTTP request cancel is
  not delivered mid-flight; audit log grows unbounded and has no cross-process lock (duplicate
  seq possible); proposal store assumes a single writer; accepted proposals have no undo;
  sensors write `scratch` files under `.scarpa-agent/work` which are never garbage-collected.
- Speech: whisper-feature build/real run was not reproduced (needs CMake/MSVC/LLVM); only
  moonshine-tiny was transcribed on this host, the other nine models' accuracy/latency are
  unmeasured; Windows TTS time-to-first-audio is not measured (whole-clip synthesis);
  `WindowsTts` ignores SSML and `tts_prep` SSML is unused by the v0 engine; linear resampling
  has no anti-alias filter; phone PTT `SCA1` → ASR → `SCV1` loop, voice selection UI,
  vocabulary settings and cleanup wiring into the host are not integrated in this slice
  (documented as deferred); cleanup non-English lists and self-correction limitations are
  documented; filler list removing "er"/"um" can hit real acronyms/words.
- Process: `oracle-guard` is blind to `loop/agent`/`loop/speech` test files; tests written by
  the implementer are not independent evidence.
