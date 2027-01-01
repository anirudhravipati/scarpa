# Review 009c — Review 009a blocking P2 fixes (agent + speech)

Reviewer: independent subagent (did not write this code). Inspected range `408ead5..e2ede66`
and tested a detached worktree at `e2ede66`. Note: branch tip is now `560fbf4`, whose only
change is the unrelated `docs/paper-loop/phase2-bridge.md`; nothing in the reviewed paths
differs. Only this review file was written; no product/tests edited.

**Verdict: PASS.** All four blocking items are fixed and tested. Remaining findings are
non-blocking documentation/comment accuracy and narrow residual edges.

## Tests run (detached temp worktree at `e2ede66`, copied `build/scarpa-loop.exe`, removed after)

- `cargo test --offline --no-fail-fast` in `loop/agent`: **157 passed, 0 failed** (lib 35,
  cli 10, codemode 17, context 3, env_dir 1, independent_property 9, independent_tests 23,
  mock_loop 11, openai_provider 5, property 6, proposals 16, registry 5, sensor_tools 6,
  session_safety 10).
- `cargo test --offline --no-fail-fast` in `loop/speech`: **189 passed, 0 failed** (unit 2,
  catalog 7, cleanup 17, cli 16, download 29, dsp 12, independent_models 7,
  independent_property 11, independent_tests 14, invariant 5, mock 10, scv1 7, transcribe 12,
  tts_prep 16, tts 8, wav 12, whisper 4).
- Both suites were run concurrently and still passed. Release build, whisper feature,
  real-model/online tests and relay/UI were not run here.

## Blocking P2 verification

1. **`read:false` never reads/hashes the plan; Done/JSONL/report carry no hashes — PASS.**
   `RunSummary` fields are `skip_serializing_if = "Option::is_none"` (`session.rs:123-130`).
   Before/after hashing and `plan_changed` are gated on `permissions.read`
   (`session.rs:433-441,757-770`). Human output prints hash lines only when `plan_changed`
   (`main.rs:524-548`; false for `read:false`). No separate report writer exists. Tests:
   `session_safety_tests.rs:319-360` (summary/Done/full event stream/prefix-free),
   `:363-410` (Windows `share_mode(0)` exclusive hold over the whole run, audit and plan
   untouched), `cli_tests.rs:770-828` (garbage plan bytes, JSONL + human output).
   Other read:false gates remain in `context.rs:607,651`, `codemode.rs:979`,
   `sensor.rs:510`, `tools.rs:552,1229`, `spec.rs:478-505`. The `Session` event still names
   the plan path (pre-existing, not a hash or plan read); not blocking.

2. **Temp-WAV exception documented — PASS.** Normative
   `docs/paper-loop/speech.md:33-38` now records the transient random private WAV, exclusive
   `create_new`, removal on success/error/timeout/cancel and hard-crash residual, never in
   workspace/audit. `loop/speech/README.md:224-228` and `docs/research/speech.md:12-16,147-154,
   877-882` agree, matching `transcribe.rs:476-527` (random name, `create_new`, 0600 Unix,
   RAII `TempWav`). Minor wording: `docs/paper-loop/speech.md:5` still says "Audio is never
   persisted unless explicitly requested"; could add "except the transient CLI temp WAV".

3. **Speech research doc current (189 tests, oracle history) — PASS.**
   `docs/research/speech.md:68-78,752-760,783,823-832` reports 189 passed / 157 crate-owned +
   32 pod (7+14+11), matches measured runs and per-target table. Oracle history is honest:
   pod updated `data_len % (channels * 2) == 0` at `independent_property_tests.rs:296` with
   frame assertions; 11/11 pass. Old 178/1-failure and "contract unamended" statements are
   gone (grep found only historical references with correct current totals).

4. **Lock stale-break ownership + stored `proposal.plan` confinement — PASS.**
   Lock ownership: `StoreLock::Drop` unlinks only on matching nonce (`proposals.rs:353-365`);
   `BreakGuard::Drop` likewise (`:452-463`); full-content atomic install via staged temp +
   hard link/create_new fallback (`:372-440`); stale break takes breaker mutex, re-reads, and
   removes only if still stale (`:532-656`); abandoned breaker broken by rename + identity
   recheck (`:467-530`). Unit tests `:1513-1625`; integration `proposals_tests.rs:607-633,
   766-831` (5 real OS processes × 2 rounds) pass.
   Stored-plan confinement: `store_workspace` (`proposals.rs:60-95`) and
   `confined_stored_plan` (`:691-765`: non-empty/NUL check, absolute, no `..`, normalized,
   stripped to store workspace, link/junction-safe `sensor::confined_input`); applied in
   `accept` when no override (`:1096-1108`); CLI no longer passes the stored path as an
   override (`main.rs:1450-1483`). Tests `proposals_tests.rs:649-764` plus CLI accept half
   (`cli_tests.rs:830-855`) pass; real junction test ran.

## New findings (non-blocking)

1. **Report accuracy (`docs/research/agent-sdk-build.md:423,510`).** It says the pod-owned
   `independent_*` files "were not edited"/"Pod files untouched", but
   `loop/agent/tests/independent_tests.rs` was changed in this range (wall-clock assertions
   replaced with operation-count bounds). Also ": earlier Done exemption is removed" is only
   partly true: the older filtered stream check still excludes `Done`
   (`session_safety_tests.rs:631`), though the new assertions at `:319-360` cover Done
   directly. Correct the report wording.
2. **Stale code comment (`loop/agent/src/proposals.rs:342-346`).** It still says a stale
   lock is broken by atomically renaming it; the implementation (and README/report) uses the
   breaker mutex + `remove_file`. Update the comment.
3. **P2/P3 `store_workspace` edge (`proposals.rs:60-95`).** Workspace is the parent of the
   store's directory, so a custom store placed directly at `<workspace>/proposals.json`
   resolves its workspace to the workspace's parent, allowing a stored plan in a sibling
   directory. Documented, but consider requiring a store subdirectory or anchoring to the
   workspace explicitly.
4. **Residual narrow lock races.** `Drop` (`proposals.rs:353-365`) and stale-break
   (`:605-625`) read-then-unlink non-atomically; an old holder's Drop removing a stale lock
   between the breaker's read and remove could let a fresh creator be unlinked. Extremely
   narrow with live old holder + timing; acceptable residual, worth noting. Also
   `BreakGuard::acquire` can leave a `*.breaker.break-*` sibling if the captured guard was
   replaced in the rename window and a new path already exists.
