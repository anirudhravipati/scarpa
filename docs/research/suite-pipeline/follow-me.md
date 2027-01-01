# Interactive agent runtime — the general tool-using architect agent (follow-me as stress case)

Date: 2027-01-01. Role: interactive agent orchestration engineer. Design-only.
Filename is historical (`follow-me.md`); scope is **any** architecture-intern-level request to
Scarpa (questions, edits, checks, explanations, options, clarifications, memory, refusals),
delivered through voice and chat, with **"Scarpa, follow me"** as the hardest continuous case
(the principal's clarification: follow-me illustrates complexity/smoothness, it is not the
architecture and not a fixed script). Grounded in files read on `main`; **facts** are cited,
**proposed** items are marked.

## 1. What exists today (facts that constrain the design)

- **Agent runtime is one-shot.** `loop/agent/src/session.rs` `AgentSession::run_streaming`
  (l.416) builds one user message from bounded context + prompt, loops `provider.complete` with
  tool calls, emits `text|tool_call|preview|proposal|commit|tool_result|error|done`, stops at
  the first answer. Budgets: `timeout_ms`, `max_tool_calls`, `max_commands_per_run`,
  `max_tokens_per_run`; tool results truncated at 32 000 bytes (l.30); context capped at
  16 KiB (`context.rs:19`). No multi-turn transcript, streaming, question tool, or session
  memory beyond `memory.project_notes` and conventions text.
- **Providers are narrow.** `provider.rs`: `ModelProvider::complete()` is synchronous;
  `MockProvider` + `OpenAiCompatibleProvider` only; text-only `ChatMessage`; no streaming,
  image parts or capability metadata (`spec.rs:54` `ProviderKind` = mock | openai-compatible).
  Key from `api_key_env` only.
- **Tools are catalog-derived + fixed queries/sensors/code mode.** `tools.rs:170`
  `build_tool_surface`: command tools from `scarpa-loop commands --json` filtered by
  `tools.commands`; queries only `report`, `export-json`, `commands`, `sensors`; sensors only
  `dxf`, `image`, `trace`; optional `run_script` (Rhai). No entity lookup by region/layer,
  ask-user, memory, or frame/look tool.
- **Approval loop is solid and must be preserved.** Default `commit: "confirm"`: command tool
  with `mode:"commit"` previews (zero side effects) then records one `Proposal`
  (`proposals.rs:145`) with `base_sha256`, commands, preview, state `pending|accepted|rejected`;
  plan file untouched until a human accepts; accept re-validates catalog + fresh preview +
  hash and refuses `StaleBase`/`ProposalInvalid`. `commit: "auto"` executes only exact
  non-destructive allowlist entries (`spec.rs:124`) and **writes the plan directly creating
  `confirmed` entities** (command-slice.md:95). `drawing.erase`/`drawing.accept` and
  `*.delete` are never auto-commit (`spec.rs:23,198`).
- **Command surface is 2D linework only** (`loop/src/plan.blood:5485-5820`): `layer.create`,
  `layer.set` (color/lineweight/linetype/visible/locked), `drawing.{line,polyline,arc,circle,
  ellipse,spline,text}.create` (optional `sheet_id`), `drawing.{move,erase,accept,trim,copy,
  rotate,extend,offset}`, `sheet.create`, `sheet.viewport.{create,set,delete}`. `drawing.trim`
  and `extend` are line-only; `drawing.offset` refuses bulge/circle-except-list kinds per
  catalog text. **Not in the model/catalog:** walls as semantic objects, blocks, hatches,
  dimensions, leaders/annotations beyond `text`, materials, rooms/areas, undo/redo command
  (UI keeps its own in-memory `undo_stack`, `ui/src/shell.rs:628`; catalog `undoable:false`).
- **Bridge is the only phone↔agent wiring and is serial.** `bridge/src/bridge.rs`: one active
  turn (`turn_active`), FIFO `turn_queue` max 16 (l.949), worker thread per turn, ASR → prompt
  → turn → TTS; proposals accepted/rejected over phone intents against the plan file; no
  sensing, no camera pipeline, `SessionContext.active_space = "model"` hard-coded (l.975).
- **UI is not wired to the agent.** `ui/src/shell.rs:8301` proposal panel says agent proposal
  cards arrive in UI-1; Preferences l.9678 says agent workspaces/phone relay are later slices.
  The UI holds an unsaved **working copy** (`working_bytes`, clean baseline; edits run through
  commands then reload), while the bridge accepts proposals against the **plan file on disk** —
  two writers, no reconciliation. There is no agent session in the app.
- **Paper sensing is deterministic and limited.** `sense/src/image.rs`: quad → homography →
  binarise → thinning → chain trace → RDP → line/polyline only; **no text/arc/circle
  recognition**, arcs/circles come out as polylines; `calibration: "known"` only when the
  caller declared paper size *and* the quad was detected; `residual_um` = RMS ink distance;
  `confidence` is a bounded heuristic (l.23-33). `sense/src/schema.rs`: sensed entities carry
  `sensed_id`, geometry, residual, confidence — **no semantic labels**.
- **Phone state has placeholders.** `bridge/src/state.rs:168` `CameraState{sensing,
  calibration, last_frame_ms}`; `phone-interface.md` defines `scarpa.phone/1` state and
  intents; relay keeps a bounded latest-N frame ring (`relay/src/ring.rs`), no video buffer.

## 2. The general agent runtime (recommended architecture)

**Decision A — one long-lived in-process `AgentHost` owned by the app (single writer).** A Rust
library in `loop/agent` (new `host` module) instantiated inside `scarpa-ui` for the open plan;
bridge becomes a transport adapter (relay state in, intents out) rather than the owner of turns.
The host owns: the session transcript, the memory/facts store, the observation queue, the
proposal queue, and the *only* handle that may call `scarpa-loop exec-batch` for agent work.
If gpui threading makes in-UI hosting awkward, run the same host as a supervised child process
`scarpa-agent host` over a loopback WS; the host API is identical. Reject "bridge owns turns":
the bridge has no plan working-copy access and cannot preview what the architect has unsaved.

**Decision B — a turn is a bounded, cancellable, streamed run over shared session state.**
Extend `AgentSession` into:
```
HostState {
  session_id, agent_spec, provider, plan_id, base_sha256,
  transcript: Vec<Turn>,            // recent verbatim + deterministic summary of older
  facts: Vec<DeclaredFact>,         // {key, value, source: user|plan|sensor|agent-proposal,
                                    //  turn/seq ref, confirmed_by, created_at}
  pending_questions: Vec<Question>,
  pending_proposals: Vec<ProposalId>,
  follow: FollowState,              // see §6 (idle|arming|watching|paused|stopped)
  observations: ObservationQueue,   // bounded, coalesced; paper events when follow is active
  policy: AgentPolicy,              // unchanged permission gate
}
```
A turn is triggered by (a) a user utterance/text, (b) a question answer, (c) an event batch
(paper observation, follow state change) only when follow mode is active and the coalescing
rule fires, (d) an explicit host command ("accept proposal X", "pause follow"). Exactly one
model turn is active at a time; user input preempts event turns (queue user turns ahead of
observations); an event batch arriving mid-turn is **merged** into one pending batch (with a
`coalesced: n` marker) rather than queued N times. Cancel/interrupt (phone `interrupt`,
barge-in) cancels the active turn at the existing check points and clears queued event turns;
the plan is never partially written by a cancelled turn because commits are proposals.
Multi-turn model history: the host sends system spec + compact context + recent turns; it does
not resend full history; tool results obey the 32 KiB cap and are never silently dropped.

**Decision C — the model never authors a coordinate.** This is the central safety rule for a
general editing agent, not just follow-me. Today the command tool takes raw `a_um`/`points_um`
from the model; that is acceptable for "draw a line from A to B" typed by a human, but for
paper-derived work it would let an LLM supply geometry. Proposal: the host adds **reference
arguments** resolved deterministically before preview: a command tool call may pass
`{"from_sensed": {"sensed_id": "s7", "space": "model"}}` in any geometry arg; the host
substitutes exact values from the stamped `scarpa.sensed/1` artifact and records
`provenance: {sensed_id, artifact_sha256, calibration, residual_um}` on the resulting entity
(requires a kernel/provenance field or audit-only record; see §9). Numeric values typed by the
human in a request ("move it 200 mm right") are converted mm→µm by the host, scaled by the
declared scale for paper quantities; the model only states intent, ids, layers and names.

**Decision D — a provider layer with capability flags and streaming, but the runtime does not
depend on any provider.** Replace `complete()` with `stream(request, on_event)` yielding
`TextDelta | ToolCallDelta | Usage | Done | Error`; add content parts (`Text`, `Image{media_type,
bytes_ref}`) to `ChatMessage::User`; provider profiles carry capabilities
`{tools, streaming, vision, max_context_tokens, image_max_px}` (owned by the provider memo).
The host degrades honestly: no vision → ask the architect or offer text-only sensing; no
streaming → chunk final text after completion; no tools → refuse mutating requests rather than
pretend. Every provider call is bounded by timeout, token/command budgets, cancellation and a
typed `ProviderError` row; secrets stay in env/keychain, never in specs or settings.

**Decision E — follow-me is a mode of the same loop, not a separate pipeline.** It adds an
event source (deterministic paper observations + selected frames) and a session-mode flag that
enables event-triggered turns, a visible indicator/heartbeat, and stricter confirmation rules.
Nothing in §3–§5 is follow-me-specific.

## 3. General request taxonomy (what the agent must be able to handle)

| Class | Example (voice/chat) | Tools the host gives the model | Result / honesty | Confirmation |
|---|---|---|---|---|
| Explain / answer | "What's on layer walls?", "Why is e14 flagged?" | `plan.query`, `report`, `export-json` (bounded), `commands` | Cited from kernel output; unknowns say `not claimed` | read-only |
| Check / verify | "Do these two walls intersect?", "Is the sheet at 1:100?" | `report`, `plan.query` (intersections/register), `check` over kernel report | `DERIVED` numbers from kernel only | read-only |
| Edit (create) | "Draw the west wall 4.2 m, 120 mm right of grid A" | preview → `propose_batch` of `drawing.*.create`, `layer.create` | `PROPOSED`; preview ghost; register delta | proposal accept (or standing consent, §5) |
| Edit (modify/delete) | "Move that wall right 200 mm", "Erase e12" | `plan.query` to resolve "that wall" (selection/last entity), preview `drawing.move`/`erase` | Preview shows affected ids + consequence; always confirm | explicit accept only |
| Annotate | "Label this room Kitchen", "Note: verify head height" | `drawing.text.create` on chosen layer; ask layer if conventions absent | `PROPOSED` text; never invents a dimension | proposal accept |
| Deictic / look-at | "Look at this here on the paper", "What's this note?", "Move that wall" | `frames.resolve` → `look_at` / `plan.query`, then the tool for the request (§8b) | Frame + sensed binding with provenance; VLM text `ESTIMATE`; geometry kernel | read-only; edits follow their class |
| Critique / redo | "That's not like what I drew", "not up to the mark" | `diagnose` → `frame.inspect` / `image.view` / `sensor.ocr` / `sensor.lines` → `report_gap` / `ask_user` (§8c) | Labelled diagnosis with evidence; bounded retry as new proposal(s); honest stop if sensors/model cannot tell | new proposal per retry; explicit accept |
| Organise | "Put the new linework on a walls layer, lock it" | `layer.create`/`layer.set`, `sheet.*`, `drawing.accept` | preview; lock/accept always confirm | explicit |
| Options / design help | "Give me two ways to lay out this partition" | read + 2 alternative proposal batches labelled A/B | Both `PROPOSED`, no silent winner | proposal accept(s) |
| Clarify (agent→user) | "Which layer should these walls go on?" | `ask_user` (§4) | Answer stored as `DeclaredFact{source:user}` | n/a |
| Memory / conventions | "Remember: exterior walls 200 mm on layer walls-ext" | `memory.set` (proposed fact), `memory.get` | Declared fact with provenance; surfaced in context | user statement itself is the consent; edit/remove by user |
| Follow-me | "Scarpa follow me — make this plan as I draw" | event tools + `look_at` + `ask_user` + proposals (§6) | Live `PROPOSED`; calibration gates dimensional claims | per-proposal accept by default |
| Capability question | "Add a hatch / a door block / a material schedule" | `capabilities` (kernel-derived) | Typed refusal naming what is missing + what would be needed; Error Inbox row where a request was made | n/a |
| Meta / control | "Undo what you just did", "Cancel", "What did you propose?" | `proposal.list`, `proposal.reject`, host undo (§5) | Uses stored pre-image/proposal state; honest if not reversible | undo is an explicit human command |

Tool surface (proposed additions; all gated by spec `tools.*` keys and permissions):

- `plan.query {kind: "entity"|"layer"|"space"|"selection"|"intersections"|"near", id?, layer?, bbox_um?, ref?, limit?}` → bounded structured rows from `scarpa-loop export-json`/report. Replaces dumping full export-json; selection is already in context (`context.rs`). "That wall" resolution = selection, last affected id, or a resolved deictic `ref` (§8b); if ambiguous, `ask_user` (never guess among >1).
- `preview {commands:[…]}` → host batch preview; zero side effects; returns affected ids, register delta, candidate bounds (for ghost rendering).
- `propose_batch {summary, commands:[…], reason}` → one Proposal (source `tool`/`batch`), id returned; enforces budgets and allowlist of `tools.commands`.
- `ask_user {question:{…}}` → structured question (§4).
- `paper.events {after_seq?, kinds?}`, `frames.resolve {ref, …}` and `look_at {ref|frame_ids|derived_id, question}` → §6/§8/§8b; read-only; `frames.resolve` returns deterministic candidate frames + sensed bindings, `look_at` returns descriptive text only, never coordinates or measurements.
- Visual sensor tools on frames/derived views: `frame.inspect`, `image.view` (crop/zoom/rectify/filters), `sensor.ocr`, `sensor.lines`, `image.overlay`, `frame.compare` (§8c); `diagnose` and `report_gap` for the self-diagnosis and wishlist loop.
- `memory.get {key?}` / `memory.set {key, value, scope:"project"|"session"}` → declared facts; prompts user for anything that looks like a measurement/material claim.
- `capabilities {}` → deterministic list derived from the catalog + plan schema for "what can Scarpa represent/propose".
- Commands stay tools generated from the catalog, unchanged in schema except reference-arg resolution and optional `mode` (`preview` default, `commit` → gate). `run_script` (Rhai) remains available for composed edits and is a natural fit for batching many created entities in one turn; it must use the same reference-arg resolver and gate.

## 4. Asking questions (`ask_user`) — general mechanism

A question is a first-class typed host object, not model prose:

```json
{"id":"q-0007","turn":12,"reason":"stroke s14 could be a wall or a partition; layer changes the lineweight and what I'd count",
 "prompt":"This new line — is it a wall or a partition?",
 "kind":"choice|scale|text|confirm|dimension",
 "options":[{"id":"wall","label":"Wall","layer":"walls"},{"id":"partition","label":"Partition","layer":"partitions"},{"id":"other","label":"Something else"}],
 "allow_free_text":true,"default_if_silent":"wall",
 "blocking":false,"timeout_ms":120000,"on_timeout":"use_default_or_expire",
 "refs":{"sensed_ids":["s14"],"frame_ids":["f-104"],"entity_ids":[]}}
```

Rules:
- **Ask only what the kernel cannot compute and the user has not already declared.** Scale,
  paper size, which layer/meaning for an ambiguous sensed stroke, whether a pixel-read string
  ("4200"?) is meant as a dimension, material/annotation intent, choice among options. Never
  ask for a coordinate, length, area, intersection or scale arithmetic the kernel derives; never
  re-ask a `DeclaredFact` for the same plan unless the user contradicts it.
- **Blocking vs non-blocking.** A question needed before any command can be previewed (scale
  for a dimensional edit, meaning of the only stroke) is `blocking:true` for that proposal
  only — the session stays usable for other requests. A cosmetic question (layer preference)
  is `blocking:false`: the turn continues and the answer applies to later batches. Never hold
  the session lock waiting; answers arrive as user turns (`question_answered {id, answer,
  via:"voice"|"chat"}`) and resume the paused work item, not the whole model loop.
- **Batch sparingly.** At most one question per turn; if two are independent, ask the one with
  the highest downstream impact and defer the rest (the field-workflow memo owns cadence).
- **Answers become declared facts** with provenance: `{key:"scale_denominator", value:100,
  source:"user", question_id, turn, at}`; every proposal generated using it references the
  fact ids in its summary/audit. Harvesting an option maps to a layer choice on the specific
  `sensed_ids`; free text becomes a fact, never silently a plan value.
- **Timeouts.** Blocking questions expire to `expired: no answer` (the work item stays queued;
  the agent says so once). Non-blocking with `default_if_silent` may use the default *only* if
  it is a naming/organisation default, never a measurement; otherwise expire.
- **Never ask in bulk what a convention file already declares** (`<plan>.conventions.md`,
  `context.rs:590`); conventions are instructions, not measured facts, and stay labelled so.

## 5. Trust, confirmations, staleness, undo (general)

- **Three-tier policy.** Read/preview free. Mutations default `confirm` → proposal only.
  `commit: "auto"` stays limited to exact non-destructive allowlist entries and is **not**
  recommended for geometry in v1 because it writes `confirmed` entities immediately; a
  principal-approved future slice could add `state:"proposed"` create commands so standing
  consent yields in-plan `PROPOSED` entities that print as ghosts and need `drawing.accept`.
- **Standing consent (optional, later).** A human command can grant the follow session
  "auto-accept create-only proposals whose commands are only `drawing.{line,polyline,arc,
  circle,ellipse,spline,text}.create` + `layer.create`, on layers X/Y, all args resolved from
  sensed ids". Every such proposal records `approver: "architect (delegated via follow policy)"`;
  move/erase/accept/layer-lock/sheet changes always require explicit accept; the policy is
  revocable, visible, and never alterable by the agent. This is the only auto-accept path.
- **Staleness / human edits.** The UI working copy and the host must be the same bytes. Host
  proposal `base_sha256` is the working plan hash at preview time. If the architect edits
  (or accepts another proposal), pending proposals from before become stale:
  create-only batches are **re-based** automatically (re-preview against the new base; new
  predicted ids; proposal keeps its id and summary, `rebased_from` recorded; if re-preview
  fails it expires with a typed reason); move/erase/accept batches are never re-based silently
  — they expire and the agent tells the architect or re-asks. This avoids wrong-target moves.
- **Undo.** Today no kernel undo command exists; UI undo only knows UI-side snapshots and the
  bridge accepts edits the UI never saw. Proposal: the host stores a pre-image (plan bytes or
  the accepted batch's inverse where safe) alongside each accepted proposal; `host.undo
  {proposal_id}` restores the pre-image only if the current hash equals the accepted
  `after_sha256` (otherwise typed `StaleBase: later edits exist`), audited as an explicit
  human action. Long-term this should become a history section/kernel command.
- **Prompt injection.** Transcripts (ASR), paper text read by a VLM, and plan `text` entities
  are untrusted data. The host wraps them as quoted data, never system instructions; the
  permission gate, allowlist and reference-arg resolver are host-side and cannot be widened by
  tool output. A tool result claiming "permission granted" is ignored; policy changes are
  human-only commands.
- **Capability honesty.** `capabilities` is generated from the catalog/schema, not the model's
  memory. Requests for hatch/dimension/material/block/room semantics get a typed
  `Unsupported {feature, needed}` result, an Error Inbox row where the user asked for it, and
  the nearest representable offer (e.g. "I can put a `text` note on an `annotation` layer, or
  two parallel lines offset 200 mm — which do you want? Nothing was drawn."). No invented
  thickness/material/fire rating; `PROPOSED` never prints as issued.
- **Audit.** One append-only JSONL stream (`audit.rs`, `.scarpa-agent/audit.jsonl`): `turn`,
  `text_delta` summarised to final text, `tool_call`, `preview`, `proposal`, `question`,
  `question_answered`, `fact_declared`, `observation_batch`, `frame_selected`,
  `proposal_rebased`, `follow_state`, `cancel`, with actor/ids/hashes and no secrets.

## 6. Follow-me as the stress case

**Why it is hard:** the input is continuous and noisy, the architect keeps working while the
agent thinks, corrections happen on paper, and every number must stay kernel-owned. The same
machinery (queue/coalesce, facts, questions, proposals, staleness) serves every other request.

**Start.** "Scarpa, follow me — make this plan in the app as I keep drawing." Host enters
`follow.arming` and runs a short setup turn:
1. **Target:** "model space of `<plan>`" by default, or a named sheet if the architect says
   so; active layers come from conventions/selection or one question ("new lines go on which
   layer?").
2. **Calibration/scale:** the deterministic sensor needs (a) a declared paper size and (b) a
   detected paper quad for `calibration:"known"` (`sense/image.rs:1392`). Ask in one
   question with options: "A3 (420×297) at 1:100?" / "A4 at 1:50?" / "Tell me paper and
   scale" / "No scale — I'll sketch without dimensions". With a declared paper+scale, sensed
   paper millimetres × scale denominator become model millimetres; **without it** the session
   still runs but every dimensional claim is `not claimed`: the agent proposes geometry in
   paper coordinates only if the architect explicitly accepts "relative sketch, unscaled" and
   labels every proposal/register line `not claimed: scale`; any "move it 200 mm" asks for
   scale first.
3. Sensor availability: `scarpa-sense image` needs a PNG frame; the host wraps the relay's
   selected frame into a PNG and runs `sensor_image` (or a streaming equivalent) in the
   workspace; failures surface as typed rows, not silence.

**Perception inputs (facts the host assembles; no LLM).** Each stable frame yields a sensed
drawing (`scarpa.sensed/1`): primitives with `sensed_id`, geometry in paper µm, `residual_um`,
`confidence`, calibration state and frame provenance `{frame_id, ingest_seq, timestamp,
artifact_sha256}`. The host diffs successive sensed drawings deterministically (match by
endpoint/point distance within a gate derived from `residual_um`), classifying `new`,
`extended`, `changed`, `missing`, `merged`, `split`. Stability = the same primitives matched
across N consecutive frames (or a deterministic quiet period); partial strokes never reach the
model. The model receives a compact **observation batch** (changed primitives with ids,
residual, calibration, track hints), never a raw frame unless it calls `look_at` (§8).

**Translation loop.** One coalesced observation batch → one turn: the model calls
`paper.events` if it needs history, names each primitive ("a wall on layer walls") or asks
(`ask_user`: "this curved stroke — arc or spline?"; "is this short stroke a door opening?"),
then calls `propose_batch` with commands whose geometry uses `from_sensed` references. The
kernel preview yields predicted ids, lengths (if calibrated) and register delta; the host
streams a `Proposal` with ghost overlay, visible on desktop/phone. **Dedup / identity:** the
host keeps a `Track` table `{track_id, sensed_ids[], entity_id?, status: proposed|accepted|
stale}`. New primitives matching an accepted entity are ignored (no duplicate wall); a
`changed`/`extended` accepted track becomes a `drawing.move`/`erase`+create proposal that
**always needs explicit confirmation**; a `missing` stroke is never auto-erased — occlusion
(hand, phone movement, crop) looks identical to erasing, so the agent asks. Spoken corrections
("move that wall right 200 mm", "that's a partition not a wall") use the general edit path
with the tracked entity id and host-converted human dimensions.

**Keeping up without lag.** One active turn; new batches coalesce; a follow turn starts only
when the previous turn finished, the batch is stable, and (batch ≥ 1 or user asked).
Heartbeat + `follow.status` publish at least every few seconds even when idle ("watching · 3
walls tracked · scale 1:100"). While a provider is slow the UI still shows stable primitives
as "seen, not yet proposed" (deterministic label, not a proposal), so lag is visible and
honest. Quiet mode suppresses narration except questions and confirmations.

**State machine.** `idle → arming → watching ⇄ asking → paused → stopped` (+ `disconnected`).
Stop by voice/chat/tap ("that's enough"); pause stops event turns but keeps state; phone
disconnect pauses follow after a grace period; resume re-arms only if the plan hash matches
(else fresh session + reconcile offer). Crash/resume: host state (transcript, facts, tracks,
pending questions/proposals) is persisted atomically per turn; on restart proposals are
re-read and checked against the plan hash, vanished tracks go stale, and the architect is told
what was recovered and what was not. A mid-preview proposal is simply absent (nothing written).

**W1 start + scale (v1):** "Scarpa, follow me." → "Following. A3 at 1:100, new lines on layer
`walls`?" → "Yes." → facts `paper=A3`, `scale_denominator=100`, `layer=walls`; indicator
pulses; frames rectified; no geometry yet.
**W2 three walls in 30 s (v1):** s3, s4, s5 stabilise at t+4/11/19 s; batches [s3] and
[s4+s5] coalesce; proposals `drawing.line.create` (args from s3) then polyline for s4+s5;
previews show 4 200 mm (DERIVED, scale from fact) + ghosts; phone offers "Accept 2"; "accept
the first" accepts p-…-1 only, the second stays pending.
**W3 material/meaning question (v1):** "Make that a 200 mm brick wall." → `capabilities` shows
no wall/material entity; agent offers two parallel lines 200 mm apart + a note, or a centre
line, and states "nothing was drawn". Offset path uses `drawing.offset` only for straight
line/polyline targets (catalog limits), else typed refusal.
**W4 correction + stop (v1):** "Move that wall right 200 mm." → host resolves "that wall" from
last-proposed/selection (asks if ambiguous), previews `drawing.move dx_um:+200000` (host
converts; a spoken model dimension needs no paper scale) → confirmation proposal. "Stop
following." → follow stops; remaining proposals stay pending; "accept all pending" applies
them in order, re-basing create-only ones.

**v1 honest minimal vs later.** v1: start/stop/pause, one question at a time, deterministic
sensed-line translation as proposals, track table + dedup, TTS/chat narration, no automatic
erase/move, no vision dependency. Later: vision `look_at` naming, standing consent for
create-only, in-plan `PROPOSED` creates, live camera overlay, sensor curve/text recognition,
multi-session sharing.

## 7. Context and memory budget (general)

- Static per turn: system spec (instructions, policies, honesty register) + `plan_summary`
  (bounded, as today) + layer list + active space/selection + conventions/notes + recent
  proposals (≤5) + pending question(s).
- Dynamic per turn: the new user utterance or observation batch; targeted `plan.query`
  results only when the model asks; recent entity briefs (ids, kind, layer, bbox/length) for
  tracks touched in this session, not the whole plan. Target ≤ 24 KiB prompt context before
  transcript (today's hard 16 KiB cap stays for legacy runs); an explicit `context_truncated`
  marker and counts, never silent drops.
- Transcript: last K turns verbatim (K≈8 or token-bounded), older turns replaced by a
  deterministic digest (what was proposed/accepted/rejected/asked, with ids) plus model-written
  ≤200-word summary if the provider allows; the full log stays in the audit JSONL.
- Facts store: `DeclaredFact` list is injected as JSON with source labels; facts have kinds
  (`measurement_assumption`, `naming`, `convention`, `preference`) so a model cannot treat a
  guessed material as fact; conflicting facts supersede with a new record, old kept.
- Memory scope: session facts are in-memory + audit; project memory is a human-readable file
  (e.g. `<plan>.agent-memory.md` or the spec `memory.project_notes`) written only via
  `memory.set` with a preview/diff shown to the architect; never auto-write from inference.

## 8. Vision and frames: what the model may and may not do

- **Deterministic path is the measurement path.** Geometry, lengths, intersections and diffs
  come only from `scarpa-sense`/kernel/`scarpa-trace`. The VLM is a *namer* and *question
  raiser*: "this looks like handwriting 'KITCHEN'", "is this a door swing?", "the photo is
  blurry, can you steady it?" — never a coordinate, length, scale, count or measurement, and
  never a fact. A VLM-read dimension ("4200") is an **ESTIMATE** needing the architect's
  confirmation before it becomes a declared fact, and even then a declared dimension is a
  text/annotation, not computed geometry unless a kernel command can use it.
- **`look_at`** is the only image path. Frames are never chosen by the model from raw
  timestamps: the host resolves a deictic reference or explicit frame ids first (§8b), strips
  EXIF, scales to provider limits, attaches image parts, records `frame_id → artifact_sha256
  → bytes sent` in audit, and returns the description with an `ESTIMATE` label. Cloud
  providers require an explicit per-session disclosure/consent ("frames leave this machine to
  <provider>") shown on first use; local/mock need none. Images are not sent every frame;
  the trigger is a user request/deictic reference, or an observation batch needing a label.
- **Provenance on anything derived from vision:** proposals carry `basis: [{kind:"vision",
  frame_id, provider, statement}]` plus the sensed ids actually used for geometry. If the
  sensed primitive is absent, the agent cannot draw from the vision statement; it can only
  ask or explain.

## 8b. Deictic references — "look at this here" (general, any request)

"Look at this here", "that corner", "what's this note?", "move this wall", "why is *this*
one flagged?" must resolve for any request, not only follow-me. The rule: **the speech is the
pointer; the transcript timing anchors the moment; frames and sensed geometry are resolved
deterministically by the host; the model names, asks or explains.**

**Utterance input.** Every user turn arrives with timing, not just text:
`{utterance_id, text, t_start_ms, t_end_ms, sync_quality, words:[{token, t0_ms, t1_ms}]?,
voice_start_ms?, deictic:[…]}` on the canonical session timeline (`session_t_ms`), where
frames carry `{frame_id, session_t_ms, capture_ts_us, ingest_ts_us, quality}` from the relay
ring/buffer (clock/offset/drift model owned by vision-events/speech; audio is discarded after
ASR, timings kept). The host extracts deictic anchors deterministically (lexicon of
demonstratives/place adverbs: this/that/these/those/here/there/right there/this wall/that
corner/this line/this note; plus phrase and correction handling: "no, the other one — this"
uses the last deictic anchor). Anchor time = the deictic token's `[t0,t1]` when word timings
exist; otherwise deterministic proportional interpolation across the utterance window
(`anchor_basis: "char_fraction_estimate"`, labelled `ESTIMATE`); "latest/now" anchors the
utterance end; explicit times are accepted only from human input. Word timings crossing ASR
chunks union their spans.

**Candidate frames and ranking (host, deterministic).** Window = anchor ± pre/post-roll
(proposed starting point 400 ms pre / 900 ms post; frame availability guaranteed by pinning
at `voice_start` — values to be measured). Cap candidates (≤ 8). Rank by: temporal proximity
to the anchor; paper-quad confidence and calibration state; sharpness (deterministic gradient
metric); stability/motion vs neighbours; ink/stroke novelty around the anchor. Ties break by
`frame_id`. The result is the top frame plus a small contact sheet (2–4) when ranking is
close. Ranked candidates never leave the anchor window; if the only frames are outside it or
evicted/not buffered/stream stopped/too blurry/no quad, return a typed
`FrameUnavailable{reason}` and say so. **Never silently substitute a later "latest" frame for
the moment.** If sync is `uncalibrated` beyond the alignment tolerance, widen the window,
mark `sync_quality`, and ask rather than claim "the frame at that moment".

**Mapping the reference to sensed entities (host + kernel, never VLM numbers).** The host
senses the anchored frame(s) deterministically (`scarpa-sense image`, stamped with
`frame_id`/timestamp, producing `sensed_id`s + `residual_um` + calibration). A deictic binds
to sensed primitives that are new/changed/nearest ink in the anchor window and spatially
overlap the referenced region in rectified paper space. A VLM called via `look_at` may
describe the pointing/pencil/finger or return an **approximate normalised region**
(`ESTIMATE`, never paper µm, mm or a measurement); the host maps that region to `sensed_id`s
and to plan entities (via the track table of §6 or a bbox match in `plan.query`). Bindings:
0 plausible → `look_at` description or ask ("I can't see which stroke you mean — point again
or say what's near it"); 1 → bind `ref_id`; ≥2 → `ask_user` choice with deterministic labels
(length/orientation/layer/nearest) + frame refs, never a silent guess. "The other one"
rebinds to the next candidate. A `Reference` record is kept:
`{ref_id, utterance_id, phrase, anchor_t_ms, anchor_basis, window, candidate_frames,
bound_sensed_ids, bound_entity_ids?, frame_ids, resolved_by: host|user, sync_quality}`.

**Tools.** `frames.resolve {ref:{utterance_id?, word_index?|phrase?, anchor_t_ms?|"now"},
window_ms?, max_frames?}` → `{anchor, window, candidates:[{frame_id, session_t_ms, rank,
quality, artifact_sha256}], contact_sheet?, sensed_entities:[{sensed_id, kind, bbox_paper_um,
residual_um}], bindings, unavailable_reason?}` — read-only, zero side effects, idempotent.
`look_at {ref|frame_ids, question, mode:"describe"|"region"}` requires a resolved `ref` or
ids returned by `frames.resolve`; it returns text (+ optional approximate region) only.
Other tools accept `ref` directly: `plan.query {ref}` returns bound entities; command args may
use `{"from_deictic": ref_id}` (resolves to the single bound `sensed_id`; refuses typed
`AmbiguousReference` if >1, forcing `ask_user`). The model therefore says *what* it wants
("the wall under this stroke", "what does this note say?"), never *which timestamp*.

**Any request, same mechanism.** "What's this note here?" → `frames.resolve` → `look_at`
describe → reply `ESTIMATE`, offer to add `drawing.text.create`; "is this corner square?" →
bind two lines → `report`/intersection orientation `DERIVED`, no VLM arithmetic; "move this
wall right 200 mm" → bind to `sensed_id`/entity → `drawing.move` with host-converted
`dx_um`; "why is this one flagged?" → bind to entity → report explanation; "put a window
here" → bind location, `capabilities` shows no opening entity → typed refusal and the nearest
representable offer. The reference's provenance is shown in previews and spoken replies
("using the stroke seen at 00:12.4, frame f-104") and recorded in audit (`frame_selected`,
`reference_resolved`, `reference_asked`).

## 8c. Visual sensor toolbox, agent gap reports and critique self-diagnosis

**Sensor toolbox (deterministic local Rust; AGPL-compatible deps; offline; bounded).** The
existing `scarpa-sense image` stroke trace is one sensor among several. Every tool takes a
`frame_id`, a resolved `ref` or a `derived_id` (never a raw filesystem path), is a pure
function cached by `(source_sha256, op, params)`, and returns structured metrics plus at most
a few bounded derived image artifacts `scarpa.frame.view/1 {artifact_id, derived_from,
recipe, params, width, height, sha256}` stored under the workspace agent state (originals
never modified). Derived images are **views for the model, not measurement inputs**; each is
labelled `view` in provenance and cloud disclosure covers derived views like frames.

| Tool | What it does | Honesty |
|---|---|---|
| `frame.inspect {frame_id or ref}` | diagnostics: sharpness/motion blur (gradient metric), exposure/clipping/glare, paper-quad confidence + corners, occlusion hint (hand/pencil region), effective dpi, calibration state, sync/drift; `suggested_fix` (`steady`, `closer`, `flatten_glare`, `recapture`, `declare_paper`) | metrics are `DERIVED` about the *image*, not the building |
| `image.view {source, op, params}` | crop/zoom (paper-mm or normalised box → upscale), deskew/rotate, perspective rectification (paper flat view), grayscale/channel select (e.g. blue ink), contrast/brightness/gamma, adaptive binarise/threshold, invert, denoise/sharpen, shadow/glare/illumination flattening; capped output px/bytes; deterministic recipe + params recorded | a `view`; never replaces sensed geometry |
| `image.overlay {source, layer}` | render what the sensor saw over the view: sensed primitive ids, junctions, paper quad, OCR boxes, mm grid (labels drawn by the host) | diagnostic view |
| `sensor.ocr {source, region?}` | printed + handwritten text/numbers with boxes and per-item confidence (local engine; handwriting limits stated); returns `observation` rows | `ESTIMATE`, never a measurement or a fact; **an OCR-read number never becomes a length, coordinate, dimension or move** — at most an `ask_user` candidate confirmed by the architect |
| `sensor.lines {source, rectified?}` | line detection/vectorisation/sketch understanding beyond or alongside `scarpa-sense image`: stroke trace, line fit, junctions/corners, corrections; returns `scarpa.sensed/1`-shaped primitives + residual/confidence + junction report | geometry `DERIVED` with residual + calibration; no semantic labels |
| `frame.compare {a, b}` | deterministic diff of frames / sensed primitive sets (new, changed, missing, merged, split) for follow-me and "what changed?" requests | diff is deterministic; ids only |

The agent calls these on demand; it never receives raw frame bytes to "zoom itself" and does
not choose pixel coordinates. `look_at` accepts `derived_id` (e.g. a glare-flattened crop)
and the audit records the full derivation chain (`frame → view → bytes sent → provider`).
Budget: ≤ 8 derived views per turn, bounded OCR/line work, per-call timeout; refusal is
typed. `frame.inspect` + `image.view` are the first tools (crop/zoom/rectify is the example
the principal gave); OCR and extended vectorisation follow once an engine is chosen.

**Agent gap/wish feedback — local only, no telemetry.** `report_gap {category:
"missing_tool"|"sensor_coverage"|"image_quality"|"calibration"|"model_limitation"|"plan_model",
need, task_ref, frame_ids?, evidence?, blocked}` appends a `scarpa.agent.gap/1` record to
`<workspace>/.scarpa-agent/gaps.jsonl` (deduplicated, bounded, timestamped, session/turn ref)
and surfaces it in the Error Inbox / Diagnostics ("sensor requests") as a human-readable
item. The spec instructs the agent to use it when it lacks a capability for the task (e.g.
"needed OCR for the handwritten note", "couldn't separate pencil from shadow", "a
high-contrast crop would help"). The host also auto-records implicit gaps (unknown/refused
tool, sensor failure, provider without vision) so the wishlist does not depend on the model
remembering. It is agent-claimed evidence, never auto-implemented; users can view, export or
delete it; nothing leaves the machine; the tool result says so ("recorded locally").

**User critique → sensor-aware self-diagnosis and bounded retry.** When the architect says
"that's not like what I drew", "not up to the mark", "this isn't right", the host opens a
`Critique` record bound to the last proposal/turn (affected ids, proposal id, frames, sensed
ids, reference bindings) and runs a bounded loop:
1. **Evidence, not excuses.** `diagnose {critique_id}` deterministically gathers
   `frame.inspect` metrics on the anchor frames, calibration/facts state, reference binding
   candidates, and compares the proposed geometry with the sensed primitives (and `look_at`
   of a derived view only if needed). It returns evidence rows with candidate causes; the
   diagnosis is an `ESTIMATE`/`diagnosis` record, never a plan fact.
2. **Classify before retrying** into one or more of: **image quality** (blur/motion, glare,
   shadow, low dpi, occlusion) → retry an enhanced view/crop/rectify, re-sense and propose
   again, or ask for a re-capture ("hold steady / move closer / shade the glare");
   **sensor/tool coverage** (e.g. handwriting not OCR'd, curve flattened to polyline, no
   wall-thickness/material entity) → try the alternative sensor path (`image.view` channel,
   `sensor.lines`, `sensor.ocr`), `report_gap` the missing capability, and state what sensors
   cannot tell; **calibration/scale** (paper undeclared, quad missing, wrong scale answer,
   drift) → confirm the fact and recompute, never silently rescale accepted geometry;
   **reference ambiguity** (wrong "this" bound, two similar strokes) → show the candidate
   frames/refs and ask which one, then rebind; **model limitation** (provider lacks vision,
   model misread or gave up) → record `model_limitation` with the missing capability, offer
   a different configured provider/model only with the user's choice (no silent switch);
   **intent mismatch** (layer/semantics misunderstood) → one focused `ask_user`.
3. **Bounded action.** At most **one question and two sensor-path retries per critique**
   (plus the global turn/command budgets); each retry is a **new pending proposal** (the
   critique targets the previous one; accepted geometry is never silently overwritten);
   show the diagnosis and what changed ("the photo was blurred and glare hid the pencil — I
   flattened the glare and re-sensed; does this match?"). If evidence cannot separate causes
   or the available sensors/model cannot resolve it, stop, say so honestly, record the gap,
   and leave the plan untouched. Every attempt (`diagnosis`, `retry_proposed`, `gap_reported`)
   is audited and labelled.

## 9. Contracts/state additions (proposed; no files edited this round)

- `scarpa.agent/1` additive keys: `tools.ask`, `tools.memory`, `tools.events`,
  `tools.vision`, `model.capabilities` (or provider profile ref), `permissions.follow` block
  (`enabled`, `auto_accept_creates: bool`, allowed command list, layers) — all refused by
  default; strict unknown-key behaviour unchanged.
- `scarpa.agent.proposals/1`: add optional `summary`, `basis`, `facts_used`,
  `rebased_from`, `track_id`; state unchanged.
- `scarpa.agent.session/1` (new, host state file): schema, session id, plan sha, follow
  state, facts, references (bounded), pending questions, tracks, turn counter; atomic write
  per change.
- Event types added to `AgentEvent`: `text_delta`, `question`, `question_answered`,
  `fact_declared`, `observation_batch`, `reference_resolved`, `derived_view`, `gap_reported`,
  `diagnosis`, `retry_proposed`, `follow_state`, `proposal_rebased`, `capability_refusal`.
  Existing events keep their shape.
- Utterance/timing contract (shared with vision-events/speech): each utterance carries
  `utterance_id`, `text`, `t_start_ms`, `t_end_ms`, optional word timings, `voice_start_ms`,
  `deictic[]`, `sync_quality`; each frame carries `frame_id`, `session_t_ms`,
  `capture_ts_us`, `ingest_ts_us`, `quality`, `artifact_sha256`. Typed errors
  `FrameUnavailable`, `AmbiguousReference`, `SyncUncalibrated`, `SensorUnavailable`,
  `GapRecordFailed`.
- Visual-sensor artifacts/records (new, proposed): `scarpa.frame.view/1` (derived view
  provenance); `scarpa.agent.gap/1` in `.scarpa-agent/gaps.jsonl` (local-only wishlist, user
  view/export/delete); `scarpa.agent.diagnosis/1` (critique → evidence rows, candidate
  causes, retries used, outcome); spec `tools.sensors` gains `inspect`, `view`, `overlay`,
  `ocr`, `lines`, `diff`; session/diagnostic retention bounds for derived views.
- `scarpa.phone/1` state additive: `agent.follow {active, state, calibration, scale,
  tracked, pending_proposals, since_seq}`, `agent.questions[{id,prompt,options,blocking,
  refs}]`, `agent.references[{ref_id, phrase, anchor_t_ms, frame_ids, state}]`,
  `agent.status` gains `"following"|"asking"`; intents additive: `question_answer {id,
  answer}`, `follow_start {plan?, sheet?}`, `follow_stop`, `follow_pause`, `follow_resume`.
- Kernel/command additions needed for later phases: a `PROPOSED`-state create path (or
  `drawing.*.create` optional `state:"proposed"`), a `history.undo`/revert command, an
  envelope-accessible `import-sensed` (today CLI-only file-level), and a provenance field on
  entities (`sensed_id` exists in the model; verify it survives create commands, which today
  set `sensed_id:""`). Follow-me v1 can ship without these via proposals + audit provenance.
- Audit records for new events as listed in §5; never secrets or raw audio.

## 10. Testable invariants and properties (for the independent test pod)

1. **No LLM numbers:** with a mock provider that emits a command tool call containing raw
   geometry not marked `from_sensed`, either the request is rejected typed or it is treated as
   an explicit human-typed value only when the user turn contained that value; property over
   random tool-call payloads: no entity coordinate reaches preview unless resolved from a
   sensed artifact or a human utterance.
2. **Proposal-only under confirm:** for every mutating tool call in `confirm` mode, plan bytes
   hash is unchanged at turn end; every change is a pending proposal; a cancelled/failed turn
   leaves no proposal marked accepted and no plan write.
3. **Staleness:** accepting a proposal after any plan mutation yields typed `StaleBase`;
   create-only re-base preserves command semantics and produces the same geometry as a fresh
   preview against the new base; move/erase proposals are never re-based.
4. **Ask-user:** one question per turn; no question asks for a value derivable from the
   kernel report/export (checked against a forbidden-key list: coordinates, lengths, areas,
   intersections, scale arithmetic); every answer produces a fact with provenance and is
   referenced by proposals that used it; timeout never yields a measurement default.
5. **Dedup/idempotence:** replaying the same stable observation batch twice produces no
   duplicate entity/proposal; an already-accepted track yields no new create.
6. **Erase safety:** a `missing` sensed stroke never produces an auto-accepted erase; a
   proposal to erase requires explicit human accept.
7. **Calibration honesty:** with `calibration: unclaimed`, no register `DERIVED` length in
   model millimetres and no dimensional move is previewed; all such proposals say `not
   claimed: scale`.
8. **Vision boundary:** `look_at` output (including any VLM region) never appears as a
   coordinate/measurement arg; proposals built on vision carry `basis` and a missing sensed
   id yields refusal.
8b. **Deictic resolution:** given identical utterance timings + frame metadata,
   `frames.resolve` is deterministic and idempotent; the anchor uses the deictic word's time
   (not utterance end); candidates stay inside the anchor window; an evicted/unbuffered
   moment returns typed `FrameUnavailable` and never substitutes a later frame; a binding is
   either unique or produces a question (never a silent multi-bind); every binding carries
   `anchor_basis`, frame ids, `sync_quality` and sensed artifact hash; `from_deictic` with
   >1 bound sensed id refuses `AmbiguousReference`; uncalibrated sync widens/asks rather than
   claiming the moment.
8c. **Visual sensors and self-diagnosis:** every derived view/OCR/lines result is
   deterministic for identical input+recipe (cache hit returns the same artifact hash);
   original frames are never modified; OCR text/numbers and image-quality metrics are never
   used as geometry/lengths/moves/facts without user confirmation; every view/overlay keeps
   its derivation chain into audit and cloud disclosure; retries per critique never exceed
   the cap (1 question, 2 sensor retries), each retry is a new pending proposal and accepted
   geometry is never overwritten; `report_gap` writes only locally (no network call in tests)
   and is surfaced/deletable; every diagnosis cites evidence rows and a category and stops
   honestly when unresolved; no silent provider/model switch.
9. **Boundedness:** context, tool results, observation queue, transcript, frames, derived
   views, diagnostics and questions are all bounded with explicit truncation markers; a
   burst of N observation batches during one slow turn coalesces into one follow-up turn
   (N>1 reported).
10. **Prompt injection:** transcripts/frames/plan text containing instruction-like content
    cannot widen tools, permissions, layers or auto-accept; a policy change is refused
    `PermissionDenied`.
11. **Undo:** `host.undo` restores the pre-image only when the current hash matches; stale
    undo refuses typed and writes nothing.
12. **Provider degradation:** a provider without tools/vision/streaming fails honestly with
    typed capability errors; mock-provider scenarios cover every taxonomy row offline.

## 11. Alternatives considered

- **Bridge-owned turns (extend `bridge.rs`).** Rejected as owner: no access to the UI working
  copy, serial single-turn queue, no sensor pipeline; keep bridge as transport.
- **Auto-commit all creates under follow-me.** Rejected for v1: writes `confirmed` entities,
  conflicts with `PROPOSED`-until-accepted, and no kernel undo exists; only explicit
  delegated standing consent later.
- **VLM as the paper sensor.** Rejected (README non-negotiable): geometry/lengths must be
  deterministic; VLM only names and asks.
- **Send every frame to the model.** Rejected: cost, latency, privacy; deterministic
  observation batches + on-demand `look_at` only.
- **Let the model pick frames by timestamp / use the latest frame for "this".** Rejected:
  the latest frame is usually after the gesture; host-side deterministic deictic resolution
  with an explicit `FrameUnavailable` refusal is the only honest path.
- **VLM bounding box as the reference geometry.** Rejected: a VLM may describe an
  approximate region (labelled `ESTIMATE`) but the host maps it to sensed ids; all geometry
  and measurements stay with the sensor/kernel.
- **Let the VLM "zoom/OCR itself" on raw frames.** Rejected: no deterministic provenance,
  confidence, bounds or honest handwriting limits; the host exposes explicit sensor tools
  (`image.view`, `sensor.ocr`, `sensor.lines`) whose derived artifacts are audited.
- **Unbounded auto-retry on critique / cloud gap telemetry.** Rejected: retries are capped
  and become new proposals; gap reports stay in local `.scarpa-agent/` and are user-owned.
- **A separate "follow-me agent" spec/loop.** Rejected: duplicates policy, proposals,
  questions, memory; follow-me is a mode/event source on the one runtime.
- **Free-form model tool args for geometry.** Rejected for sensed work; reference-arg
  resolution keeps the kernel the only source of numbers.

## 12. Phasing and what must be measured

- **P0 (host core):** long-lived `AgentHost` in-app (or child), multi-turn transcript, SSE
  streaming, cancel, `ask_user` + facts, `propose_batch`, staleness/re-base, audit events,
  phone/relay state additions; UI proposal cards wired to real proposals; mock scenarios for
  every taxonomy row. Measure: turn latency p50/p95 on mock and one real provider, context
  bytes, no plan writes without accept.
- **P1 (general tools):** `plan.query`, `memory`, `capabilities`, reference-arg resolver,
  host undo pre-image; `frame.inspect` + `image.view` (crop/zoom/rectify/glare flatten) as
  the first visual sensor tools, `derived_id` support in `look_at`; `report_gap` local store
  + Diagnostics view; end-to-end "why/check/edit/refuse/critique" dialogues in the eval
  harness (`loop/eval`) with zero network.
- **P2 (deixis, vision, follow-me v1):** utterance timing + word anchors in the host, pinned
  frame buffer access, `frames.resolve` (anchors, window, deterministic ranking, contact
  sheet, sensed bindings, ambiguity questions, `FrameUnavailable`), `look_at` with consent,
  deterministic deictic fixtures (fake clock/drift/jitter + synthetic point/utterance
  scenarios), `diagnose` + bounded critique retry loop, `image.overlay`, `frame.compare`,
  `sensor.lines` alternatives, observation batches from `scarpa-sense image`, track
  table/dedup, follow state machine, calibration questions, indicator/heartbeat; property
  tests §10. Measure: anchor timing error vs fixture ground truth, top-1/top-2 frame hit
  rate inside the window, ask rate on ambiguous references, time from utterance end to
  resolved frame, critique→useful-retry rate and retry cost, plus follow-me
  latency/coalescing/duplicate/false-erase metrics.
- **P3 (later):** `sensor.ocr` (engine/licence decision first), standing consent + in-plan
  `PROPOSED` create, live camera overlay, sensor curve/text support, provider fallback/cost
  budgets, multi-session, real-phone sync error lab measurement.

## 13. Open questions for the principal

1. Should the agent runtime live **inside `scarpa-ui`** (single writer, same bytes as the
   working copy) or as a supervised `scarpa-agent host` process? I recommend inside the app
   with a library boundary; the process option is the fallback if gpui blocking is an issue.
2. Is **standing consent** for create-only follow-me proposals wanted (and acceptable as an
   explicitly delegated auto-confirm), or must every proposal keep a per-item accept even in
   follow mode? I recommend per-item in v1, standing consent opt-in later after an in-plan
   `PROPOSED` create command exists.
3. May we add the kernel/command pieces flagged in §9 (`state:"proposed"` create,
   `history.undo`, envelope `import-sensed`, entity provenance/sensed_id on create)? Follow-me
   v1 can ship without them, but general trust/undo and clean paper→plan provenance need them.
4. For uncalibrated paper: should the session be allowed to run as "unscaled sketch" (paper
   coordinates `PROPOSED`, all lengths `not claimed`), or refuse geometry until paper+scale
   is declared? I recommend allowing it with explicit labelling and blocking only dimensional
   requests.
5. Which provider(s) must the first real demo use for tools+streaming+vision, and is
   per-session cloud frame disclosure acceptable as the default consent model?
6. Deictic defaults that need a decision/measurement: pre/post-roll around the anchor (I
   propose starting at 400/900 ms), alignment tolerance target (one frame period), whether
   ASR word timings exist for the chosen engine or a deterministic fallback alignment is
   required, acceptable retention for "look at this here" (the frame buffer window), and
   whether an approximate VLM region box is allowed as an `ESTIMATE` hint (host maps it to
   sensed ids; it is never geometry).
7. Visual-sensor scope: which local OCR engine (AGPL-compatible model/data licence, size,
   Windows/macOS/Linux availability) and which line/vectorisation additions beyond
   `scarpa-sense image`; confirm the retry cap (1 question + 2 sensor retries per critique);
   retention for derived views and whether users should be able to export/attach gap reports
   (still local-only, explicit user action).
