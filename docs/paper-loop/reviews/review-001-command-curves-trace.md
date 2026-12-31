# Review 001 — command envelope, curves slice, DXF curves sensor, eval scenarios, `scarpa-trace`

Reviewer: independent code-review subagent (did not write the code).
Range: `9888a3b..f70ed60` (HEAD of review = `c9f44c3`), read only from `git show HEAD:<path>` /
`git diff`; in-flight working-tree changes (`loop/src/plan.blood`, `main.blood`,
`loop/tests/plan_tests.blood`, `loop/{sense,trace}/Cargo.{toml,lock}`) were ignored.
Contracts read first: `v0-contract.md`, `plan-file-format.md`, `command-slice.md`,
`curves-slice.md`, `curve-trace-tool.md`, `team-process.md`, `ui0-backend.md`.

**Verdict: CHANGES REQUESTED** — three P0 defects (one data-loss bug in the trace atomic
writer; two honesty/correctness breaches of the curves contract) plus P1 robustness and
process findings.

## Verified green (actually run / confirmed)

- Built a detached worktree at `c9f44c3` and ran, with separate caches/DB:
  - `blood check --all-errors` → OK.
  - `blood test --engine native --timeout 180` → 52/52 pass.
  - `cargo test --offline` in `loop/sense` → 79 pass (38 lib, 9+21+11 integration).
  - `cargo test --offline` in `loop/trace` → 55 pass (33 lib, 4 check, 5 cli, 13 fit).
  - `python scripts/oracle-guard.py --base 9888a3b~1 --head HEAD` → CLEAN (but see P1-5:
    the guard's oracle list only covers root `tests/**`, not `loop/**/tests/**`).
  - Worktree removed afterwards. Not run: eval harness end-to-end, gpui-spike,
    sense raster perf, property suites (none exist at HEAD).
- Static confirmation (correct as implemented): schema 8→9 migration (`dec_entity`
  legacy branches, text tag 4→6, polyline bulges default empty, re-encode/self-check at
  `scmb_plan.blood:797-830`); canonical LEB128/zigzag/`-0.0` handling; bulge arc centre
  `h=(c/2)cot(θ/2)`, radius `c/(2|sin θ/2|)`, segment area `r²/2(θ−sinθ)` and signed
  shoelace; ellipse point/extent equations and quarter-turn canonicalisation; open-clamped
  and closed-periodic de Boor (plan and trace closed bases trace the same periodic locus);
  SVG arc flags: positive paper CCW sweep → `sweep-flag 0` with flipped Y, `large-arc`
  `|θ|>180000`, ellipse rotation `−rot` and `rotate` about centre — all correct; envelope
  strictness (unknown/duplicate keys, required keys, actor, version, command-in-catalog),
  `base_sha256`, preview/commit identical bytes and zero preview writes; CLI exit codes
  (1 typed, 2 usage) and no output on typed failure except the documented `check`
  out-of-tolerance case; trace calibration/origin maths (`pixel`, `paper_rect`), ROI clamp,
  Otsu, deterministic ordering, overlay bounds guards.

## P0 — must fix before done

**P0-1. `scarpa-trace` atomic writer deletes a restored pre-existing file on failure.**
`loop/trace/src/atomic.rs:129-143`: when placing entry `i` fails, the code restores the
backup with `fs::rename(b, &target)` (lines 133-137) and then executes
`let _ = fs::remove_file(&target);` (line 142). If `result.json` was renamed and
`overlay.png` failed (e.g. the old overlay is open in a viewer on Windows), rollback
removes the just-restored old overlay — data loss, directly contradicting the module doc
(«pre-existing targets are restored», lines 5, 60) and `loop/sense/src/atomic.rs`'s correct
pattern (which restores backups last and never removes a restored target).
Fix: delete the restored target only when no backup was restored; mirror the sense
implementation (remove placed outputs → restore all backups → clean temps) and add a
failure-injection test.

**P0-2. Flattening caps silently violate the declared 50 µm sagitta bound.**
`loop/src/plan.blood:32, 2182-2227`: adaptive flattening stops when
`segments >= MAX_FLATTEN_SEGMENTS` (16 384) or `depth >= 30` and still pushes the chord.
For an allowed ellipse `a = 1e15 µm` the true sagitta at 16 384 chords is ~1e9 µm, yet
`entity_length_um`/`entity_area_um2`/intersections and SVG report it as flattened at
`CURVE_FLATTEN_SAGITTA_UM = 50` (`curves-slice.md:57-63`). Worse, for closed curves line
2225 overwrites the last point with the first, so a cap-terminated arc gets a spurious
closing chord. The same overclaim exists in `loop/trace/src/curve.rs:26, 412-478, 756`
(«so every chord's sagitta is ≤ sagitta_um», clamped to `MAX_SAMPLES = 65_536`; ellipse
step floor `1e-5`).
Fix: make the flatteners return the achieved tolerance / a `truncated` flag; refuse typed
(or at least surface `not claimed: flatten tolerance not achieved` and a report/result
note) when the cap is reached before `tol`; never emit the 50 µm claim when it was not
achieved. Cap-derived values must be marked, not silently presented as tolerance-bounded.

**P0-3. Coincident bulge-arc/circle and bulge-arc/bulge-arc overlaps are silently dropped.**
`loop/src/plan.blood:3340-3352, 3375-3387`: if two support circles are within 1 µm of
coincident (`dc <= 1.0 && |r1-r2| <= 1.0`) the functions return **no hits**, yet
`coincident_curved_pair` (`2915-2950`) / `entity_can_overlap_curved` (`2946`) never
consider a bulged polyline against a circle/arc, so `not_claimed` (`2978-2992`) does not
add `coincident curved overlaps`. A circle drawn on a bulged arc's support therefore
reports 0 intersections and no caveat; conversely two genuinely distinct arcs with centres
0.9 µm apart and radii differing 0.9 µm are also silently dropped.
Fix: give each bulge arc an exact support key (quantised centre/radius) and treat same-key
pairs through `coincident_curved_pair` → `not_claimed`; for the near-coincident but not
identical case compute the normal two-circle intersections (or use a tolerance far below
1 µm scaled by radius) instead of returning nothing.

## P1 — fix in this or the next slice

**P1-1. DXF closed clamped SPLINE is imported with a different geometry.**
`loop/sense/src/dxf.rs:915-923`: any degree 1..3, unit-weight, clamped-uniform knot vector
is emitted as `Entity::spline(..., closed)` whenever DXF flag bit 1 is set. In the plan
(`curves-slice.md:29-35`) `closed` means *periodic wrap over the control polygon*, not a
clamped spline with closed flag; a DXF closed clamped cubic with `P0 == P3` becomes a
different curve without a warning (and `flatten_spline`, lines 1044-1075, closes it with a
straight chord instead of the true end-to-end segment). Fix: emit an **open** spline when
knots are clamped (or flatten to polyline with `approximated: "closed clamped spline"`),
and only keep `closed: true` for periodic/non-clamped knot vectors; test with a closed
clamped DXF spline whose geometry is checked after import.

**P1-2. Trace measurement is unbounded brute force on arbitrary inputs.**
`loop/trace/src/stats.rs:82-91, 128-146, 175-190`: `associate` calls `Sampled::nearest`
(linear scan over all curve segments) for every ink pixel, and coverage calls
`nearest_ink` (linear scan over **all** ink) up to 20 000 times. With the allowed 100 MP
image (say a noisy 1000×1000 ROI = 1e6 ink px, curve flattening 6.5e4 segments) this is
~1e10–1e11 distance evaluations; no timeout and no work cap. Fix: grid/bucket index over
ink and curve segments (or sort + binary search for nearest), and enforce a typed budget
(max ROI/ink points, max samples, or work estimate) with `ok:false`/typed refusal; also
cache `Curve::sample` results per entity in the trace ops.

**P1-3. Image size guard runs after full decode.**
`loop/trace/src/image.rs:51-66`: `reader.decode()` runs before the 8×8 / 20 000 px / 100 MP
check; the 100 MP limit permits ~400 MB RGBA decoded + ~400 MB `to_rgba8` + 100 MB luma
(~900 MB peak), and the only decode-time bound is the `image` crate's non-strict 512 MiB
default `max_alloc`. Fix: read dimensions first (`into_dimensions()` / `with_limits` with
explicit `max_image_width/height` and `max_alloc`) and reject before allocating; lower the
pixel cap or state the memory budget in the README.

**P1-4. Intersection cap truncates silently.**
`loop/src/plan.blood:35, 3561-3567`: hits beyond `INTERSECTION_HIT_CAP = 128` per pair are
dropped with no note; `curves-slice.md:66-67` accepts a cap only «with a typed refusal or
truncation note». A flattened ellipse crossing a dense spline easily exceeds the cap and
`report`/SVG/register say nothing. Fix: count dropped hits and append e.g.
`not claimed: intersection count capped at 128 per pair (N dropped)` (or refuse typed).

**P1-5. Existing test expectations were changed in the product commit with no oracle declaration.**
Commit `22c0cac` (curves product code + tests in one diff) modifies `loop/tests/plan_tests.blood`
(schema-9-unsupported → schema-10, `catalog.len() == 19` → 25, report entity lines,
`catalog[11].args`) and deletes the DXF «nonzero bulge rejected» expectation in
`loop/sense/tests/dxf_tests.rs`, with no `Oracle-change:` line in the commit message.
`oracle-guard.py` reports CLEAN only because its list covers `tests/**` and not
`loop/tests/**` / `loop/sense/tests/**`. Even though the changes are contract-forced, the
frozen-oracle rule requires a separate, declared, reviewed oracle change. Fix: move DFS
test edits into a declared `Oracle-change:` commit/PR section reviewed by someone else,
and add `loop/tests/**`, `loop/*/tests/**`, `loop/tests/fixtures/**` to the guard's list.

**P1-6. B-spline fit with up to 1024 control points is O(n³) dense.**
`loop/trace/src/fitcore.rs:909-946, 1077-1155`: `solve_spline_ls` builds dense `n×n`
normal equations and Gaussian-eliminates them, up to 5 reparameterisation rounds × 2
solves; at `n = 1024` (accepted by `spec.rs` and the entity contract) that is ~10^9+
flops and ~8 MB per matrix (plus temporary `a`), i.e. tens of seconds per valid request.
Fix: banded normal equations (basis width ≤ 4) or cap the seed control points for `fit`
with a typed refusal/normalisation warning; document the limit.

**P1-7. DXF parser has no input/entity caps; high-degree SPLINE flattening is expensive.**
`loop/sense/src/dxf.rs:926-941, 1044-1075`: a spline with degree `p <= n-1` but large
(e.g. p = 1000, n = 1001 control points, 2002 knots ≈ small ASCII file) bypasses the
uniform path and is flattened with de Boor O(p²) per sample × up to 4096 samples (~4e9
ops). DXF input has no byte/entity/point cap and `parse_pairs` copies the whole file three
times (normalised text + lines + `String` values). Fix: cap degree (e.g. ≤ 8) and
input/entity/control-point counts with typed refusals, and avoid the full-text copy.

## P2 — later

- **Docs/dead code:** `loop/src/scmb_plan.blood:308` still says «schema-8 `.scarpa` bytes»
  (it writes schema 9); `loop/trace/src/fitcore.rs:531-548` computes `seed_c`, discards it
  and the comment claims a plausibility filter that does not exist; `loop/src/plan.blood`
  `validate_unused_fields`/`validate_entity_geometry` are fine but `rotate/start_mdeg` on
  arc/ellipse remain unbounded i64 (trig precision loss near 1e18 mdeg) — normalise or
  bound angles in validation.
- **Trace spec strictness:** `loop/trace/src/spec.rs:358-470` ignores unknown top-level and
  seed keys (README documents this for top-level only); `parse_entity_json` ignores
  unknown entity args and accepts a command object without `version`. Prefer strict
  rejection (or document all three).
- **Polyline duplicate vertices / bulge on zero-length segment:** `drawing.polyline.create`
  (`plan.blood:1577`) allows consecutive duplicates and a bulge on them;
  `bulge_pieces` (`2307-2329`) silently skips zero-length segments, dropping the bulge
  from length/area/intersections while validation accepts it. Reject duplicate
  consecutive vertices (or non-zero bulge on a zero-length segment) explicitly.
- **SCMB decode memory amplification:** `loop/src/scmb_plan.blood:519-529, 895-919` bounds
  counts only by remaining *bytes*, not by minimum encoded size per record; a ≤256 MB
  crafted file can request tens of millions of `Entity`/`str` entries before failing.
  Bound `count` by `remaining / min_record_bytes` (e.g. ~20 bytes/entity, 1 byte/string).
- **DXF layer tokens:** `dxf.rs` `layer_of` passes arbitrary layer names through; Blood's
  `validate_sensed` requires ASCII tokens, so a DXF layer like `Walls - 1` makes
  `import-sensed` refuse the whole file. Sanitise with a deterministic mapping + warning.
- **Licence/attribution:** `examples/paper/architects/NOTICE.md` + manifest cover the
  HABS TIFs, IBM Plex OFL licence is included under `loop/experiments/gpui-spike`, and the
  new trace deps (`image` MIT/Apache) are pinned in `Cargo.lock`; no issue found, but note
  ~20 MB of binary TIFF/`.scarpa` fixtures in git without LFS (repo weight).
- **Eval assertion weakness:** `loop/eval/src/scenarios/curves.rs:1054,1063,1104` checks
  full-ellipse length only within `[2πb, 2πa]`, open-spline length only `> chord`, and
  closed-spline area only `> 0`; assert against an independent numerical reference
  (Ramanujan/Romberg or very fine sampling) and add a negative-bulge (clockwise) area/arc
  case.

## What is missing from tests

- **Property suites** (required by `team-process.md` from UI-0; none at HEAD): encode→
  decode→encode byte equality incl. schema 8→9; bulge/ellipse/spline length/area
  translation/rotation invariance; intersection symmetry + point-on-curve; preview vs
  commit state/hash equality; accept idempotence; validation refuse-invalid.
- **P0 regressions:** trace atomic rollback with a forced rename failure preserving the
  old target; flatten cap behaviour (huge ellipse/spline must flag or refuse, never claim
  50 µm); coincident bulge-arc vs circle/arc → `not_claimed`; near-coincident distinct arcs.
- **Curves geometry:** SVG flags checked by parsing/rasterising (current tests look for
  substrings only); negative sweep ellipse/arc; reversed or rotated-equivalent splines as
  overlaps; hit-cap truncation note; closed spline area/length against reference.
- **Schema 8 fixture:** confirm the committed fixture exercises both a polyline and a text
  (tag remap) and that `export-json` shows `bulges_mdeg: []` and defaults for migrated
  entities.
- **Trace robustness:** oversized/decompression-bomb image, large ink/segment counts
  (budget/typed refusal), 1024-point spline seed fit, closed spline fit checked against
  Blood's periodic spline (cross-tool agreement), `fit` bad-quality (`within_tolerance:false`)
  exit-0 contract, atomic-writer failure, `check` with entity JSON lacking `layer`.
- **DXF:** closed clamped SPLINE shape; degree > 3 with large n; BOM/CRLF/odd spacing
  already partly covered; layer names with spaces/unicode; warning order determinism.
