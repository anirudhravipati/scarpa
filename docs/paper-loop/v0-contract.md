# Paper Loop v0 contract (frozen for the build team)

This file fixes the cross-language boundary. Blood package `loop/` (**scarpa-loop**) and the Rust
crates `loop/sense` (**scarpa-sense**) and `loop/eval` (**scarpa-eval**) must agree on it.
Coordinates are integer micrometres (`µm`, 1 m = 1 000 000 µm) in **paper coordinates**:
origin bottom-left of the sheet, +X right, +Y up. Angles are signed millidegrees, CCW positive.
For v0 the plan is a 1:1 paper-space plan (the sheet is the world); model-space at scale comes later.

## `scarpa.sensed/1` — Rust sensor → Blood import

```json
{
  "schema": "scarpa.sensed/1",
  "source": { "kind": "dxf|image|synthetic", "name": "file-name", "sha256": "" },
  "paper": { "width_um": 420000, "height_um": 297000, "calibration": "known|unclaimed", "note": "" },
  "entities": [
    { "sensed_id": "s1", "kind": "line", "layer": "0", "a_um": [0, 0], "b_um": [100000, 0],
      "residual_um": 0.0, "confidence": 1.0 },
    { "sensed_id": "s2", "kind": "polyline", "layer": "0",
      "points_um": [[0, 0], [100000, 0], [100000, 50000]], "closed": false,
      "residual_um": 0.0, "confidence": 1.0 },
    { "sensed_id": "s3", "kind": "arc", "layer": "0", "center_um": [50000, 50000],
      "radius_um": 20000, "start_mdeg": 0, "sweep_mdeg": 90000,
      "residual_um": 0.0, "confidence": 1.0 },
    { "sensed_id": "s4", "kind": "circle", "layer": "0", "center_um": [50000, 50000],
      "radius_um": 20000, "residual_um": 0.0, "confidence": 1.0 },
    { "sensed_id": "s5", "kind": "text", "layer": "0", "position_um": [10000, 10000],
      "height_um": 3500, "rotation_mdeg": 0, "text": "KITCHEN",
      "residual_um": 0.0, "confidence": 1.0 }
  ]
}
```

Notes:
- Plan geometry is NOT required to lie inside the paper page: coordinates must lie in the
  bounded domain ±1e15 µm; the paper is the plot page (out-of-page geometry is clipped by the
  plot, not rejected by the model). An explicit `render --paper WxH` override validates that all
  geometry fits the override page and refuses typed with no output otherwise.
- Plan name, layer names and entity ids are ASCII tokens (letters, digits, `_ - . #`; plan
  name ≤128 chars, layer/entity ids ≤64, no whitespace/control) so line-oriented reports cannot
  be forged. Layer colour is `#RRGGBB`; lineweight 0..10 mm; linetype one of continuous, dashed,
  center, hidden, dotted.
- Arc sweep is nonzero and strictly less than a full turn (`0 < |sweep_mdeg| < 360000`); a
  full-turn DXF ARC is emitted by the sensor as a `circle`.
- All keys on a struct are present in JSON for its kind; entities use the shared keys above.
- `residual_um` is the fitted RMS error in micrometres (0 for vector input): for the raster
  sensor it is the RMS distance of the original ink pixels to the fitted segment chain, so it
  includes the ink stroke half-width (a clean sheet measures a few hundred µm, never 0).
  `confidence` is a bounded scale in `[0,1]` (`clamp(1 - residual/2000 µm)` for the raster
  sensor; 1 for vector input) — a heuristic, not a probability. `calibration` is `"unclaimed"`
  whenever the paper scale is not established from a declared dimension, grid, sheet size or
  user calibration; `paper.note` states the basis.
- Blood import converts every sensed entity into a `proposed` plan entity with
  `provenance: "sensed"`, keeping `sensed_id`, `residual_um`, `confidence`, and the layer name
  (creating the layer, default style, if absent).
- The sensor never emits semantic labels (no `wall`/`door`); it emits geometry only.

## `scarpa.plan/1` — deterministic JSON debug export (NOT the authored file)

**The authored plan file is binary `.scarpa`** — SCMB v1 envelope, plan `schema_version = 8`,
7 sections (string table, schema_version, name, paper, layers, entities, next_id), CRC-32C,
canonical minimal varints/zigzag/f64 rules, strict refusals. The normative byte layout is
`docs/paper-loop/plan-file-format.md`. Every authored CLI verb reads and writes `.scarpa`
binary only; JSON is written only by `export-json` as a debug view and is not accepted as plan
input. The JSON shape below is that debug export (same keys as before), deterministic and
re-readable to the same plan.

```json
{
  "schema": "scarpa.plan/1",
  "name": "paper-loop",
  "paper": { "width_um": 420000, "height_um": 297000 },
  "layers": [
    { "name": "0", "color": "#1B222A", "lineweight_mm": 0.25, "linetype": "continuous",
      "visible": true, "locked": false }
  ],
  "entities": [
    { "id": "e1", "kind": "line", "layer": "0", "state": "proposed", "provenance": "sensed",
      "sensed_id": "s1", "residual_um": 0.0, "confidence": 1.0,
      "a_um": [0, 0], "b_um": [100000, 0] },
    { "id": "e2", "kind": "polyline", "layer": "0", "state": "confirmed", "provenance": "declared",
      "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
      "points_um": [[0, 0], [1, 0]], "closed": false },
    { "id": "e3", "kind": "arc", "layer": "0", "state": "confirmed", "provenance": "declared",
      "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
      "center_um": [0, 0], "radius_um": 1000, "start_mdeg": 0, "sweep_mdeg": 90000 },
    { "id": "e4", "kind": "circle", "layer": "0", "state": "confirmed", "provenance": "declared",
      "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
      "center_um": [0, 0], "radius_um": 1000 },
    { "id": "e5", "kind": "text", "layer": "0", "state": "confirmed", "provenance": "declared",
      "sensed_id": "", "residual_um": 0.0, "confidence": 1.0,
      "position_um": [0, 0], "height_um": 3500, "rotation_mdeg": 0, "text": "KITCHEN" }
  ],
  "next_id": 6
}
```

Flat entity struct: every common field plus the kind-specific fields are materialised in the
JSON (unused kind fields are zero/empty/default). This keeps Blood's JSON simple. The plan
always has layer `"0"` unless imported layers exist; `next_id` is the next integer suffix
(`e<next_id>`).

**Agent command parity (binding principle, `docs/paper-loop/agent-command-parity.md`).** Every
operation the app offers — drawing, view, selection, history, file lifecycle (save/open/quit),
preferences, plot/export, sensors, agent control — is a registered command with a typed schema.
The UI, CLI, scripts and the agent call the same registry; nothing the human can do may be
unavailable to the agent, and vice versa. In v0 the Blood plan commands are pure named functions
(`import_sensed`, `accept`, `move`, `add_line`, `trim`); add `scarpa-loop commands` (optional,
cheap) listing the catalog as JSON so the next slice can wrap it in the `scarpa.command/1`
envelope (`actor`, `mode: preview|commit`, change record).

## Blood CLI (`scarpa-loop`)

Run the binary from `loop/` (`blood build -o ../build/scarpa-loop.exe` from `loop/` or
`blood run -- …` inside `loop/`). Verbs and exit codes (0 ok, 1 typed failure with
`scarpa-loop for <path>: <reason>` on stderr and no output file, 2 usage):

```
scarpa-loop import-sensed SENSED.json OUT.scarpa
scarpa-loop accept PLAN.scarpa [--all | ID...] OUT.scarpa
scarpa-loop move PLAN.scarpa ID DX_UM DY_UM OUT.scarpa
scarpa-loop add-line PLAN.scarpa LAYER X1_UM Y1_UM X2_UM Y2_UM OUT.scarpa
scarpa-loop trim PLAN.scarpa TARGET_ID CUTTER_ID PICK_X_UM PICK_Y_UM OUT.scarpa   (v0.1, optional)
scarpa-loop report PLAN.scarpa
scarpa-loop render PLAN.scarpa OUT.svg [--paper WxH]   (page defaults to the plan's paper)
scarpa-loop export-json PLAN.scarpa OUT.json          (debug export only; not plan input)
scarpa-loop commands [--json]                         (command catalog)
```

Plan inputs are read by leading bytes: `SCMB` → binary plan decoder (schema 8; schema 7 Building
is a typed `not a plan file`, schema > 8 `Unsupported`); anything else, including `{`, is a typed
`not a plan file (binary .scarpa required)` refusal. `scarpa.sensed/1` JSON stays the sensor →
Blood interchange format.

`accept` with no IDs means `--all`. Moving/adding/trimming never changes another entity's
`state`; accepting changes `proposed` → `confirmed` (idempotent on already-confirmed ids).
`move` moves a line (both endpoints), polyline (all points), arc/circle (center), text
(position); a typed refusal covers unsupported kinds if any.

`report` prints deterministic machine-readable lines:

```
plan <name>
paper <width_um> <height_um>
entities total=<n> confirmed=<n> proposed=<n> lines=<n> polylines=<n> arcs=<n> circles=<n> texts=<n>
layer <name> entities=<n> visible=<true|false> locked=<true|false>
length_um <entity_id> <um>
area_um2 <entity_id> <um2>
intersections <n>
intersection <id_a> <id_b> <x_um> <y_um> <kind>
register FACTS 0 / DERIVED <n> / ESTIMATES 0 / PROPOSED <p> / not claimed: <comma-separated>
```

Numbers printed with 3 decimals unless integral micrometre coordinates (3 decimals for
coordinates and lengths, 3 for areas). `kind` ∈ `endpoint|proper|overlap`. Derived count `n`
is the number of numeric values computed above (lengths + areas + areas/counts, deterministic
documented rule); `p` is the count of proposed entities. `not claimed` lists what the plan
cannot sense (e.g. `semantic labels`), never guessed.

`render` writes deterministic SVG: page = plan paper size in mm (1 µm = 0.001 mm), white
background, entities in layer colour/lineweight/linetype, `confirmed` solid, `proposed` drawn
dashed in `#7C3AED` with a `PROPOSED` marker and never styled as issued; a title/register block
with plan name, `FACTS 0 / DERIVED n / ESTIMATES 0 / PROPOSED p`, and `not claimed`; no clock,
randomness or locale. Same input → byte-identical SVG.

## Blood `exact2d` contract (for `loop/src/exact2d.blood`)

Pure functions; coordinates i64 µm; `Pt { x, y }`, `PtF { x: f64, y: f64 }`.

- `orient(a, b, c) -> i64` returns -1/0/1 from an **exact 128-bit cross product**.
  Blood has no `i128`; implement the exact sign with 64×64→128-bit limb arithmetic
  (`u64` halves, checked/`@overflow(wrap)` where needed) or an equivalent exact method.
  Do not rely on `f64` cross products for the sign: coordinates reach ±1e15 µm and the
  cross product reaches ~4e30.
- `segments_intersect(a, b, c, d) -> Option<SegHit>` where `SegHit` is either
  `.Point { x, y, t, u }` (f64 µm, parameters in [0,1]) or `.Overlap { a: Pt, b: Pt }`.
  Classification: proper interior crossing, endpoint/touch, collinear overlap; parallel disjoint
  → None. Coordinates rounded to nearest µm when materialising for the plan; exact sign tests
  are i128.
- `line_circle_points(a, b, center, radius_um) -> Vec<PtF>` (0–2 points, f64 µm).
- `point_in_polygon(p, ring) -> bool`, `polygon_area_um2(ring) -> f64` (absolute area),
  `polyline_length_um(points) -> f64`, `arc_length_um(radius_um, sweep_mdeg) -> f64`,
  `circle_area_um2(radius_um) -> f64`, `dist_um(a, b) -> f64`, `circle_intersections(...)`
  (may be included).
- `trim(Pt a, Pt b, Pt c, Pt d, Pt pick) -> Option<(Pt, Pt)>` — cut the a–b segment at its
  intersection with c–d keeping the side of `pick` (for the optional trim verb).
- Snap candidates and the arrangement builder may be added as long as the above stay stable.

## Rust crates

- `loop/sense` (`scarpa-sense`, bin + lib): `dxf`, `synthetic`, `image` subcommands; output
  `scarpa.sensed/1` JSON at `OUT` atomically only on success; deterministic; no network.
  Dependencies limited to crates already pinned in the repo if possible (`serde`, `serde_json`,
  `png`, `sha2`); no OpenCV. For raster: paper corner detection → homography → binarise →
  skeleton/trace → line/polyline fit → residual; calibration from declared paper size, if the
  sheet cannot be calibrated output `calibration: "unclaimed"`.
- `loop/eval` (`scarpa-eval`, bin): discovers/uses `build/scarpa-loop.exe` and
  `build/scarpa-sense.exe` (or runs `cargo run`/`blood build` via `--build`), runs scenarios,
  asserts invariants, measures wall time, writes `build/eval-report.json`. Rust only; no Python.
