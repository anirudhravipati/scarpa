# Review 002 — re-review of Review 001 fixes

Reviewer: independent re-reviewer (did not write the code).
Range: `0a8c26f..c4f45a9` (HEAD `c4f45a9`; commits `d2bcc7b`, `e241309`, `c4f45a9`).
Reviewed committed HEAD only (`git show HEAD:<path>` / `git diff`); uncommitted `loop/ui/` ignored.
Contracts/process read: `docs/paper-loop/reviews/review-001-command-curves-trace.md`,
`curves-slice.md`, `curve-trace-tool.md`, `team-process.md`, `AGENTS.md` (frozen oracle).

**Verdict: CHANGES REQUESTED** — all three P0 defects from Review 001 are substantially fixed and
the code/tests are green, but two issues remain: (1) `plan.blood` flattening still accepts chords
on a sampled flatness test, not a proof, and a concrete cubic counterexample silently exceeds the
50 µm sagitta bound by ~5.3%; (2) the frozen-oracle gap (Review 001 P1-5) is not fixed and the new
commits again changed existing test expectations in product commits with no `Oracle-change:`
declaration.

## Verified green (run vs inspected)

Built a detached worktree at `c4f45a9`, ran with a separate Blood `--db` and cargo target dir, then
removed it.

- `blood check --all-errors` → `ok: check`.
- `blood test --engine native --timeout 240` → 87/87 pass (was 52 at Review 001).
- `cargo test --offline` in `loop/sense` → all pass, 100 tests listed, including 11 proptest
  properties (0.15 s), DXF tests, image header-rejection tests.
- `cargo test --offline` in `loop/trace` → all pass, 90 tests listed, including `hardening_tests`
  8/8 (0.74 s), `property_tests` 5/5 (4.83 s), `fit_tests` 13/13, `cli_tests` 5/5.
- `python scripts/oracle-guard.py --base 0a8c26f --head HEAD` → CLEAN, but **"0 oracle files"**
  (the guard does not see `loop/**/tests/**`; see P1-5).
- Inspected (not run): eval harness/gpui, sense raster perf, README budget prose. `proptest` is
  pinned `=1.12.0` in both `loop/sense` and `loop/trace` `Cargo.toml`/`Cargo.lock`.

## Per-original-finding status

**P0-1 — trace atomic rollback data loss: FIXED.**
`loop/trace/src/atomic.rs:160-192` now rolls back in order: remove only placed outputs in reverse
order (`placed` is true only for temp→target renames actually performed), then restore every
backup and never delete a restored target, then clean temps only. A failed restore keeps the
backup file (old bytes preserved). Success deletes backups only after all placements. Tests cover
placement failure after first placement (`:261`), first placement failure (`:295`), mixed
new/pre-existing (`:320`), *restore* failure keeping both backups (`:349`), real directory-target
failure (`:398`, `:421`), duplicate targets / missing parent (`:439`). No data-loss path found.

**P0-2 — flattening bound / closed chord: PARTIAL (trace FIXED; plan still not provable).**
- Trace `loop/trace/src/curve.rs:490-625`: circle/arc/ellipse chord counts from proved bounds
  (`analytic_chord_count`, `:841-859`), spline Bézier pieces (`:936-997`) accepted only when every
  interior control point is within `sag` of the chord (`flatten_bezier_piece`, `:1019-1064`, convex
  hull ⇒ rigorous), typed `FlattenError` `flatten_tolerance_exceeded` when 65 536 chords or depth
  64 is hit, closed periodic splines end naturally on the start point, no overwrite/extra chord.
  Tests: high curvature (`:1526`), analytic bound (`:1608`), cap refusal (`:1671`), closed curves
  (`:1734`), plus `hardening_tests.rs:96,141`.
- Plan `loop/src/plan.blood:2684-2735`: cap/depth now return typed `PlanError.Unsupported` (no
  silent cap overrun) and closed curves pin the final endpoint to the first point without a
  spurious closing chord; `entity_length/area`, `report`, `svg.render` use checked paths
  (`:3060`, `:3119`, `svg.blood:342-356`) and `not_claimed` adds `flatten tolerance not achieved`.
  Tests at `loop/tests/plan_tests.blood:4004-4067`.
- **Residual defect:** acceptance is still a 4-point sample (`:2708-2718`: q1/qm/q3 at
  u = 0.25/0.5/0.75), not a bound. Cubic spline control points `(0,0) (0,118.52) (100,0) (100,0)`
  (a valid degree-3 clamped spline, one Bézier piece) gives deviation 49.99 µm at u=0.25 (max of
  the three samples) so the single whole chord is accepted, while the actual peak at u=1/3 is
  `4/9·118.52 = 52.68 µm` — a silent ~5.3 % violation of the declared 50 µm bound (affects
  length/area/intersections and the claim). The 512-sample property test permits `sag + 0.5`
  (`property_tests.blood:1606`), so this class is not caught by the suite. The trace-side
  Bézier control-point test is the pattern to reuse in Blood.

**P0-3 — coincident bulge-arc overlaps: FIXED (one residual edge case).**
`supports_coincide_f` (`loop/src/plan.blood:2866-2880`) uses a scale-relative ~1e-9 µm tolerance
(not 1 µm), and `coincident_curved_pair` (`:3565-3609`) now routes bulge-polyline vs circle/arc
(support coincide + arc overlap for arcs; full circle always) and bulge-vs-bulge pieces on one
support with positive overlap through the no-finite-hits + `not_claimed: coincident curved overlaps`
path (`pair_hits` `:4185`, `not_claimed_text` `:3653-3667`). Near-coincident distinct supports fall
through to normal two-circle intersections (`circle_circle_points_f`, radius-scaled tolerance)
rather than returning nothing. Tests `plan_tests.blood:4069-4118` cover bulge/circle, bulge/arc,
disjoint arc, two-vertex-decomposition bulge/bulge, near-coincident circle and bulge pairs (hits
returned as `proper`). Residual P2: a bulged polyline vs a full **ellipse** whose radii are equal
(circle-equivalent ellipse) is not treated as coincident (`coincident_curved_pair` only checks
circle↔ellipse), so it can report finite hits without the caveat.

**P1-1 — DXF closed clamped SPLINE: FIXED.**
`loop/sense/src/dxf.rs:1111-1160`: clamped direct splines are emitted `closed: false` with
`closed_clamped_splines` count and deterministic warning; non-uniform/rational clamped splines
flatten open (no closing chord); only non-clamped (periodic) vectors keep `closed: true`. Tests
`dxf_tests.rs:886-1097` check open clamped geometry (including P0==P4 case) and flattened open
non-uniform closed-flag case plus warnings.

**P1-2 — trace nearest-neighbour cost / ink budget: FIXED.**
`stats.rs` now builds a segment BVH (`PolylineIndex`) and ink kd-tree (`PointIndex`) once per
evaluation (`:123-126`), `point_at_fraction` is O(log n) binary search, flattenings are computed
once per curve in `ops.rs` (`:217`, `:290`, `:373`, `:866`); ink budget default 100 000 / hard
1 000 000 with typed `too_many_ink_points` before fitting (`spec.rs:15-16`, image ink extraction
stops storing at the limit while reporting the count). Tests: `hardening_tests.rs:248` (budget
refusal + raise), `:313` (29 040 ink × 1024-point spline under 30 s debug; 0.74 s observed for the
whole hardening file).

**P1-3 — image decode-after-size guard: FIXED.**
Trace `loop/trace/src/image.rs`: 64 MiB file cap, header-only `into_dimensions()` probe before
decode, 10 000 px side / 25 MP caps (`:18-27`, `:125-212`), `image::Limits` max width/height/alloc
(256 MiB) on the real decode, dimension re-check after decode; README states worst-case memory
(~130 MB). Sense `loop/sense/src/image.rs:116-155` checks PNG header dimensions and
`MAX_DECODED_FRAME_BYTES` (400 MiB) before allocating the buffer, decoder `png::Limits`; README
documents ~500 MB worst-case accepted peak. Tests: trace `hardening_tests.rs:407` (patched PNG
headers rejected fast), sense `image.rs` unit tests `rejects_oversized_png_header_before_frame_allocation`.

**P1-4 — intersection hit cap visibility: FIXED.**
`intersections_scan` returns `(hits, dropped)` (`plan.blood:4224-4265`) counting per-pair drops;
`not_claimed_text` appends `intersection count capped at 128 per pair (N dropped)` in
`not_claimed`/report/register (`:3653-3674`, `:5527`), and SVG uses `not_claimed` (`svg.blood:303`).
Test `plan_tests.blood:4120-4148` verifies 128 hits, 172 dropped, deterministic note, and absence
under the cap.

**P1-5 — frozen-oracle declaration and guard coverage: NOT FIXED.**
`scripts/oracle-guard.py` was not changed: `static_oracle_reason` still matches root `tests/**`
(`:200`) and the oracle list (`:49`) omits `loop/tests/**` and `loop/*/tests/**`, so the guard
reports "0 oracle files" for this range. The new commits still alter existing expectations in
product commits without an `Oracle-change:` line: `d2bcc7b` changes `catalog.len() == 21` (twice)
in `loop/tests/plan_tests.blood`, and `c4f45a9` changes the existing DXF closed-spline assertions
in `loop/sense/tests/dxf_tests.rs` in the same diff as `loop/sense/src/dxf.rs`. Commit messages
`d2bcc7b`, `e241309`, `c4f45a9` contain no declaration. Contract-forced or not, this is a direct
AGENTS.md frozen-oracle violation and the gap remains.

**P1-6 — B-spline fit O(n³): FIXED.**
Fit seeds are capped at 64 control points (`curve.rs:41`, `spec.rs:858-864`, typed spec error
naming the cap); `fitcore.rs:1093-1100` defensively rejects `seed.len() > 64`; check still handles
1024-point entities via linear-ish flattening. Test `hardening_tests.rs:185` checks cap refusal
for fit and 1024-point check acceptance.

**P1-7 — DXF caps / high-degree spline work: FIXED.**
`dxf.rs:48-61`: 64 MiB bytes, 2 M pairs, 200 000 entities; degree > 8 skipped with warning;
control points ≤ 1024, knots ≤ 2048, samples clamped 64..=4096 (so de Boor O(p²) is bounded by
p ≤ 8). Tests `dxf_tests.rs:1333` (high degree bounded time), `:1365` (caps warnings), `:1466`
(random malformed splines never panic/bounded).

## Property suites

All three are independent and contract-derived, not implementation mirrors:
- `loop/tests/property_tests.blood` (LCG as team-process specifies for Blood): independent
  B-spline evaluator (`:640`), exact2d laws, encode/decode/validation, move/rotate/accept/copy,
  preview==commit, intersection symmetry/on-curve/dedup, spline flattening + length. Genuine
  properties; 87 total tests pass quickly. Minor weakness: flatten checks allow `sag + 0.5` and
  sample 512 points, so as noted under P0-2 it misses the analytic/unproved plan bound.
- `loop/sense/tests/property_tests.rs` (proptest, fixed seed, bounded case counts 40/24/16):
  schema/JSON round-trip byte equality, old JSON without bulges, DXF LWPOLYLINE/ELLIPSE mapping
  against independently computed expected values (bulges, radii, rotation, angles), arbitrary
  bytes/strings/malformed DXF return typed errors and never panic, RDP/convex hull/homography
  invariants. Strong assertions (110 prop_assert), 11 tests in 0.15 s.
- `loop/trace/tests/property_tests.rs` (proptest, fixed seed; 8/6/6/5/3 cases): independent 3 px
  PNG rasteriser, real CLI fit→check→perturbed-check→determinism, fitted geometry vs truth in
  contract tolerances, missing calibration refusal with zero outputs. Real end-to-end properties,
  bounded at 4.83 s; Bezier cases are intentionally restricted to moderate non-looping cubics, a
  reasonable scope choice.

## New findings / residual risks

- **P1 (residual of P0-2).** `plan.blood:2708-2718` sampled flatness acceptance — concrete 52.68 µm
  chord claimed at 50 µm; must use a proved test (Bézier control points in convex hull as on the
  trace side) or tighten/certify the threshold.
- **P1 (existing P1-5).** Oracle guard gap and undeclared test-expectation edits in product
  commits.
- **P2 (new regression).** `loop/src/plan.blood:730` page-fit check flattens splines at
  **0.05 µm** with the same 16 384-chord cap. A valid spline within the 50 µm cap (e.g. a
  ~3 m-radius spline on a 6 m+ page needs ~540 chords at 50 µm but ~17 200 at 0.05 µm) is refused
  with `Unsupported (curve flatten)` by `render --paper`, even though plain `render` accepts it.
  Page containment does not need 1000× finer sagitta; use `CURVE_FLATTEN_SAGITTA_UM` or a
  bounding-control-point check.
- **P2.** Circle-equivalent full ellipse vs bulged polyline not in `coincident_curved_pair`
  (finite hits claimed, no `not claimed` caveat).
- **P2 (performance).** `not_claimed` / `register_line` recompute full intersection scans
  (`derived_count` calls `intersections`, then `not_claimed` calls `intersection_dropped_count`,
  each running `intersections_scan` including curve flattening). For batch/exec envelopes with
  many curved entities this multiplies O(n²) geometry work per command; consider threading the
  scan result or caching flattened curves.

Overall: P0-1 and P0-3 are clean, trace flattening is rigorous, the robustness P1s are genuinely
closed with real tests, and the property suites are a substantial improvement — but the plan-side
bound violation and frozen-oracle process gap need a small follow-up before PASS.
