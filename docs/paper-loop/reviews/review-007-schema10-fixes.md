# Review 007 — Schema 10 Review 006 fixes re-review

Reviewer: independent re-reviewer (did not write this code). Range `e455452..dabf491`
(HEAD `dabf491`). Only this review file was written.

**Verdict: PASS.** P1-1 is fixed in product code, tests and eval, with no new P0/P1 defect
found. Several P2 leftovers from Review 006 remain (stale normative doc lines, UI/core odd-paper
tolerance mismatch, missing two-sheet Blood/UI/odd-paper tests, narrowed property-test inputs);
they are listed below and should be cleaned up, but none blocks the slice.

## Run vs inspected

**Run** in detached temp worktrees at `dabf491` and `e455452`, both removed afterwards, with
private Blood DBs (repo clean afterwards):

- `blood check --all-errors` → ok; `blood test --engine native` from `loop/` → **109/109 pass**
  (107 prior + 2 new: `plan_tests` cross-space test, `property_tests` cross-space property).
- `cargo test --offline`: `loop/eval` **72 lib + 3 CLI pass**; `loop/sense` **11 pass**;
  `loop/trace` **5 pass**; `loop/ui` **67 pass** (with `build/scarpa-loop.exe` built from `loop/`).
- `scarpa-eval --only sheets_loop --keep` → **15 steps PASS** (2.0–2.6 s); full harness →
  **9/9 scenarios, 106 steps, PASS** (11.6 s).
- Built old (`e455452`) and new (`dabf491`) loop binaries; SHA-256 old vs new renders identical on
  `ui0-model-sheet.scarpa` (layout1, A102), `plan-schema9.scarpa`, `plan-schema8.scarpa`, and
  `trim-paper.scarpa` layout1 single partial viewport (300×200 mm, 1:100).
- Added `vp2` (1:50, 30°, 120×90 mm) to that layout1 with the old binary: new render is
  byte-deterministic across two runs; vp2 drops e3–e6 (all conservatively outside the clip rect)
  and keeps e1/e2; vp1 block unchanged; SVG 12,307 → 7,879 B.
- `python scripts/oracle-guard.py --base origin/main --head HEAD` and
  `--base e455452 --head HEAD` → **CLEAN (0 oracle files)**.
- Inspected every diff in `e455452..HEAD`, docs, catalog text, tests and eval; did not run the
  desktop UI/window smoke or visually review screenshots.

## Per-item status

**P1-1 cross-space trim/extend — FIXED.** `trim_entity` refuses
`target_loc.space != cutter_loc.space` (`loop/src/plan.blood:1501-1502`), `drawing_extend` does the
same for boundary (`:2717-2718`); `space` is `0` for model and `sheet_index+1` for each sheet
(`:1297-1320`), so model↔sheet and two-different-sheet pairs both fail in both directions. Preview
and commit share these pure paths; batch/exec failures abort with no output and unchanged bytes
(verified in `plan_tests.blood` new test, `property_tests.blood:3044+`, and eval step
`verify.trim_extend_space_isolation`, `loop/eval/src/scenarios/sheets.rs:2060+`). Same-space
model/model and sheet/sheet trim/extend still succeed in all three suites; eval's six cross-space
pairs are real cases that would geometrically succeed under the old mixing. Catalog text updated
for `trim`, `drawing.trim`, `drawing.extend` (`plan.blood:5420,5617,5711`). Test gaps (P2-3 below):
no two-sheet Blood unit/property case (eval covers it) and no UI typed `TRIM`/`EXTEND` cross-space
Inbox test that Review 006 suggested.

**P2-1 stale comments / unused constant — MOSTLY FIXED, docs incomplete.**
`LEGACY_V9_SCHEMA_VERSION` removed; `scmb_plan.blood:1-42,787-795` and `plan.blood:1062-1070,5350`
corrected. But `docs/paper-loop/plan-file-format.md` still contradicts §8: line 26
`schema_version = 8`, line 49 section 2 `= 8`, lines 56-57 “bumps schema_version to 9 and appends
section id 8”, the section table has no section-8 row, and line 130 still lists `render` without
`--sheet` (explicitly requested in Review 006).

**P2-2 UI parser validation — MOSTLY FIXED, tolerance mismatch.**
`loop/ui/src/model.rs:411-442` rejects nonpositive/oversized root paper and missing/invalid sheet
paper (no root-paper fallback); `:446-507` validates viewport ids/duplicates, size/domain, centre
in page, rect inside page (i128-safe), model_center domain, scale 1..=1e9 and rotation
±360000, all typed; test `:1819+`. However the odd-paper rect rule at `:475,483` still accepts the
ceil centre `(w+1)/2`, while Blood now accepts only floor (`plan.blood:518-529`); a hand-crafted
export with a ceil-centred odd-paper viewport parses in the UI but is rejected by core, and
`docs/research/ui0-build.md:318` falsely claims “same odd-paper full-page floor/ceil tolerance as
`validate_viewport`”. Product-generated exports always use floor so normal paths are safe.

**P2-3 UI nits — FIXED with minor residuals.** `space_toggle_aria` gives stable Model/Paper names
without active-sheet data (`shell.rs:344-349`, used at status, test `:8147`). `SHEET NEW` now
requires exactly 2 or 4 tokens and names `missing height_mm` / `unexpected extra arguments`
(`:3487-3501`; test `:8082`). Tab strip is an `overflow_x_scroll` tracked-scroll container with
`‹`/`›` actions when >3 sheets, `switch_space` auto-scrolls the active tab
(`:1270,329-341,5874-5929`), and the simulated test `:8173` proves 24 tabs overflow, active-tab
auto-scroll, no errors, and clamped scroll actions. Residual: scroll buttons appear only when
sheet count >3 (narrow windows with ≤3 long tabs have wheel/auto-scroll only), and keyboard
focus-ring entries for tabs/scroll controls remain absent (documented).

**P2-4 SVG flatten cache + AABB cull — FIXED, perf sanity test absent.** Splines flatten once
per entity per render (`svg.blood:452-470`) and culling uses conservative model bounds (`plan.blood:4152-4164`)
transformed to paper AABBs (`svg.blood:162-178`). Culling is intentionally disabled for
single-viewport and full-page viewports (`svg.blood:498`), so legacy output is byte-identical
(verified above). Multi-viewport output is deterministic and culls only outside entities; curves
use containing boxes and text uses a rotation-safe square. No 20+-viewport sanity/perf test was
added, as Review 006 had suggested.

**P2-5 catalog arithmetic — FIXED.** `schema10-modelspace-sheets.md:69` now says 27+4 = 31.

**P2-6 odd-paper axis rule — CORE FIXED, tests/UI not aligned.** `viewport_axis_inside_page`
(`plan.blood:518-529`) accepts only exact rects plus the explicit floor-centred full-page
migration axis; ceil is rejected and documented at `:575-578`. No Blood test was added for floor
accepted / ceil rejected on odd paper (existing validation tests use even paper), and UI still
accepts ceil (above).

## New findings (all P2)

1. **Stale normative doc** (`plan-file-format.md:26,49,56-57,130`, missing section-8 row): schema
   10 readers contradict their own §8; add the row, update header/section values, remove the
   “later bumps to 9” sentence, add `--sheet`.
2. **UI/core odd-paper rule divergence** (`model.rs:475,483` vs `plan.blood:522`; doc
   `ui0-build.md:318`): drop the ceil branch and say floor only; add a typed-error test.
3. **Property-test narrowing in a mixed product diff** (`property_tests.blood:2919-2928,2995-3008`):
   random inputs were restricted to lines near the model centre/in page. Since culling is disabled
   for the single-viewport helper (`svg.blood:498`), the old inputs still pass; the narrowing
   unnecessarily loses far-from-centre/off-page transform coverage in the same diff as product
   code (the `Oracle-change:` commit line is mixed; guard is clean only because `loop/tests` and
   `loop/eval` are outside its oracle set).
4. **Test gaps from Review 006**: two-sheet cross-space trim/extend case in Blood
   `plan_tests`/`property_tests` (eval has both trim and extend pairs); UI typed cross-space
   `TRIM`/`EXTEND` Inbox error test; odd-paper floor/ceil Blood test; 20+-viewport perf sanity.
5. **Minor**: `show_scroll` only for >3 sheets; no test asserts the trailing `+` is exposed at
   max right offset (reachable in principle once the active last tab scrolls into view).

## Residual risks

- Desktop/window behaviour and the new/updated PNGs were not exercised/visually reviewed; tab
  reachability is proven only in the simulated GPUI test.
- viewport `locked` still has no enforcement semantics (pre-existing/documentation-only).
- Multi-viewport culling can drop a PROPOSED marker whose anchor lies just outside a partial
  viewport (marker is in px space, outside entity bounds) — sub-marker edge case only.
- `oracle-guard` remains blind to `loop/tests/**` and `loop/eval/**`; provenance separation for
  paper-loop oracle changes is still unenforced by tooling.
