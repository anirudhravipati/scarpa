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
  tests/                     unit tests (in src/) + authored integration suites (90 tests, incl. 6 property tests)
                             + independent pod suites (independent_tests.rs 23, independent_property_tests.rs 9)
```

## Build and test

Prerequisites: Rust 1.101 (see `viewer/rust-toolchain.toml`; `scripts/env.ps1` puts cargo on
PATH) and the Blood authority built at `build/scarpa-loop` (`build/scarpa-loop.exe` on Windows;
plus `build/scarpa-sense` / `scarpa-sense.exe` for sensor tests):

```powershell
. .\scripts\env.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\loop-build.ps1 -SkipCargo   # builds build\scarpa-loop.exe
Push-Location loop\agent
cargo fetch            # first time only: rhai 1.28.0, ureq 3.6.1 (rustls + ring + webpki roots), tempfile + proptest (dev)
cargo test             # 159 tests: 127 authored here (35 unit + 92 integration, incl. 6 proptest properties)
                       #   + 32 independent pod tests (independent_tests 23, independent_property_tests 9);
                       #   all run against the real build\scarpa-loop(.exe)
cargo build --release  # binary in $env:CARGO_TARGET_DIR\release\scarpa-agent.exe
Pop-Location
```

`scripts/loop-build.ps1` does not yet build `loop/agent` (that script is outside this slice);
build it with `cargo build --release` in `loop/agent`, or copy the release binary beside the
other tools yourself. All integration tests locate `scarpa-loop` (`scarpa-loop.exe` on Windows)
via `SCARPA_LOOP_EXE`, the current directory, or the repository's `build/` directory; the
built-in agent directory is resolved at compile time (`loop/agent/agents`) or via
`SCARPA_BUILTIN_AGENTS_DIR`. Tests use platform-aware binary names
(`std::env::consts::EXE_SUFFIX`); Windows `cmd /C mklink` helpers are `cfg(windows)`-only with
Unix symlink equivalents (or cfg-gated skips), so `cargo test` needs no PowerShell. No test talks
to a real LLM; the OpenAI provider is tested against a local fake HTTP server and its TLS stack
is rustls with the ring provider and webpki roots (no native-tls/OpenSSL).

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
scarpa-agent help | version | --version
```

`scarpa-agent --version` (also `version` and `-V`) prints `scarpa-agent <version> (<target-triple>)`.
The version comes from repository-root `VERSION` when present and non-empty (fallback `0.1.0`),
and the compile target triple is baked at build time (`build.rs` -> `SCARPA_VERSION` /
`SCARPA_TARGET`).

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

`--allow-commit` is the invoking human's standing approval for proposals created by a
**successfully completed** run: under `commit: "confirm"` and only when `report.ok` (stop reason
`completed`), the CLI accepts the run's proposals afterwards through the same
`ProposalStore::accept` path (actor provenance + approver `--approver`, default `human:cli`).
A run that failed, hit a budget, timed out or was cancelled **never** auto-accepts: the plan is
not changed, its proposals stay `pending` for an explicit `proposals accept` decision, and the
CLI prints `[allow-commit] skipped: run did not complete successfully (stop=…)` (JSONL:
`{"type":"allow_commit_skipped",…}`). `RunReport::accept_eligible()` and
`AgentSession::accept_run_proposals()` implement the same rule for SDK callers (`RunFailed`
otherwise). The flag never widens a spec: `commit: "never"` and `commit: "auto"` are unaffected.
Because proposals from one run share the same base plan hash, only the first of several
proposals can be accepted on that base; later ones are refused as stale (nothing is written)
and must be re-run.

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
  For the mock provider, a `model` ending in `.json` names a workspace-relative scenario file and
  must be a confined relative path (no `..`, drive prefix, leading slash or backslash); the CLI
  additionally canonicalizes it and refuses it if a symlink/junction resolves outside the
  workspace. Non-mock `model` values are plain identifiers and are never read as files.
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
    When `read: false`, only the `commands` query (catalog metadata, no plan data) can be
    exposed; `preview`/`commit` are necessarily off. The context builder then sends **no
    plan-derived data at all** (no plan summary, selection, active space, nearby briefs,
    report/register or recent proposals) and the session does not invoke `export-json` or
    `report`; the model receives `{"read_permission": false, "note": "…"}` plus caller-supplied
    conventions if configured. Workspace reads for `memory.project_notes` and the automatic
    plan-adjacent conventions file are skipped with `read: false` (an explicit
    `--conventions-file` from the human is still passed as instructions).
  - **Previews and command tools are gated on `read` AND `preview`.** `tools.commands` patterns
    may still be listed on a `read:false`/`preview:false` spec (and the generated tool surface
    may name those command tools), but every preview/commit call — command tool call in any
    mode, `preview_single`/`preview_batch`, the permission gate, code-mode `preview()`/
    `commit()`/`commit_batch()`, and `run_script` itself when `read:false` — is refused typed
    `PermissionDenied` before any plan hash, cache lookup, plan read or subprocess call. The
    refusal carries no plan-derived data (`affected_ids: []`, empty `register`, no
    `result`/`change`/hashes). `read:true, preview:false` may still read context/report but can
    never preview or commit. Sensor tools require `read` as well. This enforcement is in the
    runtime (not only spec validation), so even a directly constructed `ToolContext`/policy
    cannot preview without both flags.
  - **No plan hashing with `read:false`.** The session never opens or hashes the plan bytes when
    `permissions.read` is false: `plan_before_sha256`/`plan_after_sha256` stay `None` and are
    omitted entirely from the serialized `RunSummary` (`Done` event / JSONL / reports), and
    `plan_changed` stays false. No plan hash, plan summary, report text or plan content appears
    in events, the run report or CLI output. A `read:false` run therefore succeeds even when
    the plan file's bytes are unreadable/invalid (it never touches them).
- **context**: flags default to `report: true`, others false. `nearby` means the selected
  entities' geometry briefs from `export-json` — a file-based session has no cursor, and pixels
  are never a source of coordinates.
- **memory.project_notes**: optional workspace-relative confined **file** path (no `..`, no
  drive/leading slash/backslash, and not directory-shaped: `"."`, `"./"`, `"notes/"`, `"a/."`
  are refused; `"./notes.md"` and `"notes/a.md"` are accepted); read as project notes for the
  context when the file exists.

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
- **Accept** (`scarpa-agent proposals accept ID`, or `ProposalStore::accept`) is serialized
  within the process (store mutex) and across processes by a sibling lock file
  (`proposals.lock`). The lock content carries an ownership token
  (`v1 pid=… nonce=… created_ms=…`) and is installed atomically (complete content staged in a
  private temp file, then hard-linked into place / `create_new` fallback), so a fresh lock is
  never observable empty. A fresh lock held by another operation → typed `ProposalBusy`. A lock
  older than 120 s is assumed abandoned: a short-lived breaker mutex (`<lock>.breaker`, same
  token format, held only for the inspect/remove critical section) is acquired first, the lock
  is re-read under it and removed only if still stale, then contenders race to install a fresh
  lock atomically (hard-link create-new: exactly one winner). Creators can only install when the
  lock path is absent, so a stale break never removes or displaces a fresh live lock. `Drop`
  removes a lock/guard **only if it still carries that handle's nonce**, so an old holder whose
  lock was broken can never unlink a newer holder's live lock. Steps, each refused typed with no
  change on failure:
  1. the proposal exists and is `pending` (duplicate accept/reject → `ProposalState` /
     `ProposalBusy`), and the target plan is resolved safely — an explicit `--plan` is the
     human's override; without it the stored `proposal.plan` must be an absolute, normalized
     path to a plain (non-symlink/non-junction) file inside the proposal store's workspace
     (`store_workspace`: parent of the store directory, i.e. `<workspace>` for the default
     `<workspace>/.scarpa-agent/proposals.json` or a custom `<workspace>/state/props.json`).
     Stored paths outside that workspace, relative paths, `..`, workspace-directory paths and
     link-like components are refused `ProposalInvalid`; a missing plain file is `Io`. Plans
     legitimately stored elsewhere require `--plan PLAN` explicitly;
  2. **integrity check against the live catalog**: `actor_kind` is `agent` or `script`,
     `agent_id` is a token, `actor == "<kind>:<agent_id>"`, `base_sha256` is a lowercase hex
     SHA-256, commands are non-empty (≤ 10 000), every command exists, is envelope-executable,
     matches the catalog version, and has only known arg names with required args present;
     the stored preview carries `ok:true` and consistent `before/after_sha256` and
     `affected_ids` (`ProposalInvalid` otherwise);
  3. the plan's current SHA-256 equals `base_sha256` (`StaleBase`);
  4. a **fresh zero-side-effect `exec-batch --preview`** of the stored commands must match the
     stored preview's `after_sha256` and `affected_ids` (`ProposalInvalid` otherwise — this
     catches a tampered `proposals.json` that keeps a stale preview);
  5. the batch executes to a temp output in the plan directory (`exec-batch --out`), with
     `after_sha256` checked against the preview;
  6. the plan hash is re-checked and the original plan bytes are kept for rollback; the temp
     output is renamed over the plan atomically and the resulting hash verified;
  7. the proposal is marked accepted with `accepted = {approver, accepted_at, before_sha256,
     after_sha256, affected_ids, register, result}` and the store saved — if saving fails the
     original plan bytes are restored and the proposal stays pending;
  8. the `proposal_accepted` audit record is appended.
  The batch commands carry actor `{kind:"agent", id:"<id>"}` (or `{kind:"script", id:"<name>"}`
  for standalone scripts — the plan's token rule forbids `:` in `actor.id`, so the envelope's
  typed actor is the plan-level encoding of `agent:<id>`). Because schema-10 plans have no
  change-log section, approver provenance lives in the proposal record and audit log, not in the
  plan bytes; the plan bytes are exactly the accepted command batch. Failures (stale base,
  integrity mismatch, failing batch, rename failure, store save failure) leave the plan
  byte-identical (or restored) and the proposal pending, and are audited as
  `proposal_accept_failed`. The only window after the commit point is an audit write failure:
  the plan and proposal are already accepted, so the error says exactly that instead of
  pretending nothing happened. `proposals.json` remains trusted local state; the integrity
  check + fresh preview ensure a tampered record cannot silently execute a different batch or
  forge its actor, but a human who crafts a complete valid proposal (matching preview included)
  is equivalent to a human deliberately approving that command batch.
- **Reject** marks the proposal rejected with `{rejected_at, approver, reason}` and audits it; the
  plan is untouched. It takes the same lock as accept. Terminal states refuse further decisions
  (`ProposalState`).

## Tool surface

- **Queries** (`tools.queries`), no arguments:
  `report` (deterministic report text + register, ≤ 24 KB), `export-json` (plan JSON,
  `scarpa.plan/1`, truncated with a marker above 24 KB), `commands` (full catalog),
  `sensors` (which sensor executables are available).
- **Sensors** (`tools.sensors`), subprocesses with all paths confined to the workspace by a
  symlink-safe resolver: paths are normalized lexically (`..` escapes and outside absolute paths
  → `PathOutsideWorkspace`), then **every component is inspected with `symlink_metadata` before
  anything is created or written**. A symbolic link, junction or any Windows reparse point
  anywhere on the path (input components, output parent directories, `.scarpa-agent/work`, or an
  existing final output file) is refused (`PathOutsideWorkspace`) without creating directories or
  files on the other side; missing parent directories are created one level at a time under an
  already-verified plain directory. The final target's type is validated (file for
  `sensor_dxf`/`sensor_image`, directory for `sensor_trace` `out`). A residual
  time-of-check/time-of-use window against a hostile process mutating the workspace mid-call
  remains (single-user local tool).
  - `sensor_dxf {input, output?, paper?, units?}` → `scarpa-sense dxf IN OUT [--paper WxH] [--units mm|cm|m]`.
  - `sensor_image {input, output?, paper?, max_res?}` → `scarpa-sense image IN --out OUT [--paper WxH] [--max-res 200..4000]`.
  - `sensor_trace {op: "fit"|"check", spec, out?}` → `scarpa-trace fit|check --spec SPEC --out DIR`;
    returns the bounded `result.json`, `fit_ok`, `within_tolerance`, and output paths. `out` is
    resolved as a symlink-safe output directory and pre-existing `result.json`/`overlay.png`
    links are refused.
  Inputs must be existing plain files inside the workspace; outputs default to
  `.scarpa-agent/work/<kind>-<unique>…` inside the workspace. Sensor numbers come only from the
  deterministic sensor binaries; a sensed file keeps `PROPOSED` primitives and never modifies
  the plan. Missing binaries are typed `SensorUnavailable`. (`--loop-exe` scratch files use the
  same safe work-directory resolution.)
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

- **Confirm-mode commits validate the cumulative pending batch prefix.** `preview()` is always
  a single-command preview against the current plan (unchanged base). In `confirm` mode,
  `commit()` / `commit_batch()` preview the **pending batch prefix plus the new commands** with
  one atomic `exec-batch --preview`, so a command may depend on earlier queued commands (create
  a layer, then draw on it). A prefix preview failure leaves the queue unchanged and returns a
  typed error map; the script's returned `preview` for `commit()` is the compact last-command
  slice of that prefix preview (`result` = this command's preview entry, `affected_ids` = the
  cumulative batch's ids, plus `batch_size`/`before_sha256`/`after_sha256`); `commit_batch`
  returns the prefix preview. `auto` mode still previews and commits each call against the
  updated plan.
- **A script is atomic with respect to proposals.** Queued commits exist only in memory until the
  script returns successfully; at script end the whole pending batch is validated once more with
  `exec-batch --preview` (a defensive re-check) and only then is ONE proposal created. A runtime
  error, budget stop, cancelled script or failed final preview discards the queued commands and
  creates no proposal (a script that completes but whose queued batch fails the final preview
  returns `ok:false`). With prefix validation a batch conflict is normally refused at the
  conflicting `commit`/`commit_batch` call (queue keeps the earlier valid commands), so the
  final-preview failure path is only reachable through external plan changes or races.
- **`proposal_id` returned by `commit()` is provisional until the script completes.** It is the
  id the proposal receives if the script finishes successfully; if the script fails, no
  proposal with that id exists. Audit records for queued commits are therefore **buffered** and
  written when the script ends: on success each `script_commit` record carries the real
  `proposal_id`, `ok:true`, `detail.queued:true`, `detail.discarded:false`; on failure they are
  written with **no** top-level `proposal_id`, `ok:false`, `detail.queued:true`,
  `detail.discarded:true` and a reason — never a pointer to a nonexistent proposal. Refused
  commits are audited immediately with `ok:false` and no proposal id. The `proposal` record and
  `script_end` carry the irreversible id.
- **Audit events**: every `preview`/`script_preview`, queued/refused/auto `script_commit`,
  proposal, auto `commit`, `script_start` and `script_end` is audited with `actor`
  (`agent:<id>` or `script:<name>`) and `script` id (`<name>#<n>`), plus `proposal_id` where a
  proposal exists.
- `preview()`/`commit()`/`commit_batch()` respect the actor's `tools.commands` patterns
  (`CommandNotAllowed` otherwise) and only accept envelope-executable catalog commands.
  `catalog()` returns the **full** catalog for information only — it grants nothing; the tool
  allowlist and permission gate are enforced on every preview/commit.
- The script's final expression value and `print` output are returned; `query(key)` values come
  from the session context passed to `run` (standalone scripts have an empty context; with
  `read:false` only conventions/notes placeholders and `read_permission:false` are present).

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

With `permissions.read == false` the context is **not built from the plan at all**: the session
skips `export-json`/`report`/proposal listing, and the context is
`{"read_permission": false, "note": "…plan-derived data omitted…"}` plus `conventions` (if
`context.conventions` is set: caller-supplied text only) and a `project_notes` placeholder
saying workspace notes were not read. `load_context_texts` also skips the automatic plan-adjacent
conventions file and `memory.project_notes` when `read` is false. Both reads refuse symlinks /
junctions: a link-like plan-adjacent conventions file is a typed `PathOutsideWorkspace` error, and
project notes are resolved through the same symlink-safe workspace confinement as sensors.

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
  No streaming; the request (headers and body) is bounded by `timeout_ms`
  (`timeout_global` + `timeout_recv_body`, `ureq` 3.6 with rustls, the ring crypto provider
  and webpki roots — no native-tls/OpenSSL on any platform).
  - **Response body cap**: successful bodies are read through `limit(2 MiB)`
    (`MAX_PROVIDER_RESPONSE_BYTES`); a larger body stops with a typed `ProviderError` naming the
    cap instead of being buffered. Error bodies are capped at 64 KiB
    (`MAX_PROVIDER_ERROR_BODY_BYTES`).
  - **Redirects are never followed** (`max_redirects(0)`): a 3xx response is a typed
    `ProviderError` (`redirect; redirects are not followed`), so the API key is never forwarded
    to another location.
  - **Tool-call bounds**: at most 64 tool calls per response, ids ≤ 256 bytes without control
    characters, names non-empty ≤ 128 bytes from `[A-Za-z0-9_.-]` (names are echoed in
    unknown-tool errors, so they are bounded and charset-limited), arguments JSON ≤ 256 KiB.
    Violations are typed `ProviderError`.
  HTTP ≥ 400, non-JSON bodies, malformed tool-call arguments, missing env var and timeouts are
  typed (`ProviderConfig`, `ProviderError`, `Timeout`). The key is never stored in a spec, logged
  or shown in `Debug` output. Real-LLM behaviour is untested here; the provider is exercised
  against a local fake HTTP server, including a full two-request tool-call loop through the CLI,
  a 2 MiB+ body, a 3xx redirect and a huge error body.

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
// --allow-commit equivalent: only a completed run is eligible; RunFailed otherwise.
if report.accept_eligible() {
    let acceptance = session.accept_run_proposals(&report, Some(&plan), "human:cli")?;
    // acceptance.accepted: Vec<AcceptOutcome>, acceptance.failures: Vec<(id, AgentError)>
}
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
- Property-based tests cover the baseline invariants (glob semantics, spec validation/round-trip,
  permission invariants, auto-allowlist against the live catalog, `auto_allows`/command
  authorization predicates, context bound and `read:false` plan-freedom); the independent
  test/property pod may extend them (e.g. adversarial Rhai corpus, proposal state machine loops,
  `commit_batch` near the 10 000-command limit).
- Proposal store concurrency uses a sibling `.lock` file with an ownership token, atomic
  install, a breaker mutex for stale breaks (120 s) and ownership-checked `Drop`; cross-process
  accept contention is covered by a multi-process CLI stress test and an 8-thread stale-break
  stress unit test. A crashed breaker can leave an abandoned `*.breaker` guard (broken after
  120 s) or a harmless `*.break-*`/`*.tmp-*` sibling behind (never a stale canonical lock). Live
  guard contention waits up to ~80 ms then returns typed `ProposalBusy`. The audit log still
  has no cross-process lock (two processes writing the same session concurrently could interleave
  `seq`), grows unbounded (no rotation), and an audit append failure after a commit is reported
  as a typed error stating the acceptance already stands.
- A stored `proposal.plan` accepted without `--plan` must lie inside the proposal store's
  workspace; `--proposals` pointing at a store outside the plan's workspace therefore needs an
  explicit `--plan PLAN` at accept time (or keep the store under the workspace).
- `proposals.json` is trusted local state in the sense that a human who crafts a complete,
  internally valid proposal (matching preview, valid commands/catalog args) can have it executed
  by accepting it; the accept-time integrity checks + fresh preview stop accidental or partial
  tampering, not a deliberate forged batch.
- The link-confinement tests create real directory junctions via `cmd /C mklink /J` on Windows
  (`cfg(windows)` only) and directory symlinks via `std::os::unix::fs::symlink` on Unix; file
  symlinks fall back to `symlink_file` on Windows and skip with a message only when the host
  cannot create them (e.g. no Developer Mode/elevation).
- Confirm-mode code mode validates every queued call against the pending batch prefix, so the
  "individually valid but batch-conflicting" case is refused at the conflicting call and the
  earlier valid queue is kept; the script-end final preview is a defensive re-check whose failure
  path (discarding the queue) is reachable only through external plan changes or races.
- `scripts/loop-build.ps1` does not yet build `loop/agent` or copy `scarpa-agent.exe` into
  `build/`.

## North star

Where the task left a choice, the SDK follows `docs/north-star.md`: `PROPOSED` geometry is never
counted or written until accepted; proposals, refusals and audit records say exactly what was and
was not changed; the model-facing context labels "nearby" honestly (no cursor exists); sensors
and the kernel supply every number (never the LLM); unsupported/refused actions are typed and
named in plain words.
