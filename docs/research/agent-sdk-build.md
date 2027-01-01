# Agent SDK build report — `loop/agent` (`scarpa-agent`)

Status: implemented in `loop/agent/` (new crate `scarpa-agent`, library + `scarpa-agent` CLI)
with built-in agent data, examples, README and **159 passing tests** (127 authored here: 35 unit
+ 92 integration incl. 6 property tests; plus the independent pod's 32 tests — 23
`independent_tests.rs`, 9 `independent_property_tests.rs`) after the Review 008a, independent pod,
Review 009a and portability follow-ups (it was 88 tests at the initial review, 114 after the first
follow-up, 147 after the pod follow-up and 157 after Review 009a). Normative design:
[`docs/paper-loop/agent-sdk.md`](../paper-loop/agent-sdk.md); task brief: declarative agent SDK
with one runtime, proposals, audit, bounded Rhai code mode and optional OpenAI-compatible
provider. Everything runs against the real Blood authority (`build/scarpa-loop.exe`) and real
sensor executables; only model replies are scripted in tests.

## What was built

| Path | Role | Lines |
|---|---|---:|
| `loop/agent/Cargo.toml`, `Cargo.lock` | crate `scarpa-agent`; lib `scarpa_agent` + bin `scarpa-agent` | — |
| `src/spec.rs` | strict `scarpa.agent/1` loader/validator (unknown keys, tokens, permissions, self-escalation, budgets) | 1021 |
| `src/glob.rs` | command pattern validation/matching (`*`, `prefix.*`, `prefix*`, exact) | 107 |
| `src/registry.rs` | `AgentRegistry`: built-ins + `--agents-dir` / `$SCARPA_AGENTS_DIR` / `<workspace>/agents`; duplicate ids refused; list/show | 293 |
| `src/catalog.rs` | catalog from `scarpa-loop commands --json`; arg JSON-schema generation; loop-exe discovery | 280 |
| `src/loop_cli.rs` | subprocess bridge: `exec --preview`, `exec-batch --preview/--out`, `report`, `export-json`; timeout/cancel polling; typed loop-error extraction | 455 |
| `src/audit.rs` | append-only JSONL audit log, per-session sequence continuation | 297 |
| `src/proposals.rs` | `Proposal` record + store, atomic accept via `exec-batch` + rename, reject, stale-base/state checks | 628 |
| `src/context.rs` | bounded context builder (≤ 16 KiB) from export-json/report/selection/conventions/notes/recent proposals | 704 |
| `src/tools.rs` | tool surface from catalog + spec; preview cache; `ToolContext`; permission gate (`never`/`confirm`/`auto`); queries | 1424 |
| `src/sensor.rs` | `sensor_dxf`/`sensor_image`/`sensor_trace` subprocesses; lexical + canonical workspace path confinement | 527 |
| `src/provider.rs` | `ModelProvider`, strict `MockProvider` scenario, `OpenAiCompatibleProvider` (ureq + rustls/ring/webpki roots), request/response mapping | — |
| `src/session.rs` | `AgentSession`, events, budgets (tools/commands/tokens/time), cancel, JSONL-ready event values | 685 |
| `src/codemode.rs` | sandboxed Rhai engine, limits, host API, proposal batching, per-call script audit | 1296 |
| `src/main.rs` | CLI `list`, `show`, `run`, `script`, `proposals list|accept|reject`, exit codes 0/1/2 | 1417 |
| `src/error.rs`, `src/util.rs`, `src/lib.rs` | typed errors, hashing/time/atomic-write/truncation helpers, public re-exports | 339 |
| `agents/*.json` | built-in agents as data: `drafter`, `checker`, `paper-reader` | 3 files |
| `examples/` | mock scenarios for the three built-ins, `preview.rhai`, `lines50.rhai` | 5 files |
| `README.md` | usage, spec reference, proposals, code-mode host API, providers, limits | — |
| `tests/*.rs` + `tests/common/mod.rs` | 9 integration suites, 59 tests | ~3320 |

Dependencies added (fetched online once; `serde`/`serde_json`/`sha2`/`tempfile` were already in
the local cargo cache): `rhai = "=1.28.0"` (`default-features = false`, features `std`, `serde`,
`no_time`, `no_module`) and `ureq = "=3.6.1"` (`default-features = false`; initially `native-tls`,
replaced in the portability follow-up below with `rustls-no-provider` + `rustls-webpki-roots` plus
`rustls = "=0.23.48"` with the `ring` provider, so Linux builds need no OpenSSL and no CMake/NASM
C toolchain; see the portability follow-up for exact results).

## Behaviour highlights

- **Spec validation** is strict at every object level. Self-escalation is refused: `auto` without
  an allowlist, wildcard allowlists, destructive allowlist entries (`drawing.erase`,
  `drawing.accept`, `sheet.viewport.delete`, `*.delete`, `*.accept`, `*.quit`, … and anything the
  catalog marks `requires_confirm`), allowlist entries not covered by `tools.commands`,
  `commit_command_allow` outside `auto`, commit without `preview`, `preview` without `read`,
  plan-reading tools/code mode without `read`, unknown query/sensor names, malformed globs,
  workspace-escaping `memory.project_notes`, literal secrets in `api_key_env` (must be an
  env-var name), bad base URLs and out-of-range budgets.
- **Tool surface** is generated from `scarpa-loop commands --json` (31 catalog entries, 21
  envelope-executable incl. `layer.create`/`drawing.*`/`sheet.*`; the 10 bare CLI verbs such as
  `report`, `exec-batch` are excluded). Tool names replace dots with underscores
  (`drawing_line_create`) for OpenAI function-name compatibility. Each command tool accepts the
  catalog args plus `mode: "preview"|"commit"` (default preview). A preview runs
  `scarpa-loop exec PLAN CMD --preview` with a `base_sha256` guard and is cached per plan hash +
  command + args; every call is audited (cache hits included).
- **Permission gate** (`ToolContext::gate_commit`): `never` refuses typed; `confirm` records a
  pending `Proposal` (single command per command tool, one batch per script) and never writes;
  `auto` executes only exact allowlisted, non-destructive commands, refuses the whole call
  otherwise (no silent downgrade to a proposal), writes via `exec-batch --out <temp>` + rename,
  verifies the resulting SHA-256 and audits a `commit` record. Preview runs before any commit
  decision; a failed preview never queues anything.
- **Proposals** (`p-<session>-<seq>` in `<workspace>/.scarpa-agent/proposals.json`): preview
  record with `{ok, result, change, affected_ids, register}` + hashes, base SHA-256, state.
  Accept checks state and base hash (mismatch → `StaleBase`, audited as failure, plan and
  proposal untouched), runs `exec-batch` with actor `{kind:"agent", id:"<id>"}` (or
  `{kind:"script", id:"<name>"}`), atomically renames the output over the plan, re-hashes, and
  stores `accepted {approver, accepted_at, before_sha256, after_sha256, affected_ids, register,
  result}`; reject only marks/audits. Failed batches leave the plan byte-identical and the
  proposal pending, with no temp files left behind.
- **Code mode** (`src/codemode.rs`): confirmed working end to end. A 50-line loop queues **one**
  proposal with 50 commands (`preview` 50 ×, per-commit previews cache-hit and audited, final
  `exec-batch --preview` validates the batch sequentially, then one proposal is written); accept
  applies 50 commands atomically with `script:lines50` actor provenance (`lines=50`,
  `entities total=62` on the fixture). A runtime error after queueing discards pending commands
  and creates no proposal. Sandbox tests confirm `timestamp`, `sleep`, `exit`, `rand`, `system`,
  `read_file`, `write_file`, `import`, `run("whoami")` all fail typed; infinite loops stop on
  operation budget (`BudgetExceeded`), time budget (`Timeout`) and cancel (`Cancelled`);
  recursion is bounded; output is capped at 16 KiB and the return value at 8 KiB; `json_parse` /
  `json_stringify`, map and JSON-string argument forms, `plan()`, `report()`, `query()` and
  `catalog()` are tested; two fresh runs produce identical output, commands and preview.
- **Context** is verified against captured provider requests: plan summary (layers, sheets,
  viewports, counts), selection with existence flags, active space, report + register, nearby
  briefs, conventions and project notes, recent proposals, generated tool list; spec flags omit
  sections; a 200-item selection plus 2 × 100 KB conventions/notes stays ≤ 16 KiB with
  `context_truncated: true` and valid JSON.
- **Sensors**: `sensor_dxf` runs the real `build/scarpa-sense.exe` on a minimal DXF (1 LINE →
  `entity_count 1`, `by_kind.line 1`, output under `.scarpa-agent/work/`); `confined_input` /
  `confined_output` tests cover `..` escapes, nested escape, absolute outside/inside paths, and
  verify nothing is created outside the workspace; all args are validated before touching the
  filesystem. `sensor_trace` is tested for confinement/arg errors and typed
  `SensorUnavailable`/`SensorFailed` depending on whether `scarpa-trace.exe` is built.
- **OpenAI-compatible provider** is tested against a local fake HTTP/1.1 server: a real
  two-request tool-call loop over HTTP (system/user → assistant `tool_calls` → tool result →
  final text), `Bearer` key read from the env var, model/temperature/max_tokens/tools mapping,
  usage summing (15 + 28 = 43 tokens), HTTP 401 typing, non-JSON and malformed-arguments errors,
  timeout (`Timeout`), missing env var (`ProviderConfig` naming only the variable), key redacted
  from `Debug`, and a full CLI run with `--provider openai` against a workspace agent spec.

## Deviations and decisions (normative doc vs. this build)

1. **Audit default path**: the task brief says `<workspace>/.scarpa-agent/audit.jsonl`; the
   design doc mentions `.scarpa-agent-log/`. The brief was followed: `.scarpa-agent/audit.jsonl`
   (with `--audit` override); proposals live beside it in `.scarpa-agent/proposals.json`.
2. **`actor: "agent:<id>"` in the plan**: the command envelope validates `actor.id` as a token
   (`[A-Za-z0-9_.#-]`, no colon), so `exec-batch` carries `{kind:"agent", id:"<id>"}` (and
   `{kind:"script", id:"<name>"}` for standalone scripts). The string label `agent:<id>` /
   `script:<name>` is used in proposals, audit records and events. `agent:<id>` is the
   plan-level encoding of that typed actor.
3. **Approver provenance "into the plan"**: schema-10 plans have no change-log section and the
   envelope refuses unknown keys. Approver provenance (`approver`, timestamps, before/after
   hashes, batch result) is therefore recorded in the proposal record and the audit log; the plan
   bytes are exactly the accepted batch applied with actor provenance. No schema change was made.
4. **`--allow-commit`**: policy stays authoritative — it never widens a spec. Under `confirm` it
   is treated as the invoking human's approval: after the run, each proposal created by that run
   is accepted through the normal accept path with `--approver` (default `human:cli`), so state,
   audit records and staleness rules are identical. Under `never`/`auto` it has no effect (a note
   is printed). Multiple proposals from one run share a base hash, so only the first can be
   accepted; the CLI prints a note and later ones fail `StaleBase` with the plan untouched.
5. **`commit: "auto"` with non-allowlisted commands** refuses typed (`PermissionDenied`) rather
   than falling back to a proposal; destructive commands are refused at spec load and again at
   the gate.
6. **Rhai sandbox findings**: `no_module` removes the default file module resolver (`import` is a
   parse error); `no_time` removes `timestamp`/`elapsed`; the runtime-RNG default feature is off.
   Rhai's *language-core* package still registers `sleep` (blocks the thread) and `exit` even
   with `no_time`, so both are shadowed with typed refusals. `eval("...")` is parser-level, not a
   registered function: it evaluates Rhai inside the same sandboxed engine and is tested to stay
   within the operation budget. `parse_json` remains as an undocumented alias of `json_parse`
   shape; `disable_symbol` does not affect identifiers, so it is not used as a control.
7. **Code-mode batch validation timing**: individual `commit`/`commit_batch` calls preview
   immediately, and the accumulated batch is previewed again as one atomic batch when the script
   completes; only then is the single proposal created. A script that fails (or whose final batch
   preview fails) creates no proposal even if `commit()` returned `ok` earlier. This is
   documented in the tool description, README and host-return note.
8. **Extra spec keys**: `permissions.max_tool_calls` (default 64) and
   `permissions.max_tokens_per_run` (default 200 000) were added (optional) to satisfy the
   "tool-call caps / token caps" brief; both are strictly range-checked. Built-in specs use them.
9. **`AgentSession::spawn`**: the doc's `spawn(spec, workspace, plan)` needs a provider and
   catalog in practice; `spawn(spec, workspace, plan, session_id, provider)` discovers
   `scarpa-loop` and the catalog, and `spawn_with(spec, SessionConfig, provider, Arc<catalog>)`
   is the explicit core constructor.
10. **Extra event types**: besides `session`, `context`, `text`, `tool_call`, `preview`,
    `proposal`, `error`, `done`, the stream carries `commit` (auto) and `tool_result` (bounded).
11. **Budgets are session-scoped**: one CLI invocation is one session; repeated SDK `run` calls
    on one `AgentSession` share counters (stricter than per-call reset).
12. **`nearby` context**: a file-based session has no cursor, so `nearby` is the selected
    entities' geometry briefs from `export-json`, labelled as such rather than inventing pixels
    or proximity.
13. **Built-in `checker` "opens issues"**: there is no issue object in schema 10; `checker` is
    read-only critique over report/register/sensors and creates no issue records (deferred).
14. **`OpenAiCompatibleProvider`**: non-streaming chat completions via `ureq`; no retry logic;
    HTTP requests cannot be interrupted mid-flight by the cancel flag (bounded by `timeout_ms`);
    no real-LLM transcript is recorded as evidence — only the local fake-server tests.
15. **`scripts/loop-build.ps1`** is outside the allowed files for this slice and was not edited;
    it neither builds `loop/agent` nor copies `scarpa-agent.exe` into `build/`.

## Tests and how to run

```powershell
. .\scripts\env.ps1
# prerequisites already present on this host: build\scarpa-loop.exe, build\scarpa-sense.exe
Push-Location loop\agent
cargo test
cargo build --release
Pop-Location
```

Result on 2027-01-01 at the initial review (debug, Windows, Rust 1.101.0): **88 passed, 0
failed** (pre-Review-008a baseline; the follow-up section below lists the 26 added tests and the
current **114 passed, 0 failed**):

| Suite | Tests | Covers |
|---|---:|---|
| lib unit tests (`src/*.rs`) | 29 | glob patterns; spec validation incl. unknown keys, auto/self-escalation, destructive allowlist, budgets, memory paths, model/secrets; context summary/flags/bound; RFC 3339 timestamp format and epoch conversion; truncation; audit sequencing; proposal summary/state; catalog parsing; mock stubs; OpenAI request/response mapping; gate preview composition |
| `tests/registry_tests.rs` | 5 | built-in data loads; user dir; duplicate ids across builtin/user and user/user; invalid specs name the file; missing required vs optional dirs; catalog facts |
| `tests/env_dir_tests.rs` | 1 | `SCARPA_AGENTS_DIR` required dir, `SCARPA_BUILTIN_AGENTS_DIR` override and empty-dir refusal |
| `tests/mock_loop_tests.rs` | 11 | drafter mock loop + audit fields; checker/read-only + unknown tool + bad args; `never` preview-only; failed preview typed + corrected retry; `auto` allowlist and destructive refusal with real plan write; tool-call/command/token budgets; timeout; cancel; deterministic re-run; prompt+completion token sum |
| `tests/proposals_tests.rs` | 7 | accept atomic write + actor/approver provenance + audit sequence continuation; stale base (plan/proposal untouched, audited); reject + unknown ids; failing batch aborts whole batch and leaves proposal pending; plan override; 3-command batch sequential ids; store sequence/duplicate/corruption |
| `tests/codemode_tests.rs` | 16 | preview zero side effects + script audit; 50-line loop = one proposal + accept → 62 entities/50 lines; `commit_batch` maps/JSON string + typed bad entries; runtime error discards queue; `never` refusals; `auto` allowlist + whole-batch refusal; forbidden APIs absent; operation budget; time budget; recursion bound; cancel during loop; output/value caps; JSON helpers + plan/report/query/catalog; agent tools.commands enforced in code mode; `run_script` tool in mock loop; determinism in two fresh workspaces |
| `tests/context_tests.rs` | 3 | captured provider request: plan summary, selection, active space, nearby, report/register, conventions/notes, tools, context event; flags omit sections + recent proposals; plan-adjacent conventions/explicit override/missing file; huge inputs bounded and valid JSON |
| `tests/sensor_tools_tests.rs` | 5 | tool surface filtering; confinement (relative, `./`, absolute inside, `..`, nested escape, absolute outside, no outside files created); real `scarpa-sense dxf` run + summary + args + path refusals + audit; trace/trace confinement and availability typing; image args |
| `tests/openai_provider_tests.rs` | 4 | real HTTP tool-call loop with fake server (headers, body, tool result message, usage); config/HTTP 401/non-JSON/bad-args/unreachable errors and Debug redaction; timeout; CLI `--provider openai` end-to-end with a workspace agent spec |
| `tests/cli_tests.rs` | 7 | list/show/version/help/usage and env/workspace/--agents-dir registry behaviour; drafter run → proposals list → accept (approver, audit append-only prefix, sequence) → stale accept → reject → terminal-state refusals; JSONL stream shape/seq; `--allow-commit` (approver, hash change, `never` note); provider/agent/plan/usage errors; context flags + custom audit/proposals paths; script preview/propose/accept/auto/agent/policy usage errors/infinite-loop, script runtime failure, mixed auto refusal |

Manual verification also ran all `examples/`: `scenario-drafter.json`, `scenario-checker.json`,
`scenario-paper-reader.json`, `preview.rhai`, `lines50.rhai` under confirm (`--agent drafter`,
one proposal, 50 commands), under `--preview` (commit refused inside the script, exit 0, no
proposal) and under `--permissions auto --allow-command drawing.line.create` (50 direct
commits, `lines=50`). Timings on this host (debug build): `lines50.rhai` ~1.3 s for 50 previews +
50 commits + final batch preview; accepting the 50-command proposal ~0.1 s; CLI test suite ~2 s;
all 88 tests ~8 s.

The test oracle for this slice is only the new `loop/agent` tests; no existing test, fixture,
golden, script or budget was modified. `scripts/oracle-guard.py` therefore has no existing-oracle
changes from this work.

## Review 008a follow-up (2027-01-01)

All agent P2 findings from `docs/paper-loop/reviews/review-008a-agent-speech.md` were addressed
inside `loop/agent/` (+ README and this report); `loop/speech` and everything else were not
touched.

**P2-A — `--allow-commit` never accepts proposals from failed runs.** `RunReport::accept_eligible()`
is `ok && stop_reason == "completed"`. `AgentSession::accept_run_proposals()` checks it and
returns typed `RunFailed` without calling accept for a failed, budget-exceeded, timed-out or
cancelled run; the CLI checks the same predicate before accepting and prints
`[allow-commit] skipped: run did not complete successfully (stop=…)` (JSONL:
`{"type":"allow_commit_skipped","stop_reason":…,"pending_proposals":[…],"plan_changed":false}`);
a failed run still exits 1 and its pending proposals can only be accepted explicitly.
Regression tests: `session_safety_tests` budget/timeout/cancel/completed (each failed run has a
pending proposal from turn 1 and proves the plan is untouched, the proposal stays pending and an
explicit accept still works), plus CLI test `cli_allow_commit_never_accepts_proposals_from_a_failed_run`
(human output and JSONL, BudgetExceeded with a pending proposal, no accept attempt audited).

**P2-B — `read: false` leaks no plan data.** `build_context` returns early with
`{"read_permission": false, "note": …}` when `permissions.read` is false: no `plan`, `report`,
`selection`, `active_space`, `nearby` or `recent_proposals` keys (only caller-supplied conventions
and a "notes not read" placeholder when `context.conventions` is on). `AgentSession` skips
`export-json`, `report` and proposal listing entirely for such a spec; `load_context_texts` skips
the automatic plan-adjacent conventions file and `memory.project_notes` (explicit
`--conventions-file` still passes through); the tool surface can only contain `commands`.
Tests: `session_safety_tests::read_false_*` (capturing provider with **garbage plan bytes** so any
plan read would fail, plus user-message leak checks, plan-query tool unavailable, unit context
shape) and property `context_is_always_bounded_valid_json_and_plan_free_when_read_false`.

**P2-C — provider and path robustness.**
- Provider responses are read through ureq's `Body::with_config().limit(…)`: successful bodies
  cap at 2 MiB (`MAX_PROVIDER_RESPONSE_BYTES`), error bodies at 64 KiB
  (`MAX_PROVIDER_ERROR_BODY_BYTES`), both stopping with typed `ProviderError` (`BodyExceedsLimit`)
  instead of unbounded `read_to_string`. `timeout_recv_body` is set alongside `timeout_global`.
  Redirects are disabled (`max_redirects(0)`); any 3xx is a typed `ProviderError` so the bearer
  key is never forwarded. `parse_openai_response` bounds tool-call count (≤ 64), ids (≤ 256
  bytes, no control chars), names (≤ 128 bytes, `[A-Za-z0-9_.-]`, never echoed in full on
  violation) and argument JSON (≤ 256 KiB). Tests: unit
  `openai_response_bounds_tool_calls_names_ids_and_arguments`; integration
  `huge_response_bodies_are_capped_and_redirects_are_not_followed` (2 MiB+ body, 302 with
  Location proving only one request is made, 64 KiB+ 401 body).
- Mock scenario path from `model.model`: spec validation refuses any `.json` model that is not a
  confined workspace-relative path (`..`, drive prefix, leading `/` or backslash) for the mock
  provider; the CLI additionally canonicalizes the candidate and requires it to stay inside the
  canonical workspace (so a symlink/junction resolving outside is not read). Explicit
  `--scenario`/`SCARPA_MOCK_SCENARIO` remain human-supplied paths. Tests: spec unit property/
  `mock_scenario_model_path_is_confined_to_the_workspace`; CLI
  `cli_mock_scenario_paths_from_model_config_are_confined_to_the_workspace` (traversal rejected at
  `list` and `run` as `InvalidSpec`, a valid `scenarios/demo.json` inside the workspace still
  works, outside-resolving file symlink skipped when the host cannot create file symlinks).

**P2-D — proposal accept atomicity, locking and tamper checks.**
- Store operations (`add`/`accept`/`reject`) take the process-local mutex **plus** an exclusively
  created sibling lock file (`<proposals>.lock`, 120 s stale-lock break, `Drop` removes it);
  contention returns typed `ProposalBusy`. A held fresh lock refuses `add`, `accept` and `reject`
  without touching the plan, store or foreign lock.
- `accept` re-fetches the proposal under the lock, validates it against the live catalog
  (`actor_kind` ∈ {agent, script}, token `agent_id`, `actor == "<kind>:<id>"`, lowercase hex
  `base_sha256`, non-empty commands ≤ 10 000, each command exists/envelope-executable/catalog
  version/known arg names/required args, `preview.ok == true`, matching preview hashes and
  affected-id arrays) → `ProposalInvalid`; checks the current base hash → `StaleBase`; runs a
  **fresh zero-side-effect `exec-batch --preview`** and requires its `after_sha256` and
  `affected_ids` to equal the stored preview fingerprint → `ProposalInvalid`; then executes the
  batch to a temp output, compares `after_sha256`, re-checks the plan hash, keeps the original
  plan bytes, renames over the plan, verifies the hash, marks accepted and saves the store.
- Post-commit failure handling: rename failure touches nothing; hash mismatch after rename or
  store-save failure restores the original plan bytes (so the plan and pending proposal stay
  consistent) and audits `proposal_accept_failed`; only an audit-append failure after plan+store
  commit returns an error that explicitly says the proposal was accepted and the plan updated but
  the audit record is missing (the acceptance stands). Store `add` is lock-guarded too.
- Tests (`proposals_tests`, 11): ten tampering cases (commands substituted with stale preview,
  forged actor kind/label/id, unknown arg, unknown command, CLI-only command, bad version,
  preview after/before hash tampering) all refused `ProposalInvalid` with the plan untouched and
  `proposal_accept_failed` audited, then the pristine store still accepts; Windows share-mode
  lock on the plan forces rename failure mid-accept → typed `Io`, plan/hash unchanged, proposal
  pending, no temp files, audit failure, later retry succeeds; concurrent accepts in 3 rounds →
  exactly one winner, loser `ProposalState`/`ProposalBusy`, plan changed once, one audit record;
  held lock refuses add/accept/reject `ProposalBusy`; audit-path failure after commit returns the
  honest "was accepted and the plan was updated" error; lock cleaned up. The old handcrafted
  fake-preview "failing batch" test was replaced because such a record is now refused before
  execution.

**P2-E — code-mode semantics made explicit and fixed.**
- Confirm-mode `commit()` and `commit_batch()` now preview the **cumulative pending batch prefix**
  (pending commands + new ones) with one `exec-batch --preview`, so sequential dependencies
  inside one script work (`layer.create` then `drawing.line.create` on the new layer); a prefix
  conflict (duplicate layer) is refused typed with the queue unchanged. The returned `preview`
  for `commit()` is the compact last-command slice of the prefix preview (with cumulative
  `affected_ids`/`batch_size`); `preview()` itself remains a single-command preview of the
  current plan. `auto` mode is unchanged (each commit updates the plan). The final script-end
  `exec-batch --preview` is kept as a defensive re-check; a batch conflict now fails at the
  conflicting call rather than at the end, and the queue-discard path remains for runtime errors
  and external races.
- **Audit ids are no longer provisional lies.** Confirm-mode queued commits are buffered in
  script state and flushed at script end: when the proposal is created, each `script_commit`
  record carries the real `proposal_id`, `ok:true`, `detail.queued:true`, `detail.discarded:false`
  (with its compact per-call preview); if the script fails, budget-stops or its final preview
  fails, the records are written with **no** top-level `proposal_id`, `ok:false`,
  `detail.discarded:true` and a reason. Refused commits are audited immediately without a
  proposal id. The `proposal` record and `script_end` carry the real id. A failure writing the
  proposal or end audit record now keeps the already-created proposal in the outcome instead of
  dropping it. The `proposal_id` returned to the script remains a provisional handle documented
  as realized only on completion.
- `catalog()` is documented (tool description + README) as the full catalog for information
  only; `tools.commands` and the gate stay authoritative (tested with `drawing.erase` visible in
  `catalog()` but refused by `preview`).
- Tests (`codemode_tests`, 17): prefix dependency + conflicts + audit record counts/ids;
  runtime-error discarded records (no `proposal_id`, `discarded:true`); 50-line single-proposal
  loop; auto/never policies; agent tool allowlist vs catalog; run_script tool loop.

**P2-F — property tests and missing regressions.** Added `proptest = "=1.12.0"` (dev) and
`tests/property_tests.rs` with 6 properties: glob definition/validation, accepted-spec
permission invariants + JSON round-trip over random raw specs, well-formed spec parse/round-trip,
auto allowlist vs the live catalog (this property exposed that `drawing.trim` is
`requires_confirm` in the catalog but not name-destructive: spec validation/gate refuse it via
`CommandInfo::is_destructive()`, while the pure `is_destructive_name`/`Permissions::auto_allows`
name rule cannot see catalog flags — documented and tested at both layers),
`auto_allows`/`AgentPolicy::command_allowed` predicates, and context bound + valid JSON +
`read:false` plan-freedom. Missing tests from the review were added for read=false context,
`--allow-commit` on failed runs, tampered/concurrent accept, the prefix-conflict queue case, and
OpenAI huge body/redirect/malformed content. Still left to the independent test/property pod:
adversarial Rhai corpus/fuzzing (FnPtr/method-call tricks, nested eval, near-limit containers,
10 000-command `commit_batch`), a full proposal state-machine property loop, and external-process
concurrency stress.

**Exact verification after the follow-up** (debug, Windows, Rust 1.101.0):

- `cargo test --no-fail-fast` → **114 passed, 0 failed**: lib unit 32; `cli_tests` 9;
  `codemode_tests` 17; `context_tests` 3; `env_dir_tests` 1; `mock_loop_tests` 11;
  `openai_provider_tests` 5; `property_tests` 6; `proposals_tests` 11; `registry_tests` 5;
  `sensor_tools_tests` 6; `session_safety_tests` 8; main unit 0. No compiler warnings.
- `cargo build --release` → `Finished release profile` (18.8 s).
- Environment notes: directory junctions could be created on this host, so the junction
  confinement tests (sensors, context notes, `.scarpa-agent/work`) ran for real; creating file
  symlinks failed (no Developer Mode/elevation), so the final-component file-symlink branches in
  `sensor_tools_tests`, `session_safety_tests` and `cli_tests` implemented but skip with an
  explicit message here (the Windows reparse-point check is the same `is_link_like` code path
  exercised by junctions).

**Remaining limits after the follow-up** (also listed in README): the audit log has no
cross-process lock and grows without rotation; an audit write failure after commit is reported
but cannot be rolled back (the plan/store are already committed); `proposals.json` remains
trusted local state in that a deliberately forged, fully consistent proposal (valid catalog
commands + matching preview) can be accepted by a human; symlink checks have a residual TOCTOU
window against a hostile concurrent process; file-symlink branches were not executed on this
host; the script-end final-preview failure path is only reachable through external changes/races
because prefix previews catch batch conflicts earlier; real-LLM behaviour, streaming and
mid-flight HTTP cancellation remain unverified/unimplemented.

## Independent agent+speech pod follow-up (2027-01-01)

The independent pod's suite (`loop/agent/tests/independent_tests.rs` 23 tests,
`loop/agent/tests/independent_property_tests.rs` 9 tests; not edited by the implementer) found
one product bug and one flaky authored property; both are fixed in `loop/agent/` product/test
code only.

**P1/P2 — `read:false` / `preview:false` preview leak (product fix).** The generated command
tool surface listed command tools from `tools.commands` regardless of permissions and
`ToolContext::preview_single` only checked the catalog/tool allowlist, so a
`read:false, preview:false` spec could call `drawing_line_create` (`mode: preview` or `commit`)
and receive `affected_ids`, `register` and hashes. The independent test
`read_false_spec_never_leaks_plan_data_through_context_or_command_previews` reproduced it.
Fix (runtime enforcement, not only spec validation — the independent suite expects
`checked_spec` to accept a spec with non-empty `tools.commands` and `build_tool_surface` to
still list the named command tool, which must then refuse typed on call):

- `ToolContext::check_preview_permitted()` refuses typed `PermissionDenied` when
  `permissions.read == false` (message names `read=false`) or `permissions.preview == false`
  (message names `preview=false`). It runs **before** any plan hash, preview-cache lookup, plan
  read or subprocess call.
- Enforced in `preview_single` (returns a failure `PreviewResult` with `ok:false`, empty
  `affected_ids`, empty `register`, `result`/`change` null, no hashes; audited as a failed
  preview), `preview_batch` (Err `PermissionDenied`), `gate_commit` (defense in depth for
  directly constructed policies), `execute_sensor` (`read=false` refused before path
  resolution), and `codemode::run_script` (a `read=false` policy refuses the whole script typed
  `PermissionDenied` with `script_end` audit `detail.refused:true`, so no `plan()`/`report()`/
  `preview()`/`commit()` host call can run; with `read:true, preview:false` read-only scripts
  still run, `plan()` works and `preview()`/`commit_batch()` return typed `PermissionDenied`).
- Command tools stay listed on the surface when `tools.commands` names them; calling them in
  any mode returns `{ok:false, error:{code:"PermissionDenied",…}}` with no plan-derived fields,
  and the session event stream (preview/tool_result/proposal) carries no plan name, affected
  ids, register or hashes. (At this follow-up the `done` summary still carried the plan file's
  before/after SHA-256 hashes; Review 009a P2-1 below removed plan hashing entirely for
  `read:false` runs.)
- Tests added in `tests/session_safety_tests.rs`
  (`read_false_or_preview_false_actors_cannot_preview_commands_or_leak_plan_data`): blind spec
  surface listing + tool calls in preview/commit modes, direct `preview_single`/`preview_batch`/
  `gate_commit` refusals, sensor refusal, audit records (failed preview, no proposal), session
  loop with two refused command calls and leak checks over preview/tool_result/proposal events,
  `read:true, preview:false` tool/helper refusals, code-mode `read=false` whole-script refusal
  and `preview=false` script behavior. The independent failing test now passes.

**Flaky authored property (`wellformed_specs_always_parse_and_roundtrip`).** The strategy
`name in "[A-Za-z0-9 ._-]{1,40}"` could generate a whitespace-only name (e.g. `" "`), which the
spec validator correctly refuses. Generator changed to
`"[A-Za-z0-9._-][A-Za-z0-9 ._-]{0,39}"` (first character non-space); product strictness
unchanged.

**Memory path `.` refusal.** `is_relative_confined_path` accepted `"."` (and `"./"`, `"a/."`,
`"notes/"`), which name a directory or the workspace itself rather than a file. It now refuses
`"."`, anything ending in `/` or `/.`, and requires at least one normal path component; a
leading `./` before a real file name (`"./notes.md"`, accepted by the independent suite) and
`"notes/a.md"` remain valid. Spec unit test extended with those refused/accepted cases.

**Exact verification after the pod follow-up** (debug, Windows, Rust 1.101.0):

- `cargo test --no-fail-fast` → **147 passed, 0 failed**: authored here 115 (lib unit 32,
  cli 9, codemode 17, context 3, env_dir 1, mock_loop 11, openai_provider 5, property 6,
  proposals 11, registry 5, sensor_tools 6, session_safety 9) + independent pod 32
  (`independent_tests` 23, `independent_property_tests` 9). No compiler warnings.
- `cargo build --release` → `Finished release profile` (19.9 s).
- Independent test files were read but not modified.

**Remaining notes:** command tools may still appear on a tool surface for a `read:false` /
`preview:false` spec by design of the independent contract, but are inert (typed refusal, no
plan data, no subprocess, no audit leak); spec validation still permits `tools.commands` with
`read:false` for the same reason. All limits from the previous follow-up section still apply.

## Review 009a follow-up (2027-01-01)

Review 009a's three agent P2 items are fixed in `loop/agent/` (+ README/help and this report);
the pod-owned `independent_*` test files were not edited.

**P2-1 — `read:false` no longer reads/hashes the plan or exposes hashes in Done/JSONL/reports.**
`AgentSession::run_streaming` previously called `sha256_file(plan)` unconditionally before and
after the loop and published `plan_before_sha256`/`plan_after_sha256` in `RunSummary` (Done event,
JSONL, CLI output). Now both hashes are computed **only when `permissions.read` is true**; with
`read:false` both stay `None`, `plan_changed` stays `false`, and the two fields are
`#[serde(skip_serializing_if = "Option::is_none")]`, so serialized summaries omit them entirely
rather than emitting nulls. Together with the existing context/tool/preview/code-mode gating, a
`read:false` run never opens, reads or hashes plan bytes anywhere. Tests (the earlier Done
exemption is removed):

- `session_safety_tests::read_false_sends_no_plan_derived_context_and_never_reads_the_plan` now
  asserts `RunSummary`/Done summary have no `plan_before_sha256`/`plan_after_sha256` keys, no
  hash value (full or 12-char prefix), plan name, report text or hash-named field appears anywhere
  in the serialized events (Done included), and `plan_changed` is false.
- New `session_safety_tests::read_false_run_never_opens_plan_bytes_and_done_has_no_hashes`: on
  Windows the plan file is held open with `share_mode(0)` during the whole run (any open/read
  would fail) while a `read:false` scenario runs; the run succeeds, Done/events/audit contain no
  plan hash or hash fields, and the plan is untouched.
- New CLI test `cli_read_false_run_jsonl_and_human_carry_no_plan_hash_or_summary`: a `read:false`
  agent runs on garbage plan bytes; JSONL Done summary has no hash keys and neither JSONL nor
  human stdout/stderr contains the plan hash, plan name, report text or hash fields
  (`plan_changed=no` in the human summary).

**P2-3 — lock stale-break ownership race fixed (token + breaker mutex, no live lock removed or
displaced).** Lock files now carry an ownership token
(`v1 pid=<pid> nonce=<token> created_ms=<unix-ms>`), are installed atomically (complete content
staged in a private `.tmp-*` file then hard-linked into place, `create_new` fallback), and
`Drop` removes the lock only if the file still carries that handle's nonce. Stale-lock breaking
no longer unlinks or renames the lock directly: a short-lived breaker mutex (`<lock>.breaker`,
same token format/atomic install, ownership-checked `Drop`, abandoned breaker >120 s broken with
rename + identity verification) is acquired first; under it the lock is re-read and removed only
if it is still stale. Creators can only install when the lock path is absent, so a fresh live
lock can never be removed or displaced by a stale break, only one breaker wins, and after the
breaker releases the guard all contenders race via atomic install (one winner). Transient Windows
sharing/delete errors are treated as retry/Busy rather than IO. (An earlier rename+restore
variant was replaced after the new 8-thread × 12-round stress test exposed a two-winner window;
the breaker-mutex design passes repeated stress runs.) Tests:

- Unit (`src/proposals.rs`): `old_holder_drop_never_unlinks_a_new_holders_lock` (stale lock
  broken, new holder owns it, old handle drop keeps it, real drop removes it);
  `fresh_locks_are_never_broken_and_unknown_old_content_is_not_removed` (fresh v1 and fresh
  legacy locks untouched + `ProposalBusy`); `concurrent_stale_break_has_one_winner_and_never_removes_the_winner_lock`
  (8 threads × 12 rounds: exactly one `Ok`, losers all `ProposalBusy`, winner nonce intact, no
  `.break-*` leftovers, simulated ghost drops never remove the winner's lock).
- Integration (`tests/proposals_tests.rs`): `stale_lock_is_broken_but_fresh_legacy_lock_is_kept`;
  new `concurrent_accept_from_separate_processes_writes_the_plan_exactly_once` (5 real
  `scarpa-agent proposals accept` OS processes per round × 2 rounds: exactly one exit 0, losers
  exit 1 with typed `ProposalBusy`/`ProposalState`, plan gains exactly one line, exactly one
  `proposal_accepted` audit record, lock cleaned up). Stress-run 10+ additional times without
  flakes alongside the full suite.

**P2-4 — stored `proposal.plan` confined without an explicit `--plan`.**
`store_workspace()` defines the workspace of a proposal store as the parent of the store's
directory (the `<workspace>` for the default `<workspace>/.scarpa-agent/proposals.json`, and also
for a custom `<workspace>/state/props.json`). `ProposalStore::accept` without an override now
passes the stored `proposal.plan` through `confined_stored_plan`: it must be absolute and
normalized (no `..`), lie inside the store workspace, and resolve as a plain file with no
symlink/junction/reparse point on any component (reuses the sensor confinement walk). Violations
(`outside the proposal store workspace`, relative path, `..`, workspace-directory path, link-like
component) are refused `ProposalInvalid` before any read/write and audited as failed accepts; a
missing plain file inside the workspace keeps the ordinary typed `Io` ("cannot open plan …"; the
independent pod test expects that code). An explicit `--plan PLAN` remains the human's override
and can target any canonical plan path. The CLI `proposals accept` no longer canonicalizes the
untrusted stored path and passes it as an override: it forwards `--plan` only when given, and
derives the default audit workspace from the store workspace. Tests: unit/CLI-level
`stored_plan_path_outside_the_store_workspace_is_refused_unless_plan_is_given` (outside,
relative, `..`, workspace dir, missing file; explicit override still succeeds and writes only the
override), `stored_plan_through_a_junction_inside_the_workspace_is_refused` (real junction),
`custom_store_directory_resolves_plan_inside_parent_workspace`, and CLI
`cli_read_false_run_jsonl_and_human_carry_no_plan_hash_or_summary`'s accept half (tampered outside
path refused `ProposalInvalid`; `--plan plan.scarpa` override accepted and writes only the
workspace plan).

**Docs/help.** README and `scarpa-agent help` document: no plan hashing/output for `read:false`;
lock ownership tokens, atomic install, breaker-mutex stale break and ownership-checked drop; and
the stored-plan confinement rule (plans stored outside the store workspace need explicit
`--plan`).

**Exact verification after the Review 009a follow-up** (debug, Windows, Rust 1.101.0):

- `cargo test --no-fail-fast` → **157 passed, 0 failed**: authored here 125 (lib unit 35, cli 10,
  codemode 17, context 3, env_dir 1, mock_loop 11, openai_provider 5, property 6, proposals 16,
  registry 5, sensor_tools 6, session_safety 10) + independent pod 32 (`independent_tests` 23,
  `independent_property_tests` 9). No compiler warnings.
- `cargo build --release` → `Finished release profile` (27.5 s).
- Pod files untouched; junctions available and exercised on this host; file symlinks still
  unavailable (skips as documented).

**Remaining limits:** the breaker guard is held only for the microsecond-scale
inspect/remove critical section (contenders wait up to ~80 ms then `ProposalBusy`); a crash
inside a break can leave an abandoned guard that is broken after 120 s, and `*.break-*`/`*.tmp-*`
sibling files can remain only if a breaker crashes mid-operation (never a stale canonical lock);
the audit log still has no cross-process lock or rotation; `--proposals` pointing at a store
outside the plan's workspace requires an explicit `--plan` at accept time; deliberate
fully-consistent tampered proposals remain trusted local state as before.

## Portability follow-up (2027-01-01)

Per `docs/paper-loop/install-update.md` (Windows x64 + macOS arm64 + Linux x64), inside
`loop/agent/` only (+ README and this report; `independent_*` test files untouched):

- **TLS**: `loop/agent/Cargo.toml` replaces `ureq`'s `native-tls` feature with
  `rustls-no-provider` + `rustls-webpki-roots` and declares `rustls = "=0.23.48"`
  (`default-features = false`, features `ring`, `std`, `tls12`, `logging`). The provider builds
  its `ureq::Agent` with `TlsProvider::Rustls` and an explicit `rustls::crypto::ring`
  `CryptoProvider`, so no platform needs OpenSSL or a CMake/NASM C build. Body caps (2 MiB
  response / 64 KiB error), `timeout_global` + `timeout_recv_body`, and no-redirects
  (`max_redirects(0)`, `max_redirects_will_error(false)`, `http_status_as_error(false)`) are
  unchanged. `rustls 0.23.48` marks `ring::default_provider` deprecated (no post-quantum
  key exchange); that single call is locally `#[allow(deprecated)]` with a comment. `Cargo.lock`
  contains `rustls`, `ring`, `webpki-roots`, `rustls-webpki`, `rustls-pki-types`, `ureq` and no
  `native-tls`, `openssl*`, `schannel`, `security-framework*`, `rustls-native-certs` or
  `aws-lc-*`. New `tests/version_portability_tests.rs` guards the lockfile/Cargo.toml (2 tests).
- **Version**: new `build.rs` reads repository-root `VERSION` when present and non-empty
  (fallback `0.1.0`) and bakes `SCARPA_VERSION` + `SCARPA_TARGET` (`TARGET`); `lib.rs` exports
  `VERSION` and `TARGET`; `version` / `--version` / `-V` prints
  `scarpa-agent <version> (<target-triple>)`. No root `VERSION` exists in this checkout, so the
  fallback prints `scarpa-agent 0.1.0 (x86_64-pc-windows-msvc)`.
- **Cross-platform tests**: `tests/common/mod.rs` adds `exe_name` using
  `std::env::consts::EXE_SUFFIX` (loop authority, `scarpa-sense`, panic message); `src/catalog.rs`
  and `src/sensor.rs` use `EXE_SUFFIX` too, so `scarpa-loop` discovery on Unix looks for
  `scarpa-loop` (no hard-coded `.exe`). `tests/cli_tests.rs` file-symlink helper is `cfg(windows)`
  (`cmd /C mklink` + `symlink_file` fallback) with a Unix `std::os::unix::fs::symlink` equivalent;
  `tests/proposals_tests.rs`, `tests/sensor_tools_tests.rs` and
  `tests/session_safety_tests.rs` directory-junction helpers are `cfg(windows)` `cmd /C mklink /J`
  with Unix directory-symlink equivalents; the Windows-only backslash escape case in
  `sensor_tools_tests.rs` is `#[cfg(windows)]` (on Unix `..\x` is a plain filename, not an
  escape). The Windows share-mode rename-failure and exclusive-open injections stay cfg-gated
  skips on non-Windows. No test in `loop/agent` uses a `.cmd` mock helper or PowerShell (the only
  Windows shell use was `cmd /C mklink`, now cfg-gated); `independent_*` files are unmodified.
- **Proposal store refresh (pre-existing race exposed by the full-suite run)**: `accept` and
  `reject` now re-read the proposal store from disk while holding the cross-process store lock
  and process mutex (`refresh_locked`, using the same parser as `open`). Before, a contender
  process that had opened `proposals.json` before another process committed an accept kept its
  stale pending snapshot and failed with `StaleBase` after the lock was released instead of the
  typed `ProposalState` the concurrent-accept test (and README step 1) requires. This does not
  change any single-process semantics.
- **Exact verification** (Windows x64, Rust 1.101.0, latest post-change run):
  - `cargo test --offline --no-fail-fast` from `loop/agent` → **159 passed, 0 failed**
    (lib unit 35; cli 10; codemode 17; context 3; env_dir 1; independent_property 9;
    independent_tests 23; mock_loop 11; openai_provider 5; property 6; proposals 16;
    registry 5; sensor_tools 6; session_safety 10; version_portability 2), no compiler warnings.
  - `cargo build --release --offline` → `Finished release profile [optimized] target(s) in 19.73s`
    (incremental after the debug/test build; cold first run 1m 24s), no warnings;
    `target/release/scarpa-agent.exe` (7,773,184 B);
    `scarpa-agent --version` → `scarpa-agent 0.1.0 (x86_64-pc-windows-msvc)`.
  - Note: `rustls 0.23.48` was fetched once into the local cargo cache during resolution
    (the pre-existing cache had 0.23.46, below `ureq 3.6.1`'s `0.23.48` minimum); both reported
    commands then ran with `--offline`. The equivalent Unix/macOS runs were not executed on this
    Windows host.
  - Oracle note: `loop/agent/tests/**` is inside the frozen oracle set
    (`docs/testing/oracle-guard.md`); the portability edits to existing test files above are
    mixed with product changes and need the manager's `Oracle-change` declaration/split.

## Honest limits / deferred

- Real-LLM evaluation is not claimed; no key was used. The provider is real HTTP code tested
  against a local server, not against OpenAI.
- Streaming, retries/backoff, provider-side token counting, and mid-flight HTTP cancellation are
  not implemented.
- Accepted proposals have no dedicated undo command beyond `scarpa-loop`'s own files; acceptance
  provenance lives outside the plan bytes (point 3).
- Sensed geometry cannot yet be turned into a proposal by an agent tool because `import-sensed`
  is CLI-only in the envelope; `paper-reader` proposes declared geometry from measured values.
- No issue objects for `checker`; no named/reusable scripts; no exports from an agent run other
  than audit/proposals JSON; no UI picker or spec authoring (future slices).
- Property tests exist as a baseline (6 properties in `tests/property_tests.rs`, added by the
  Review 008a follow-up); the independent test/property pod may extend them with adversarial Rhai
  corpora, a proposal state-machine loop and external-process stress.
- The CLI `--provider openai` path uses the spec's `base_url`/`api_key_env`; there are no
  overrides for base URL/model/key on the command line (so switching providers means editing or
  adding a spec, except the built-ins which already declare the fields).
- One subprocess call may exceed the remaining run deadline by up to the call's own
  `timeout_ms`; correctness never depends on it (every timeout/cancel is typed).
- Audit log: append-only, no cross-process lock (concurrent writers of one session can interleave
  `seq`), no rotation; a failed audit append after an accepted commit is reported as a typed
  error stating that the acceptance stands.
- `proposals.json` is local trusted state; accept-time integrity checks + fresh preview stop
  partial/accidental tampering, not a deliberately forged complete proposal. Store locking uses
  a sibling `.lock` file (120 s stale break); a lock left by a crashed process blocks for at most
  that window.

## North star

Consulted where the task left room (`docs/north-star.md`): (1) what an output claims — proposals
return `committed:false` and say the plan was not changed, `--allow-commit` records the human as
approver, accepted results carry register lines and before/after hashes; (2) defaults that could
overstate knowledge — `nearby` is honestly labelled as selected-entity briefs because no cursor
exists, and model context never claims pixels; (3) interface honesty — refusals are typed and
name the refused command/policy, sensors return what the deterministic binaries measured, and
`checker` makes no issue/mutation claim it cannot back. Where the brief/doc forced a choice
(audit path, actor token encoding, no plan change for approver provenance), the brief/doc won
and the difference is recorded above.
