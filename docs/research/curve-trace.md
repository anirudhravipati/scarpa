# Curve trace tool — prototype results (`scarpa-trace`)

Implementation: `loop/trace/` (crate `scarpa-trace`), design
[docs/paper-loop/curve-trace-tool.md](../paper-loop/curve-trace-tool.md), usage and contract
[loop/trace/README.md](../../loop/trace/README.md). Measured 2026-12-31 on Windows, debug
tests and release binary built offline from the cargo cache with rustc 1.101.0.

## What works

* `scarpa-trace fit --spec SPEC.json --out DIR` and `check` with `scarpa.trace/1` specs,
  typed errors, exit codes 0/1/2, atomic `result.json` + `overlay.png` writes, deterministic
  bytes on repeat runs.
* All six models fit **and** check: `line`, `circle`, `arc`, `ellipse` (full + partial arc,
  explicit and `bbox_um` seeds), `bezier` (emitted as `drawing.spline.create`, degree 3, four
  control points) and `bspline` (open clamped and closed periodic, degree 1–3). Nothing among
  the six is deferred.
* Calibration: `pixel` (uniform scale + origin, Y flipped) and `paper_rect` (axis-aligned
  rectilinear map, assumption stated in notes). Missing calibration is refused with the typed
  error `calibration required` and no outputs. Fitting runs in paper space, so an anisotropic
  `paper_rect` still recovers paper circles/ellipses (tested with 250 vs 294 µm/px).
* Image input: PNG (required), TIFF and JPEG and RGBA PNG via `image 0.25.10`; Otsu ink
  threshold (dark-on-light) or fixed `ink_threshold`; ROI clamping.
* Statistics: `ink_points`, `support_points`, `coverage`, `rms_px`, `rms_um`, `max_px`,
  `within_tolerance`, `confidence`; measured on the **quantised command curve** so that
  `check` on the emitted command reproduces the fit's statistics exactly.
* Overlay: ROI grayscale crop, 2 px curve (green in tolerance, red otherwise), magenta
  residual whiskers, blue ROI frame, dashed orange seed on refusals, bitmap-font legend
  (a small verdict swatch instead of the text box when the ROI is under 110×40 px).
* Typed refusals with no command: `ink_threshold_failed`, `insufficient_ink`,
  `insufficient_support`, `degenerate_seed`, `full_turn_arc`, `cannot_fit`.

## Decisions worth knowing

* **`min_coverage` (default 0.8)** is an addition to the design note's `within_tolerance`
  formula (`rms/max ≤ tol` and `support ≥ min_support`). Without it, a curve that runs far
  past the ink end passed on residual alone; `coverage` is the fraction of the curve lying on
  ink. Lower it via `options.min_coverage` to accept partial overhang. Coverage measures
  curve→ink; how much ink the curve explains is in `support_points`/`ink_points`.
* **`fit` exit code** is 0 whenever `ok: true` (a command was produced; quality is
  `statistics.within_tolerance`, which can be false, e.g. a 5 px stroke at the 2 px default
  tolerance). **`check` exit code** is 0 only when `within_tolerance: true`; a negative
  verdict writes `result.json` (`ok: true`, `within_tolerance: false`) and exits 1.
* **Open-curve endpoints follow the ink extent.** Line endpoints are the extreme support
  projections onto the TLS line; arc/ellipse-arc start/sweep follow the support angular
  extent; Bézier `P0`/`P3` are pinned to the support cross-section centroid at each end of
  the seed parameter range; B-spline endpoints come from the LS fit. Endpoints therefore
  include up to ~half a stroke width of round caps rather than being cap-corrected.
  (Originally line endpoints were just the projected seed endpoints; a seed 0.5 mm off along
  the line left cap ink up to 3.2 px beyond the segment end, which made `max_px` fail for a
  geometrically perfect line. Ink extent fixed that and matches the arc/ellipse semantics.)
* **Free Bézier endpoints overhang.** With all four control points free, geometric LM slid
  the curve 8–9 mm past the ink at each end (coverage 0.92, extra stroke drawn by the
  command). Pinning endpoints to the ink extent fixed coverage to 1.0 and raised control
  point accuracy (demo: P0/P3 within 0.2–0.4 mm, interior controls ≤ 1.1 mm).
* **Geometric refinement for Bézier/B-spline.** Pure alternating "closest parameter + linear
  least squares" stalls at a reparameterised fixed point when chord length is a poor proxy
  for the Bézier parameter: on a 100 mm cubic it stuck 3–5 mm away in curve space with 3–
  5 mm control-point errors, and for B-splines it left 0.26 mm curve deviation. Adding an
  orthogonal-distance Levenberg–Marquardt stage (envelope-theorem Jacobian over control
  points, closest-point parameters recomputed each trial) removed the stall: Bézier curve
  deviation ≤ 0.08 mm in the unit fixture, control points within 0.9 mm; open B-spline
  control points within 0.31 mm. The LM stage is dense over `2n × 2n` and runs for `n ≤ 64`
  control points; larger splines keep the alternating result.
* **Residual = ink pixels to curve, no thinning.** `rms_px` includes the stroke half-width:
  a clean 3 px anti-aliased stroke fits at RMS ≈ 0.90 px (max ≈ 1.6–1.8 px); a 5 px stroke
  reports RMS ≈ 1.5 px, max > 2 px and fails the default 2 px tolerance while still producing
  a command — the intended honesty behaviour, shown by test.
* **`paper_rect` anisotropy**: `rms_px` is the pixel-space residual, `rms_um` the true
  paper-space residual under the rectilinear map; they differ by the local scale (not one
  global factor when X/Y scales differ).
* **Closed spline convention**: periodic uniform B-spline over the wrapping control polygon,
  parameter `t ∈ [0, n)`, `c(i+u) = Σ w_j(u) P[(i+j) mod n]` with cardinal degree-`p` weights.
  The curves-slice Blood implementation does not exist yet in this worktree; this convention
  must be reconciled when it lands.

## Deferred / not claimed

* No skeletonisation or centreline extraction (residuals carry half stroke width; sub-pixel
  centre recovery is not claimed).
* No automatic seed initialisation; a seed within the association radius (default
  `max(3 px, 0.5 mm)`) is required. Ink from other strokes within that radius counts as
  support (no robust outlier rejection).
* No homography or rotated `paper_rect`; no pixel-space output without calibration (refused).
* No multi-curve chains, semantic labels, vector PDF/DXF input, camera frames; no spline
  weights, custom knots or degree > 3; dense geometric refinement only for ≤ 64 control
  points.
* `spline` is not a valid `spec.model` value (the spec model names are `bezier`/`bspline`;
  check entities with kind `spline` use `model: "bspline"` or no model). `spec.model = arc`
  cannot produce a full turn: use `circle`. An arc seed within `2·margin` of a full turn is
  refused (`cannot_fit`) rather than guessed.
* Otsu on a flat ROI reports `ink_threshold_failed`, not `insufficient_ink` (zero ink pixels
  under a successful Otsu threshold is impossible; `insufficient_ink` arises with a fixed
  `ink_threshold` below the background).

## Measured accuracy (synthetic, 520×400 px, 4 px/mm, 3 px anti-aliased strokes, 30–100 ms fit)

| model | truth | fitted command error | rms_px | max_px | coverage |
|---|---|---|---|---|---|
| line | (−40,10)→(40,60) mm | endpoints 172 / 172 µm, angle < 0.01° | 0.9164 | 1.543 | 1.000 |
| circle | c (0,42) mm, r 24 mm | centre 1 µm, radius 16 µm | 0.9001 | 1.748 | 1.000 |
| arc | c (5,40) mm, r 28 mm, 30°+110° | centre 50 µm, r 29 µm, start 268 mdeg, sweep 673 mdeg | 0.8992 | 1.722 | 1.000 |
| ellipse full | c (0,42) mm, 32/17 mm, 30° | centre 1 µm, 23 / 7 µm, rotation 19 mdeg | 0.8984 | 1.796 | 1.000 |
| ellipse arc | 30/18 mm, 20°, 30°+220° | centre 2 µm, 8 / 7 µm, rot 2 mdeg, start 1021 mdeg, sweep 1586 mdeg | 0.9100 | 1.684 | 1.000 |
| bezier | 4 controls, 100 mm span | controls 179 / 891 / 902 / 264 µm; curve dev ≤ 0.5 mm (test bound) | 0.9028 | 1.703 | 1.000 |
| bspline open | 6 controls, degree 3 | controls 157 / 43 / 41 / 109 / 187 / 308 µm; curve dev ≤ 0.4 mm (bound) | 0.8974 | 1.656 | 1.000 |
| bspline closed | 5 controls, degree 2 | controls 418 / 238 / 144 / 158 / 175 µm; curve dev ≤ 0.6 mm (bound) | 0.8913 | 1.636 | 1.000 |

All rows pass `within_tolerance` at `max_residual_px = 2.0` (coverage gate 0.8, support ≥ 30).
The ~0.9 px RMS is the 3 px stroke scatter. A full 2 px `check` of each fixture passes; a
shifted line (5 mm off), an off-radius circle, an overlong curve inside the ROI (coverage
0.767 < 0.8) and tight thresholds (`max_residual_px = 0.3`) fail with exit 1 and red overlays.

## Real-crop experiment (manual, not a test)

Source: `build/paper-worker/wright-attempt/plan-render.png` (1680×1188, worker run from the
paper loop), a thin 1 px tan door-swing arc in the garage, ROI `[1312, 454, 1348, 488]`
(36×34 px), calibration `pixel 4 px/mm origin [0,0]` (arbitrary for geometry), seed three
user-picked points on the arc, `assoc_radius_px = 2.5`, `min_support_px = 10`:

* Otsu threshold 177, 59 ink pixels (the arc plus a few pixels of an adjacent dark wall end);
  39 support pixels; coverage 1.0; `rms_px = 0.5075`; `max_px = 2.0049` (> 2.0 by 0.005 px,
  one supported boundary pixel) → `within_tolerance: false` at the default 2.0 px; command
  emitted: arc centre (335.607, −121.095) mm, radius 6.025 mm, start 96.989°, sweep 80.902°.
* The overlay shows the red fitted arc lying on the thin stroke. The first attempt with three
  blind seed points ~5 px off the arc fit only 22 of 88 ink pixels and inferred a 13.7 px arc:
  the tool reported support 22 and `within_tolerance: false` rather than pretending; with
  seeds on the stroke it recovered the arc. This is the intended sensor behaviour (the worker
  chooses the trace and confirms; the tool measures).

## Tests and timings

`cargo test --offline`: **55 passed, 0 failed** in 6.8–7.3 s test execution (7.4–9.5 s wall,
two runs under different load): 33 unit (`src/`), 13 `tests/fit_tests.rs`,
4 `tests/check_tests.rs`, 5 `tests/cli_tests.rs`.

Release CLI timings (5 runs each, wall incl. process start, 520×400 px fixtures):
line 24.8–157.6 ms (avg 51.8, one cold outlier; next slowest 31 ms), circle 32.6–43.6 ms,
arc 22.2–33.9 ms, ellipse full 54.5–64.0 ms, ellipse arc 36.4–48.2 ms, bezier 42.9–48.2 ms,
bspline open (6 ctrl) 254.6–569.3 ms, bspline closed (5 ctrl) 166.0–182.9 ms, check circle
30.0–43.7 ms. The B-spline fit is dominated by the dense geometric LM refinement; it is the
only model above 70 ms. Release build 5.8 s (cached), binary ≈ 2.0 MB.

## Limits that remain

* Seeds must follow the stroke within the association radius; a seed endpoint 6 px off an ink
  end leaves the end cap unassociated (observed in test authoring: coverage stayed 1.0 but
  `max_px` reported supported boundary pixels at ~3 px and failed the 2 px tolerance, as
  designed).
* Start/end of an authored `check` curve can leave ink behind the start within the
  association radius; with the default 3 px radius that ink counts in `max_px` (up to 3 px),
  so a shorter-than-ink entity can fail residual even though its own samples all lie on ink.
* `max_px` is sensitive to stray ink or speckle near the curve (a single dark speckle pixel
  within the association radius can fail the default 2 px tolerance; use a looser
  `max_residual_px`, a fixed `ink_threshold` or a tighter ROI).
* Determinism is for the same binary/platform (`f64` transcendentals).

## Review-001 follow-up (2026-12-31) — trace findings fixed

All trace-crate findings from `docs/paper-loop/reviews/review-001-command-curves-trace.md`
were addressed in `loop/trace/` only (`loop/sense`, `loop/src`, `loop/eval` untouched by
this pass). The contract and exact limits are in `loop/trace/README.md`; test count is now
90 (55 unit, 13 fit, 4 check, 5 CLI, 8 hardening regressions, 5 seeded proptest).

- **P0-1 atomic writer (`src/atomic.rs`)**: rollback now removes only outputs newly placed by
  this call, restores every pre-existing target from its backup and **keeps** it (restored
  targets are never deleted), leaves a backup that cannot be restored in place with the old
  bytes, and cleans all temps. Unit tests inject placement and restore failures (including
  failure on the second output after the first was placed) plus a real directory target;
  old bytes are preserved byte-for-byte with no temp/backup leftovers.
- **P0-2 flattening (`src/curve.rs`)**: circles/arcs/ellipses use analytic chord counts with
  no minimum-step floor or clamping; splines are converted exactly to Bézier pieces via Boehm
  knot insertion and subdivided with de Casteljau until every interior control point lies
  within `sagitta_um` of the chord (convex-hull proof for every accepted chord). Curves that
  need more than 65 536 chords or depth 64 (e.g. a legal `r = 1e15 µm` circle/ellipse or a
  full-domain spline) are refused with typed `flatten_tolerance_exceeded` (`ok:false`, no
  command) instead of being flattened beyond tolerance. Closed periodic splines naturally
  end on their start (zero-length closing edge; endpoint never overwritten) and closed
  ellipse/circle closing edges are the regular final analytic step — no spurious closing
  chord. Unit tests verify the per-chord bound for sagittas 0.5–500 µm and high-curvature
  degree 1–3 splines, knot-insertion pieces against spline evaluation, and closed endpoints.
- **P1-2 nearest neighbours / work bounds**: segment BVH for point-to-curve nearest, kd-tree
  for nearest ink, binary-search arc-fraction sampling, and one paper-space flattening reused
  for pixel space. Ink budget `options.max_ink_points` (default 100 000, hard ceiling
  1 000 000) with typed `too_many_ink_points` (full count still reported, stored pixels
  bounded by the budget). Dense regression: 29 040-ink ROI checked with a 1024-control-point
  closed spline completes in well under a second (debug).
- **P1-3 image decode-after-size-check**: the image file size is capped at 64 MiB from file
  metadata before any parsing; header dimensions are then read without allocating a pixel
  buffer and checked against side ≤ 10 000 px and ≤ 25 MP before `decode()`; decode runs with
  `image::Limits` (`max_alloc` 256 MiB); common 8-bit layouts convert to luma without an
  extra full-size RGBA copy. A < 1 KB PNG declaring 20 000×20 000 px is rejected in < 1 s
  with a typed `image:` error naming the limit and stating it was rejected from its header
  before decoding; a 64 MiB + 1 byte file is rejected from metadata before parsing;
  corrupt/truncated PNG/JPEG/TIFF inputs are typed errors (tests, no panics). Working memory
  for an accepted 25 MP frame is ≈ 130 MB (8-bit RGBA) and ≈ 330 MB worst case (16-bit RGBA).
- **P1-6 spline fit O(n³)**: `fit` seeds are capped at 64 control points (typed spec error
  naming the cap); `check` still evaluates spline entities up to 1024 control points (tested
  with a 1024-point closed cubic drawn to its own raster, within tolerance).
- **P2 trace items**: dead `seed_c` removed from `fit_ellipse`; seed JSON is strict (unknown
  keys rejected) and bounded (coordinates ±1e15 µm, radii (0, 1e15] µm, angles ±1e9 mdeg,
  `points_um` ≤ 1024, Bézier exactly 4); option ranges bounded; named command objects
  require `version: 1`; entity metadata keys are documented as ignored; remaining non-test
  panics removed (overlay PNG encoding returns a typed `io:` error, result serialisation has
  a typed fallback, fitted-curve invariant and spec unwrap removed).

Release timings after the fixes are unchanged within noise (fit 17–60 ms for
line/circle/arc/ellipse/bezier, 138–250 ms for B-splines, check circle 20–41 ms); the
synthetic accuracy table is unchanged to within 0.01 px (see `loop/trace/README.md`).
