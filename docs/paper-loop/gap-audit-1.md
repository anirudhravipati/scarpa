# Gap audit 1 — paper-loop v0 slice

Audited commit: `f76e957` (`feature/paper-loop`, parent `a00a99c`; `origin/main` is `4f31105`).
Scope: `docs/paper-loop/*`, `loop/src/*.blood`, `loop/tests`, `loop/sense`, `loop/eval`,
`loop/experiments/render-proto`, gate scripts, built `build/*`. Read-only audit; this file is
the only artifact written.

## P0 — must fix now

### P0-1. Frozen-oracle guard fails: branch is not based on current `origin/main`
**Severity: blocker (process/oracle).** `git merge-base HEAD origin/main` is `c7c1095`, while
`origin/main` is `4f31105` (contains `4814d26` "Cut view token clip line"). The slice's own diff
is additions only; the guard flags missing upstream oracle files because the branch base
predates them. **Fix:** rebase `feature/paper-loop` onto `origin/main`, then re-run the guard
(must be CLEAN / additions only).

### P0-2. `scarpa-sense synthetic` could leave a partial artifact
If the second output rename fails, the first output is already created. **Fix:** all-or-nothing
multi-file writes (stage temps, rename, roll back on failure).

## P1 — next slice

### P1-1. DXF full-turn ARC cannot be imported by Blood
DXF `ARC` with equal start/end angles maps to `sweep_mdeg = 360000`, which Blood refuses.
**Fix:** emit a `circle` for a full-turn arc.

### P1-2. DXF geometry outside the assumed A3 frame senses but cannot import
Plan validation refused points outside the paper page; real model-space DXF exceeds the sheet.
**Fix:** allow plan geometry anywhere in the bounded ±1e15 µm domain; the paper is the plot page,
not a coordinate jail. `render --paper` explicitly validates content fits the override page.

### P1-3. Sensor `residual_um` semantics drift from the contract
Contract said fitted RMS error; the raster sensor measures RMS distance of original ink pixels to
the fitted chain including stroke half-width (clean sheet ≈200–380 µm), and `confidence` is a
bounded 2000 µm heuristic, not a probability. **Fix:** align contract/README/code docs.

### P1-4. Curved intersections are f64-only, domain-fragile and untested
Local tolerances needed; coincident identical circles/arcs silently returned no hit; no tests for
line-circle/arc/circle intersections. **Fix:** local-scale tolerance, explicit `not claimed` for
coincident curved overlaps, comprehensive curved intersection tests, document f64 limitation.

### P1-5. README overclaims arrangement, snap, diff and incidence graph
The README listed arrangement/incidence/snap/move-diff as present; v0 has pairwise confirmed
intersections only. **Fix:** correct README.

### P1-6. Eval proves only the clean-sheet happy path; thresholds are loose
**Fix:** add skew+noise, calibration-unclaimed/A3/sensor-determinism/commands/help checks, tighten
clean thresholds (measured 362.6 µm endpoint/0.000°/1.0 recall-precision → 1500 µm/1.0°/≥0.90),
add sensor re-run byte identity.

### P1-7. Performance budgets not measured; render-500 at/over budget
**Fix:** add perf scenario recording report-100 and render-500 medians in `eval-report.json`
honestly; don't fail correctness on timing.

### P1-8. Plan/report text validation and CLI argument gaps
Names/ids interpolated raw into report lines; `accept PLAN.scarpa --all` with missing OUT wrote a
file named `--all`. **Fix:** ASCII token validation for plan/layer/entity names, reject
option-like tokens in output slots, add `help`/`--help`/`version`.

### P1-9. Command-parity catalog is a 9-verb shell
**Fix (catch-up):** structured catalog: version, summary, typed args, mutates, undoable,
requires_confirm, aliases; `help`; `commands` text+JSON. Full envelope/exec next slice.

### P1-10. DXF unsupported entities silently dropped
**Fix:** deterministic stderr warning naming skipped counts; JSON schema unchanged; README note.

## P2 — later

- Circle circumference omitted from measurements → add `length_um` for circles; include in DERIVED.
- `render --paper` override could clip without warning → validate against override page and
  refuse typed; SVG text uses generic sans-serif (no PDF/DXF-out or native viewport yet).
- Process/experiment debt: experiment log; `loop-test.ps1` should record/report staleness and run
  the guard; render-prototype files were in progress.

## Verified green (independent at f76e957)

- Gate: Blood 27/27, sense 54/54, eval 40/40, E2E 3/3 scenarios (35 steps), ~30 s; Blood tests
  1.9 s.
- Binary `.scarpa`: schema 8, 7 sections, CRC; JSON plan/corrupt refused typed with no output;
  SVG byte-deterministic with PROPOSED ghosts/register; proposed-only plans contribute 0 DERIVED.
- Sensor: skew/noise works, deterministic, calibration unclaimed without `--paper`; 6 lines + 3
  polylines on synthetic.

## Not claimed / unverified

- Raster sensor on photographs/sketches; line/polyline only; upright paper only; 14 mm border
  never sensed; bright-convex-quad heuristic.
- DXF: ASCII only, no blocks/INSERT/bulges; text alignment ignored; A3 default paper.
- Curved intersections f64; not exact at 1e15 domain edge; trim line-line only.
- No native 60 fps viewport; no PDF/DXF-out; cross-platform byte-identical not claimed.
