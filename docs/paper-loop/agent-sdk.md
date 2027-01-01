# Agent SDK — declarative agents, one runtime, optional code mode

Goal: no hard-coded single agent. Agents are **data** (a validated spec file) loaded by a reusable
Rust runtime library (`loop/agent`, crate `scarpa-agent`) and CLI. During development we author
agents as JSON files; later a user can write down what they want (or the app writes the spec from
a conversation) and spawn it. Every agent acts only through Scarpa's command envelope, sensors and
permissions; Blood stays the referee, the architect stays the controller.

## What an agent is (`scarpa.agent/1` JSON)

```json
{
  "schema": "scarpa.agent/1",
  "id": "drafter",
  "name": "Drafter",
  "version": 1,
  "description": "Proposes drawing edits on the open plan; never commits without approval.",
  "model": { "provider": "mock|openai-compatible", "model": "…", "base_url": "…",
             "api_key_env": "SCARPA_LLM_API_KEY", "temperature": 0.1,
             "max_output_tokens": 4096 },
  "instructions": "You are a careful draftsman … (system prompt)",
  "tools": {
    "commands": ["drawing.*", "layer.set", "sheet.*"],   // registry names/globs, or ["*"]
    "queries": ["report", "export-json", "commands", "sensors"],
    "sensors": ["dxf", "image", "trace"],
    "code_mode": true
  },
  "permissions": {
    "read": true,
    "preview": true,
    "commit": "never|confirm|auto",
    "commit_command_allow": ["drawing.line.create", "drawing.polyline.create"],
    "max_commands_per_run": 500,
    "max_script_ops": 200000,
    "timeout_ms": 60000
  },
  "context": { "selection": true, "active_space": true, "report": true,
               "nearby": true, "conventions": true },
  "memory": { "project_notes": "optional file/agent-memory path" }
}
```

- Spec validation is strict and typed (unknown keys refused; ids tokens; permissions sane:
  an agent cannot grant itself tools/permissions beyond the spec; `auto` commit only allowed for
  commands matching `commit_command_allow`, default none). Built-in agents ship under
  `loop/agent/agents/` (e.g. `drafter`, `checker`, `paper-reader`); project agents live in
  `<project>/agents/*.json` or `$SCARPA_AGENTS_DIR`; later the app shows a picker and lets the
  user author/edit specs (natural language → spec is a later UI feature).
- No secrets in the spec: `api_key_env` names an environment variable. Default local/mock
  provider runs offline (tests and demo); a real LLM provider is optional configuration.

## Runtime (`loop/agent`, Rust)

- **Registry:** load/validate built-in + user specs; list/show; duplicate ids refused.
- **Model provider trait:** `complete(messages, tools) -> events`; built-ins: `MockProvider`
  (deterministic scripted tool calls for tests/eval) and an `OpenAiCompatibleProvider`
  (chat-completions tool calling over HTTP; base URL/model/key from env/spec; no streaming in v0,
  cancellable/timeout-bounded). Provider is swappable; the runtime never assumes one model.
- **Tool surface generated from the contract, not hand-written prose:**
  - command tools from `scarpa-loop commands --json` filtered by `tools.commands`; calling one
    validates args against the catalog and runs **preview** (zero side effects) — a commit goes
    through the permission gate (propose → human confirm, or auto only if explicitly allowed and
    matching allowlist).
  - query tools: `report`, `export-json`/plan JSON, `commands`, sensor/context queries; read-only.
  - sensor tools: `scarpa-sense` (dxf/image/synthetic) and `scarpa-trace` (fit/check) via
    subprocess with paths confined to the plan/session workspace.
  - code mode: one `run_script` tool (below).
- **Proposals (the approval loop):** every mutating action from an agent becomes a
  `Proposal` record: id, agent id, session, sequence, commands (batch), preview result/affected
  ids/register delta, `base_sha256`, state `pending|accepted|rejected`, actor. Default policy
  `commit: "confirm"`: the runtime never writes the plan file; it records proposals and returns
  their summaries. Accepting a proposal (human command/UI later) executes the batch with actor
  `agent:<id>` plus approver provenance; rejecting discards it. `commit: "never"` agents
  (checker) can only read/preview. `commit: "auto"` is scoped by `commit_command_allow` and is
  refused for delete/overwrite/accept-like destructive commands.
- **Context builder:** sends the model a bounded structured context: active plan summary (spaces,
  sheets/viewports, layers), selection ids, report/register, nearby entities (if requested),
  recent proposals, declared conventions/project notes, and available tool list. Pixels are
  never the source of dimension truth; coordinates come from the plan/sensors only.
- **Audit log:** append-only JSONL (session id, seq, actor, tool/command, args, preview result,
  proposal id, timestamps) written under the workspace (`.scarpa-agent-log/` or `--audit` path);
  never hidden. Same records are queryable by future UI/agent commands.
- **Budgets/cancel:** max tool calls/commands, script ops, timeout, token caps; run stops typed.
- **Public API:** `AgentRegistry::load(...)`, `AgentSession::spawn(spec, workspace, plan)`,
  `session.run(prompt, Context) -> Stream<Event>` where events are text/tool_call/preview/
  proposal/error/done; CLI wraps it. This is the SDK users/plugins/UI will call later.
- **CLI:** `scarpa-agent list`, `scarpa-agent show ID`, `scarpa-agent run --agent ID --plan
  PLAN.scarpa --prompt "…" [--provider mock|openai] [--jsonl] [--allow-commit] [--audit PATH]`,
  `scarpa-agent script --file X.rhai --plan PLAN.scarpa [--preview|--propose]`.

## Code mode (`run_script`, sandboxed Rhai)

**Yes, code mode is valuable here** — not as a replacement for the typed command API but as an
additional tool so an agent can do loops, computation and composed edits in one call instead of
hundreds of tool calls (the Wright worker issued 365 separate `exec` calls; the Kahn worker 588
— both would be one short script). It is also the user scripting surface (AutoLISP-like
automation) in Rust.

- Runtime: embedded **Rhai** (pure-Rust, sandboxed engine in the agent host). Scripts get no
  filesystem, network, clock, randomness or process APIs; engine operation/time limits apply.
- Host API (the only effects a script can have):
  - `catalog()` → command catalog (maps/JSON);
  - `preview(name, args)` → cached preview result (zero side effects) — map with ok/result/
    change/register or typed error;
  - `commit(name, args)` / `commit_batch(commands)` — allowed only under the agent's permission
    policy; in the default `confirm` mode **queues a Proposal** instead of writing the plan and
    returns the proposal id/summary;
  - `report()`, `plan()` (read-only export-json map), `query(key)` — current context;
  - helpers: `json_parse(str)`, `json_stringify(value)` so scripts can work with args/results;
  - optional sensor helpers later (`trace_fit(...)`) via confined workspace paths.
- Every preview/commit is audited with actor agent + proposal id; script output is capped;
  script errors return typed messages to the model to self-correct.
- Code mode is an **agent tool**, not arbitrary execution: the same permission gate, audit log
  and proposal flow apply; the sandbox cannot reach the OS. Scripts can be saved/reused as
  named commands in a future slice.

## Built-in agents (examples, all data)

- `drafter` — proposes drawing/layer/sheet edits from a natural-language request; commit never
  (proposals only).
- `checker` — read-only critique: report/lengths/areas/intersections/register, opens issues;
  no mutations.
- `paper-reader` — read-only sensors + curve trace; reports what a sheet contains; proposes
  geometry via commands only as proposals.
- Users add their own specs as files; no code change required to define a new agent.

## Tests / eval (independent pod)

Spec loader/validation (unknown keys, bad permissions, self-escalation refused), registry
duplicate/paths, permission gate (never/confirm/auto allowlist; no plan write unless allowed),
mock provider tool-call loop, code-mode sandbox (fork/loop limits, preview zero side effects,
commit gating/proposal queue, no FS/net/clock APIs, JSON helpers, deterministic), proposal
accept/reject lifecycle via CLI/library, audit log contents, context builder bounds, CLI; agent
evals with scripted intents over example plans (valid tool calls, no unconfirmed commits,
honest refusals, undo-able accepted proposal); code review.
