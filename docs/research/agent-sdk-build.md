# Agent SDK build report — `loop/agent` (`scarpa-agent`)

Status: implemented in `loop/agent/` (new crate `scarpa-agent`, library + `scarpa-agent` CLI)
with built-in agent data, examples, README and 88 passing tests. Normative design:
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
| `src/provider.rs` | `ModelProvider`, strict `MockProvider` scenario, `OpenAiCompatibleProvider` (ureq + native-tls), request/response mapping | 638 |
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
`no_time`, `no_module`) and `ureq = "=3.6.1"` (`default-features = false`, feature `native-tls`,
which uses Windows schannel / OpenSSL elsewhere and avoids a C crypto build on this host).
`cargo build --release` succeeds (42 s cold); `cargo test` debug ~8 s.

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

Result on 2027-01-01 (debug, Windows, Rust 1.101.0): **88 passed, 0 failed**:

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
- No proptest/property suite in this crate (unit + integration only); the independent test pod
  may add property tests and adversarial scenarios.
- The CLI `--provider openai` path uses the spec's `base_url`/`api_key_env`; there are no
  overrides for base URL/model/key on the command line (so switching providers means editing or
  adding a spec, except the built-ins which already declare the fields).
- One subprocess call may exceed the remaining run deadline by up to the call's own
  `timeout_ms`; correctness never depends on it (every timeout/cancel is typed).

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
