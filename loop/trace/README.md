# scarpa-trace

Deterministic Rust curve sensor for the paper loop (`loop/trace`, package `scarpa-trace`,
binary `scarpa-trace`). Given a reference raster image and a region of interest it turns a
curved stroke on the sheet into a Scarpa `drawing.*.create` command, or measures an authored
Scarpa curve against the same ink — with measured statistics and an overlay PNG.

No clock, randomness, network, OpenCV or Python exist in any product path. Same input bytes +
same build → byte-identical `result.json` and `overlay.png`. The tool never mutates a plan;
the worker commits with `scarpa-loop exec`.

Normative design: [docs/paper-loop/curve-trace-tool.md](../../docs/paper-loop/curve-trace-tool.md)
and entity/command shapes in [docs/paper-loop/curves-slice.md](../../docs/paper-loop/curves-slice.md).
Measured results and limits: [docs/research/curve-trace.md](../../docs/research/curve-trace.md).

## Layout

| File | Contents |
|---|---|
| `src/lib.rs` | `TraceError` (typed errors, exit-code mapping), SHA-256, module wiring |
| `src/geom.rs` | `Pt`, distances, linear solve, Jacobi eigensolver, matrix inverse, flattened-curve nearest/fraction |
| `src/calib.rs` | `pixel` and `paper_rect` calibration, unit conversion, assumption notes |
| `src/curve.rs` | Curve entities in paper space; B-spline basis/evaluation (clamped open, periodic closed), adaptive flattening, quantisation, command args, entity JSON parsing |
| `src/fitcore.rs` | Numerical kernels: TLS line, LM circle, algebraic + geometric ellipse, cubic Bézier and B-spline least squares + geometric LM refinement |
| `src/image.rs` | Raster decode (PNG, JPEG, TIFF), luma, ROI clamp, Otsu/fixed ink threshold |
| `src/spec.rs` | `scarpa.trace/1` spec parsing, seeds, options, layer |
| `src/stats.rs` | Support association, ink↔curve residuals, coverage sampling, tolerance verdict, confidence |
| `src/ops.rs` | `fit` / `check` orchestration, fit rounds, typed refusals, notes |
| `src/overlay.rs` | Deterministic overlay PNG renderer + 5×7 bitmap legend |
| `src/result.rs` | `scarpa.trace.result/1` document |
| `src/atomic.rs` | All-or-nothing writes for `result.json` + `overlay.png` (pattern from `loop/sense`) |
| `src/synth.rs` | Deterministic synthetic rasteriser (tests/demos): strokes, anti-alias or hard edges, speckle |
| `src/main.rs` | CLI |
| `tests/` | `fit_tests.rs`, `check_tests.rs`, `cli_tests.rs`, `common/mod.rs` |

## Build and test

```powershell
. .\scripts\env.ps1
cd loop\trace
cargo test --offline
cargo build --release --offline
# binary: $env:CARGO_TARGET_DIR\release\scarpa-trace.exe
```

Dependencies (all pinned to versions present in the local cargo registry cache):
`serde 1.0.230`, `serde_json 1.0.157`, `png 0.18.1`, `sha2 0.10.9`, and `image 0.25.10`
(`default-features = false`, features `png`, `jpeg`, `tiff`). PNG is the required format;
JPEG and TIFF decode through the same `image` dependency.

## CLI

```
scarpa-trace fit   --spec SPEC.json --out DIR
scarpa-trace check --spec SPEC.json --out DIR
scarpa-trace --help
scarpa-trace --version
```

`--spec=PATH` / `--out=DIR` inline forms are also accepted. `image.path` inside the spec is
resolved relative to the spec file's directory when it is not absolute. Outputs are
`DIR/result.json` (always, once the image and spec are valid) and `DIR/overlay.png`.

Exit codes:

| code | meaning |
|---|---|
| `0` | `fit`: result written with `ok: true` (a command was produced; its quality is in `statistics.within_tolerance`). `check`: result written with `ok: true` **and** `within_tolerance: true`. |
| `1` | Typed spec/IO/image error (stderr `scarpa-trace for <spec>: <reason>`, no outputs written); **or** a result was written with `fit ok: false` (typed `reason`, no command); **or** `check` completed with `within_tolerance: false` (or `ok: false`). |
| `2` | Usage error (stderr `scarpa-trace for usage: <reason>`). |

A short stderr line names the refusal / out-of-tolerance verdict when `result.json` was
written; stdout stays empty. So `fit` exit 0 means "a curve was fitted" (check the statistics
for quality), while `check` exit 0 is a pass verdict usable as a gate.

## Spec — `scarpa.trace/1`

```json
{
  "schema": "scarpa.trace/1",
  "op": "fit",
  "image": { "path": "crop.png", "roi_px": [x0, y0, x1, y1] },
  "calibration": { "kind": "pixel", "px_per_mm": 3.7795, "origin_px": [0, 0] }
              |  { "kind": "paper_rect", "px": [x0, y0, x1, y1], "paper_um": [x0, y0, x1, y1] },
  "model": "line|circle|arc|ellipse|bezier|bspline",
  "layer": "0",
  "seed": { "...": "fit only, model-specific (paper um / mdeg)" },
  "entity": { "...": "check only: command object, command args or kind-tagged entity" },
  "options": { "sagitta_um": 50, "max_residual_px": 2.0, "min_support_px": 40 }
}
```

* `schema` must be `scarpa.trace/1`; `op` must be `fit` or `check` and match the subcommand.
* `image.roi_px = [x0, y0, x1, y1]` is an integer pixel rectangle `[x0, x1) × [y0, y1)`
  (pixel `(col,row)` centre at image coordinates `(col+0.5, row+0.5)`). Numbers are rounded
  and clamped to the image; at least 2×2 px must remain inside the image. Ink is extracted
  only inside the ROI.
* `calibration` is **required** for both operations. Missing, null or kind-less calibration
  is refused with the typed error `calibration required: ...` (exit 1, no outputs).
* `layer` (optional, default `"0"`) is placed in emitted command args.
* `model` is required for `fit`, optional for `check` (if given it must agree with the
  entity's kind; `bezier`/`bspline` both mean a `spline` entity, and an entity kind
  `spline` is checked with `model: "bspline"` or with no model).
* Unknown top-level keys are ignored; unknown `options` keys are rejected (typo guard).

### Seeds (`fit`, paper µm / millidegrees CCW)

| model | seed forms | emitted command |
|---|---|---|
| `line` | `{a_um, b_um}` | `drawing.line.create {layer, a_um, b_um}` |
| `circle` | `{center_um, radius_um}` or `{points_um: [p1, p2, p3...]}` (≥3; uses first/middle/last) | `drawing.circle.create {layer, center_um, radius_um}` |
| `arc` | `{points_um: [p_start, ..., p_mid, ..., p_end]}` (≥3, ordered along the arc) or `{center_um, radius_um, start_mdeg, sweep_mdeg}` | `drawing.arc.create {layer, center_um, radius_um, start_mdeg, sweep_mdeg}` |
| `ellipse` | `{center_um, major_radius_um, minor_radius_um, rotation_mdeg?, start_mdeg? (0), sweep_mdeg? (360000)}` or `{bbox_um: [x0,y0,x1,y1], rotation_mdeg?}` | `drawing.ellipse.create {layer, center_um, major_radius_um, minor_radius_um, rotation_mdeg, start_mdeg, sweep_mdeg}` |
| `bezier` | `{control_points_um: [p0, p1, p2, p3]}` (exactly 4) | `drawing.spline.create {layer, control_points_um, degree: 3, closed: false}` |
| `bspline` | `{control_points_um, degree? (3), closed? (false)}` | `drawing.spline.create {layer, control_points_um, degree, closed}` |

Seed semantics and assumptions:

* **line** — TLS (PCA) direction + offset through the support ink; endpoints follow the
  **ink extent** along the fitted line (extreme orthogonal projections of support pixels,
  oriented to agree with the seed). Endpoints therefore include up to about half a stroke
  width of end caps; the seed supplies the stroke identity, not the final endpoint positions.
* **circle** — geometric least squares (Levenberg–Marquardt on `Σ(‖p−c‖−r)²`) from the seed
  circle or the circumcircle of the three seed points.
* **arc** — geometric circle fit on the support; `start_mdeg`/`sweep_mdeg` come from the
  support ink's angular extent along the seed's sweep direction (folded offsets from the seed
  start). Sign of sweep follows the seed. Extent includes ink caps (≤ ~half a stroke width).
  Refusals: `full_turn_arc` when the seed points' start and end coincide or support covers a
  full turn; `cannot_fit` when the seed is too close to a full turn for a well-defined extent
  (`|sweep| + 2·margin ≥ 360°`), when no support lies in the seed sweep, or when the fitted arc
  is shorter than 1 px.
* **ellipse** — `bbox_um` is the axis-aligned bounding box (in paper coordinates) of the
  rotated ellipse; it is inverted with `rotation_mdeg` (singular near 45°/135° → typed
  `degenerate_seed`; axis-aligned rotations are exact). Full ellipse (`|sweep_mdeg| = 360000`)
  is emitted canonically as `start_mdeg = 0, sweep_mdeg = 360000`; `rotation_mdeg` is
  canonical in `[0, 180000)`. Partial elliptical arcs (seed `|sweep| < 360000`) take their
  `start_mdeg`/`sweep_mdeg` from the support extent in parametric (eccentric anomaly) angle,
  and the sweep sign from the seed.
* **bezier** — a cubic Bézier is exactly a degree-3 clamped uniform B-spline with four
  control points (knots `[0,0,0,0,1,1,1,1]`), so the fit emits a `spline` entity with
  `degree = 3`, four control points. Endpoints `P0`/`P3` are pinned to the ink extent (the
  centroid of the support cross-section in a ~1.25 px arc-length band at each end of the
  seed parameter range); `P1`/`P2` are fitted. A note records the conversion.
* **bspline** — open clamped uniform B-spline over `[0, 1]`; when `closed`, a periodic
  uniform B-spline over the wrapping control polygon, parameter `t ∈ [0, n)`. `degree` 1..3,
  `degree ≤ points−1`, 2..1024 points. Emitted as `drawing.spline.create` with the seed's
  degree/closed. Closed splines are sampled with the periodic convention stated here.
* Seed JSON shape/type/positivity errors are spec errors (exit 1, no outputs). Geometric
  degeneracies discovered while building the seed curve (collinear points, zero sweep,
  coincident arc start/end, singular bbox inversion) produce `ok: false` with
  `reason: "degenerate_seed"` or `"full_turn_arc"`, a statistics block, an overlay and no
  command.

### Check entities (`check`)

`entity` accepts:

1. a command object: `{"name": "drawing.arc.create", "version": 1, "args": {...}}`
   (`version`, if present, must be 1; the name determines the kind);
2. a kind-tagged entity: `{"kind": "arc", "center_um": ..., ...}` or
   `{"kind": "arc", "args": {...}}` (sensed-style fields at top level);
3. plain command args `{"layer": "0", "center_um": ..., ...}` — the kind then comes from
   `spec.model`.

Kinds: `line`, `circle`, `arc`, `ellipse`, `spline` (plus `bezier`/`bspline` via `spec.model`).
`ellipse` defaults: `rotation_mdeg = 0`, `start_mdeg = 0`, `sweep_mdeg = 360000`. `spline`
defaults: `degree = 3`, `closed = false`. Entities are validated against the curves-slice
contract (positive radii, `minor ≤ major`, arc `0 < |sweep| < 360000`, ellipse
`0 < |sweep| ≤ 360000`, spline `2..1024` points, `degree 1..3`, `degree ≤ points−1`,
coordinates ≤ ±1e15 µm); invalid entities are spec errors (`invalid spec: invalid entity: ...`).
Contradictory kind sources (e.g. `entity.kind = circle` vs `spec.model = line`) are refused.

### Options

| key | default | meaning |
|---|---|---|
| `sagitta_um` | `50` | flattening tolerance for ellipse/spline sampling and coverage/whiskers (µm) |
| `max_residual_px` | `2.0` | tolerance on `rms_px` and `max_px` |
| `min_support_px` | `40` | minimum number of associated ink pixels |
| `assoc_radius_px` | `max(3.0, 0.5 mm in px)` | ink within this pixel distance of the curve is support / counts as covered |
| `min_coverage` | `0.8` | minimum curve coverage (fraction of curve samples inside the ROI within the association radius of an ink pixel) |
| `ink_threshold` | absent → Otsu | fixed luma threshold: ink = luma ≤ threshold |

## Image processing and ink

* Decode PNG/JPEG/TIFF → 8-bit luma (alpha composited over white, Rec.709 luma, rounded;
  image 8..20000 px per side, ≤ 100 MP). No inverted (light-on-dark) mode.
* **Otsu** threshold on the ROI luma histogram: ink = luma ≤ threshold, dark-on-light assumed.
  Requires class separation `mean_bright − mean_dark ≥ 16` luma levels; a flat ROI or low
  contrast yields `ok: false`, `reason: "ink_threshold_failed"` (not a guess). A blank ROI is
  therefore `ink_threshold_failed` under Otsu; `insufficient_ink` (zero ink pixels) arises
  with `ink_threshold` set below the ROI's background level. With Otsu, zero ink cannot occur
  when the threshold succeeds.
* **Ink pixels** are all thresholded pixels in the ROI; each is a pixel centre. No thinning or
  skeletonisation is performed: the stroke's full width is kept, so residuals include the
  stroke half-width (a 3 px wide stroke gives RMS ≈ 0.9 px on a perfect centreline fit; a
  wider stroke reports a correspondingly larger residual — see tests).
* **Association**: for `fit`, support starts as ink within `assoc_radius_px` of the seed
  curve; after each least-squares round the curve is re-associated to all ink within the
  radius and refitted (≤ 5 rounds; stops early when the support set is unchanged). If the
  support falls below `min_support_px` at any point the fit is refused
  (`insufficient_support`).
* **Fitting is done in paper space** (ink pixel centres mapped through the calibration), so
  a `paper_rect` calibration with unequal X/Y scales still recovers true paper circles and
  ellipses. Support association, coverage and pixel residuals are measured in pixel space.

## Statistics (measured, never asserted)

| field | definition |
|---|---|
| `ink_points` | thresholded ink pixels in the ROI |
| `support_points` | ink pixels within `assoc_radius_px` of the fitted/checked curve |
| `coverage` | fraction of equally spaced curve samples (step ≤ 1 px along the pixel-space flattening, ≥ 16 samples) lying inside the ROI whose nearest ink pixel centre is within `assoc_radius_px`; samples outside the ROI are not judged and a note reports how many |
| `rms_px`, `max_px` | RMS and max distance of **support ink pixels to the curve** in pixel space. If `support_points = 0` these fall back to curve-sample-to-nearest-ink distances inside the ROI and a note says so (never a vacuous 0) |
| `rms_um` | RMS distance of support ink pixels to the curve in **paper space** (µm); for `pixel` calibration it equals `rms_px × 1000 / px_per_mm`; for `paper_rect` it is the true paper-space residual under that mapping. In the `support_points = 0` fallback it is the paper-space curve-to-ink RMS |
| `within_tolerance` | `support_points ≥ min_support_px` **and** `rms_px ≤ max_residual_px` **and** `max_px ≤ max_residual_px` **and** `coverage ≥ min_coverage` **and** at least one judged curve sample |
| `confidence` | heuristic in `[0,1]`: `clamp(coverage / (1 + rms_px / max_residual_px), 0, 1)`; not a probability |

Notes on the verdict:

* `min_coverage` (default 0.8) is an addition to the design note's residual+support formula:
  without it a curve that runs far past the ink (or is half on nothing) would pass on
  residual alone. `coverage` is the fraction of the *curve* that lies on ink; how much of
  the ROI's ink the curve explains is visible through `support_points`/`ink_points`.
* On refused fits (`ok: false`) the statistics describe the **seed curve** (notes say so),
  `within_tolerance` is forced `false` and `confidence` is `0.0`; for `insufficient_support`
  `support_points` is the seed's support count.
* All numbers are rounded deterministically (`coverage`/`rms_px`/`max_px`/`confidence` 4
  decimals, `rms_um` 2 decimals) and `-0.0` is normalised to `0.0`.
* Statistics for a successful `fit` are measured on the **quantised command curve**, so
  checking the emitted command reproduces the fit's statistics exactly.

## Result — `scarpa.trace.result/1`

```json
{
  "schema": "scarpa.trace.result/1",
  "op": "fit",
  "ok": true,
  "model": "arc",
  "command": { "name": "drawing.arc.create", "version": 1, "args": { "layer": "0", "...": "..." } },
  "statistics": {
    "ink_points": 668, "support_points": 668, "coverage": 1.0,
    "rms_px": 0.8992, "rms_um": 222.47, "max_px": 1.7215,
    "within_tolerance": true, "confidence": 0.6899
  },
  "overlay": "overlay.png",
  "notes": ["calibration ...", "ink: otsu ...", "association radius 3 px ...", "fit: ..."]
}
```

* `reason` appears only on `ok: false`; `command` appears only on successful `fit`;
  `overlay` is `"overlay.png"` whenever an overlay was written. `check` sets `model` to the
  entity kind (`line|circle|arc|ellipse|spline`) and has no `command`.
* Command args use integer µm / millidegrees and the field sets from curves-slice:
  `line {layer, a_um, b_um}`, `circle {layer, center_um, radius_um}`,
  `arc {layer, center_um, radius_um, start_mdeg, sweep_mdeg}`,
  `ellipse {layer, center_um, major_radius_um, minor_radius_um, rotation_mdeg, start_mdeg, sweep_mdeg}`,
  `spline {layer, control_points_um, degree, closed}`. `rotation_mdeg ∈ [0, 180000)`,
  `start_mdeg ∈ [0, 360000)`, full ellipse `start = 0, sweep = 360000`; arc sweep keeps the
  fitted sign and is never 0 or ±360000.
* Typed reasons for `ok: false`: `ink_threshold_failed`, `insufficient_ink`,
  `insufficient_support`, `degenerate_seed`, `full_turn_arc`, `cannot_fit` (singular least
  squares, non-convergent/degenerate fit, fit endpoint rounding to zero size, arc shorter
  than 1 px, etc.). `notes` always explains which check failed.
* `notes` always include: calibration assumption, ink threshold/ROI summary, association
  radius, seed interpretation notes (bbox, Bézier conversion, closed spline), the fit summary
  (rounds, quantised curve) and any evaluation notes (samples outside ROI, fallback
  residuals, tolerance failure detail).

## Overlay (`overlay.png`)

Deterministic RGB PNG the size of the ROI crop:

* reference crop in grayscale (the ROI pixels themselves);
* **curve** 2 px thick: green `#22C55E` when `within_tolerance`, red `#EF4444` otherwise;
* **residual whiskers** from curve samples inside the ROI to the nearest ink pixel (magenta
  `#D946EF`, 1 px, at most 64 evenly subsampled samples, only where distance > 0.5 px);
* **ROI frame** blue `#3B82F6` (1 px around the crop);
* **seed curve** dashed orange `#F97316` on fit refusals (never drawn on success);
* **legend** box at top-left (dark background): verdict line (`FIT ARC OK` /
  `FIT ARC TOLERANCE FAIL` / `CHECK ELLIPSE OK` / ... or `FIT ARC FAIL` + `REASON <typed>` +
  `INK n SUP s MIN m`), `RMS x.xxPX MAX y.yyPX`, `COV c.ccc SUP s/n`; 5×7 bitmap font
  (A–Z, 0–9, `. / _ - : = % ( ) + ,`), unknown characters render as spaces. When the crop is
  smaller than 110×40 px the text box would hide the crop, so only a 6×6 px verdict swatch
  (green/red on a dark 8×8 tile) is drawn instead.

## Determinism and outputs

* No clock, randomness, hash-map iteration or locale dependence. Fixed iteration orders and
  counts everywhere. Byte-identical `result.json` and `overlay.png` for the same input and
  build (PNG encoding via `png` with fixed header fields only).
* `result.json` + `overlay.png` are written all-or-nothing: staged to sibling temp files,
  flushed/synced, then renamed with backups; a failure restores pre-existing files. Spec,
  calibration and image errors never create or touch the output directory.
* `f64` transcendental functions (`sin`, `cos`, `atan2`, `acos`, `hypot`) mean byte identity
  is claimed for the same binary/platform, not across different libm implementations.

## Honesty limits and what is deferred

* **One curve chain per call.** No whole-sheet vectorisation, no semantic labels, no
  curves-into-lines decomposition, no automatic seed detection: `fit` always needs a seed
  curve within the association radius of the stroke of interest. Ink from other strokes that
  happens to lie within the association radius of the curve is counted as support and will
  raise the residual honestly; there is no robust outlier rejection.
* **No skeletonisation.** Residuals measure ink pixels to the curve, so the stroke half-width
  is included (`rms_px` ≈ 0.9 px for a clean 3 px stroke at 4 px/mm). A thicker stroke can
  exceed a fixed `max_residual_px` even for a perfect centreline fit; the tool reports it
  rather than adjusting thresholds. Thin single-pixel raster lines are supported (see the
  real-crop experiment in the research note), but sub-pixel stroke centres are not recovered.
* **ROI is the measurement region.** Curve samples outside the ROI are not judged; ink
  outside the ROI is ignored. `check` can only say "this curve lies on ink here"; it cannot
  know that the ROI's ink was meant to be longer (use `support_points/ink_points` and the
  overlay to judge extent).
* **Seed quality matters.** Association radius defaults to `max(3 px, 0.5 mm)`; ink farther
  than that from the seed (e.g. a seed ending 6 px short of the stroke end) is not associated.
  Endpoints of fitted open curves (line, arc, ellipse arc, Bézier anchors, spline endpoints
  when sampled) follow the ink extent, so they include up to about half a stroke width of
  round end caps; they are not centreline-cap corrections.
* **Circle/arc/ellipse assume isotropic paper geometry** after calibration. `pixel`
  calibration is a uniform scale with flipped Y; `paper_rect` is an axis-aligned rectilinear
  map (pixel rect top-left ↔ paper top-left `(x0, y1)`) with no rotation or perspective.
  A skewed photograph needs a homography, which is not implemented.
* **Ellipse** fitting is algebraic conic (Halir–Flusser) + geometric Levenberg–Marquardt;
  full ellipses and arcs up to < 360° are supported. Very short arcs are ill-conditioned
  without a good seed; no degeneracy-to-line detection is attempted (the residual/coverage
  report shows it).
* **Bézier / B-spline** fitting uses linear least squares with chord-length (Bézier) or
  seed-projection (spline) parameterisation, deterministic reparameterisation rounds, and a
  geometric (orthogonal-distance) LM refinement stage. The dense geometric stage runs for
  up to 64 control points (a 2n×2n solve); larger splines use the alternating least-squares
  result only. Control points of a fitted spline are sensitive to sub-pixel
  reparameterisation even when the curve itself lies on the ink; the reported statistics
  measure the **curve**, which is what the command draws. The closed periodic B-spline
  convention (`t ∈ [0, n)`, uniform periodic weights) is defined here because the Blood
  entity implementation is a separate slice; verify once curves-slice lands in the core.
* **Image formats**: PNG required, JPEG/TIFF decode through `image`. Bitonal/anti-aliased
  PNGs work (Otsu handles both); no inverted drawings, no EXIF rotation, no multi-page TIFF.
* **Not implemented / deferred**: automatic seed initialisation, skeleton/centreline
  extraction, robust outlier trimming, homography / rotated `paper_rect` calibration,
  pixel-space output without calibration (refused by design), vector PDF/DXF input,
  multi-curve chains, arbitrary-knot or rational splines (degree > 3, weights), camera
  frames. None of the six requested models is deferred: line, circle, arc, ellipse, bezier
  and bspline all fit and check.

## Measured results

Host: Windows, worktree and cargo target dir on C: (`scripts/env.ps1`), cargo/rustc 1.101.0,
offline build. Details and the real-crop experiment are in
[docs/research/curve-trace.md](../../docs/research/curve-trace.md).

### Tests (debug, `cargo test --offline`)

55 tests pass, 0 failed (2026-12-31), test execution ≈ 6.8–7.3 s (wall 7.4–9.5 s incl.
cargo, two runs under different machine load):

| target | tests | time (run A / run B) |
|---|---|---|
| unit tests in `src/` (geom, calib, curve, fitcore, image, overlay, lib) | 33 | 0.23 s / 0.26 s |
| `tests/fit_tests.rs` | 13 | 4.30 s / 4.34 s |
| `tests/check_tests.rs` | 4 | 1.35 s / 1.39 s |
| `tests/cli_tests.rs` | 5 | 0.95 s / 1.29 s |

Coverage of the suite: synthetic raster fixtures for every model (3 px anti-aliased and
2.5 px hard-edged strokes, rotated/partial ellipses, bbox seeds, cubic Bézier, open cubic and
closed quadratic B-splines), parameter recovery bounds, statistics/confidence formula,
quantised-command statistics equal to `check` statistics, overlay dimensions/colours/
determinism, byte-identical repeat runs, anisotropic `paper_rect` calibration, refusals
(`insufficient_ink`, `insufficient_support`, `ink_threshold_failed`, `degenerate_seed`,
`full_turn_arc`, `cannot_fit`), half-stroke-width honesty (5 px stroke fails the 2 px
tolerance and passes at 3 px), speckle noise, `check` true/bad/under-covered/tight-tolerance
cases, entity parsing errors, CLI exit codes 0/1/2, missing-calibration refusal with no
outputs, spec validation errors, and PNG/RGBA-PNG/TIFF/JPEG decoding.

### Synthetic fit accuracy (520×400 px, 4 px/mm = 0.25 mm/px, 3 px anti-aliased strokes)

| model | fixture truth | measured error of fitted command | rms_px | max_px | coverage |
|---|---|---|---|---|---|
| line | (−40,10)→(40,60) mm | endpoints 172 µm / 172 µm, angle < 0.01° | 0.9164 | 1.543 | 1.000 |
| circle | center (0,42) mm, r 24 mm | center 1 µm, radius 16 µm | 0.9001 | 1.748 | 1.000 |
| arc | c (5,40) mm, r 28 mm, 30°+110° | center 50 µm, radius 29 µm, start 268 mdeg, sweep 673 mdeg | 0.8992 | 1.722 | 1.000 |
| ellipse (full) | c (0,42) mm, 32/17 mm, 30° | center 1 µm, 23 µm / 7 µm, rotation 19 mdeg | 0.8984 | 1.796 | 1.000 |
| ellipse (arc) | 30/18 mm, 20°, 30°+220° | center 2 µm, 8 µm / 7 µm, rotation 2 mdeg, start 1021 mdeg, sweep 1586 mdeg | 0.9100 | 1.684 | 1.000 |
| bezier | 4 control points, 100 mm span | control points 179 / 891 / 902 / 264 µm; curve deviation ≤ 0.5 mm (test bound) | 0.9028 | 1.703 | 1.000 |
| bspline open | 6 control points, degree 3 | control points 157 / 43 / 41 / 109 / 187 / 308 µm; curve deviation ≤ 0.4 mm (test bound) | 0.8974 | 1.656 | 1.000 |
| bspline closed | 5 control points, degree 2 | control points 418 / 238 / 144 / 158 / 175 µm; curve deviation ≤ 0.6 mm (test bound) | 0.8913 | 1.636 | 1.000 |

`rms_px ≈ 0.9 px` is the 3 px stroke half-width scatter, not parameter error. All rows have
`within_tolerance: true` with `max_residual_px = 2.0`, `min_support_px = 30`,
`min_coverage = 0.8`.

### Release timings (`cargo build --release --offline`, 5 runs, wall clock incl. process start)

| command (520×400 px ROI fixtures) | min | avg | max |
|---|---|---|---|
| `fit` line | 24.8 ms | 51.8 ms* | 157.6 ms* |
| `fit` circle | 32.6 ms | 36.1 ms | 43.6 ms |
| `fit` arc | 22.2 ms | 26.7 ms | 33.9 ms |
| `fit` ellipse (full) | 54.5 ms | 60.0 ms | 64.0 ms |
| `fit` ellipse (arc) | 36.4 ms | 43.3 ms | 48.2 ms |
| `fit` bezier | 42.9 ms | 45.2 ms | 48.2 ms |
| `fit` bspline open (6 ctrl, 3) | 254.6 ms | 324.5 ms | 569.3 ms |
| `fit` bspline closed (5 ctrl, 2) | 166.0 ms | 175.6 ms | 182.9 ms |
| `check` circle | 30.0 ms | 33.7 ms | 43.7 ms |

*The line row includes one cold first-run outlier (157.6 ms); the next-slowest run was 31 ms.
Release build from a cached target dir: 5.8 s; binary `scarpa-trace.exe` ≈ 2.0 MB.
