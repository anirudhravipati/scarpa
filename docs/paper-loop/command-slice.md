# Command slice — typed envelope (`scarpa.command/1`) and core drawing commands

Status: next slice after v0 (plan schema stays **8**; no file-format change needed: all new
commands use the existing layer/entity records). Implements the first half of
`agent-command-parity.md`: every operation is a registered command with typed args; the CLI,
scripts and the agent call the same registry; preview has zero side effects.

## Command envelope — `scarpa.command/1`

```json
{
  "schema": "scarpa.command/1",
  "actor": { "kind": "human|agent|script", "id": "architect" },
  "mode": "preview|commit",
  "name": "drawing.line.create",
  "version": 1,
  "args": { "layer": "walls", "a_um": [0, 0], "b_um": [5000, 0] },
  "base_sha256": "optional hex sha256 of the input .scarpa bytes"
}
```

- Unknown keys refused; `schema` must equal `scarpa.command/1`; `name` must be in the catalog;
  `version` must match the catalog version; `actor.kind` one of human|agent|script and
  `actor.id` a valid token; `mode` preview or commit; `args` validated by the command.
- `base_sha256`: when present it must equal the SHA-256 of the input `.scarpa` file bytes,
  otherwise the typed error `stale base revision` (exit 1, no output).
- `mode: preview` **must have zero side effects**: compute the candidate plan/result, print the
  result JSON, write no file, change no state. `mode: commit` requires `--out OUT.scarpa`, writes
  the candidate atomically (encode → decode → compare → single temp+rename), prints the result.

Result — `scarpa.command.result/1` (stdout, deterministic JSON, one line or pretty; parseable):
```json
{
  "schema": "scarpa.command.result/1",
  "ok": true,
  "name": "drawing.line.create",
  "version": 1,
  "actor": { "kind": "human|agent|script", "id": "architect" },
  "mode": "preview|commit",
  "result": { "entity_id": "e7" },
  "change": {
    "command": "drawing.line.create",
    "args": { ... },
    "actor": { ... },
    "mode": "preview|commit",
    "affected_ids": ["e7"],
    "before_sha256": "...",
    "after_sha256": "..."
  },
  "register": "FACTS 0 / DERIVED 12 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels, material properties, code compliance"
}
```
On failure: exit 1 with the usual typed stderr `scarpa-loop for <path>: <reason>` and no output
file; for envelope failures the reason names the field (e.g. `unknown command`, `missing args`,
`unknown arg`, `stale base revision`); exit 2 for CLI usage. Preview's `affected_ids` lists ids
that would change (new ids predicted using next_id without mutating the plan).

## CLI

```
scarpa-loop exec PLAN.scarpa COMMAND.json --out OUT.scarpa     (commit; requires mode=commit)
scarpa-loop exec PLAN.scarpa COMMAND.json --preview            (preview; no output allowed)
scarpa-loop exec PLAN.scarpa COMMAND.json --preview --out X    (usage error 2: --out with --preview)
```

`--preview` overrides nothing: if the envelope says `mode: commit` but `--preview` is given, run
as preview and report `mode: "preview"`. If the envelope says `mode: preview` and `--out` is
given without `--preview`, require `--preview` (usage error 2) — a preview envelope never writes.

## Command catalog for this slice

Existing pure commands stay (`accept`, `move`, `add-line`, `trim`, `import-sensed`, `report`,
`render`, `export-json`, `commands`) and are exposed in the catalog; the envelope can call the
document commands below (file-level verbs stay CLI-only for now: import-sensed, report, render,
export-json, commands).

New commands (all pure, deterministic, returning the new plan + affected ids + a small `result`):

| command | args (all coordinates µm, angles mdeg) | behaviour |
|---|---|---|
| `layer.create` | `name` token; optional `color` `#RRGGBB` (default `#1B222A`), `lineweight_mm` (default 0.25), `linetype` (default `continuous`) | add a layer; duplicate name → typed error |
| `drawing.line.create` | `layer`; `a_um` [x,y]; `b_um` [x,y] (non-degenerate: a != b) | confirmed declared line, new id from next_id |
| `drawing.polyline.create` | `layer`; `points_um` (≥2 points); `closed` bool (default false) | confirmed declared polyline; points may repeat? reject consecutive duplicate identical points? keep: at least 2, all bounded; closed needs ≥3? allow 2 closed? require ≥3 if closed |
| `drawing.arc.create` | `layer`; `center_um`; `radius_um` (>0); `start_mdeg`; `sweep_mdeg` (0<abs<360000) | confirmed declared arc |
| `drawing.circle.create` | `layer`; `center_um`; `radius_um` (>0) | confirmed declared circle |
| `drawing.text.create` | `layer`; `position_um`; `height_um` (>0); `rotation_mdeg` (default 0); `text` (nonempty, no control chars, ≤1024 bytes UTF-8) | confirmed declared text |
| `drawing.move` | `id`; `dx_um`; `dy_um` | move any entity kind; bounded result; updates intersections |
| `drawing.erase` | `id` | delete an entity (proposed or confirmed); unknown id typed error |
| `drawing.accept` | `ids` optional [token]; `all` optional bool (default false); at least one of the two; `all:true` accepts all proposed | confirm proposed → confirmed (idempotent); unknown id typed error |
| `drawing.trim` | `target_id`; `cutter_id`; `pick_um` [x,y] | exact trim per existing trim |

Layer existence: creating an entity requires the layer to exist and not be locked; `layer.create`
with duplicate name fails; `drawing.move`/`erase` work regardless of layer lock? Keep simple:
lock blocks create/move/erase on that layer (typed `layer locked`) — test.
All entities created are `state: "confirmed"`, `provenance: "declared"`, `sensed_id: ""`,
`residual_um: 0.0`, `confidence: 1.0`; ids are `e<next_id>` incrementing; id allocation only for
the created entity (predicted id for preview identical).

`commands --json` catalog shape: keep existing fields for all commands; each command entry:
`{name, version, summary, description, args:[{name,type,required}], mutates:"document"|"none",
undoable:false, requires_confirm:bool, aliases:[...]}`. prefixes: aliases for drawing commands
may include AutoCAD-like letters (L for line, PL for polyline, A for arc, C for circle, TXT for
text, M for move, E for erase, TR for trim, LA for layer) — but the catalog is the source; do
not change existing aliases tests without need.

## Honest limits

- No undo history or document revision counter yet (schema 8 has none); `before_sha256` is the
  file hash. `undoable` stays false until a history section exists (next schema bump).
- File-level app operations (save/quit/preferences/sensors) are catalogued in
  `agent-command-parity.md` but not implemented in this slice.
- Tests required: catalog includes all commands with typed args; preview produces no file/state
  change (byte-identical input, OUT absent); commit writes and records actor (human vs agent
  same state, actor differs); wrong schema/unknown command/unknown-arg/missing-arg/stale
  base_sha256/bad actor/mode errors; each new command happy path + validation errors (duplicate
  layer, unknown layer, locked layer, degenerate line, bad radius, bad sweep, bad points,
  empty/control text); move all kinds; erase proposed/confirmed; accept all/idempotent; trim;
  preview predicted id equals commit id.
