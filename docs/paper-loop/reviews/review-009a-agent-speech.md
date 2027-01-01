# Review 009a — Review 008a fixes + independent pod follow-up (agent + speech)

Reviewer: independent re-reviewer (did not write this code). Worktree clean at HEAD `83ed6fa`;
range `015c3e2..HEAD`. Only this review file was written.

**Verdict: CHANGES REQUESTED.** No P0/P1 product defect remains in the Review 008a fix set; every
P1 is fixed and tested, and the thematic P2 fixes are present. Three small P2 items block a clean
PASS: (1) `read:false` runs still read/hash the plan and publish before/after hashes in the `done`
summary/JSONL instead of "no plan fields/hashes in results/events"; (2) normative
`docs/paper-loop/speech.md:33-34` was not amended for the temp-WAV exception (P2-S2 asked for it);
(3) `docs/research/speech.md` reports a failing/stale independent oracle and wrong totals that do
not match HEAD. One lock-ownership edge and two flaky tests are also recorded.

## Run vs inspected

**Ran** in a detached temp worktree at HEAD (copied `build/scarpa-loop.exe`, removed afterwards):
- `cargo test --offline --no-fail-fast` in `loop/agent` → **147 passed, 0 failed** (lib 32, cli 9,
  codemode 17, context 3, env_dir 1, independent_property 9, independent_tests 23, mock_loop 11,
  openai_provider 5, property 6, proposals 11, registry 5, sensor_tools 6, session_safety 9).
- `cargo test --offline --no-fail-fast` in `loop/speech` → **189 passed, 0 failed** (unit 2,
  catalog 7, cleanup 17, cli 16, download 29, dsp 12, independent_models 7, independent_property
  11, independent_tests 14, invariant 5, mock 10, scv1 7, transcribe 12, tts_prep 16, tts 8, wav
  12, whisper 4). Real Windows TTS tests executed and passed; whisper/real-model/online tests
  env-gated.
- A first, **parallel** agent+speech run exposed two flaky tests (below); each passes alone and
  both suites pass sequentially. Not run: `--features whisper`, real transcribe model, online
  download, relay/UI, full gate script.

**Inspected**: full diff and source for the listed paths, independent pod files, existing-test
diffs, READMEs/research reports, normative `speech.md`/`agent-sdk.md`.

## Review 008a items

**Speech**
- **P1-1 PASS** — rates bound to 8–192 kHz (`dsp.rs:16-23,68-75`, `wav.rs:180-184`), resample
  input/output caps checked before allocation (`dsp.rs:88-112`), duration check before downmix/
  resample in `to_16k_mono` (`dsp.rs:142-160`). 1 Hz small/2 MB tests and rate-boundary tests pass.
- **P1-2 PASS** — `transcribe-cli` polled at 10 ms with timeout/cancel, kill+reap, 64 KiB bounded
  and drained stdout/stderr (`transcribe.rs:58-64,294-410`), pre-cancel short-circuit
  (`:449-453`); whisper worker bounded wait/cancel (`whisper.rs:203-254`); TTS WinRT status polling
  with timeout/cancel (`tts.rs:266-315`). Fake sleeping/chatty engines and real TTS 1 ms/cancel
  tests pass. Honest limits (whisper C call cannot be interrupted; transcribe kills only direct
  child) are documented.
- **P1-3 PASS** — `DownloadOptions` connect/response/idle/poll/total-budget timeouts
  (`download.rs:42-58`), `timeout_per_read` (`:185`), idle/total checks and cancel polling in the
  read loop (`:495-555`). Stall, trickle, cancel-token and cancel-marker fixture tests pass.
- **P2-S1 PASS** — inline markers become spaces, whitespace collapse preserves punctuation
  (`tts_prep.rs:7-10,255-270`); chunk/total limits clamped to 4000 (`:74-75`). Operator tests pass.
- **P2-S2 PARTIAL** — private random temp WAV with `create_new`, 0600 on Unix, removed on every
  return path (`transcribe.rs:483-525`); leak tests pass. **But `docs/paper-loop/speech.md:33-34`
  still says "no temp files by default"**; only `loop/speech/README.md` and the research report
  record the exception (`docs/research/speech.md:14-16` admits the contract was not edited).
- **P2-S3 PASS** — ETag-only entries never take the already-installed shortcut and recompute sha
  (`download.rs:249-274`); URL parsed as exact https or exact loopback (`catalog.rs:76-127`);
  unique temp sibling + atomic rename, single leading BOM tolerated, remove saves manifest before
  deleting (`store.rs:75,101-116,388-425`). TTS prep is now the CLI default via `synthesize_reply`
  (`tts_prep.rs:669-...`, `main.rs:364-372`) with `--raw-text` escape.
- **P2-S4 PASS** — argv safety, chatty cap, cleanup filler list drops `er` (documented/tested),
  WAV/SCV1/TTS-prep proptests added. Caveat: SCV1 cross-check now uses an in-test mirror
  (`scv1_tests.rs:1-15`) instead of the relay crate, so no test cross-checks speech frames through
  relay's actual codec.

**Agent**
- **P2-A PASS** — `accept_eligible()` requires `ok && stop=="completed"` (`session.rs:150-152`);
  `accept_run_proposals` refuses ineligible runs (`:346-362`); CLI skips with human/JSONL output
  (`main.rs:845-881`). Failed-run tests pass.
- **P2-B PARTIAL** — context/tools/code/sensor are gated (`context.rs:256-289`, `session.rs:445-
  464`, `tools.rs:546-567,581`, `codemode.rs:979-1007`, `sensor.rs:506-516`); `read:false` leak
  test passes and no plan fields appear in preview/tool payloads. **However `session.rs:427,744`
  still call `sha256_file(plan)` unconditionally and expose `plan_before_sha256/after_sha256` in
  `RunSummary` (`:122-124`) → `Done` event/JSONL/report (`:777`)** even with `read:false`. The
  test exempts `Done` (`session_safety_tests.rs:535-536`) and the report acknowledges it
  (`agent-sdk-build.md:383-384`), but this still reads the plan and puts hashes in results/events,
  contrary to the contract comment "no plan-derived data at all".
- **P2-C PASS** — provider body cap 2 MiB / error 64 KiB, redirects disabled and 3xx typed
  (`provider.rs:18-22,347-356,600-670`), tool-call count/id/name/args bounds (`:475-555`); mock
  `model.model` confined at spec + canonicalized in CLI (`spec.rs:619-626`, `main.rs:663-680`);
  sensor/context/work-dir confinement walks components, rejects link-like/reparse points before
  create/write (`sensor.rs:80-96,171-337,388`, `loop_cli.rs:81-85`, `context.rs:599-680`), with
  junction tests passing.
- **P2-D PASS (edge noted)** — store mutex + sibling `.lock`, stale break, `ProposalInvalid`
  revalidation against live catalog + fresh preview fingerprint, rollback of plan on verify/store
  failure, honest post-commit audit failure (`proposals.rs:247-320,347-520,636-950`). Tamper,
  rename-lock, concurrent-accept and lock-tests pass. Edge: after a 120 s stale break, the old
  holder's `Drop` unlinks `self.path` unconditionally (`proposals.rs:251-255,288-295`), so it can
  delete a newer holder's lock; and `proposal.plan` (`:669-671`) is not checked to lie under the
  workspace/store directory when no override is passed.
- **P2-E PASS** — confirm-mode commits preview cumulative pending prefix (`codemode.rs:409-510,
  619-696`); queued audits buffered, flushed with real id on completion or `discarded:true` without
  id on failure (`:152-185,1043,1372`), proposal kept on audit-write failure; tests pass.
- **P2-F PASS** — implementer `property_tests.rs` (6) and `session_safety_tests.rs` (9) plus pod
  suites run green. Note the old `failing_batch_on_accept...` test was replaced (not extended) in
  the same slice; commit-time failure is now covered by the Windows rename-lock test.

## Independent pod / pod-found bugs

Pod files are separate and contract-level (subprocess CLI, independent SCV1 mirror, fixture
server, fake engines, proptests) with different failure modes; no pre-existing pod assertions were
weakened. Changes to owned tests in the same diff: `cleanup_tests` expectations for `er` (approved
review decision), `property_tests` generator no longer emits whitespace-only names (correct fix),
and removal of the speech→relay dev-dependency cross-check.

- **read:false/preview:false preview leak — FIXED** (runtime refusal before hash/cache/subprocess,
  empty plan-derived fields; code-mode `read:false` refused, `read:true preview:false` read-only
  scripts still work; sensors refused). Pod test and session tests pass. Residual hashes issue
  above.
- **WAV frame alignment — FIXED** typed at decode (`wav.rs:190-201`); aligned roundtrips stay
  byte-identical. The pod oracle **is** updated at `independent_property_tests.rs:296`
  (`data_len % (channels*2) == 0`) and passes 11/11 — contradicting the report.
- **models status missing active file — FIXED** (exit 0, `active`, `active_path:null`,
  `active_problem`, `installed[].file_present`; `main.rs:1022-1130`); pod test 7/7 pass.
- **BOM — FIXED** single leading BOM only; save canonical without BOM; double BOM/wrong schema/
  trailing/BOM-only still typed errors (`store.rs:75`); tests pass.

## New findings (all P2; no P0/P1)

1. **P2-1 `read:false` still hashes/reads the plan and leaks hashes in events**: `session.rs:427,
   744,752-753,777`; test exemption `session_safety_tests.rs:535-536`. Skip hashing when
   `permissions.read` is false (leave hashes `None`, `plan_changed=false`) and assert no hash in
   `Done`/`RunReport`.
2. **P2-2 Speech contract + report honesty**: amend `docs/paper-loop/speech.md:33-34` for the
   transient WAV exception/lifetime; correct `docs/research/speech.md:71-73,756-762,786,830-841`
   (actual HEAD: oracle updated, 189/189 pass; the report says 10/11 and 178 pass/1 fail).
3. **P2-3 Lock stale-break ownership race**: `proposals.rs:251-255,288-295` — verify a nonce/pid
   before unlinking in `Drop` and on stale break.
4. **P2-4 Test robustness/coverage**: agent pod test `independent_tests.rs:1350` enforces a 5 s
   wall-clock bound on a debug map loop observed at 4.03 s alone and 7.28 s under parallel load
   (failed once); pre-existing `download_tests.rs:589-609` binds/drops an ephemeral port and can
   hit a parallel server's port (failed once with "sha256 mismatch", passes alone/sequential).
   Concurrency accept test uses threads, not separate processes; no test drives two OS processes
   on the `.lock`.

## Residual risks / test gaps

Whisper-feature/real models, transcribe.cpp real run, online download, relay/phone loop and UI
were not re-run here; sensor symlink checks retain a TOCTOU window; stale `.lock` requires 120 s
after a crash; detached transcript/whisper worker threads can outlive timeout; TTS timeout is
per WinRT operation, not total; audit log still unlocked/unbounded; SCV1 wire compatibility no
longer exercised against relay's real decoder; oracle guard remains blind to `loop/agent` and
`loop/speech` tests.
