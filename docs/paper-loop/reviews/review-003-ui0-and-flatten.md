# Review 003 — UI-0 shell and plan flattening fix

Reviewer: independent code reviewer (did not write the code).
Range: `81111fd..f564ae5` (HEAD `f564ae5` = UI-0 shell + property tests; `d3a96df` = plan
flattening fix). Reviewed the committed tree only; no product code, test or script edited.
Contracts read: `DESIGN.md`, `PRODUCT.md`, `docs/paper-loop/ui-plan.md`, `decisions.md`,
`team-process.md`, `AGENTS.md`, `docs/research/ui0-build.md`, Review 002.

**Verdict: CHANGES REQUESTED.** The flattening fix is rigorous and green; UI-0 is a real,
broad, mostly honest shell with good tests and themes, but file handling has three data-safety
defects (failed OPEN corrupts the working copy and lets a later SAVE overwrite the previous
valid plan; SAVE is non-atomic over the destination; NEW/OPEN silently discard unsaved edits),
plus several concrete UI/accessibility mismatches below.

## Verified green (run vs inspected)

Detached worktree at HEAD `f564ae5` (`scarpa-review-003`, separate Blood `--db`); removed after.

- **Blood** (worktree): `blood check --all-errors` → `ok: check`; `blood test --engine native
  --timeout 240` → **90 listed / 90 executed / 90 passed**, 0 failed, 14.2 s. Rebuilt the core
  binary from HEAD into a temp path (`blood build -o ...`) and ran the UI suite against it.
- **UI** (`loop/ui`, `cargo test --offline`): **41 passed, 0 failed** in 21.9 s (39 pure unit
  tests + 2 `#[gpui::test]` simulated-window suites), both against the existing
  `build/scarpa-loop.exe` and against the freshly built HEAD binary. Build emits 27 warnings
  (dead code incl. unused `display_grips`, `ZoomEntity`, `fmt_pt`, `shortcut_toggle`).
- **Oracle**: feature-branch `scripts/oracle-guard.py --base 81111fd --head HEAD` → CLEAN,
  "0 oracle files". Running the `chore/oracle-guard-loop` guard (commit `1773742`) on the same
  range → CLEAN, 2 additions only (`loop/tests/plan_tests.blood`,
  `loop/tests/property_tests.blood`, both appended at EOF, 0 changes). No existing check
  changed, deleted, loosened or re-pinned; property tests are append-only. `loop/ui/tests/`
  does not exist (UI tests are inline `src` `#[cfg(test)]`, outside the oracle glob).
- **Independent checks run**: Python reimplementation of Blood's open/closed spline evaluators
  vs the new Bézier pieces: max error 1.35e-13 over degrees 2–3, n=3..9, random controls;
  500 random full/partial/reversed ellipses vs dense sampling: worst deviation 49.96 µm
  (bound holds). Performance sanity on HEAD binary: 1024-control-point open spline
  import 37 ms, report 111 ms, render 138 ms; closed 1024-point 34/19/25 ms.
- **Inspected only**: sense/eval/trace crate tests (unchanged files), the screenshots and
  capture scripts, README/build docs. Did not run the desktop window.

## Flattening fix (d3a96df) — verified, no P1/P2 blocking issue

- `spline_insert_knot` (`plan.blood:2683`) is correct Boehm insertion; open clamped
  (`:2745`) raises interior knots to multiplicity p and yields `n-p` Bézier pieces; closed
  periodic (`:2788`) refines each wrapped span at knots p and p+1; both match
  `spline_open_point`/`spline_closed_point` numerically (my check above) and in property tests.
- `flatten_bezier_pieces_checked` (`:2886`) accepts a piece only when every interior control
  point is within tol of the chord; convex hull + convex distance proves the bound. Caps fail
  typed `Unsupported (curve flatten)`; closed curves pin the last point to the first without a
  spurious chord. `bezier_split` is standard de Casteljau. `flatten_ellipse_checked` (`:2951`)
  uses the analytic bound `a·h²/8` with `h ≤ sqrt(8·tol/a)` (or π/2 when tol ≥ a), min 8/2
  chords, typed cap refusal; full ellipse endpoints pinned to first. Verified above.
- Counterexample: `plan_tests.blood:4214+` checks exact endpoints, dense deviation ≤ 50.01 µm
  on the 118 µm cubic (old code accepted one chord), closed cubic/quadratic closure, checked
  length/area, and huge-curve typed refusal + `not_claimed` "flatten tolerance not achieved".
  Property tests (`property_tests.blood:1930-2281`, independent dense reference + fast sound
  bound) cover 6 integer counterexamples, 8 seeded open/high-curvature cubics, 8 closed
  cubics, 8 full/partial ellipses, huge spline/ellipse. They also allow `sag + 0.05` (reasonable
  numerical slack; new tests, nothing weakened). `plan_has_flatten_failure` still surfaced in
  `not_claimed`; report/render/intersections/page-fit all call the checked 50 µm path; SVG
  validates first then uses the unchecked helper consistently.
- Review 002 page-fit P2 is fixed: `validate_entity_in_page` (`plan.blood:729-737`) now flattens
  at 50 µm with 50.2 µm slack instead of 0.05 µm. Minor residual: chord point allowed 50.2 µm
  outside plus 50 µm sagitta means a curve can be accepted up to ~100 µm beyond the page; note
  for later precision, not blocking.
- Degree 1–3 is validated (`plan.blood:659`), so the p>3 refusal is unreachable in valid plans.

## Findings

### P1 — data safety (blocking)

**P1-1. Failed OPEN poisons the working copy; a later SAVE overwrites the previous valid plan.**
`shell.rs:639-683` does `fs::copy(path, &self.work_plan)` (`:648`) and only then validates via
`load_working()` (`export-json` + `report`). On failure (`:681`) it reports the error but leaves
`self.plan`, `doc_path`, `dirty` as the previous document while `work_plan` now holds the bad
bytes. Pressing Save (`save_to`, `shell.rs:1124-1142`) reads that bad `work_plan` and
`fs::write`s it over the previously opened `.scarpa`. Fix: copy to `open.next.scarpa`, run
`export-json`/`report`/`PlanModel::from_json` on the candidate, and only on success swap
working copy + state (atomic replace); on failure delete candidate and leave everything
untouched. Never update `work_plan` from an unvalidated source.

**P1-2. SAVE and working-copy replacement are not atomic.** `save_to` (`shell.rs:1133`) writes
directly over the user's destination with `fs::write`; a crash, power loss or disk-full mid-write
truncates/corrupts the only saved plan. `write_working` (`shell.rs:986-993`) removes the existing
`working.scarpa` before `fs::rename`, so a rename failure loses the working plan (and
`do_undo`/`do_redo` then record `unwrap_or_default()` empty bytes at `:1070`, `:1101`). Plot
(`plot_to_svg`, `:1144-1175`) also writes the SVG directly with no temp/replace. Fix: write to a
temp file in the destination directory, flush/sync, then atomically replace (Windows
`ReplaceFileW`/`MoveFileExW(..., REPLACE_EXISTING)` or backup-and-restore); keep the old file on
any failure; use the same helper for working copy and SVG output. The comment "swapped in
atomically" (`core_link.rs:6`) is not true of the caller.

**P1-3. NEW and OPEN silently discard unsaved edits.** `new_blank` (`shell.rs:609-637`) and
`open_plan_path` (`:639-683`) replace the plan and clear undo/redo/selection/inbox even when
`dirty == true`; QAT New/Open (`:4055-4056`) and Ctrl+N/Ctrl+O are always enabled with no
confirmation or even echo warning. The deferred list mentions only quit-with-unsaved-changes;
this loses unsaved work through ordinary commands. Fix: when `dirty`, require confirmation
(the one modal the plan allows) or refuse typed `NEW`/`OPEN` with a plain error naming the
modified state and offering `SAVE`/`!` override; disable or guard QAT New/Open accordingly.

### P2 — concrete defects / UI quality

1. **Dark-theme Paper mode makes near-white layers vanish.** `theme.rs:165-171`: on paper,
   `lum > 0.72` returns `theme.ink`; in dark theme that is `#c0caf5` on `#f7f7f2` paper =
   **1.5:1** contrast (light theme `#4c4f69` = 7.4:1 works). Fix: use a fixed dark paper ink
   (e.g. `#1B222A`) for high-luminance layers on paper regardless of theme; add a test.
2. **Grip cap claim is false; 1024-point spline paints 1024 grip quads per frame.**
   `viewport.rs:569` calls `grips(e)`; `display_grips` (`model.rs:852`) is dead code, while
   `ui0-build.md:75` claims "capped for very dense splines". Fix: use `display_grips` and also
   skip grips for entities on hidden layers (`viewport.rs:567-583` currently draws grips even
   when the layer is invisible).
3. **Palette headers get no visible focus ring.** `focus_items` (`shell.rs:418-455`) includes
   `palette-header-*`, but `palette_section` (`:4687-4757`) never consults `KB_FOCUS_ID` / uses
   `ui_btn`, so Tab focus on the four headers is indicated only by the command-line prompt, not
   a 2 px ring on the control (contrary to `ui0-build.md:179-181`). Fix: render focus state for
   headers or build them with `ui_btn`.
4. **Accessibility gaps beyond the deferred OS-focus caveat.** Viewport canvas
   (`shell.rs:4446-4462`) and command-line canvas (`command_line.rs:657-662`) carry no AccessKit
   role/label; clickable inbox rows (`shell.rs:5116-5123`) and selection-cycling rows
   (`:5248-5261`) have no role/tab_stop and no keyboard selection path (Tab ring cannot reach
   them; Enter cannot pick a cycling row). Disabled Undo/Redo remain `Role::Button`+`tab_stop`
   with no disabled state, and the focus ring is a 2/3 px border swap (layout-affecting), not
   the DESIGN "primary at full strength with 2 px offset".
5. **Contrast and scale below the DESIGN/PRODUCT AA bar.** Measured: light `ink_muted #6c6f85`
   on panel/chrome `#e6e9ef` = **4.06:1** (used pervasively at 9.5–10.5 px, below 4.5:1);
   light focus/primary `#7287fd` on panel/canvas = **2.62 / 2.81:1** (below 3:1 for focus
   indicators); dark PROPOSED `#7c3aed` on canvas = 3.00:1 (panel 2.68:1) for 1.25 px dashed
   strokes; dark primary selection `#7aa2f7` on white paper = 2.34:1; selected text is recoloured
   with no halo/outline (`viewport.rs:534-539`). Tokens match `DESIGN.md` verbatim, so this is a
   design-token issue the implementation should raise/handle (e.g. darker paper/selection ink,
   full-strength labels, larger text). Many chrome labels are 9–10.5 px and rows 18–23 px vs
   DESIGN's 11–13 px / 24–32 px compact density; panel titles lack the specified tracking.
6. **Promised surfaces missing and not in the deferred list.** Right-click status toggle
   settings; palette dock/auto-hide/close (only collapse exists, `:5200-5233`); Properties
   `DECLARED`/rule-id/`not claimed` fields (only "DERIVED" tags on some lengths; spline says
   "(sampled)", bulge-polyline length does not); status "scale" shows the camera zoom (`1:2`,
   `camera.rs:106`) unlabelled, not annotation/plot scale; register chip abbreviates
   `DERIV/EST/PROP` and omits `not claimed` visibly (`shell.rs:5364-5367`, `:4093`), while
   PRODUCT calls the wording binding (`FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`);
   `Paper` replaces the promised `Layout1` vocabulary (honest for UI-0 but state it).
7. **Undo/redo misses current layer and dirty baseline.** Snapshots omit `current_layer`
   (`shell.rs:1020-1025`); `LAYER NEW` sets it locally (`:2721-2724`), so undoing layer creation
   leaves `current_layer` pointing at a deleted layer and subsequent draws fail until the user
   picks another. Undo after save leaves `dirty=true` forever. Fix: snapshot `current_layer`
   (and a saved-state marker or content hash) and validate on restore.
8. **Curve display/picking fidelity and coverage.** Ellipse/spline display, hit-test, AABB and
   snap intersections use fixed 72/96 samples independent of curvature or zoom
   (`viewport.rs:180-195`, `model.rs:641-656`); a 1024-control spline can be visibly faceted
   and picked/snapped inaccurately. None of the six shipped example plans contains an ellipse,
   spline, or non-zero bulge (checked via `export-json`), so those display paths have no
   committed end-to-end test; only two screenshots (both Model mode) are committed, with
   Paper, Clean Screen, PROPOSED, focus ring and multi-row Error Inbox evidence removed.
   Committed UI tests cover line/circle/text/move/copy/rotate/offset/erase/trim/extend typed,
   pointer line/arc-less snaps/polar/marquee/pan; interactive PLINE/ARC/ELLIPSE/SPLINE/RECTANG,
   close, OTracking, dynamic-input tool entry, keyboard Enter activation and pick-based modify
   are only claimed via the real-message transcript/captures.
9. **Test gate depends on an untracked binary.** `scripts/loop-test.ps1` adds `ui` to the cargo
   loop before `loop-build.ps1` builds `build/scarpa-loop.exe` (and `build/` is gitignored);
   on a clean checkout / after `-SkipBuild` cleanup, UI tests fail to find the core binary
   (plus `locate_core_finds_the_repo_binary`). Fix: build the Blood binary before UI tests or
   have the UI tests locate/require an explicit `SCARPA_LOOP_EXE` and skip with a clear gate
   message.
10. **Minor command/error honesty.** `cmd_text` treats a leading numeric word as height
    (`TEXT 30,270 2026 site plan` → 2026 mm tall "site plan", `shell.rs:2370-2391`); SPLINE
    help says "through control points" but clamped B-splines only interpolate endpoints;
    warnings from successful PLOT/import/export/report stderr are dropped (`shell.rs:1165-1172`,
    `core_link.rs:331-352, 382-392`) and generic warning text gets status `failed`
    (`core_link.rs:149-160`); `cmd_layer NEW` silently ignores unrecognised trailing tokens
    (`:2715-2720`); error inbox `Info` severity is never produced.

## Process / deferred list judgment

- **Skill evidence missing.** `team-process.md:58,83` requires skill-use evidence for UI work
  and says a UI change without loading `impeccable` first is not done; `docs/research/ui0-build.md`
  contains no record of `impeccable`, `emil-design-eng`, `animate`/`animation-performance`, or
  a `skills:` line. The code visibly reaches for craft (tokens, roles, hover/active, states,
  empty-state copy), but the required process evidence is absent. Add the loaded-skills list to
  the report (or state which were loaded with what outcome).
- **Deferred list** is detailed and mostly honest (ribbon depth, proposals, grips display-only,
  text/sampling, pan modifiers, drafting simplifications, layers, selection, command line,
  Error Inbox, dialogs, a11y OS focus, fonts/icons, perf, backend drift), but omits the P1 file
  issues, the invisible palette-header focus ring, the false grip-cap claim, right-click toggle
  settings, palette dock/auto-hide, Properties register fields, status scale semantics, dropped
  CLI warnings, and the fixed-sampling/curve-kind coverage gap.
- **Oracle**: CLEAN on both guards; property tests are additions only, independent reference
  sampling, not weakened. Note the flatten `plan_tests.blood` additions were authored in the
  product commit (allowed as ADDITION by the chore guard); the independent pod's property tests
  in `f564ae5` are the independent oracle.

## Residual risks

x86-64 desktop only; no real Narrator/UIA or IME run; native file dialogs unexercised; process-per-
action (exec + export-json + report) costs tens of ms per edit; full-plan AABB/flattening on every
pointer move and full repaint with no tile cache (fine for 271 entities; 10⁵+ deferred); malformed
`.scarpa` is rejected via export-json rather than parsed by the UI; no unsaved-changes quit
confirmation; capture scripts are real but destructive/desktop-bound and not part of CI; the
dark Paper-mode contrast bug and token contrast findings should be fixed before claiming WCAG 2.2 AA.
