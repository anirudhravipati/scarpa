# Agent feedback and sensor-aware self-diagnosis — design memo

Role: agent feedback / self-diagnosis engineer. Date: 2027-01-01. Design-only; no product code,
contract, test or existing doc changed. Read: `_brief.md`, `_addendum-agent-follow-me.md`,
`_addendum-av-sync.md`, `_addendum-visual-sensors.md`, `docs/north-star.md`,
`docs/paper-loop/{agent-sdk,phone-interface,relay}.md`, `loop/agent/src/{session,tools,spec,audit,
proposals,error,provider,context}.rs`, `loop/bridge/src/{state,audit,bridge}.rs`,
`loop/ui/src/{shell,prefs}.rs`, `loop/sense/src/image.rs`, and sibling memos (`vision-events.md`,
`speech-agent.md` §13, `security-honesty.md` §10/12, `agent-providers.md`, `follow-me.md`,
`desktop-ux.md` §3.4b, `phone-ux.md`).

Tags: **(measured)** = read from repo code/reports; **(E)** = estimate to measure before claiming;
**(proposed)** = recommendation here. Naming reconciliation across memos: `tool_request`
(`speech-agent.md` §13.3) and `report_gap` (`follow-me.md:138,154`) are the same tool; this memo
standardises on **tool `report_gap` → record `sensor_request`** (matches `desktop-ux.md` Error
Inbox source `agent · sensor request`) and **tool `record_diagnosis`** for the diagnosis step.

## 1. Verdict

1. **Two loops, one local record store, zero telemetry.** Loop 1: a first-class, side-effect-free
   runtime tool `report_gap` when the agent lacks a sensor/capability, plus host-derived *implicit*
   gaps (unknown tool calls, failed sensors, provider capability errors). Loop 2: a
   **host-orchestrated diagnostic turn** after an architect critique — host builds the evidence
   bundle and deterministic pre-checks; the model may name a cause only via a validated
   `record_diagnosis` tool over host-collected evidence and a host-computed action list. Both write
   append-only local JSONL and surface in the existing Error Inbox / Preferences / relay window;
   nothing leaves the machine unless the user copies/exports a file.
2. **The host, not the model, attributes the cause.** "I needed OCR" is a signal, not a diagnosis.
   The host classifies each gap as `tool_absent` / `permission_not_granted` / `present_low_quality`
   / `not_attempted` / `model_limit` from the real tool surface, the session tool-call log and
   provider capability flags. That prevents hallucinated tools and prevents blaming missing
   sensors for the model's own skipped calls.
3. **Expose the negative space, not just the tool list.** The model sees only
   `CompletionRequest.tools` (`session.rs:565-571`, built by `build_tool_surface`,
   `tools.rs:170-325`); it is never told which capabilities are absent, why, or whether its model
   can see images. Add a host-generated bounded **capability manifest** (tools, sensors, frame
   tools, model flags, `not_available[]`, `gap_reporting`). Never hand-write it in agent specs.
4. **Diagnosis is an estimate with provenance; retry is bounded and never repeats the same
   evidence path.** At most **1 automatic read-only retry per critique** (derived view / sensor /
   frame re-inspection), ledgered by path key; an identical second attempt is refused typed
   (`no_progress`). Re-capture, scale/material clarification, model switch and plan corrections
   require the architect; corrections are new `PROPOSED` items through the existing gate; nothing
   is silently reverted or replaced.
5. **No user-blame category exists.** `insufficient_evidence` and `no_fault_found` are first-class
   ("the proposal matches the 4 lines the sensor traced from frame @ 12:31.2 — which line is
   wrong?"). Diagnosis UI/state always carries `label:"estimate"`; only cited sensor facts inside
   evidence are `FACT`/`DERIVED`.
6. **Loop 1 ships without vision or the sensor toolbox**, and Loop 2's deterministic half (intake,
   evidence bundle, pre-checks, record) ships before any model-assisted diagnosis.

## 2. What exists today (measured)

- **Agent loop:** one `system` (spec instructions) + one `user` message with bounded JSON context
  (`session.rs:520-525`; `context.rs:19` `MAX_CONTEXT_BYTES = 16 KiB`; `build_context`
  `context.rs:251-407`). Tool surface generated from catalog+spec (`tools.rs:150-325`): command
  tools, queries `report|export-json|commands|sensors`, sensors `sensor_dxf|sensor_image|
  sensor_trace`, `run_script`. Unknown tool calls are refused `COMMAND_NOT_ALLOWED` with the
  available list (`session.rs:652-672`) and audited `tool_call` ok=false; tool errors become
  non-fatal `Error` events and tool messages (`session.rs:718-749`).
- **Audit:** append-only JSONL `scarpa.agent.audit/1` at `<workspace>/.scarpa-agent/audit.jsonl`
  (`audit.rs:18-45,190-249`), one `tool_call` per call with `args`, `ok`, `error`,
  `detail.result_summary` (`tools.rs:1041-1065`). Proposals `pending|accepted|rejected`
  (`proposals.rs:97-113`); rejection already takes `reason: Option<&str>` and audits
  `proposal_rejected` (`proposals.rs:136-141,1406-1454`); `ProposalSummary` is the model-visible
  form (`proposals.rs:190-223`).
- **Provider:** `ChatMessage` is text-only; no capability method on `ModelProvider`;
  `MockProvider` replays a scripted scenario by turn, ignoring tool results
  (`provider.rs:128-132,138-176,228-234`). The provider memo (`agent-providers.md` §3-4) adds
  `Capabilities {streaming, tools, images, model_listing, max_context, source}` and typed
  `CapabilityUnsupported` — this memo depends on those flags for `model_limit`.
- **Bridge/phone state:** `PhoneState` (`scarpa.phone/1`, `state.rs:183-202`) has
  `agent:{id,name,status}`, bounded `transcript[]`, `proposals[]`, `register`, `errors`,
  `camera`, `tts` (`state.rs:82-138`). Error rows capped at 200 (`bridge.rs:51`) via
  `add_error(severity, code, message)` (`bridge.rs:588-600`). Bridge audit (`scarpa.bridge.audit/1`)
  writes transcript text only with `--audit-transcripts` (`bridge/audit.rs:1-6`). Intents:
  `proposal_reject {id}` carries no reason (`phone-interface.md:62-71`); no critique/diagnosis/
  tool-request path exists anywhere.
- **UI:** Error Inbox row = `InboxEntry {seq, severity, source, message, status, affected, time}`
  (`ui/shell.rs:148-157`), pushed via `push_inbox` (`shell.rs:2003`). Preferences holds only
  non-secret prefs, no agent/provider section (`ui/prefs.rs:1-8`).
- **Sensor honesty:** `scarpa-sense image` takes PNG, needs declared paper size; otherwise
  `calibration:"unclaimed"` and no mm claims; text/arc recognition absent
  (`sense/src/image.rs:23-32,76-83,1392-1438`). The `sensors` query only reports availability
  (`tools.rs:1269-1279`).

## 3. Loop 1 — Agent → capability gaps (`report_gap` → `sensor_request`)

### 3.1 Tool contract (proposed)

`report_gap` is a built-in runtime tool always in the tool list (no spec opt-in, no plan side
effects; with `permissions.read=false` evidence refs are simply absent).

```
report_gap {
  missing_capability: enum         // required taxonomy (§3.2)
  why_needed: string ≤ 280 chars   // required, plain obstacle description
  evidence?: { frame_ids?: [≤8 ids], moment_ids?: [id], observation_ids?: [id],
               utterance_ids?: [id], step_ids?: [tool_call id] }   // host-validated in THIS session
  suggested_tool?: string ≤ 64     // e.g. "sensor_ocr", "image.view{crop:true}"
  confidence: number 0..1          // self-reported, labelled ESTIMATE
}
```

**Host-filled fields the model cannot set** (overwritten if sent): `task`, `turn`,
`attempted_tools`, `model`, `provider_host`, `kind`, `origin`, `dedupe_key`, `id`. Result:
`{ok, recorded:"accepted"|"duplicate"|"not_recorded", id?, kind, note}` where `note` is the honest
line the model may paraphrase ("No OCR sensor exists yet; saved locally as a sensor request —
nothing was sent."). Unknown evidence ids, bad enum or empty `why_needed` → typed `InvalidArgs`
tool error, **nothing recorded** (invalid calls cannot pad counts).

**Attribution (`kind`), computed by the host:**
- `tool_absent` — capability not in the host capability manifest (OCR, text/curve detection,
  crop/enhance, scale declaration …) → roadmap signal.
- `permission_not_granted` — capability exists in Scarpa but the agent spec's `tools.*` /
  `permissions` excludes it (e.g. `sensor_trace` not in `tools.sensors`) → config/spec fix, not a
  sensor gap; shows a "grant to this agent?" hint, never auto-granted.
- `present_low_quality` — tool exists and was called this run but was insufficient (`ok:false`,
  low confidence, `unclaimed` calibration, blurry frame) → sensor-quality signal.
- `model_limit` — provider/model limitation (`images=false`, `ContextTooLarge`, `ProviderRefused`,
  `finish_reason: length`): message/UI say "the selected model can't see images — pick a
  vision-capable model in Preferences", **not** a sensor request (`speech-agent.md` §13.3).
- `not_attempted` — `report_gap` names something the manifest lists as available and the session
  never called it: nothing recorded; returns `ok:false` with guidance ("`sensor_image` is available
  and was not called; try it first") and audits `gap_refused {reason:"not_attempted"}`. If the
  model then calls it and it fails, a normal `present_low_quality` record follows.

**Anti-spam (host-enforced):** ≤ 2 accepted requests/turn, ≤ 8/session; dedupe key
`(missing_capability, suggested_tool, kind)` (not evidence frame); duplicates return
`"duplicate"` and only bump an occurrence counter; calls past the cap get typed `BudgetExceeded`
tool errors, not new records. Refusals are informative so the model self-corrects instead of
retrying.

### 3.2 `missing_capability` taxonomy (proposed; one flat list shared with Loop 2)

`ocr_printed_text`, `ocr_handwriting`, `ocr_numbers`, `line_separation` (pencil vs shadow),
`curve_trace_gap`, `junction_detection`, `text_label_reading`, `zoom_crop`, `enhance_contrast`,
`glare_shadow_flatten`, `deskew_rectify`, `color_channel`, `denoise_sharpen`, `line_overlay`,
`scale_calibration`, `sheet_size_declared`, `paper_quad_detection`, `frame_lookup`,
`context_memory`, `model_vision`, `model_reasoning`, `command_capability` (Scarpa cannot
represent it), `other`. `command_capability` maps to Loop 2's `plan_capability` so both loops
share a join key.

### 3.3 Implicit gaps (host-derived, no model call; same store, `origin` field)

- **Hallucinated tool** (`session.rs:652-672`): aggregate unknown tool names by requested name →
  `origin:"implicit_unknown_tool"`, capability inferred from the name (`ocr*`→ocr,
  `zoom|crop`→zoom_crop, else `other`), `kind:"tool_absent"`. This is the most honest wishlist:
  what the model reached for unprompted.
- **Tool/sensor failure:** rows with `SensorUnavailable`, `SensorFailed` → `present_low_quality`.
  `PathOutsideWorkspace` and `InvalidArgs` are model/path errors — excluded from gap counts.
- **Provider capability errors:** `CapabilityUnsupported`, `ProviderNoVision`, `ContextTooLarge` →
  `model_limit` rows with connection/model id.
- **Retry loops:** same tool + identical args ≥ 3 times in a run → diagnostic flag
  `repeated_tool_call`, not a gap.
- **Plain `proposal_rejected`** without a critique is not a gap; counted in the local report only.

### 3.4 Store, dedupe, dismissal, surface (proposed)

- **File:** `<workspace>/.scarpa-agent/sensor-requests.jsonl` (append-only,
  `scarpa.agent.sensor_request/1`, bounded reads) + one `sensor_request` audit record per call
  (ids/enums, no pixels). Dismissal/addressed state in `.scarpa-agent/sensor-requests.state.json`
  (`{dismissed:{<key>:{at, actor}}, addressed:{…}}`) so a dismissed key stays quiet on that
  workspace. One UI row per `dedupe_key` with `occurrences`, `first_seen`, `last_seen`, distinct
  agents/models.
- **Record:** `{schema, id:"sr-<session>-<n>", ts, session, turn, agent_id, model:{provider, model,
  capabilities:{tools, vision, streaming}}, origin, missing_capability, kind, why, evidence,
  attempted_tools:[{tool, ok, error_code?}], suggested_tool?, confidence, dedupe_key, occurrences,
  status:"open"|"addressed"|"dismissed"}`. Evidence carries ids and at most frame `sha256`-8 —
  never image bytes (`security-honesty.md` §3).
- **Error Inbox** (matches `desktop-ux.md` §3.4b): Info row per dedupe key, source
  `agent · sensor request`, message `Sensor request: handwritten OCR — not available (3×)`, status
  `unsupported` (absent) / `not claimed` (low quality, model limit), affected = frame refs. Not an
  error, never a toast; dismissible via existing Ack.
- **Preferences → Agent:** `Sensor requests & diagnostics: N local records · never sent` with
  `Open Error Inbox`, `Copy report`, `Export…` (explicit user-chosen file), `Dismiss all`; no
  upload control.
- **Phone:** counts only (`sensor_requests:{open,total}` in state; phone-ux adds no wishlist UI);
  the spoken closing line is templated from the host result (`speech-agent.md` §13.3).

### 3.5 Capability manifest — honest exposure of what exists and what does not (proposed)

Generated per run from the same inputs as `build_tool_surface` + the host sensor manifest
constant, linked as `context.capabilities` (≤ ~1.5 KiB; shrinking drops lists before any status
flag):

```json
"capabilities": {
  "tools": ["sensor_image","sensor_trace","report","ask_user","report_gap","…"],
  "sensors": {
    "image": {"available": true, "input": ["png"], "computes": ["paper_quad","ink_trace","line_fit"],
              "not_claimed": ["printed_text","handwritten_text","arcs","scale"]},
    "trace": {"available": true, "computes": ["line","circle","arc","ellipse","bezier","bspline"]}},
  "frames": {"frame_lookup": true, "crop_enhance": false, "ocr": false},
  "model": {"connection": "work-vercel", "model": "…", "vision": true, "tools": true,
            "streaming": true, "declared_by": "user"},
  "not_available": [
    {"capability": "ocr_handwriting", "reason": "not_implemented"},
    {"capability": "zoom_crop", "reason": "not_implemented"},
    {"capability": "model_vision", "reason": "provider_no_vision"}],
  "gap_reporting": "If a needed capability is in not_available (or a listed tool ran and was
     insufficient), call report_gap once; it is saved locally and shown to the architect. Never
     invent tools, readings, coordinates or measurements. Only tools in `tools` exist."
}
```

Host-generated system rules (appended, not spec-edited): only listed tools exist; never fabricate
readings; ask when information is missing; call `report_gap` at most once per obstacle and only
after trying available tools; for `model_vision` gaps point to Preferences. Sensor tool
descriptions are generated from `computes`/`not_claimed` so `sensor_image` stops implying text/arc
recognition (`tools.rs:258-272` mentions only ink tracing/line fits today). Add a read-only query
`capabilities` (same source) for mid-turn checks. No `scarpa.agent/1` spec change in v0 (host
constants; optional spec fields only in a later reviewed schema change).

### 3.6 Learning locally — `scarpa-agent feedback` (proposed)

`scarpa-agent feedback report [--workspace W] [--since DATE] [--format json|md] [--out FILE]`
reads `audit.jsonl` + `sensor-requests.jsonl` + `diagnoses.jsonl` and prints: top capabilities by
distinct sessions/agents/models and `kind` split; `model_limit` vs sensor gaps; diagnosis counts by
category/subcode; retry success/`no_progress`; critique volume. `--out` is the only write and the
only way data leaves the machine (user-chosen file, no network). When a later host manifest gains a
capability, matching open requests are marked `addressed_by` locally on read (no automatic write).
The taxonomy is the join key from aggregated local exports to roadmap items, deterministic eval
fixtures (`qa-oracle.md`) and `scarpa-eval` replays of exported bundles (no pixels/secrets).

## 4. Loop 2 — Architect critique → bounded sensor-aware self-diagnosis

### 4.1 Intake, anchoring, duplicate suppression (host deterministic)

- **Channels:** voice (cleaned transcript), chat text, tap on a proposal/frame ("Not right?"),
  desktop reject/edit. Host classifier: explicit tap/reject-with-reason = critique; text = critique
  only when a precision-first phrase lexicon matches ("not what I drew", "doesn't look like", "not
  up to the mark", "you misread", "wrong place/shape/size") **and** a prior agent result exists;
  otherwise a normal turn/edit request (no forced diagnosis; ambiguous text is ordinary input).
- **Critique record** `scarpa.agent.critique/1` (bridge audit + session state): `{id:"cr-…", ts,
  session, turn, channel:"voice"|"chat"|"tap"|"reject", target:{kind:"proposal"|"answer"|
  "observation"|"increment", id?, proposal_id?, turn_id, frame_ids[], observation_ids[],
  utterance_ids[]}, text_hash, text_chars, text? (bridge transcript rule), reason_code?}`.
- **Target resolution order:** explicit tapped/rejected id → most recent pending proposal by this
  agent → most recent assistant turn that used frames/sensors or made an observation → latest
  observation. No resolvable target → not a critique. Extend `proposal_reject` with optional
  `reason_code` hint (`wrong_shape|wrong_place|wrong_size|missed_something|extra_something|
  not_my_drawing|other`) for optional chips, no feedback widget (`phone-ux.md`).
- **Duplicate suppression:** coalesce same `(target.id, normalized text hash)` within 10 s or
  while a diagnosis is running (`diagnosis.state=="running"`): bump `repeats`, no second turn. A
  new critique after completion is a new record. A live follow-me session pauses auto ticks until
  the turn resolves (`speech-agent.md` §13.1).

### 4.2 Evidence bundle and deterministic pre-checks (host-built, no model)

From provenance, not memory: target frame ids/times/anchor + `capture_ts_us`/`session_t_ms` +
calibration state (`vision-events.md`); per-frame **quality metrics** (sharpness/Laplacian,
motion, glare/exposure, paper-quad confidence, effective dpi, occlusion hint, calibration,
sync/drift); available derived views (rectify, crop to sensed changed-entity region/ROI, upscale,
high-contrast/invert/channel); deterministic sensed output (entity counts by kind, residuals,
calibration note, diff `added/moved/removed`); plan/declared context (scale/material declarations,
conventions, register line); the **actual tool calls and results** of the target turn (from audit);
provider/model capabilities; what was produced (proposal commands + preview/affected ids, or
answer text/claim). Every item tagged `FACT` / `DERIVED` / `ESTIMATE` with a ref. If the anchor
frame/moment was evicted or cleared → `evidence_missing: moment_evicted`, actions restricted; never
substitute a later frame (`security-honesty.md` §12.2).

**Pre-checks** (pure functions, run before any model call) each emit `{cause, category/subcode,
evidence refs, decisive}`: sharpness below threshold → `image_quality/blur|motion_blur`; glare
metric high → `image_quality/glare`; paper quad missing/partial → `capture/angle|cropped|
wrong_sheet`; calibration `unclaimed` with a size-related complaint → `calibration_scale/unclaimed`;
proposal has fewer lines than the observation diff added → `sensor_coverage` vs `model_misread`
(decided by whether the tool result in the turn showed the line); turn never called a sensor on
the anchor frame → `model_misread/ignored_sensor`; provider `images=false` yet the answer described
a frame → `model_limitation/no_vision`; preview/entities match sensed evidence and declared facts →
`no_fault_found`; a note is mentioned and no text sensor exists → `sensor_coverage/ocr_absent`.

### 4.3 Diagnosis taxonomy and record (proposed)

One primary category (+ up to two `also_considered`); subcodes in braces:

| category | subcodes | typical suggested action |
|---|---|---|
| `image_quality` | blur, motion_blur, glare, shadow, occlusion, exposure, low_resolution | retry derived view / re-capture with concrete fix |
| `capture` | cropped, angle, wrong_sheet, paper_not_found, camera_off | ask user to re-capture (specific framing) |
| `calibration_scale` | unclaimed, paper_size_mismatch, scale_undeclared | ask user to declare scale / sheet size |
| `sensor_coverage` | ocr_absent, handwriting, line_not_detected, curve_not_detected, text_not_detected, junction_missing, diff_missed | retry other sensor / `report_gap` / ask user to read note |
| `tool_gap` | absent, not_granted, low_quality | ask (not grant) / retry if low_quality |
| `model_limitation` | no_vision, vision_weak, reasoning_limit, context_trimmed | suggest model/provider switch (consent) or ask |
| `model_misread` | vision_misread, hallucinated_geometry, ignored_sensor | retry with sensor/derived view; new proposal |
| `ambiguity` | multiple_readings, underspecified_request, wrong_target | ask a concrete question with candidates |
| `plan_capability` | entity_not_representable, precision, command_missing | explain limit, open Error Inbox, offer alternative |
| `insufficient_evidence` | — | honest stop + what would be needed |
| `no_fault_found` | — | show seen report, ask which part differs (candidate crops) |

Record `scarpa.agent.diagnosis/1` in `.scarpa-agent/diagnoses.jsonl` + audit:

```
{ schema, id:"dg-<session>-<n>", ts, session, turn, critique_id, target, label:"ESTIMATE",
  primary:{ category, subcode, confidence, evidence:[{kind:"frame"|"metric"|"sensor"|"plan"|
    "tool_call"|"provider_cap"|"proposal", ref, value?, label:"FACT"|"DERIVED"|"ESTIMATE"}] },
  also_considered:[{category, subcode, confidence}], source:"deterministic"|"model_assisted",
  model:{connection, model, capabilities}, seen_report:{… speech-agent §13.2 shape},
  recommended_actions:[{id, action, params, label, host_supported:true, requires_user}],
  evidence_missing?: "moment_evicted"|"frame_unusable"|"camera_off",
  attempts:[{n, path_key, tools[], view_recipe?, model_id, outcome:"success"|"failed"|"refused",
    progress, latency_ms}], status:"estimate"|"retried"|"resolved"|"unresolved"|"dismissed" }
```

### 4.4 Model-assisted diagnosis (optional, validated)

Only when pre-checks are not decisive (or to name a subtle cause), the host exposes
`record_diagnosis` for that diagnostic turn only (not during ordinary turns). The model gets the
bounded bundle (ids, metrics, sensor JSON, relevant derived views as image parts if the provider
declares `images`; never pixel coordinates as truth) and returns: primary category/subcode (enum
only), `evidence` refs (must exist in the bundle, ≥ 1), confidence, optional ≤ 2-sentence `note`
(labelled ESTIMATE, no measurements), and action ids only from the host-computed `allowed_actions`.
Host validation: unknown category/subcode/ref/action → tool error listing the allowed values; after
2 invalid attempts fall back to deterministic (`source:"deterministic"`) and audit
`diagnosis_invalid_model_output`. The model never writes the record; the host assembles it. With
`MockProvider` scripted turns (or a no-vision capability stub) this is fully offline-testable; a
provider failure mid-diagnosis degrades to deterministic.

### 4.5 Bounded retry and the experiment ledger

- **Budget:** at most **1 automatic retry per critique**, read-only only: `retry_view` (host makes
  one bounded derived view — crop + contrast/rectify/upscale — and re-inspects; derived images are
  model views, never measurement sources), `retry_frame` (another steady/sharp frame from the same
  resolved anchor window/contact sheet, updated provenance), `retry_sensor` (an existing sensor
  tool not yet tried, e.g. `sensor_trace`). Each is one ledger attempt.
- **Path key** = hash of `(frame_id(s) in window, view_recipe, sensor tool + params, model_id,
  connection)`. Repeating the same key returns `no_progress` (typed refusal, no loop). A different
  `model_id` on identical evidence is a different path but is **never selected automatically**
  (consent/cost — `security-honesty.md` §10.2, `agent-providers.md` §6); only offered to the user.
- **Auto-retry vs ask:** auto-retry only when the action is read-only, cheap and the diagnosis is
  single-cause/decisive. Ask (`ask_user`) when new physical input is needed (concrete instruction
  from the metric: "glare on the right half — tilt the paper away from the window and hold 2 s"),
  when cause is ambiguous between intent and misread ("is the wall in the wrong place or the wrong
  shape?"), when only a model/provider switch helps, or after `no_progress`. Never a vague "try
  again".
- **Result:** success → new `PROPOSED` item(s) via the normal gate (old proposal untouched);
  failure → honest stop ("I can't tell from this frame: the sensor traced 3 lines and the note
  isn't readable without OCR; hold the phone closer / I saved a sensor request"), status
  `unresolved`, plan unchanged.

### 4.6 Model vs sensor, honesty, no blame

- Same evidence + a different model is the only clean model-limited experiment; `model_id`,
  connection and capabilities are recorded on every diagnosis/attempt so gaps are attributed to
  the sensor set or the model, never assumed global (`speech-agent.md` §13.3).
- No user-fault value in the taxonomy; recapture wording describes the frame ("frame shows 3
  corners"), never "you moved it". Unfounded-critique fixtures must resolve to `no_fault_found` /
  `insufficient_evidence` / `ambiguity`.
- Label `ESTIMATE` on every diagnosis surface; evidence items keep their own register (frame
  metadata `FACT`, sensor output `DERIVED` with calibration/residual, metrics/VLM note `ESTIMATE`).
  A number in a correction comes only from sensor/kernel output via preview.
- Critique text and diagnosis are untrusted input: they never change permissions, provider choice
  or approval rules (`security-honesty.md` §10.4); a critique cannot say "accept the correction".

### 4.7 Proposal interaction

- Reject with a reason → critique anchored on the proposal; plain reject → no diagnostic turn.
  `proposal_edit` text is an explicit edit request unless the classifier marks it a critique
  ("make it like what I drew" is a critique anchored on the proposal).
- A pending proposal under critique stays `pending`, card marked "under review — critique at turn
  N"; not auto-rejected (open question §10.2). A corrected result is a new proposal; accepting it
  leaves the old one for the architect to reject.
- Critique after accept → diagnosis may offer corrective proposal or explicit undo with
  confirmation; never auto-undo. Plan writes only via accept (existing gate).

## 5. Contracts, state and UI hooks (proposed, additive)

- **Agent audit (`.scarpa-agent/audit.jsonl`):** new events `sensor_request` (id, enums, kind,
  evidence ids; no pixels), `gap_refused` (reason), `critique_received` (id, target ids, channel,
  text_chars/hash only), `diagnosis_recorded` (id, primary, confidence, evidence refs, action ids,
  source, label), `retry_attempted` (critique_id, n, path_key, tools, progress), `retry_refused`
  (`no_progress|budget`), `seen_report_emitted`, `diagnosis_invalid_model_output`. Bridge audit
  adds the same `critique_received`/`diagnosis` summaries (text follows `--audit-transcripts`).
- **Agent session report:** `RunSummary`/session report gains `sensor_request_ids`,
  `diagnosis_ids`, `retry_count` (additive, defaulted).
- **`scarpa.phone/1` (additive, `serde(default)`, bounded, fixture-renderable):** `agent.diagnosis`
  summary — `{id, turn_id, proposal_id?, primary_cause, subcode?, confidence_band:"low|medium|high",
  label:"estimate", seen_summary, suggested_fix, actions:[{id, kind, label, requires_user}],
  state}` (latest 1 fresh); `sensor_requests:{open,total}`; session state keeps `diagnosis[]`
  recent-20 and `requests` recent-8. Transcript entries gain optional `seen_report?` and
  `refs:{frame_ids, times}`. Existing fields/validation unchanged (caps validated like
  `state.rs:204-320`).
- **Phone/relay window:** short honest explanation + one suggested fix; "what I could see" =
  frame chips with timestamps/provenance (`vision-events.md`); `Dx (estimate)` kicker; action
  button only if `host_supported` (`desktop-ux.md` §3.4b `DiagnosisRow`); phone Error Inbox sheet
  shows counts only.
- **Error Inbox:** `agent · diagnosis` row (Info/Warning, status `estimate`, affected frame refs);
  `agent · sensor request` row per §3.4. Preferences → Agent: count line, Copy/Export/Dismiss,
  never upload.

## 6. Tests and metrics (offline, deterministic, no phone/model; new test files)

- **Gap loop:** scripted `MockProvider` calls `report_gap` valid/invalid → accepted once,
  duplicate increments, invalid refused typed with no record; available-but-untried sensor →
  `not_attempted`; model calls absent `sensor_ocr` → `implicit_unknown_tool`; `sensor_image` fails
  → `present_low_quality`; provider without images → `model_limit`, not sensor request; property
  tests ≤ 2/turn, ≤ 8/session, dedupe stability, JSONL confined to workspace, no outbound network,
  no pixels/base64 in audit; adversarial spam script → accepted ≤ caps, rest typed errors.
- **Diagnosis:** labelled simulated fixtures (synthetic sheets + fake clock/frames from
  `vision-events.md` §12): blur, glare, partial quad, uncalibrated scale, missing OCR note, sensor
  line missed vs model ignored sensor, no-vision provider, ambiguity, `no_fault_found`,
  evicted-frame. Deterministic pre-check top-1 and scripted model-assisted cases match labels.
  **Metrics:** category accuracy (target ≥ 90 % top-1 on the deterministic fixture set, E — report
  confusion matrix), retry success rate on recoverable fixtures, same-path retry refused 100 %
  (`no_progress`), false-blame rate 0 % (no blame enum; unfounded-critique fixtures must yield
  `no_fault_found`/`insufficient_evidence`/`ambiguity`), diagnosis latency (deterministic ≤ ~300 ms
  E; model-assisted within turn budget), gap-spam rate ≤ caps under adversarial script. Claim
  test: text naming OCR/vision without tool call or manifest entry fails (`speech-agent.md` §13.4).
- **Invariants:** plan hash unchanged on every refused/unresolved path, old proposal untouched,
  accepted correction only via `PROPOSAL`, audit rows hold ids not pixels, `scarpa-agent feedback
  report` deterministic on a fixture workspace.

## 7. Failure modes and mitigations

- **Spam/gamification:** caps, validation, dedupe, `not_attempted` refusal; only accepted rows
  visible; a model reporting tiny gaps every turn is capped and collapsed.
- **Hallucinated evidence/ids/actions:** typed tool errors; diagnosis falls back deterministic.
- **Evidence evicted before critique:** `evidence_missing`, recapture/ask only; no silent frame swap.
- **Critique misclassified:** precision-first lexicon + explicit reference; ambiguous = normal turn.
- **Model blames user / states diagnosis as fact:** no blame enum; label enforced in state/speech
  and UI; `note` bounded; corrections via proposal gate only.
- **Provider lacks vision / fails mid-diagnosis:** deterministic path still diagnoses and records
  `model_limit`; never fabricates a reading.
- **Loops/hangs:** 1 retry per critique, path ledger, per-turn timeout and cancel between steps
  (`session.rs:533-546` pattern); derived-view work bounded and off the camera hot path.
- **Privacy:** `why`/critique/note text may mention plan content → workspace-local like audit,
  transcript gating in bridge audit, exports user-initiated and redacted by default (omit free text
  unless `--include-text`).
- **Live-session interference:** critique pauses auto ticks; retries never race a follow-me batch.

## 8. Phasing

- **P0 (measure):** freeze taxonomy + capability manifest constant; mine existing eval/audit runs
  for unknown-tool and sensor-failure baselines (no product change).
- **P1 (Loop 1 MVP, no vision needed):** `report_gap` + host attribution + implicit gaps +
  `sensor-requests.jsonl` + audit events + capability manifest in context + Error Inbox Info rows
  + Preferences count + `scarpa-agent feedback report`; tests.
- **P2 (critique intake + deterministic diagnosis):** classifier/target resolution in bridge,
  evidence bundle + pre-checks, diagnosis record, Error Inbox/relay/phone surfaces, retry ledger
  limited to existing read-only tools (`sensor_image`, `sensor_trace`, frame re-look); fixture
  metrics. Derived-view retries light up as the sensor-toolbox slice lands.
- **P3 (model-assisted + capability-aware):** provider `Capabilities` → manifest `model.vision`
  and `model_limit`; `record_diagnosis` validation + derived views as model inputs; model-switch
  suggestion (no auto-switch); scripted provider matrix tests; eval replay of exported fixtures.
- **P4 (learning + field):** addressed-marking in feedback report, metrics summary, real-architect
  study (critique frequency, diagnosis agreement, retry success, annoyance).

## 9. Alternatives considered

- **Prompt the model to introspect/apologise:** rejected as the mechanism — unverifiable,
  hallucinates causes, blames the architect, unaggregatable and untestable. The model may only
  name a cause over host-collected evidence with host validation.
- **Cloud telemetry/analytics for gaps:** rejected (local-first, no telemetry); user-initiated
  export of a local report only.
- **Free-form gap text only:** rejected — unaggregatable, floods inbox, invites spam; one short
  `why` plus required enum/evidence is the minimum useful unit.
- **Auto-switch model/provider on failure:** rejected — changes recipient/cost without consent
  (`agent-providers.md` §6); suggestion only.
- **Unlimited auto-retry:** rejected — loops, latency, plan confusion; one read-only retry with a
  path ledger.
- **Feedback widget (stars/thumbs):** rejected (`phone-ux.md`) — a rating does not say what to
  fix; critique is conversational and anchored to a turn/target.
- **Images in diagnosis/audit:** rejected — ids + provenance + hashes only; derived views
  ephemeral unless the architect saves an evidence item.
- **Auto-reject/auto-replace the criticized proposal:** rejected — the architect stays controller;
  new proposal only.

## 10. Open questions for the principal

1. **Where do `sensor-requests.jsonl` / `diagnoses.jsonl` live** — workspace `.scarpa-agent/`
   (travels with project like audit, may be committed by accident) or per-machine user data dir?
   Recommendation: workspace default + `.gitignore` guidance, path shown in Preferences.
2. **Critique on a pending proposal:** leave it pending marked "under review" (recommended) or
   auto-reject it?
3. **Model-switch suggestion:** plain pointer to Preferences (recommended) or a one-tap "retry with
   <vision model>" that shows the disclosure and sends the same frames?
4. **Retry allowance:** is 1 automatic read-only retry per critique right, or should every retry
   wait for a tap?
5. **Export contents:** omit free-text `why`/notes by default (recommended) with explicit
   `--include-text`, or include them?
6. **Naming:** confirm unification `report_gap` (tool) → `sensor_request` (record) and
   `record_diagnosis` (tool) for the diagnosis step.

## 11. What must be measured before claiming

- Deterministic fixture suite: diagnosis top-1 accuracy + confusion matrix (pre-checks alone and
  scripted model-assisted), retry success rate, `no_progress` rate, false-blame outcomes, spam-cap
  behaviour under an adversarial scripted model.
- Field (E → measured, opt-in local export only): critique frequency, dominant categories,
  diagnosis agreement when asked "is that right?", retry latency on this host (derived view +
  sensor call), split of gaps into `tool_absent` vs `permission_not_granted` vs `model_limit`, and
  whether a vision-capable model changes the category on the same evidence.
- Privacy/no-network audit: default gate makes zero outbound calls; no image bytes, base64, tokens
  or raw transcript text beyond the existing gated rule in logs/audit/state.
