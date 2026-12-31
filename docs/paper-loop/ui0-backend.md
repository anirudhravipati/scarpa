# UI-0 backend pre-slice — layer.set, modify commands, batch exec, paper source

Small Blood slice that unblocks UI-0 and the worker friction list. Plan schema stays **9**
(no file-format change). All commands are pure, registered in `commands --json`, usable through
`scarpa.command/1` (`exec`).

## New / changed commands

- **`layer.set`** — args: `name` (existing layer token), optional `color` (`#RRGGBB`),
  `lineweight_mm` (0..10), `linetype` (continuous|dashed|center|hidden|dotted), `visible`
  (bool), `locked` (bool). At least one field required; unknown fields refused; unknown layer
  typed error. Updates the layer's style/flags; existing entities unchanged. Returns the updated
  layer summary. (Fixes monochrome imported/worker/example plans: layer.create only adds new.)
- **`drawing.copy`** — args `{id, dx_um, dy_um}`: creates a new confirmed declared entity of the
  same kind/layer/geometry translated by the offset, new id from next_id; returns
  `entity_id`. Bounded domain checked; layer locked blocks it; round-trip geometry exact for all
  kinds (points/centres/control points translated; angles unchanged).
- **`drawing.rotate`** — args `{id, center_um, angle_mdeg}`: rotates the entity about the centre
  by angle CCW (rounded to nearest µm; quarter turns exact integer where the kind allows).
  line/polyline(+bulges sign unchanged)/spline control points rotate; arc start_mdeg += angle;
  circle centre; ellipse centre + rotation_mdeg += angle; text position + rotation_mdeg += angle.
  Angles normalised modulo 360000 for start/rotation where applicable; existing validation
  preserved; layer locked blocks it.
- **`drawing.extend`** — args `{id, boundary_id, pick_um}`: line target only (line-line
  extension to nearest intersection with boundary line; keeps the end nearer `pick_um`, extends
  that end; if already intersecting, returns unchanged or typed `already intersects`? Keep:
  extend the endpoint on the side of pick to the first intersection beyond it; typed
  Unsupported for non-line/curved; unknown ids typed). Deterministic.
- **`drawing.offset`** — args `{id, distance_um, side: "left"|"right"}` (side relative to the
  entity's direction, or `"outer"`/`"inner"` for closed shapes? Keep `side: "left"|"right"` and
  define: for line a→b, left is the +90° normal side; for circle/arc, `"left"` = outward
  (larger radius), `"right"` = inward; distance > 0; circle/arc radius ± distance must stay >0;
  arc sweep/start unchanged). Supports line, circle, arc, and straight-segment polyline (each
  segment offset and joined with miter; closed polylines offset outward/inward with correct
  orientation; bulge segments typed Unsupported for v0). Creates a new confirmed declared entity
  (new id); returns `entity_id`. Unknown kind typed `Unsupported`.
- **`exec-batch`** (CLI + envelope): `scarpa-loop exec-batch PLAN.scarpa BATCH.json --out OUT.scarpa`
  and `--preview`. `BATCH.json` is `{"schema":"scarpa.command.batch/1","commands":[
  {"actor":..., "mode":"commit", "name":..., "version":..., "args":...}, ...]}` (each command may
  carry actor/mode; `mode` must be commit; `schema` and `version` per command as in
  `scarpa.command/1`, no `base_sha256` per inner command — batch-level optional `base_sha256`
  allowed). Applies commands sequentially in memory, each validated; any failure aborts the whole
  batch (typed error naming index + command, no output file, exit 1). On success writes OUT
  atomically (encode→decode→compare) and prints deterministic
  `scarpa.command.batch.result/1` with per-command `{ok, name, result, affected_ids}`, aggregate
  `affected_ids`, `before_sha256`, `after_sha256`, `register`, and actor of each command
  preserved. `--preview` zero side effects (no file write). Usage errors exit 2. Update help and
  catalog (`commands --json` includes `exec-batch`? file-level verb: include under commands
  list as before for file-level verbs; document).
- **`source.kind: "paper"`** — accept `paper` as a sensed source kind on `import-sensed`
  (alongside dxf|image|synthetic); source name still token-validated with fallback. Rust sensor
  schema also accepts `"paper"` in the enum for round-trip (no emitter change).

## Tests

Layer.set all fields/errors; copy/rotate all kinds + locked/bounds; extend success/refusals;
offset line/circle/arc/polyline + refusals; exec-batch success (multiple commands, one write,
per-command actors/results, aggregate affected ids), failure mid-batch aborts with no output,
preview no side effects, determinism; catalog includes layer.set/drawing.copy/rotate/extend/
offset with typed args and aliases (LA? layer.set alias `LA`? existing aliases stay unique: use
aliases: `LAYER`? Keep aliases optional; avoid clashes with L/PL/A/C/EL/SPL/M/TXT/E/TR).
Run check/test/build; existing gate green.
