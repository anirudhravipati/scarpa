# scarpa-agent — Scarpa Agent SDK

Declarative agents, one Rust runtime, an approval loop and sandboxed Rhai code mode.
Agents are **data** (`scarpa.agent/1` JSON files); the reusable crate `scarpa-agent`
(`loop/agent`, lib + `scarpa-agent` binary) loads them, generates the tool surface from
`scarpa-loop commands --json`, runs a bounded model/tool loop, and routes every mutating action
through a permission gate. The architect stays the controller: under the default policy an agent
can only propose — it never writes the plan file without acceptance.

`scarpa-loop` (Blood) remains the authority for the plan, geometry, validation, previews and
commits. `scarpa-sense` and `scarpa-trace` remain the deterministic sensors. `scarpa-agent` adds
no plan semantics of its own: it orchestrates the typed command envelope, records proposals and
appends an audit trail.

Normative design: [`docs/paper-loop/agent-sdk.md`](../../docs/paper-loop/agent-sdk.md). Build
report, deviations and limits: [`docs/research/agent-sdk-build.md`](../../docs/research/agent-sdk-build.md).

## Layout

```
loop/agent/
  Cargo.toml                 crate scarpa-agent (lib scarpa_agent + bin scarpa-agent)
  agents/                    built-in agents as data: drafter.json, checker.json, paper-reader.json
  examples/                  mock scenarios + Rhai scripts (scenario-*.json, preview.rhai, lines50.rhai)
  src/
    spec.rs                  AgentSpec: strict scarpa.agent/1 loader and validation
    glob.rs                  command-name patterns/globs
    registry.rs              AgentRegistry: built-in + user dirs, duplicate ids refused
    catalog.rs               command catalog from `scarpa-loop commands --json`
    loop_cli.rs              subprocess bridge (exec --preview, exec-batch, report, export-json)
    audit.rs                 append-only JSONL audit log
    proposals.rs             Proposal records, store, accept (atomic) / reject
    context.rs               bounded structured context (plan summary, selection, report, ...)
    tools.rs                 tool surface, preview cache, permission gate, queries
    sensor.rs                sensor tools (dxf, image, trace) with workspace path confinement
    provider.rs              ModelProvider trait, MockProvider, OpenAiCompatibleProvider
    session.rs               AgentSession, events, budgets, timeout, cancel
    codemode.rs              sandboxed Rhai engine and host API
    main.rs                  scarpa-agent CLI
  tests/                     unit tests (in src/) + 9 integration suites (59 tests)
```

## Build and test

Prerequisites: Rust 1.101 (see `viewer/rust-toolchain.toml`; `scripts/env.ps1` puts cargo on
PATH) and the Blood authority built at `build/scarpa-loop.exe` (plus `build/scarpa-sense.exe` for
sensor tests):

```powershell
. .\scripts\env.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\loop-build.ps1 -SkipCargo   # builds build\scarpa-loop.exe
Push-Location loop\agent
cargo fetch            # first time only: rhai 1.28.0, ureq 3.6.1 (native-tls), tempfile (dev)
cargo test             # 88 tests: 29 unit + 59 integration, all against the real build\scarpa-loop.exe
cargo build --release  # binary in $env:CARGO_TARGET_DIR\release\scarpa-agent.exe
Pop-Location
```

`scripts/loop-build.ps1` does not yet build `loop/agent` (that script is outside this slice);
build it with `cargo build --release` in `loop/agent`, or copy the release binary beside the
other tools yourself. All integration tests locate `scarpa-loop.exe` via `SCARPA_LOOP_EXE`,
the current directory, or the repository's `build/` directory; the built-in agent directory is
resolved at compile time (`loop/agent/agents`) or via `SCARPA_BUILTIN_AGENTS_DIR`. No test talks
to a real LLM; the OpenAI provider is tested against a local fake HTTP server.

## CLI

```
scarpa-agent list        [--agents-dir DIR]... [--workspace DIR] [--json]
scarpa-agent show ID     [--agents-dir DIR]... [--workspace DIR] [--json]
scarpa-agent run         --agent ID --plan PLAN.scarpa --prompt TEXT
                         [--provider mock|openai] [--scenario PATH] [--jsonl]
                         [--audit PATH] [--proposals PATH] [--allow-commit] [--approver NAME]
                         [--selection ID,ID...] [--active-space ID] [--conventions-file PATH]
                         [--agents-dir DIR]... [--workspace DIR] [--loop-exe PATH] [--session ID]
scarpa-agent script      --file X.rhai --plan PLAN.scarpa
                         [--agent ID | [--permissions never|confirm|auto] [--allow-command NAME]...
                          [--preview|--propose] [--max-ops N] [--timeout-ms N] [--max-commands N]]
                         [--name ID] [--audit PATH] [--proposals PATH] [--session ID]
                         [--agents-dir DIR]... [--workspace DIR] [--loop-exe PATH] [--json]
scarpa-agent proposals list | accept ID | reject ID
                         [--proposals PATH] [--plan PLAN.scarpa] [--audit PATH]
                         [--approver NAME] [--reason TEXT] [--workspace DIR]
                         [--loop-exe PATH] [--json]
scarpa-agent help | version
```

Exit codes: `0` ok, `1` typed failure (stderr `scarpa-agent for <path>: <Code>: <reason>`),
`2` usage (`scarpa-agent for usage: <reason>`). The workspace defaults to the plan's directory
(or `--workspace`). State lives under `<workspace>/.scarpa-agent/`:
`audit.jsonl` (append-only, override `--audit`) and `proposals.json` (override `--proposals`).
`sensor_*` tools also write under `.scarpa-agent/work/`.

### Quick start (mock provider, offline)

The committed fixture `loop/tests/fixtures/plan-schema9.scarpa` has layers `0`, `curves`,
`profiles` and migrates to schema 10 on read. Work on a copy:

```powershell
$ws = Join-Path $env:TEMP "scarpa-agent-demo"; Remove-Item -Recurse -Force $ws -ErrorAction SilentlyContinue
New-Item -ItemType Directory $ws | Out-Null
Copy-Item loop\tests\fixtures\plan-schema9.scarpa "$ws\plan.scarpa"

$agent = "$env:CARGO_TARGET_DIR\release\scarpa-agent.exe"   # after cargo build --release
$loop  = "build\scarpa-loop.exe"

& $agent list
& $agent show drafter

# A deterministic scripted model calls report, commands, preview and two commits.
& $agent run --agent drafter --plan "$ws\plan.scarpa" --prompt "Draw two 60 mm guide lines on layer curves" `
    --provider mock --scenario loop\agent\examples\scenario-drafter.json --loop-exe $loop --session s-demo

# Exit 0, two pending proposals, plan hash unchanged. Inspect and decide:
& $agent proposals list --workspace $ws
& $agent proposals accept p-s-demo-1 --workspace $ws --loop-exe $loop --approver architect:alice
& $agent proposals accept p-s-demo-2 --workspace $ws --loop-exe $loop   # exit 1: StaleBase (plan changed)
& $agent proposals reject p-s-demo-2 --workspace $ws --reason "superseded"
& build\scarpa-loop.exe report "$ws\plan.scarpa"
```

`--allow-commit` is the invoking human's standing approval for proposals created by that run:
under `commit: "confirm"` the CLI accepts the run's proposals afterwards through the same
`ProposalStore::accept` path (actor provenance + approver `--approver`, default `human:cli`).
It never widens a spec: `commit: "never"` and `commit: "auto"` are unaffected. Because proposals
from one run share the same base plan hash, only the first of several proposals can be accepted
on that base; later ones are refused as stale (nothing is written) and must be re-run.

### Code-mode examples

```powershell
# Queue 50 lines as ONE proposal batch (default confirm policy: never writes the plan)
& $agent script --file loop\agent\examples\lines50.rhai --plan "$ws\plan.scarpa" --loop-exe $loop --name lines50 --session s-lines
& $agent proposals accept p-s-lines-1 --workspace $ws --loop-exe $loop

# Read-only exploration: plan(), report(), query(), preview(), json_parse/json_stringify
& $agent script --file loop\agent\examples\preview.rhai --plan "$ws\plan.scarpa" --loop-exe $loop --agent drafter

# Direct execution only for explicitly allowlisted, non-destructive commands
& $agent script --file loop\agent\examples\lines50.rhai --plan "$ws\plan.scarpa" --loop-exe $loop `
    --permissions auto --allow-command drawing.line.create --name lines50 --session s-auto

# Preview-only: commit()/commit_batch() inside the script are refused typed
& $agent script --file loop\agent\examples\lines50.rhai --plan "$ws\plan.scarpa" --loop-exe $loop --preview
```

With `--agent ID` the agent's own spec policy is authoritative (combining it with
`--permissions`, `--allow-command`, `--preview`, `--propose`, `--max-ops`, `--timeout-ms` or
`--max-commands` is a usage error), and the agent's `tools.commands` and `tools.code_mode` are
enforced inside the script too. Without `--agent`, the optional `--permissions` policy applies to
the standalone `script:<name>` actor; the default is `confirm` (propose only).

### Real provider (optional)

`OpenAiCompatibleProvider` calls any OpenAI-compatible `POST <base_url>/chat/completions`
endpoint with tool calling (non-streaming in v0). The spec names the environment variable; no
secret is ever stored in a spec or printed:

```json
"model": {
  "provider": "openai-compatible",
  "model": "gpt-4o-mini",
  "base_url": "https://api.openai.com/v1",
  "api_key_env": "SCARPA_LLM_API_KEY",
  "temperature": 0.1,
  "max_output_tokens": 2048
}
```

```powershell
$env:SCARPA_LLM_API_KEY = "..."   # your key; never committed
& $agent run --agent drafter --plan "$ws\plan.scarpa" --prompt "..." --provider openai --loop-exe $loop
```

Built-in agents declare `provider: "mock"` plus the OpenAI model fields, so `--provider openai`
works without editing them; `--provider mock` (the default for those specs) needs a scripted
scenario via `--scenario PATH`, `SCARPA_MOCK_SCENARIO`, or a workspace-relative `.json` filename in
`model.model`. A missing env var is a typed `ProviderConfig` error naming only the variable.

## Agent spec (`scarpa.agent/1`)

```json
{
  "schema": "scarpa.agent/1",
  "id": "drafter",
  "name": "Drafter",
  "version": 1,
  "description": "…",
  "model": { "provider": "mock", "model": "…", "base_url": "…", "api_key_env": "SCARPA_LLM_API_KEY",
             "temperature": 0.1, "max_output_tokens": 2048 },
  "instructions": "system prompt …",
  "tools": { "commands": ["drawing.*", "layer.set", "sheet.*"], "queries": ["report", "export-json", "commands", "sensors"],
             "sensors": ["dxf", "image", "trace"], "code_mode": true },
  "permissions": { "read": true, "preview": true, "commit": "never|confirm|auto",
                   "commit_command_allow": ["drawing.line.create"],
                   "max_commands_per_run": 500, "max_script_ops": 200000, "timeout_ms": 60000,
                   "max_tool_calls": 64, "max_tokens_per_run": 200000 },
  "context": { "selection": true, "active_space": true, "report": true, "nearby": true, "conventions": true },
  "memory": { "project_notes": "agent-memory.md" }
}
```

Validation is strict and typed (`InvalidSpec`); **unknown keys are refused at every level**.

- **ids**: `id` is a token (`[A-Za-z0-9][A-Za-z0-9_.#-]{0,63}`); `name` is 1..=128 chars; `version` ≥ 1;
  `instructions` non-empty (≤ 64 KiB); `description` ≤ 2048 chars.
- **model**: `provider` is `mock` or `openai-compatible`; `model` is required; `base_url`
  (`http://`/`https://`, no credentials/query/fragment) and `api_key_env` (an env-var NAME
  matching `[A-Za-z_][A-Za-z0-9_]*`, never a literal secret) are required for
  `openai-compatible`; `temperature` ∈ [0, 2]; `max_output_tokens` default 4096 (1..=131072).
- **tools**: `commands` patterns are `"*"`, `"prefix.*"`, `"prefix*"` or exact names (one trailing
  `*` only; no duplicates); every pattern must match at least one envelope-executable command in
  the live catalog. `queries` ⊆ {`report`, `export-json`, `commands`, `sensors`}; `sensors` ⊆
  {`dxf`, `image`, `trace`}; `code_mode` bool default false.
- **permissions**:
  - `read` (default false) gates plan/workspace reads; `preview` (default false) requires `read`;
    `commit` is required (`never` | `confirm` | `auto`).
  - `commit: "confirm"` or `"auto"` requires `preview: true` (commits are previewed first).
  - `commit: "never"`/`"confirm"` may not carry `commit_command_allow`; `commit: "auto"` requires a
    non-empty allowlist of **exact** command names (no wildcards). Every allowlisted name must
    exist, be envelope-executable, be covered by `tools.commands` (self-escalation refused), and
    not be destructive: `drawing.erase`, `drawing.accept`, `sheet.viewport.delete` and anything
    ending in `.erase`, `.delete`, `.accept`, `.remove`, `.clear`, `.purge`, `.quit`, `.reset`,
    `.undo`, `.redo` (plus any catalog entry with `requires_confirm`) can never be auto-committed.
  - Budgets: `max_commands_per_run` 1..=10000 (default 500), `max_script_ops` 1..=10 000 000
    (default 200 000), `timeout_ms` 100..=3 600 000 (default 60 000), `max_tool_calls` 1..=10000
    (default 64), `max_tokens_per_run` 1..=100 000 000 (default 200 000).
  - `report`/`export-json`/`sensors` queries, sensor tools and `code_mode` require `read: true`.
- **context**: flags default to `report: true`, others false. `nearby` means the selected
  entities' geometry briefs from `export-json` — a file-based session has no cursor, and pixels
  are never a source of coordinates.
- **memory.project_notes**: optional workspace-relative confined path (no `..`, no drive/leading
  slash); read as project notes for the context when the file exists.

Built-in specs (all data, no code): `loop/agent/agents/drafter.json` (commit confirm, code mode,
drawing/layer/sheet tools), `checker.json` (commit never, no command tools, code mode off),
`paper-reader.json` (commit confirm, geometry create tools, all three sensors, code mode on).
User specs load from each `--agents-dir`, `$SCARPA_AGENTS_DIR`, and `<workspace>/agents/*.json`.
Explicit dirs and the env dir must exist; a missing `<workspace>/agents` is skipped. Duplicate ids
are refused across all sources (`DuplicateAgent`) — no silent override.

## Permissions, proposals and the approval loop

Every model-facing tool call is audited and returned as JSON; refusals are typed
`{ok:false, error:{code,message}}` and never crash the loop.

- **Command tools** are generated from `scarpa-loop commands --json` for names matching
  `tools.commands`; `drawing.line.create` is exposed as `drawing_line_create` (dots are not legal
  in OpenAI tool names). Each takes the catalog args plus `mode` (`"preview"` default, or
  `"commit"`). Calling a command runs `scarpa-loop exec … --preview` first (zero side effects,
  cached per plan hash + command + args); preview failures are typed and queue nothing. A
  `mode: "commit"` call routes through the gate:
  - `never`: refused `PermissionDenied`; no proposal, no write.
  - `confirm` (default): the runtime records a pending `Proposal` and returns its summary. **The
    plan file is never written.** Each committing tool call creates its own proposal; one
    `run_script` call queues at most one proposal for the whole script.
  - `auto`: only commands that are exactly in `commit_command_allow` and non-destructive execute
    directly. Anything else is refused `PermissionDenied` for the whole call (no partial batch,
    not silently converted to a proposal). Direct commits are atomic (`exec-batch --out` to a
    temp file in the plan directory, then rename) and audited as `commit`.
- **Proposal record** (`proposals.json`, schema `scarpa.agent.proposals/1`):
  `id` (`p-<session>-<seq>`), `agent_id`, `session`, `seq` (store-global), `created_at`, `actor`
  (`agent:<id>` or `script:<name>`), `actor_kind`, `plan`, `source` (`command` | `tool` |
  `script`), optional `script`, `commands` (`[{name, version, args}]`), `preview`
  (`{ok, result, change, affected_ids, register, before_sha256, after_sha256}`; for batches
  `result.results[]` carries per-command results), `base_sha256`, `state`
  (`pending` | `accepted` | `rejected`), optional `accepted` / `rejected`.
- **Accept** (`scarpa-agent proposals accept ID`, or `ProposalStore::accept`): checks the plan's
  current SHA-256 against `base_sha256` (mismatch → `StaleBase`, nothing written), builds a
  `scarpa.command.batch/1` batch whose commands carry actor `{kind:"agent", id:"<id>"}` (or
  `{kind:"script", id:"<name>"}` for standalone scripts — the plan's token rule forbids `:` in
  `actor.id`, so the envelope's typed actor is the plan-level encoding of `agent:<id>`), runs
  `scarpa-loop exec-batch PLAN BATCH --out <temp>`, checks `after_sha256`, renames the output over
  the plan atomically, and marks the proposal accepted with `accepted = {approver, accepted_at,
  before_sha256, after_sha256, affected_ids, register, result}`. The audit record carries actor
  `agent:<id>` (or `script:<name>`), `approver`, `proposal_id` and the batch result. Because
  schema-10 plans have no change-log section, approver provenance lives in the proposal record
  and audit log, not in the plan bytes; the plan bytes are exactly the accepted command batch.
  Failures (stale base, failing batch, missing plan) leave the plan byte-identical and the
  proposal pending; a failed accept is audited as `proposal_accept_failed`.
- **Reject** marks the proposal rejected with `{rejected_at, approver, reason}` and audits it; the
  plan is untouched. Terminal states refuse further decisions (`ProposalState`).

## Tool surface

- **Queries** (`tools.queries`), no arguments:
  `report` (deterministic report text + register, ≤ 24 KB), `export-json` (plan JSON,
  `scarpa.plan/1`, truncated with a marker above 24 KB), `commands` (full catalog),
  `sensors` (which sensor executables are available).
- **Sensors** (`tools.sensors`), subprocesses with all paths confined to the workspace
  (`PathOutsideWorkspace` on `..` escapes, absolute paths outside, or symlink escapes):
  - `sensor_dxf {input, output?, paper?, units?}` → `scarpa-sense dxf IN OUT [--paper WxH] [--units mm|cm|m]`.
  - `sensor_image {input, output?, paper?, max_res?}` → `scarpa-sense image IN --out OUT [--paper WxH] [--max-res 200..4000]`.
  - `sensor_trace {op: "fit"|"check", spec, out?}` → `scarpa-trace fit|check --spec SPEC --out DIR`;
    returns the bounded `result.json`, `fit_ok`, `within_tolerance`, and output paths.
  Inputs must be existing files inside the workspace; outputs default to
  `.scarpa-agent/work/<kind>-<unique>…` inside the workspace. Sensor numbers come only from the
  deterministic sensor binaries; a sensed file keeps `PROPOSED` primitives and never modifies
  the plan. Missing binaries are typed `SensorUnavailable`.
- **Code mode**: `run_script {script, description?}` when `tools.code_mode` is true.

## Code mode (sandboxed Rhai)

Embedded Rhai 1.28 compiled with `default-features = false, features = ["std", "serde", "no_time",
"no_module"]`: there is no filesystem module resolver (`import` is a parse error), no time package
(`timestamp()`/`elapsed` absent) and no runtime RNG feature. Rhai's language-core package still
registers `sleep` and `exit`, so both are shadowed with typed refusals. No filesystem, network,
clock, randomness or process API exists. Rhai's parser-level `eval("...")` evaluates Rhai inside
the same sandboxed engine (same limits, no new host functions); it cannot reach the OS and is
tested to stay within the operation budget.

Limits: `max_script_ops` (engine operation limit), `timeout_ms` (progress-callback deadline),
cancel flag, call depth 32, expression depth 48/24, 256 variables, ≤ 1 MB strings, ≤ 10 000
array/map entries, source ≤ 256 KiB, captured output ≤ 16 KiB (with `…[truncated]`), return value
≤ 8 KiB JSON. Failures are typed (`BudgetExceeded`, `Timeout`, `Cancelled`, `ScriptError`).

Host API (the only effects a script can have):

| function | meaning |
|---|---|
| `catalog()` | array of catalog command maps (`name`, `version`, `args`, `mutates`, `requires_confirm`, …) |
| `preview(name, args?)` | zero-side-effect preview → map `{ok, name, result, change, affected_ids, register, before_sha256, after_sha256, side_effects}` or typed error map; cached per plan hash + name + args; audited on every call |
| `commit(name, args?)` | under `confirm`: previews and queues the command into this script's single pending proposal → `{ok:true, mode:"proposal", proposal_id, queued_index, preview}` (plan never written). Under `auto`: allowed only for exact non-destructive allowlist entries → executes atomically → `{ok:true, mode:"auto", committed:true, result, …}`; otherwise typed refusal map. Under `never`: refusal map. |
| `commit_batch(commands)` | array (map or JSON string) of `{name, args?, version?}`; under `confirm` the whole batch is previewed atomically with `exec-batch --preview` and queued as one batch; under `auto` executed, or refused whole if any command is not allowlisted; typed error map on any invalid entry |
| `report()` | deterministic plan report text |
| `plan()` | export-json map (`scarpa.plan/1`), cached per script call |
| `query(key)` | `plan_summary`, `report`, `selection`, `active_space`, `conventions`, `notes`, `recent_proposals` |
| `json_parse(str)` | JSON string → Rhai value (`ScriptError` on invalid JSON) |
| `json_stringify(value)` | Rhai value → JSON string |

Arguments may be **Rhai maps** (`#{ layer: "curves", a_um: [0,0], b_um: [1000,0] }`) or **JSON
strings** (`"{\"layer\":\"curves\",...}"`); results are Rhai maps/arrays/strings. `print`/`debug`
output is captured into the script result (never printed by the library; the CLI prints it).

Semantics worth knowing:

- A script is atomic with respect to proposals: queued commits exist only in memory until the
  script returns successfully. At script end the whole pending batch is validated again with
  `exec-batch --preview` (one subprocess call); only then is ONE proposal created. A runtime error,
  budget stop or failed final preview discards the queued commands and creates no proposal.
  A script that completes but whose queued batch fails preview returns `ok:false`.
- Every `preview`, `commit`, `commit_batch`, final batch preview and proposal is audited with
  `actor` (`agent:<id>` or `script:<name>`), `script` id (`<name>#<n>`) and `proposal_id`.
- `preview()`/`commit()`/`commit_batch()` respect the actor's `tools.commands` patterns
  (`CommandNotAllowed` otherwise) and only accept envelope-executable catalog commands.
- The script's final expression value and `print` output are returned; `query(key)` values come
  from the session context passed to `run` (standalone scripts have an empty context).

## Context builder

`AgentSession::run(prompt, &SessionContext)` sends the model two messages: the spec's
`instructions` as the system prompt and a user message containing the bounded context JSON (≤
**16 KiB**, `MAX_CONTEXT_BYTES`) followed by the architect's request. The context is built from
`scarpa-loop export-json` and `scarpa-loop report` — never from pixels:

- `plan`: name, paper, next_id, entity counts (total/confirmed/proposed, by kind, by space),
  layers with entity counts/visibility/lock, sheets with paper, entity counts and viewports
  (scale denominator, rotation, lock, geometry) — capped and marked with `*_omitted` counters;
- `selection` (if `spec.context.selection`): selected ids with existence
  (`kind`, `layer`, `state`, `space` — model space or sheet id);
- `active_space` (if `spec.context.active_space`): `model` or sheet id, existence, kind;
- `nearby` (if `spec.context.nearby`): geometry briefs of the selected entities, labelled as
  "nearby" because a file-based session has no cursor;
- `report` (if `spec.context.report`): register line + report text (≤ 4096 chars, truncation
  flagged);
- `conventions` / `project_notes` (if `spec.context.conventions`): declared conventions text
  (`--conventions-file`, or plan-adjacent `<plan stem>.conventions.md` when no flag is given) and
  the spec's `memory.project_notes` file if it exists (each ≤ 4096 chars);
- `recent_proposals`: last 5 proposal summaries;
- the available tool list is sent as the provider's `tools` parameter, generated from the
  catalog and the spec.

When the bound is exceeded, long text is cut, viewports/selection/nearby/layers/sheets are
trimmed with `*_omitted` counters, and `context_truncated: true` is set; a last-resort valid JSON
envelope carries a compact excerpt — the serialized context never exceeds the bound.

CLI flags: `--selection e1,e2,...`, `--active-space ID`, `--conventions-file PATH`.

## Providers

```rust
pub trait ModelProvider {
    fn name(&self) -> &str;
    fn complete(&mut self, request: &CompletionRequest) -> AgentResult<CompletionResponse>;
}
```

- `MockProvider` — deterministic scripted turns from JSON (`scarpa.agent.mock/1`, strict keys):

```json
{
  "schema": "scarpa.agent.mock/1",
  "description": "optional",
  "turns": [
    { "text": "Reading the plan.", "tool_calls": [ { "name": "report", "args": {} } ] },
    { "text": "Proposing a line.", "tool_calls": [
      { "name": "drawing_line_create", "args": { "layer": "curves", "a_um": [0,0], "b_um": [60000,0], "mode": "commit" } }
    ] }
  ],
  "final_text": "Done.",
  "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 }
}
```

  Each `complete` consumes the next turn (tool-call ids default to `call-<turn>-<index>`); after
  the turns are exhausted it answers with `final_text` and no tool calls. Later turns are how a
  scenario reacts to an earlier refusal or preview. The transcript is ignored, so scenarios are
  stable; optional `usage` lets tests exercise token budgets.
- `OpenAiCompatibleProvider` — `POST <base_url>/chat/completions` with
  `Authorization: Bearer $<api_key_env>`, `model`, `messages` (system/user/assistant with
  `tool_calls`/tool with `tool_call_id`), `tools` (function definitions with JSON-schema
  parameters), `tool_choice: "auto"`, `temperature`, `max_tokens`; parses `choices[0].message`
  (`content` string/null/text parts, `tool_calls[].function.arguments` as JSON text) and `usage`.
  No streaming; the whole request is bounded by `timeout_ms` (`ureq` 3.6 with `native-tls`).
  HTTP ≥ 400, non-JSON bodies, malformed tool-call arguments, missing env var and timeouts are
  typed (`ProviderConfig`, `ProviderError`, `Timeout`). The key is never stored in a spec, logged
  or shown in `Debug` output. Real-LLM behaviour is untested here; the provider is exercised
  against a local fake HTTP server, including a full two-request tool-call loop through the CLI.

## Audit log

Append-only JSONL at `<workspace>/.scarpa-agent/audit.jsonl` or `--audit PATH` (per
`session`+`seq`). Every record has `schema: "scarpa.agent.audit/1"`, `ts` (UTC RFC 3339),
`session`, `seq`, `actor`, `event`, `tool`, `args` (null when not applicable) and, where
relevant, `preview`, `proposal_id`, `script`, `ok`, `error`, `detail`, `approver`.

Events: `tool_call` (every tool call, including the command name and proposal id),
`preview` / `script_preview`, `proposal` (created), `commit` (auto), `script_start`,
`script_commit` (queued, refused or auto), `script_end` (ok, error, discarded queued count),
`proposal_accepted`, `proposal_rejected`, `proposal_accept_failed`. Accept/reject records continue
the proposal's session sequence in the workspace's audit file.

## Budgets, timeout and cancel

- Tool calls: `max_tool_calls` (fatal `BudgetExceeded` when reached; the excess call is not run).
- Commands: `max_commands_per_run` across queued proposals and direct commits (excess is refused
  typed; an existing proposal stands).
- Tokens: `max_tokens_per_run` when a provider reports usage; checked before the next model call.
- Time: `timeout_ms` bounds each `scarpa-loop` subprocess and the run loop deadline between calls
  (a blocking provider call is bounded by its own request timeout; the deadline is checked before
  the next tool call). Code-mode scripts get `timeout_ms` total.
- Cancel: `AgentSession::cancel_handle()` (`Arc<AtomicBool>`) is checked before each model call,
  tool call, subprocess poll and script progress tick; a blocking provider HTTP request is only
  observed when it returns (bounded by its timeout).
- Budgets live on the session (one CLI invocation is one session); repeated `run` calls on the
  same SDK session share the counters.

## Library API (selected)

```rust
use scarpa_agent::{AgentRegistry, RegistryOptions, CommandCatalog, AgentSpec, AgentSession, SessionConfig,
                   SessionContext, MockProvider, ProposalStore, AuditLog};

let catalog = CommandCatalog::load_from_exe(&loop_exe)?;
let registry = AgentRegistry::load(&RegistryOptions { builtin_dir: None, include_builtin: true, user_dirs: vec![] }, &catalog)?;
let spec = registry.require("drafter")?.clone();
let provider = Box::new(MockProvider::from_file(Path::new("scenario.json"))?);
let mut config = SessionConfig::new(workspace, plan, "session-1");
config.context = SessionContext { selection: vec!["e1".into()], ..Default::default() };
let mut session = AgentSession::spawn_with(spec, config, provider, std::sync::Arc::new(catalog))?;
// or: AgentSession::spawn(spec, workspace, plan, session_id, provider) — discovers scarpa-loop and catalog
let report = session.run_streaming("prompt", &context, &mut |event| { /* text, tool_call, preview, proposal, commit, tool_result, error, done */ });
let id = report.summary.proposal_ids[0].clone();
let audit = AuditLog::open(&default_audit_path(workspace))?;
let outcome = session.ctx.proposals.accept(&id, Some(&plan), "human:cli", &session.ctx.loop_cli, &audit)?;
```

Events (`AgentEvent`, serialized with `type` and optional `seq` in JSONL): `session`, `context`
(`bytes`, `truncated`), `text`, `tool_call` (`step`, `call_id`, `tool`, `args`), `preview`,
`proposal` (full record), `commit` (auto), `tool_result` (bounded to 8 KiB for the stream; the
model receives up to 32 KiB), `error` (`fatal` flag), `done` (`ok`, `summary`: steps, tool calls,
queued commands, auto commits, proposal ids, tokens used, plan before/after SHA-256, stop reason).
Non-fatal tool refusals do not fail a run; provider errors, budget/timeout/cancel stops, and
context/loop failures do. Code mode: `scarpa_agent::codemode::run_script(&ToolContext, source,
label) -> ScriptOutcome`.

## Deferred / not claimed

- No streaming model responses; no real-LLM eval run is recorded (only the local fake HTTP server
  test). Token budgets rely on provider-reported usage.
- Built-in `checker` "opens issues": there is no issue model in schema 10, so it reports
  read-only critique (report/register/observations) and creates no issue records.
- Sensed output is not imported into the plan by an agent tool: `import-sensed` is a CLI-only
  verb not callable through the command envelope, so `sensor_*` tools return the sensed file path
  for the architect/human pipeline.
- No undo of an accepted proposal beyond the plan tooling; no plan-embedded approver provenance
  (schema 10 has no change-log section — provenance is in the proposal record and audit log).
- Named/reusable scripts, script output as a plan command, and a UI picker/authoring flow are
  future slices.
- Property-based tests are not included (the independent test pod may add them).
- `scripts/loop-build.ps1` does not yet build `loop/agent` or copy `scarpa-agent.exe` into
  `build/`.

## North star

Where the task left a choice, the SDK follows `docs/north-star.md`: `PROPOSED` geometry is never
counted or written until accepted; proposals, refusals and audit records say exactly what was and
was not changed; the model-facing context labels "nearby" honestly (no cursor exists); sensors
and the kernel supply every number (never the LLM); unsupported/refused actions are typed and
named in plain words.
