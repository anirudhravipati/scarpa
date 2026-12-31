# Curves slice — every kind of line drawable in the first version

Principal decision: **the first version must let any kind of line be drawn, however complicated.**
Today the plan has line / straight polyline / arc / circle / text. This slice adds the missing
curve families, bumps the plan file to **schema 9** (schema 8 files still load and migrate), and
keeps every measurement honest about what is exact and what is flattened at a declared tolerance.

## Entity kinds after this slice

All coordinates integer micrometres, angles signed millidegrees CCW positive, bounded ±1e15 µm.
Common entity fields stay: `id`, `kind`, `layer`, `state`, `provenance`, `sensed_id`,
`residual_um`, `confidence`.

1. **line** — unchanged.
2. **polyline** — gains **per-vertex bulge** `bulges_mdeg: Vec<i64>` with the same length as
   `points_um` (or empty for all-straight). `bulges_mdeg[i]` is the included arc angle of the
   segment from vertex i to the next (vertex 0→1, …, last→first when `closed`), 0 = straight
   chord, positive CCW, `|angle| < 360000`. Arc radius from chord and angle:
   r = chord / (2·sin(|θ|/2)); a bulge segment is the minor arc (|θ| < 360000), centre on the
   perpendicular bisector, CCW for positive θ. This is AutoCAD's LWPOLYLINE bulge expressed as an
   exact integer angle (bulge = tan(θ/4) is derived, never stored). Validation: `bulges_mdeg` is
   empty or same length as points; each |angle| < 360000; closed requires ≥3 points (unchanged).
3. **arc** — unchanged (centre, radius, start_mdeg, sweep_mdeg, 0<abs<360000).
4. **circle** — unchanged.
5. **ellipse** (full ellipse or elliptical arc) — `center_um`, `major_radius_um: i64` (>0),
   `minor_radius_um: i64` (>0, ≤ major), `rotation_mdeg: i64` (major-axis angle from +X CCW),
   `start_mdeg: i64`, `sweep_mdeg: i64` (0<abs≤360000; 360000 = full ellipse). Point at angle t
   (parametric/eccentric anomaly): centre + R(rotation)·(a cos t, b sin t).
6. **spline** (B-spline) — `control_points_um: Vec<[i64;2]>` (2..1024 points), `degree: i64`
   (1..3, default 3; degree ≤ points-1), `closed: bool` (default false). A **clamped uniform
   B-spline** over its control points (degree 1 = straight segments; degree 2/3 smooth);
   when closed, the control polygon wraps (periodic closure, evaluated over the wrap) —
   a closed spline is a closed curve. No weights, no custom knot vector in v0; imported DXF
   splines with non-uniform knots/weights are flattened to a polyline with a deterministic
   skipped/approximated warning (never silently rewritten).
7. **text** — unchanged.

## Commands (registry, `scarpa.command/1`)

- `drawing.polyline.create` — args gain optional `bulges_mdeg` (default empty; must match points).
- `drawing.ellipse.create` — `{layer, center_um, major_radius_um, minor_radius_um,
  rotation_mdeg? (0), start_mdeg? (0), sweep_mdeg? (360000)}`; confirmed declared entity.
- `drawing.spline.create` — `{layer, control_points_um, degree? (3), closed? (false)}`;
  confirmed declared entity.
- Existing line/arc/circle/text commands, `drawing.move` (ellipse/spline control points move;
  bulge polyline points move), `drawing.erase`, `drawing.accept`, `drawing.trim` (line-line
  only remains; curved trim explicitly typed unsupported for now) work over the new kinds.
- Catalog (`commands --json`) lists the new commands with typed args/aliases (EL for ellipse,
  SPL for spline; PL unchanged) and requires_confirm unchanged.

## Geometry, measurement and honesty

- **Exact / closed-form:** line/polyline straight lengths; bulge polyline segment arc length
  r·|θ| (sum + chords); arc length r·|sweep|; circle circumference 2πr and area πr²; full
  ellipse area πab; bulge-polyline closed area (shoelace of vertices plus circular-segment
  areas, signed by θ, exact closed-form in f64); arc/circle/line intersections as today.
- **Flattened with declared tolerance:** ellipse and spline lengths, spline closed area,
  ellipse/spline intersections, bulge-polyline intersections (bulge segments are arcs —
  intersect as arc/line/circle primitives where practical, else flattened). Declared constant
  `CURVE_FLATTEN_SAGITTA_UM = 50` (0.05 mm): flatten every non-elementary curve so the chord
  sagitta is ≤ 50 µm before measuring/intersecting. All these numbers are `DERIVED` with the
  tolerance documented in docs/report comments; nobody may claim exactness for them. Report
  adds nothing to `not claimed` for computed lengths; the README/contract states the tolerance.
- **Intersections:** pairwise among all confirmed entities; intersection kinds stay
  `proper|endpoint|overlap`; curved overlaps (coincident circles/arcs/ellipses/splines) stay
  `not claimed: coincident curved overlaps` rather than silent; a bounded cap (e.g. 128 points
  per entity pair) with a typed refusal or truncation note is acceptable if documented.
- **SVG render:** bulge polyline segments and ellipse/elliptical arcs use exact SVG arc/path
  commands (A) with correct flags; full ellipse can use `<ellipse>` with rotation; splines are
  sampled (sagitta ≤ 50 µm) into a smooth `<path>` of line segments; PROPOSED styling unchanged.
- **Report:** `length_um` printed for line, polyline (with bulges), arc, circle, ellipse
  (including full ellipse), spline; `area_um2` for closed polyline (bulge formula), circle,
  full ellipse; DERIVED count includes each printed numeric as before; curve flatten tolerance
  documented.

## SCMB plan file — schema 9

- Header `schema_version = 9`, same 7 sections (string table, schema_version, name, paper,
  layers, entities, next_id). Entity encoding gains the new kind tags: polyline tag 1 now
  writes its `bulges_mdeg` vector after `closed`; ellipse tag 5; spline tag 6; text moves to
  tag 7 (tags are the enum order: line 0, polyline 1, arc 2, circle 3, ellipse 4? — **use this
  final order: line=0, polyline=1, arc=2, circle=3, ellipse=4, spline=5, text=6**). Keep common
  fields before kind-specific fields. Ellipse: center x,y i64, major_radius i64, minor_radius
  i64, rotation_mdeg i64, start_mdeg i64, sweep_mdeg i64. Spline: count + control points
  (x,y i64), degree i64, closed bool.
- **Reading schema 8:** the plan decoder accepts header schema 8 and migrates: polyline
  `bulges_mdeg = []` (all straight); text tag was 4 in schema 8 so a v8 text entity maps to
  text in v9; no ellipse/spline exist in v8. Encoding always writes schema 9. Debug JSON
  `scarpa.plan/1` gains the new fields (empty/zero defaults on old entities); `export-json`
  reflects schema 9 plan; JSON debug is not accepted as plan input (unchanged).
- Tests: schema 9 round-trip/re-encode/determinism for every new kind; schema 8 files still
  decode and re-encode to 9; unknown tags refused; validation errors for bulges mismatch,
  bad radii, degree > points-1, etc.

## Rust sensor (`scarpa.sensed/1` extension, additive optional fields)

- Add optional polyline field `bulges_mdeg` (array of signed millidegrees; omitted or empty =
  straight), optional kinds `ellipse` (`center_um`, `major_radius_um`, `minor_radius_um`,
  `rotation_mdeg`, `start_mdeg`, `sweep_mdeg`) and `spline` (`control_points_um`, `degree`,
  `closed`). Old sensed JSON without them stays valid (Blood defaults).
- DXF reader: LWPOLYLINE code 42 bulges → `bulges_mdeg` (convert bulge b to θ = 4·atan(b) in
  millidegrees, rounded; a bulge ≥ 1 or ≤ -1 becomes the corresponding major arc angle
  handling, |θ| < 360000); ELLIPSE (10/20 center, 11/21 major-axis endpoint vector → major
  radius & rotation, 40 ratio → minor, 41/42 start/end radians → start/sweep mdeg, CCW);
  SPLINE (70 flags bit1 closed, 71 degree, 72/73 counts, 40 knots, 10/20 control points; if
  knots are clamped uniform within tolerance import as spline; else flatten via de Boor to a
  polyline and warn deterministically). Keep skipped-entity warnings.
- Raster image sensor unchanged (still lines/polylines; curves as polylines).

## Eval

New scenario `curves_loop`: via `exec` create layer + one of every kind (line, polyline with
bulge, arc, circle, ellipse full + arc, spline open + closed), commit & preview predicted id;
`report` lengths/areas/intersections (e.g. line through full ellipse → 2 intersections, spline
crossing line, bulge arc through line), `render` SVG contains arc/ellipse/spline path elements
deterministically; schema 8 fixture migration smoke; invalid curve args typed errors; catalog
includes ellipse/spline with typed args. Update eval parsers for new fields/kinds and the
`scarpa.plan/1`/SCMB header schema 9.
