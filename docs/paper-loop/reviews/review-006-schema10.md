# Review 006 — Schema 10 model space + sheets/viewports

Reviewer: independent reviewer (did not write this code). Range: `e3b0dc0..7fe86c0`
(HEAD `7fe86c0`). Only this review file was written.

**Verdict: CHANGES REQUESTED.** One P1 correctness defect in cross-space `trim`/`extend`
(silent wrong geometry), plus P2 documentation/UI/validation/perf nits. Everything else in the
slice is contract-conformant and verified green, including migration parity against a real
pre-change binary.

## Run vs inspected

**Run** (detached worktrees at HEAD and at `e3b0dc0` under `C:\Users\ravip\River Pilot\`, both
removed after; private Blood DB; shared cargo target; only review file left behind):

- `blood --db <private> check --all-errors` → exit 0; `blood test --engine native` → **107
  listed / 107 passed** (65 plan + 29 property + 13 exact2d).
- `cargo test --offline`: `loop/eval` **72 lib + 3 CLI pass**; `loop/sense` **11 pass**.
- `loop/ui`: first run `cargo test` failed **48/64** because the worktree had no
  `build/scarpa-loop.exe` (`locate_core`); after `blood build -o build/scarpa-loop.exe` at HEAD,
  **64/64 passed**. That dependency is acknowledged in `docs/research/ui0-build.md`; normal
  `scripts/loop-test.ps1` builds Blood first, so this is environmental, not a defect.
- Rebuilt `scarpa-eval --release` at HEAD and ran the full harness: **9/9 scenarios, 105 steps,
  PASS** (7.98 s), including `sheets_loop` (14 steps, 1477 ms).
- Built `e3b0dc0` Blood binary in a **fresh** Blood DB (shared DB reused a stale schema-10
  artifact) and diffed old/new report + SVG on `plan-schema8.scarpa` and `plan-schema9.scarpa`.
- Cross-space `trim` repro against the HEAD binary (see P1-1).
- `python scripts/oracle-guard.py --base e3b0dc0 --head HEAD` → CLEAN, 0 oracle files (the guard
  does not cover `loop/tests` or `loop/eval`; see provenance).
- Verified fixture headers: `plan-schema9.scarpa` schema 9 / 7 sections / 994 B, committed in
  `e3b0dc0` and unchanged in HEAD; `plan-schema8.scarpa` schema 8 / 7 sections / 446 B;
  `ui0-model-sheet.scarpa` schema 10 / 8 sections / 1299 B.

**Inspected only:** every file in `git diff e3b0dc0..HEAD` (Blood codec/commands/render/report,
tests, all eval diffs, all UI diffs, docs), catalog output (`31` commands, aliases unique), test
diffs for removed assertions, screenshots metadata (6 PNGs present; not visually reviewed),
`docs/research/ui0-build.md` deferred list. Did not run the desktop UI, native dialogs, or a
window smoke.

## Verified green

- **SCMB section 8 / header:** encoder emits schema 10, 8 sections, section 8 after `next_id`
  with spec field order; decoder requires 7 sections for schema 8/9 (migrates) and 8 for schema
  10, refuses schema > 10 `Unsupported`, schema 7 `not a plan file`, schema 0 invalid; canonical
  re-encode equality enforced for schema 10; legacy migration re-encode/round-trip self-check
  deterministic. String-table first-use/unused cases exist for schema 10 (`plan_tests:1218,1226`).
- **Validation:** ≥1 sheet, unique sheet ids/names tokens, paper positive/bounded, viewport id
  token/unique-in-sheet, rect inside paper (with odd-full-page rounding, see P2-6), w/h > 0,
  scale 1..1e9, |rotation| ≤ 360000, model_center bounded, paper entities page-fit, ids unique
  across model + all sheets, shared layers, model entities bounded ±1e15 and not page-jailed.
- **Migration:** schema 8/9 decode to default `layout1`/`Layout1`/old paper/empty entities/`vp1`
  full-page 1:1 at page centre, rotation 0, unlocked. Old-vs-new on both fixtures: report adds
  only `sheets 1` and `sheet layout1 ...`; SVG entity/register lines are **byte-identical**
  (14/14 and 7/7); only the `<svg data-sheet>` attribute and `<defs>` clip wrapper differ.
- **Commands:** `sheet.create/viewport.create/set/delete` validate, are pure/atomic, return
  typed errors, and work in preview/commit and `exec-batch`; `sheet_id` on all 7
  `drawing.*.create` (absent/null/"" = model, unknown/typed rejected); catalog has 31 entries
  with unique aliases (`SHEET`, `VPC/VPS/VPD`, `SH/VP` UI-side); preview==commit id prediction
  across model and paper spaces tested; batch with sheet commands tested.
- **Render:** transform `center + R(rot)·((p−model_center)/N)` matches contract sign (CCW y-up,
  SVG y-flip handled); π/2 exact branches; arc/ellipse/text add viewport rotation, radii/text
  height divide by N, bulge arcs scale radius and preserve sweep; clipPath rect is paper rect
  flipped correctly; viewports in declaration order, model culled by clipPath, no frames
  plotted, paper entities and titleblock on top, hidden layers emit nothing, PROPOSED ghost +
  marker preserved through viewports; default = first sheet; `--sheet` unknown typed; `--paper`
  validates rendered sheet paper entities + viewport rects and refuses typed with no output
  (CLI writes only after computing SVG).
- **Report:** `sheets <n>` + per-sheet lines after `paper`; aggregate `entities`/layer counts
  span model + sheets; lengths/areas span all confirmed entities; intersections computed
  separately per model/sheet space (no cross-space) with flattened id mapping; DERIVED matches
  printed rows; migrated plans' numeric lines unchanged.
- **UI:** schema-10 parse (with schema-9 synthesised default), real `[Model][sheets…][+]` tabs,
  sheet composition (white sheet at sheet paper, viewports transformed + AABB-culled +
  `ContentMask` clipped, paper entities after, no frames, hidden layers, PROPOSED paper token),
  space-aware hit-test/selection/marquee/snaps/drafting, `draw_args` adds `sheet_id` on all 10
  create call sites (8 tools + typed paths), MOVE/COPY/ERASE/ROTATE/TRIM/EXTEND/OFFSET/ACCEPT
  by id, `SELECT` cross-space tab switch, View scale `1:N`/`1:a (+k)`/`1:1`, `SHEET`
  LIST/USE/MODEL/NEW via `sheet.create`, `VPORT LIST` + honest deferred edits, PLOT passes
  `--sheet` on sheet tabs, `--sheet` startup helper, schema-9 example migration test (271
  entities, identity transform across all entities), prior P1/P2 safety tests all still present
  and passing.
- **Tests/property:** additions are genuine: seeded schema-10 round-trip across all 7 kinds in
  model + 1–3 sheets with 1–2 viewports each (SCMB + JSON + determinism), seeded invalid-shape
  refusals (15 cases), schema-9 fixture migration determinism, cross-space non-intersection
  property with report/derived assertions, move/rotate invariants on every paper entity kind,
  and viewport transform invariants checked against the contract formula through real SVG line
  attributes (scale 1:1/1:100, translation, centre, random rotation/scale). No removed
  assertions weaken thresholds; removed lines are contract-mandated schema-10 adaptations
  (schema 9→10 headers, catalog 27→31, clip wrapper, UI snapshot `view`→`space` + `sheets`).

## Findings

### P1-1 Cross-space `trim` / `extend` silently applies one space's coordinates in another

`loop/src/plan.blood:1480-1507` (`trim_entity`) resolves `target_loc` and `cutter_loc` across
model + sheets but never checks `target_loc.space == cutter_loc.space`; it feeds
`cutter.a_um/b_um` (paper µm on a sheet, or model µm) straight into `exact2d.trim` with the
target's coordinates. `drawing_extend` has the identical defect at
`loop/src/plan.blood:2688-2716` (`boundary_loc` vs `target_loc`). Confirmed on the HEAD binary:
from `ui0-model-sheet.scarpa`, added model line `e18` `(100000,0)-(100000,200000)` and layout1
paper line `e19` `(0,100000)-(420000,100000)`; `drawing.trim {target_id:"e18",
cutter_id:"e19", pick_um:[100000,200000]}` exited 0 and changed `e18` to
`(100000,100000)-(100000,200000)` — layout1 paper coordinates were treated as model space.
The contract says entities are found by id across spaces and transforms happen in the entity's
own space, but a cutter/boundary in a different space has no defined position relative to the
target; silently mixing coordinate frames produces wrong geometry for agents and for the UI's
typed `TRIM`/`EXTEND` commands.

**Fix:** after resolving locations, reject mismatched spaces typed, e.g. in `trim_entity`
`if target_loc.space != cutter_loc.space { fail invalid("trim: target '...' and cutter '...' must be in the same space (model or the same sheet)") }`, and the same for `extend`
(target vs boundary). Update the catalog descriptions, add Blood tests (model-target/sheet-cutter,
sheet-target/model-cutter, two-sheet pair, both trim and extend), a `sheets_loop` invalid case,
and a UI test that typed `TRIM`/`EXTEND` across spaces lands a typed Inbox error; UI pick-based
trim/extend already pick within the active space only.

### P2-1 `plan-file-format.md` §1–§7 still state schema 8 / 7 sections / schema 9 Unsupported

`docs/paper-loop/plan-file-format.md` calls itself normative but lines 16 ("accepts only schema
8"), 26 (`schema_version = 8`), 31 (`section_count = 7`), 42-43 (`schema > 8`), 48 (§2 value 8),
56 ("bumps schema_version to 9 and appends section id 8"), 130-134 (schema 8 reader), and
147-149 ("schema 9 → Unsupported" in required tests) contradict the actual schema-10 reader and
§8. Add section 8 row to the table, update header values and test bullets, and `--sheet` in the
CLI list. Also stale doc comments `loop/src/scmb_plan.blood:780-789` (says schema 9 / >9) and
`loop/src/plan.blood:1052-1059` (schema-9 encode/decode). `LEGACY_V9_SCHEMA_VERSION`
(`scmb_plan.blood:39`) is unused — remove or use in the schema-range check/message.

### P2-2 UI `PlanModel` silently accepts invalid sheet paper and does not validate rotation/rect

`loop/ui/src/model.rs:418` falls back to root `paper` when a sheet's own `paper` is present but
nonpositive (`Some(p) if p.width_um > 0 && p.height_um > 0` else root paper). The UI report
(`docs/research/ui0-build.md`, Schema 10 Parsing) says missing/invalid paper fails parse. Also
no `|rotation_mdeg| <= 360000` check (`:448`) and no viewport-rect-inside-sheet check
(`:435-449`); the core validates these so the product path is safe, but hand-edited/other JSON
bypasses the stated UI validation. Fix: when `rs.paper` is `Some`, require both dimensions > 0
else error; optionally mirror rotation/rect checks; add a test for invalid sheet paper.

### P2-3 UI nits: status accessible names, trailing tokens, tab-strip overflow

- `loop/ui/src/shell.rs:6729-6730`: both `st-model` and `st-paper` accessible names embed
  `active_sheet_desc`; on a sheet the Model button reads "Model space tab — sheet 'Layout1'
  …". Use each button's own description (Model tab vs active sheet page).
- `shell.rs:3456`: `SHEET NEW name 297 210 junk` accepts `tokens.len() >= 4` and silently
  ignores trailing tokens; require exactly 2 or 4 (LAYER NEW rejects trailing junk).
- `shell.rs:5836`: view tab strip is `overflow_hidden()` with no scroll; with several sheets the
  later tabs and the `+` button are clipped and unreachable by pointer/focus ring (ribbon caps
  at 3 with "+N more"). Add horizontal scroll/overflow affordance or wrap.

### P2-4 SVG sheet composition scales as O(viewports × layers × model entities)

`loop/src/svg.blood:418-436` renders every model entity into every viewport (per layer) with no
transformed-AABB cull; spline flattening (`render_entity_xf` → `flatten_entity_points_um`,
`svg.blood:330`) is recomputed per viewport. Output size and time multiply with viewport count;
the UI already culls (`loop/ui/src/viewport.rs:648-656`). Not a contract failure; consider
culling entities whose transformed AABB misses the viewport clip rect before emitting, and
flattening each spline once per render. Add a sanity case (e.g. 20+ viewports × hundreds of
entities) to keep the cost visible.

### P2-5 Contract catalog arithmetic: 32 vs actual 31

`schema10-modelspace-sheets.md:69` says "27 → 32 entries" but names exactly four additions
(`sheet.create`, `sheet.viewport.create/set/delete`). `commands --json` returns **31**, and
`loop/eval/src/command.rs:33` pins `EXPECTED_CATALOG_COUNT = 31` with the 27+4 derivation.
Implementation matches the named set; correct the contract text to 31 (or name a missing fifth
command if one was intended).

### P2-6 Half-micron out-of-page viewport accepted on odd-sized paper

`loop/src/plan.blood:170-179` accepts either floor or ceil centre for a full-width/height
viewport on odd-µm paper; the ceil branch (`center = (W+1)/2`) puts the rect 0.5 µm past the
paper edge although the contract says inside `0..paper`. Migration only needs the floor branch
(`default_sheet` uses `W/2`). Either accept only the migration default or document the ±0.5 µm
tolerance; test both branches.

## Provenance / independence

- Git cannot prove pod separation: commit `7fe86c0` contains product, tests, eval, UI and docs
  together. The commit message declares `Oracle-change: O-S10-1 schema-10 test/eval updates
  from independent test pod`.
- `scripts/oracle-guard.py --base e3b0dc0 --head HEAD` reports **CLEAN (0 oracle files)**
  because its frozen-oracle set covers core `tests/**` etc., not `loop/tests/**` or
  `loop/eval/**`. The rule is therefore unenforced for this slice by tooling; recommend either
  separate reviewed oracle commits or adding the paper-loop test/eval expectations to the guard.
- The schema-9 fixture was committed in the prior contract commit `e3b0dc0` and is unchanged in
  HEAD; schema-8 fixture predates the slice. Fixture tests are real.

## Residual risks

- Odd-µm paper migration: default viewport rect `[-0.5, W-0.5]` clips the rightmost 0.5 µm
  (integer coordinate at `x=W`); negligible but untested.
- Viewport `locked` has no enforcement semantics anywhere (stored/displayed; `sheet.viewport.set`
  and `delete` edit/delete locked viewports). Contract does not define lock behavior — document
  it.
- UI picking/snapping model entities through a viewport is deferred (documented); 3 new PNGs
  and 3 updated PNGs present, not visually reviewed.
- SVG rotation rendering is exercised for lines (90° test + property formula) but not for
  rotated arcs/circles/ellipses/bulge polylines/splines/text through rendered SVG.

## Missing from tests

- Cross-space trim/extend rejection (after P1-1 fix), model/sheet and sheet/sheet pairs.
- SVG render with a rotated arc/circle/ellipse/bulge-polyline/spline/text (only lines rotated in
  render tests); hidden layer inside sheet composition; two viewports on one sheet with
  overlapping rects (declaration order); multiple viewports with different scales in UI status.
- Schema-10 header `section_count` mutations (7 or 9), schema-10 section-8 id gaps, legacy
  schema-9 bytes with 8 sections; odd-sized paper migration parity.
- UI typed `ROTATE`/`TRIM`/`EXTEND`/`OFFSET` on paper entities (only MOVE/COPY/ERASE covered),
  invalid sheet paper parse (P2-2), `SHEET NEW` trailing-token rejection (P2-3).
