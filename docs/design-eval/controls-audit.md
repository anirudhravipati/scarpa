# Controls audit of the 59 design-eval check rows (RQ-183 testing backpressure)

Audited file: `scripts/design-eval.py` at base commit `a4b36fcc` (main), the 59
check rows committed in `docs/design-eval/phase10/report.json`.

One row per check id, in the order the harness emits them. Columns:

1. **negative control** — the in-code control the row runs and whether the row
   actually asserts that the control was flagged (yes with the exact
   field/flag name, or none). "Vacuous" means the control expression is true
   by construction (an identity, a tautology, or an assertion on a tampered
   copy rather than on the predicate).
2. **source** — what the passing condition reads: visible output (PNG pixels,
   layout text, CLI stdout/exit, a sidecar JSON) or an internal field/state
   (named), or a mix.
3. **movable counter or gate** — whether every numeric pass condition can
   actually move with the product output, or is 0 / by construction (the
   `sync_waits` kind).
4. **tautology risk** — low / medium / high with one line why.
5. **note** — what is strong, what is weak, what is only decorative.

This audit proposes fixes; none were applied. `scripts/design-eval.py`,
`scripts/design-eval.ps1` and `scripts/eval-report-compare.py` were not
edited.

Companion: [mutation-run.md](controls-audit/mutation-run.md) and
`mutation-run.json` — the mutation catalogue run by
`scripts/mutation-catalogue.py`, which records for each mutation the probe
used and whether it came back RED (caught) or SURVIVED (a found gap).
Discipline of the catalogue: each mutation's original bytes are kept in
memory and in a temp directory outside the worktree; restore runs in a
finally block, and a hard kill (power loss) mid-mutation skips that finally —
the backup survives in the temp directory and the next run's preflight
refuses the dirty worktree until the file is restored (`git checkout -- <file>`
or from the temp backup).

## P9 / Phase 9 rows (22). P9-05-sensitivity is defined in the harness but is not one of the 59 committed rows (it runs only with `--sensitivity-probe` / `--only P9-05-sensitivity`); it is described under "Checks with no negative control" as the opt-in control.

| id | 1. negative control | 2. source | 3. movable gate | 4. tautology risk | 5. note |
| --- | --- | --- | --- | --- | --- |
| P9-14 | none | visible output: the 145 regenerated render / sheet / schedule files compared byte-for-byte with the committed files | yes — any byte difference fails; 145 artefacts, counts from the run | low — the committed file and a fresh CLI regeneration are two independent byte strings | Strongest determinism gate in the suite; it is also the gate that would catch any unintended product change. |
| EV-H | none | visible output: two CLI regenerations of the A101 sheet and the instances schedule compared to each other (`repeat_ok`) | yes | low — two real runs of the executable | Does not compare with the committed file (P9-14 does); a deterministic wrong output passes. |
| P9-01 | none | visible output: Edge 159 `getBBox` boxes of every regenerated SVG (metrics/text-fit.json) | yes — worst right overrun <= 0.5 px, outside-canvas count == 0; measured by a second engine (Chromium layout), not by the SVG writer | low | Real browser text metrics; a sound width check. |
| EV-B-clearance | none | visible output: the same Edge measured boxes | yes — overlap count must be 0 (> 0.3 unit both axes) | low | Same measurement basis as P9-01; only 0.3-unit overlaps count. |
| TY-1 | none | visible output: measured box font sizes (Edge getBBox of the regenerated SVGs) | yes — min diagnostic/schedule text >= 10 px | low | Floor compared with the measured font size, not the writer's intent. |
| P9-02 | none | visible output: measured box font sizes (Edge) | yes — min sheet text >= 2.5 mm | low | Fine. |
| EV-C-text | none | **internal**: two hard-coded text tokens (`#1B222A`, `#4B5560`) against three hard-coded backgrounds (`#FBFAF7`, `#F1EEE7`, `#FFFFFF`); the regenerated SVGs are never opened (l.4846-4854) | **no** — both sides are constants in the harness; the value only changes if someone edits the harness | **high** — the row compares harness constants to harness constants; text painted in any other colour passes | The row proves only that two chosen tokens have 4.5:1 contrast. CO-2 is the row that actually scans product output (strokes only, never text fill). |
| CO-2 | none | visible output: every distinct `stroke=` colour in the regenerated SVGs (evalkit `svg-colour-scan` or regex) minus every colour that also appears as a `fill=` anywhere (l.4855-4893) | yes — each structural stroke colour >= 3:1 against three hard-coded backgrounds | medium — the backgrounds are constants (not read from what is painted behind the stroke), and the fill-subtraction is a heuristic that can drop a real stroke colour from the set | Reasonable smoke gate; could silently exclude a colour. |
| P9-15 | **yes** — three synthetic positive-control documents (column with an interior facet seam, clip-seam stub at x = 226.37, light fill-seam polygon) pushed through the same `column_check` / `stub_check` / `fill_seam_check` predicates; `controls` (`column_facet_seams_caught`, `clip_seam_stub_caught`, `light_fill_seam_caught`) must all be true in `ok15` (l.4954-4975) | visible output: regenerated SVG `<line>` / `<polygon>` elements of ordinary-house elevation, axonometric and the A101 sheet | partly — silhouette count == 2, interior seam count == 0, stub lines outside the source extent == 0 and fill-seam stroke width >= floor (0.9 / 0.25) are measured from product SVG elements and can move; `min_ink_contrast >= 3.0` is computed from the literal palette16 list and `'#20262C'` in the harness (constant, cannot move) | low-medium — fixed coordinates (487.46, 226.37) and fixed classless ink-line regexes; if the renderer refactored the line attributes the counts would drop to 0 and fail rather than pass, which is the safe direction | Good positive controls; geometric and independent of the renderer code. |
| P9-03 | none | visible output: polygon `fill=` hex values in five canonical plans and five canonical sections | yes — neutral (`#B9C0C7`) share <= 5 % in plans, >= 3 distinct fills per plan and section | medium — only the share of one fixed neutral colour and the number of distinct fills; every layer painted a wrong-but-distinct colour passes | A smoke gate, not a correctness check (no reference to Scene materials). |
| P9-06 | none | visible output: `<line class="ann-witness" ...>` and `<line class="ann-dim">` in five SVGs plus plain `#1B222A` ink lines found by regex | yes — witness count == 2 x dimension labels, widths 0.18 (sheet) / 0.6, measured overshoot 2.0 / 4.0 mm within tolerance | medium — the overshoot is measured against the writer's own dimension-line output found by the same regex family; a consistent change in both passes | No positive control. |
| P9-08 | none | visible output: the openings schedule `.txt` rows and the `.svg` text elements, plus the A101 panel text | yes (partly) — header string, storey cell format regex `.+ [+-]d.ddd m`, every text-schedule row id and storey cell present in the SVG | medium — the SVG is asked to contain the same strings the text file holds; both come from one writer, so a consistent labelling error passes | No Scene cross-check of the level values. |
| P9-09 | none | visible output: `<text x y font-size>` positions in the regenerated sheets; legend swatch `<rect ... width="4.00" height="3.00" ... stroke-width="0.18">` regex | yes — largest vertical gap <= 60 mm (42.4 on A3), left margin >= titleblock x, legend bottom at page_h - 10 mm +/- 0.1 | medium — the gap is between the writer's own text baselines; the swatch regex is brittle and when no swatch matches, `legend_bottom is None` and the anchor assertion is **skipped** (l.5144, 5237) | The None branch is a silent pass. |
| P9-02-a3 | none | visible output: three A3 SVGs regenerated through the CLI (`page:A3`), their Edge measured boxes and Edge captures | yes — viewBox, min font >= 2.5 mm from two independent measures (SVG attribute and Edge measured), gap cap 42.4 mm, legend bottom 287.0 +/- 0.1, capture 1587 x 1122, outside canvas 0, worst right overrun <= 0.5 px | low-medium — same writer geometry as P9-09, but the measured font is an independent engine | Solid for its scope. |
| P9-05 | none in the row (the harness's opt-in P9-05-sensitivity, not among the 59 rows, is the control) | visible output: PDF bytes (MediaBox, `/Type /Page` count, extracted text stream, `/Subtype /Image`, CreationDate) and a Pillow comparison of a WinRT 300-dpi PDF raster against an Edge capture of the SVG at the same device size, box-filtered to 3508 x 2480 | yes — page box +/- 0.1 mm, one page, word multiset equality, Title/Subject, no timestamps, byte-identical re-run, and <= 0.5 % pixels over tolerance 48 outside the text mask | medium — the PDF text is compared with the SVG text the same writer produced (a shared text bug passes both); raster parity compares two different rasterisers (good) but masks all text boxes | Without `-SensitivityProbe` nothing in the row proves the parity metric can fail. |
| P9-05-vector | none inside the row (`vector_sensitivity_probe` lives in P9-05-sensitivity) | visible output: SVG `path ... A` arcs against PDF stroked polylines; SVG element counts against PDF element counts | yes — every arc matched, sweep error <= 7.5 deg, radius error <= 0.02 mm, counts equal per element kind | medium — both files come from the same writer (self-consistency of two encodings) | Reasonable structural equality. |
| P9-07 | none | visible output: regenerated schedule `.svg` text and the `.txt` rows | yes — fixed page frame (height == width * 420/594), page groups == n_pages, "page k of N" once per page, every text-schedule row id exactly once in the first column, totals once on the last page | **high-medium** — `n_pages`, `pw`, `ph` are parsed from the product's own printed header string `Paginated: N page(s), each W x H px`, and everything else is then checked against that same N; a writer that prints 1 page and draws 1 page passes whatever the real pagination | The row ids come from the `.txt` the SVG was generated from (same product). |
| P9-10 | none | visible output: CLI exit code, first stderr line, output-file existence for 14 stress states | yes — exit 0 + output file for `ok`; exit 1 + `scarpa ` in stderr + no output file for `typed_refusal` | low — pure process-level observations against a hand-typed expectation table | Solid; the expectation table itself is authored, not derived. |
| P9-13 | none | visible output: spaces `.txt`, spaces `.svg`, openings `.txt`, openings `.svg`, the A101 sheet SVG, the extracted A101 PDF text, the plain render SVG | yes — one area string and one door width extracted by regex from the text schedules must appear in every other output kind; register clause on every kind | medium — the expected value is the product's own text (a value wrong everywhere consistently passes: the literal 44.969 is never asserted); the sheet register check has a weaker fallback `or 'FACTS 0 / DERIVED' in oh_sheet` (l.5779) | Consistency only, not truth; the fallback weakens the sheet-register assertion. |
| P9-12 | none | visible output: Edge captures of all 15 sheets against committed golden PNGs (Pillow `diff_png_pure`, tol 2, 0.10 % budget) | yes — pixel diff can move | low — independent committed goldens captured earlier | Strong; the row also requires all 15 captures to be present. |
| P9-11 | none | mix: a greyscale PNG is written as evidence and never read back; the asserted number is `min_sep` = minimum relative-luminance separation between the plan polygon fill colours parsed from the SVG | **no (dead branch)** — the luminance separation is computed from the emitted fill hex strings, not from the greyscale image; with fewer than two fills `min(...)` defaults to 1.0 and the gate passes | **high** — the assertion never reads the proof image it saves; a render whose fills collapsed to one colour passes | The saved PNG is evidence only. |
| P9-04 | none (`unique_hatch` is computed from a literal palette list inside the harness, not from the product) | visible output: hatch `<line>` elements (stroke `#20262C`, width 0.13 / 0.5) against polygon bounding boxes (not polygon shapes) and swatch rects | yes — hatch line outside any fill polygon count 0, ink coverage <= 35 %, vector only, >= 1 hatch line; **`unique_hatch` is always true** (a harness list) | medium — the inside-polygon test uses the bounding box (a hatch line in the bbox corner outside the polygon shape counts as inside); the signature uniqueness is a harness constant | Coverage uses polygon bbox area. |

**P9-05-sensitivity (opt-in, not one of the 59 committed rows).** Defined in the
harness (`counts_check(checks, 'P9-05-sensitivity', ...)`, l.5589-5612) and
emitted only with `--sensitivity-probe` / `--only P9-05-sensitivity`. It IS a
working negative control, and the only proof that the P9-05 raster-parity
metric responds to a missing hairline: `parity_sensitivity_probe` deletes one
visible 0.13 mm hatch stroke from a copy of the families-sheet PDF and
requires the same box-filtered parity measure to rise by >= threshold;
`vector_sensitivity_probe` deletes one arc polyline and requires the
missing-arc count to rise; both must be `result == PASS`. Source: harness-
generated tampered PDF copies + the same parity / vector measures. Gate:
movable (a probe that finds no stroke raising the measure fails). Tautology
risk: low-medium. It is counted separately below, never among the 59.

## AD / Phase 9b rows (20)

| id | 1. negative control | 2. source | 3. movable gate | 4. tautology risk | 5. note |
| --- | --- | --- | --- | --- | --- |
| AD-M1 | none | mix: declared wall layers from the fixture JSON model; drawn left-to-right order from the regenerated detail SVG polygons | yes — >= 6 named layers with positive thickness, drawn order equals declared order, drawn band count equals layer count | low — expected values are derived from the model, observed from the sheet | — |
| AD-M2 | none | mix: model roof layers + SVG roof-band polygons relative to the wall bands | yes — >= 3 named layers, roof bottom meets wall top within 0.01 mm, roof covers the wall thickness | low | — |
| AD-M3 | none | mix: model floor layers + SVG floor-band polygons | yes — >= 2 named layers, floor top meets wall bottom, floor covers the wall thickness | low | — |
| AD-M4 | none | internal to the fixture: material ids and names from the committed model JSON only (no sheet output read) | no — a pure function of the committed fixture; it cannot change with product output | low-medium — it guards the fixture, not the renderer | — |
| AD-M5 | none | mix: the declared window opening from the model + the placeholder pane polygons and wall band polygons in the SVG | yes — opening declared and hosted by wall-external, exactly one pane band, every wall band clear of the opening, pane size equals the declared thickness x opening height | low-medium — expected pane width is the declared pane layer thickness x 0.1 | — |
| AD-S1 | none | visible output: SVG root `width`/`height`/`viewBox` attributes and two exact `<rect ...>` strings (border, titleblock) | yes — exact string equality with the expected literals | medium — exact literal string matches against writer output; any formatting change fails the check rather than the product | Brittle but honest. |
| AD-S2 | **yes** — a real perturbation: the measured insulation-batt band width is scaled x1.05 and run through the same `ad_band_within_tol` predicate, which must accept the real width and reject the perturbed one (`ad_scale_control`, asserted in `ad_scale_ok and ad_scale_control`) (l.6219-6237) | visible output: SVG polygon widths (wall bands) and heights (roof/floor bands) against the declared layer thickness x 0.1 mm | yes — every declared layer band measures its declared thickness within 0.15 mm | low-medium — expected from the model, measured from the sheet, through a real perturbation control | Good control. |
| AD-S3 | none | mix: SVG cut-band polygons and hatch lines; fill and hatch signature expected from the harness's replica of the palette/hatch assignment (`ad_slots`, `ad_stable_hash`) | yes — one distinct fill per material, no neutral band in the cut, unique signatures, hatch inside every hatched band wider than its spacing | medium — a band thinner than its hatch spacing is exempt from the hatch check (`minor < spacing -> ok`), and the inside test uses band bounding boxes | The thin-band exemption is by design but broadens as bands get narrower. |
| AD-S4 | none | visible output: insulation fill colours, hatch-line count inside its bands, and the legend row text in the SVG | yes — own colour set, > 0 hatch lines inside, exactly one legend row containing `100 mm` | low-medium | — |
| AD-S5 | none | visible output: every `stroke-width=` in the detail SVG (polygons, lines, rects, paths, circles), plus annotation class lines | yes — stroke-width set equals {0.13, 0.18, 0.25, 0.35, 0.5}, cut outline 0.35 lines present, cut-band fill seams exactly [0.25], annotation lines exactly ['0.18'] | low-medium — a strict set equality can move in either direction; it also pins the declared set the writer uses | — |
| AD-S6 | none | visible output: `ann-dim` text bodies and `ann-witness` line elements in the detail SVG; expected strings derived from the model thicknesses | yes — >= 6 dimension strings, multiset equals the model-derived strings at 3 decimals, witnesses == 2 x labels at 0.18 mm and perpendicular | low | — |
| AD-S6a | **yes** — the 0.012 m label shifted one span over onto the 0.100 m span is run through `ad_association(label_shift=...)` and must be flagged (`ad_assoc_control`, asserted in `ad_s6a_ok`) (l.6446-6469) | visible output: dimension lines (ink segments between perpendicular ticks) and `ann-dim` label centres in the detail and edited sheets; label width from a harness em-width table | yes — every label centre within 0.5 mm of its own span centre, one-to-one, no unmatched dimension line | low-medium — the em-width table is a harness approximation, but the control proves the predicate can fail | Good control. |
| AD-S6b | **yes** — a synthetic `ann-dim` label printed over a witness line must be flagged (`ad_ink_control`, asserted in `ad_s6b_ok`) (l.6507-6531) | visible output: annotation label boxes vs witness / dimension / tick ink lines in 66 regenerated SVGs | yes — zero crossings, all 66 files present, control flagged | low-medium — label boxes use the conservative em width | Good control and broad scan. |
| AD-S7 | none | mix: the fixture's own `leaders` array (expected note text + evaluated thickness) against `ann-leader` text and leader line elements in the SVG | yes — one note per visible layer, multiset equality, every note has a leader anchored inside a drawn band and reaching the label | medium — the expected note text and the drawn note both come from the same declared `leaders` array in the fixture, so a wrong leader declaration is right on both sides | The attachment/length evaluation is the independent part. |
| AD-S8 | none | visible output: key `<rect ... width="4.00" height="3.00">` swatches, their labels, and the material fills drawn; expected fills from the harness palette replica | yes — one row per drawn material, swatch fill equals the band fill | low-medium | — |
| AD-S9 | none | visible output: titleblock texts (x >= 286) in the detail SVG: sheet id, title, scale, paper, revision, date, digest, register, honesty line | yes — but every field is an exact literal/substring comparison | medium — literal strings the writer emits, expected literals in the harness (a shared wording bug passes both) | — |
| AD-S10 | none | visible output: Edge measured boxes of the detail sheet: min font, pairwise overlaps (> 0.3), and annotation label boxes over the drawn geometry bbox | yes — >= 1 measured box, min font >= 2.5 mm, 0 overlaps, 0 labels over the geometry bbox | low-medium — geometry bbox is the union of all polygons, so a label over empty space inside the bbox counts as over geometry | — |
| AD-S11 | none | visible output: PDF MediaBox, page count, extracted word multiset, `/Subtype /Image`, CreationDate | yes — 420 x 297 mm +/- 0.1, one page, word multiset equals the SVG text, no image | medium — PDF text against the SVG text of the same writer | — |
| AD-E1 | none | visible output: committed detail sheet bytes vs regenerated bytes; a second CLI `sheet` run; the CLI `example` generator output vs the committed `.scarpa` binary | yes — byte identity of three artefact pairs from real CLI runs | low | Strong determinism + fixture provenance gate. |
| AD-E2 | none | mix: the committed detail and edited fixture JSON models (diffed by the harness) and the regenerated sheet texts (dimensions, leader notes, legend rows, band sizes) | yes — model diff equals exactly three declared paths; insulation band grows 2.0 mm +/- 0.02; dimension/leader/legend deltas equal the expected multisets; other bands unchanged | low-medium — the edited fixture is pre-authored, and the expected diff is a literal; the band/dimension/legend deltas are read from the regenerated SVGs | Solid coupling check; the model diff is model-vs-model (input files). |

## Phase 10 viewer rows (17)

| id | 1. negative control | 2. source | 3. movable gate | 4. tautology risk | 5. note |
| --- | --- | --- | --- | --- | --- |
| P10-CLI | none | visible output: the exit code, the stderr/stdout substrings, the guard files left absent and the expected files written of 21 real CLI runs | yes — exact exit codes 0/1/2, exact contract substrings, 4 guard paths, 3 expected outputs | low — expected exit code and wording are hand-written literals compared with a real process | Strongest process-level contract gate in the suite. |
| P10-15 | **yes** — the tampered-expect control: a copy of smoke.scenario.json with `"yaw_deg": 55.0` changed to 65.0 must exit 1 with stderr containing `script step 10 (s11-orbit): camera.yaw_deg expected 65 got 55` and write no files (`tr['exit'] != 1 or want_err not in tr['stderr']`, `tr['files']` empty) (l.2279-2288) | mix: exit code and artefacts (state.json, layout.json, pick.json, event-log.json, summary.json, shot PNG + sidecar) of 13 real `scarpa view --script` runs (visible output) plus product internal counters in summary.json: `sync_waits`, `fence_waits`, `picks_requested` / `picks_resolved`, `frames_used`, `closed`; layout `glyph_missing`; pick observer `gpu_item_index`, `hover_source`; event-log virtual clock | **partly, by construction** — `sync_waits == 0` is 0 by construction (the row's own requirement text says the host never increments it on the product path); `fence_waits >= frames_used - 1` (35) is a floor the product's own pacing counter satisfies by construction (one wait per frame after the first) and can only fail if the counter stops being written; the rest move (frames_used == 36, picks >= 5, 26 event-log steps, clock [32,32,64], viewport rect [0,56,640,296], exact hover item / cursor string / shot sidecar fields, focused scenario exit codes and their per-scenario layout assertions) | medium — the scenario `expect` blocks are a frozen, independently authored oracle (fixed camera and pick numbers) and the tampered control proves a failing expect exits 1; the counter assertions compare the product's self-reported counters with structural values | The frozen scenario oracle lives here. Layout text mutations (clip text, register line, cursor precision) are NOT caught by this row's exit code: those asserts run in the Python harness after the scenario (`s01 layout has no register line`, `s03 status.cursor != CPU pick world`), see controls-audit mutations M01, M02, M10. |
| P10-16 | **yes** — three positive controls run through the same `window_png_problems` predicate: a blank PNG, a chrome-only PNG (must be flagged with `saturated` in its problems) and a 64-byte truncated PNG; asserted as `control_blank_flagged`, `control_chrome_flagged` (`any('saturated' in p ...)`) and `control_truncated_flagged` (l.1979-2008) | mix: the window-smoke process's single stdout JSON summary line, the `scarpa.view.shot/1` sidecar JSON and the decoded presented PNG (visible output); plus product self-reported fields `host.frames_presented`, `host.readback_ok`, `host.presented_copy`, `interaction.*` before/after values | yes — painted >= requested == 8, events_seen >= 1, posted/events/painted/selected_after minimums, yaw delta >= 5 deg, ortho shrinks, projection -> perspective, legend toggles, state hash changes, PNG size == sidecar window_rect == host size, >= 8 distinct colours, majority <= 98 %, saturated >= 1 %, sidecar app_build_sha256 == exe sha | low-medium — the PNG content predicate is independent and its controls are real; the interaction block is measured and reported by the product's own smoke harness | Strong row (needs an interactive desktop); the catalogue's mutation M05 shows it always passes an explicit `--size`, so the default window size is never exercised. |
| P10-01 | **yes** — `ctrl_01 = any('outside region' in p for p in ctrl_probs)`: a copy of the S1 layout with `top.line1` moved to x = 1590, width 200 and swatch 0 keyline set `#FFFFFF`, run through `viewer_layout_problems`, asserted in `p10_01_ok`; `ink_ctrl_flagged`: S10's `viewport.empty-reason` moved into a blank field region run through `text_ink_problems`, asserted. The glyph control (`tampered_g['glyph_missing'] = 3` then `flagged = tampered_g.get('glyph_missing') != 0`) is **vacuous** — it asserts the assignment | mix: layout JSON (renderer font metrics, regions, texts, contrast, `glyph_missing`, per-text `glyph_missing`) and the capture PNG pixels (ink inside every measured text rect, via evalkit `text-ink` or Pillow) | yes — 0 layout problems over 20 layouts, text_metrics names the renderer font metrics, every non-empty text has >= 1 ink pixel, `glyph_missing == 0` | medium — the layout geometry and font boxes are self-reported by the same Blood layout code; `glyph_missing` is the product's own count (a fallback chain drawing tofu boxes while counting 0 passes, and the ink test cannot tell a box from a glyph); the outside-region and ink controls are real | `viewer_layout_problems` never checks text content or text emptiness: an emptied or rewritten text passes the layout predicate (mutations M01, M10 survive it; P10-08 catches M10 in Python). |
| P10-02 | **yes** — `hover_ok_control`: S5's manifest camera with yaw + 1 deg must move the projected hover pixel by > 1 px (`abs(nproj - hover) > 1.0`), asserted in `cam_ok`; `fit_control`: the B1 camera with ortho height x 0.9 must be flagged by `fit_check`, asserted; `camera_controls`: the strings `Positive control: zooming with the anchor disabled` and `Positive control: a pitch inside the range is unchanged by the clamp` present in tests/phase10_tests.blood (string presence only) | mix: manifest `effective_camera`, `scene.bounds_m`, `pick.world_m` (product JSON) re-projected by the harness's own `vcam_project`; layout viewport rect; the text of tests/phase10_tests.blood | **partly** — hover world->px within 0.01 px, fit corners inside the 10 % margin +/- 1 px and nearest margin <= 0.1 px, B2 == B1/10 within 0.001, S12 smoothstep fields within 1e-4 are real; but the camera invariants (0.25 deg/px orbit, +/-89 clamp, 1:1 pan, <= 180 ms transitions) are asserted only as required unit-test **names** found as substrings in the test source file — those cannot move with the product binary (an existing test can be gutted or fail and the row still passes) | medium — the projection is an independent harness reimplementation (good); the unit-test gate is a text search of a source file | `camera_controls` are also just substrings of the same file. |
| P10-03 | **yes** — `p95_ok_control`: `viewer_p95_ms([5.0] * 110 + [25.0] * 10) > 16.7` (a pure-function control of the p95 estimator), asserted in `perf_ok` | internal / product self-reported: the GPU capture manifests' `measured.frame_times_ms`, `frame_time_p50_ms`, `frame_time_p95_ms`, `warmup_frames`, adapter identity, counts | yes — 120 frame times recorded, warm-up >= 10 excluded, adapter kind gpu, p95 <= 16.7 ms on S1/S4/S6 (B1 reported only); real wall-clock timings that can move | low-medium — the numbers are real measurements compared with 16.7 ms, but they are self-reported by the product manifest and the timing runs on a shared host | When the gate fails the row is emitted as `NOT IMPLEMENTED` (l.2986-2988), so a perf regression shows as INCOMPLETE, not FAIL. |
| P10-04 | **yes (one weak, one real)** — `colour_ctrl_ok = (not viewer_colour_within('#9C755F', '#9C7562', 2)) and viewer_colour_within('#9C755F', '#9C7560', 2)` is a pure self-test of the tolerance predicate on harness constants (always true, cannot move with product output), asserted in `depth_ok`; `wrong_face_ctrl` is real: for the first clean S1 sample whose pixel verdict is `match`, a tampered colour (want + 96 / + 64) must be classified `wrong` by the same `colour_verdict`, asserted | mix: PNG pixels sampled at the CPU pick coordinates; picks JSON (cpu hits, edge flags); building JSON materials + the harness palette replica `viewer_palette_for`; manifests; WARP and GPU PNGs for parity | yes — >= 100 non-edge samples, per-material >= 20 drawn palette pixels (min over drawn materials), parity <= 0.5 % of viewport pixels over channel diff > 8 | low-medium — the expected colour comes from the harness's replication of the Scene palette rule (an independent copy); the depth-order test compares the rendered pixel with a CPU ray cast — two different product paths | One of the strongest P10 rows; the parity stage needs the discrete GPU. |
| P10-05 | **yes** — the 2 px shift control: a capture of S1 whose camera target is moved 2 px (via the harness's own vcam_basis) must have its GPU id buffer disagree with the original S1 CPU truth on >= max(7, 1 % of 640) = 7 samples (`shift_ctrl['below_threshold']`), asserted in `pick_ok` (l.3507-3527) | mix: picks JSON (gpu and cpu hits for 32 x 20 = 640 samples per capture, 20 captures), S5 vs S1 PNGs (highlight pixel diff), layout text (tooltip, status.selection), manifest pick | yes — 640 samples per capture, `agree_total == non_edge_total` (gpu == cpu on every non-edge sample), ids exist in the building, highlight outside mask + 2 px == 0 and differing > 0, S6 `selection: 1 — `, S7 selected_count == 3 and agree == non_edge | medium — GPU id buffer and Blood ray cast are separate code paths (good); but `hover_not_selected` is computed from the harness constants `VIEWER_HOVER` / `VIEWER_SELECTED` (rel_lum difference > 0.05), not from rendered pixels, and `labels_ok` only checks that `status.selection` exists | Strong on pick agreement and the highlight mask; the "hover != selected in more than hue" pass condition is a comparison of two constants. |
| P10-06 | **yes** — 11 positive controls: ten mutations of the S8 / S9 / S14 layouts (swatch fill, hatch signature, keyline contrast, label not verbatim, collapsed chip count, swatches on a collapsed legend, missing swatch, panel width 265, single-line row pitch + 1 px, wrapped rows squeezed to 20 px) and one legend region injected into S10, each run through the same `legend_problems_for` / `legend_hidden_problems` predicates and all required true (`legend_ctrl_ok` in `legend_ok`); plus the legend-region golden crop tamper (4x4 black block) must change >= 1 px (`legend_gold_ctrl`) | mix: layout JSON (swatches, texts, regions), building JSON (materials), the harness palette and `viewer_hatch_key` replicas, and the PNG crop of the legend region against committed `legend/<state>.legend.png` goldens | yes — 18 swatches for 18 materials in canonical order, exact fill/hatch per slot, 14x14, keyline 3:1, verbatim labels (wrapped `[0]` / `[1]`), 264 px panel width, row pitch 20 px (36 px when a label wraps), collapsed chip `Materials (18)`, hidden on S10/S11/L1/E2, legend golden 0 px changed | low-medium — the expected palette/hatch are the harness replica, the layout values are product output compared against it, the goldens are committed pixels | The most thoroughly controlled row in the suite. |
| P10-07 | **yes (mixed)** — `matrix_control`: the S10 layout with its `viewport.*` texts stripped must leave no qualifying text (a self-consistency assert on the tampered copy, **vacuous** as a predicate control); `err_model_control`: S11's error layout paired with S2's model PNG must be flagged by the no-model-pixels predicate (real) | mix: layout texts (S10 identity and why-empty, S11 model / reason / remedy, L1 progress, E2 wrapped title), PNG pixels (S10 non-background count, S11 model-coloured pixels, ink inside S11 / L1 / E2 text rects), manifest summary rows, golden existence | yes — every state exit 0 with PNG / layout / picks / manifest, S13 x 2, goldens present for S* and E1 / E2, S10 >= 50 non-background pixels, S11 zero model-coloured pixels, E2 title <= 2 lines and not truncated, `glyph_missing == 0` and a fallback face recorded | medium — the first control is tautological; the text messages are literal substrings the writer emits | Real pixel checks on the empty and error states. |
| P10-08 | **yes but vacuous** — `prov_control`: strip `top.register*` from a copy of S1's layout and assert no `nominal` remains among the top.* texts; then replace `axonometric` with `front` in the copy's `top.line1` and assert the original string is gone. Both assert on the tampered copies, never through the checking code (l.3922-3932) | mix: layout `top.*` and status texts; manifest scene fields (`design_prefix`, `design_hash`, `register_clause`, `register`); building id; state JSON (projection, selected); manifest pick `world_m` | yes — 12-hex prefix equals `design_hash[:12]`; `top.line1` equals the string built from view / projection / building id / prefix; register clause verbatim + `a view, not the issued drawing`; `units: m`; selection summary; S5 cursor 3 dp equals the pick `world_m` within 0.001 m and every number has 3 decimals | medium — the expected strings are built from the manifest's own `scene.register_clause`; a Scene that emitted a wrong clause in both manifest and layout passes (`register_expected` only maps `nominal` and `as_built`) | The register-line and cursor assertions here are what catch mutations M10 and M02 in the harness (not the layout predicate). |
| P10-09 | **yes (one real, one vacuous)** — `golden_control`: S1 captured with yaw + 1 deg must differ from the S1 golden by > 0.10 %, asserted in `det_ok`; `det_control`: flip the first byte of a copy of `manifest_raw` and assert the bytes differ from the original string — always true, **vacuous** | mix: two full capture runs' raw artefact bytes (layout, picks, manifest, PNG sha256), committed golden PNG / manifest / layout triples, the yaw control PNG | yes — layout, picks and stable manifest byte-identical between the two runs; PNG sha equal or 0 px over tol 2; golden PNG <= 0.10 % at tol 2 with legend overlay rects excluded; golden layout (legend stripped) and stable manifest equal; >= 13 golden rows | medium — the two-run identity is a real determinism test; the golden comparison excludes the legend overlay rects computed from the captured layout JSON (a layout that moved the legend would exclude different pixels); `det_control` proves nothing | The yaw control and the golden triples are strong. Mutations M11 and M12 are caught here by the golden budget. |
| P10-10 | **yes but vacuous** — `ind_control = contrast(VIEWER_FIELD, VIEWER_FIELD) < 3.0`; `contrast(x, x)` is 1.0, so the control is always True; asserted as `ind_control` in `ind_ok` (l.4109) | mix: PNG pixels (count of indicator-coloured pixels in S4 / S5 / S6, tolerance 6), a greyscale PNG written and **never read back**, layout text labels (`hover:`, `selected:`, `clip:`, `selection: none`), and harness constants (`VIEWER_HOVER`, `VIEWER_SELECTED`, `VIEWER_CLIP`, `VIEWER_FIELD`) | **partly, constants** — indicator pixel counts >= 20 in real PNGs (movable); the token contrasts >= 3:1, the hover/selected luminance difference > 0.05 and the pairwise greyscale luminance separation >= 0.05 are computed from harness constants and cannot move with product output | **high** — "greyscale distinguishable" is asserted over three constant colours, not over the greyscale image saved as evidence; the positive control is an identity comparison | Needs a real control: S1 has no clip or hover pixels and should be flagged by the same count predicate. |
| P10-11 | **yes but vacuous** (plus one real behavioural case) — `clip_control`: remove `clip.plane` from a copy of S4's layout and assert `find_text(tampered, 'clip.plane') is None` (asserts the removal, not the predicate, l.4197-4201); the empty-clip capture (S4 clip moved to x = -1) is checked for the typed message `cut plane leaves no visible geometry for this view` and `clip_active` true — a real case, not a negative control | mix: layout text and state (`clip_active`, `clip-control` region, `clip.plane` text), picks JSON (CPU hits relative to x = 6 m, Cut face group), PNG pixels (cut-cap colour samples), the empty-clip control capture | yes — 0 picks beyond x > 6.001, at least one Cut hit and one non-edge cut-cap sample, every cut-cap pixel matches the expected cut material colour +/-2, neutral share <= 5 %, no clip on other states | medium — the expected cut colour is the harness palette replica; the control asserts nothing | The cut-cap pixel check is real; the `clip.plane` text equality in the harness loop (not the control) is what catches mutation M01. |
| P10-12 | **yes (one real, one arithmetic)** — `big_control`: the B1 camera with ortho height x 0.9 must be flagged by the corner-in-margin test, asserted in `big_ok`; `drop_control = (agree - int(non_edge * 0.10)) < 0.99 * non_edge` — pure arithmetic on the observed summary fields, always true when `agree == non_edge` (decoration) | mix: manifests (counts, `effective_camera`, measured timings), picks summary fields (`agree`, `non_edge`), layout viewport rect, the B2/B1 camera ratio | yes (partly) — B1 visible_items and triangles > 0, B2 CPU hits > 0, B2 does not show the whole bounding box, B1 / B2 `agree == non_edge`, p50 / p95 recorded, fit margins, B2 ortho height == B1 / 10 | medium — `agree` and `non_edge` are the picks writer's own summary fields, not recomputed here sample by sample (P10-05 does recompute them); `drop_control` is arithmetic | The fit check and the whole-bbox test are real geometry; the agreement gate trusts a summary count. |
| P10-13 | **yes** — the synchronous-readback bench run (`sync_readback: true`) must be NOT flagged by `pick_flagged` while the async run passes, and its `sync_readback_count` must be > 0 (`pick_control_flagged`, asserted in `pick_ok`, l.4341-4345) | internal / bench record: the viewer DLL `scarpa_viewer_bench` (mode pick) JSON: `pick_latency_p95_ms`, `pick_latency_frames_max`, `sync_readback_count`, `picks_resolved`, `picks_nonzero`, `triangles`, adapter | yes — triangles >= 1 000 000, p95 <= 16.667 ms, frames max <= 1, zero blocking readback waits, picks resolved and non-zero; real timing measurements | low-medium — the numbers are self-reported by the bench binary, but the control flips the readback mode through the same entry and must change the verdict; the bench is a development entry, not the product window path | Honest about its scope in the requirement text. |
| P10-14 | **yes** — the DLL bench's own `msaa_only` and `defect` controls must be `flagged: true` and `predicate_pass: false` (asserted in `lw_problems`), plus the two WARP runs' card PNG sha256 must be equal | internal / bench record: the DLL bench mode linework JSON (per-weight `coverage_err_all_px`, `channel_err_polygon_edge_excluded`, `overall`, `predicate`, `controls`), the card PNG sha256 and the card PNG against the committed golden (tol 2, 0.10 %) | yes — 4 weights, coverage error <= 0.5 px over all compared pixels, channel error <= 2, compared regions disjoint, golden budget, repeat PNG identical | medium — the good-path metric, the supersampled reference and the controls all come from the Rust bench; the harness trusts its `flagged` flags and `predicate_pass` | Strong self-controls inside the bench; the harness only repeats them at flag level. |

## Summary: checks with no negative control

A working in-code negative control is asserted in the row for **17** of the 59 checks:
P9-15, AD-S2, AD-S6a, AD-S6b, P10-01, P10-02, P10-03, P10-04, P10-05,
P10-06, P10-07, P10-09, P10-12, P10-13, P10-14, P10-15, P10-16 (P10-01, P10-02,
P10-04, P10-07, P10-09 and P10-12 each also carry one vacuous or decorative
control beside a working one). A further working control exists as the opt-in
P9-05-sensitivity check, which is not one of the 59 rows.

**3** checks carry a control that is vacuous or tautological (no working one):
P10-08 (the control asserts on a tampered copy, not through the predicate),
P10-10 (`contrast(VIEWER_FIELD, VIEWER_FIELD) < 3.0` is always true), P10-11
(removal of `clip.plane` from a copy is asserted as absent).

**39** checks have no in-code negative control at all:

- P9: P9-14, EV-H, P9-01, EV-B-clearance, TY-1, P9-02, EV-C-text, CO-2,
  P9-03, P9-06, P9-08, P9-09, P9-02-a3, P9-05, P9-05-vector, P9-07, P9-10,
  P9-13, P9-12, P9-11, P9-04 (21).
- AD: AD-M1, AD-M2, AD-M3, AD-M4, AD-M5, AD-S1, AD-S3, AD-S4, AD-S5, AD-S6,
  AD-S7, AD-S8, AD-S9, AD-S10, AD-S11, AD-E1, AD-E2 (17).
- P10: P10-CLI (1).

(59 = 17 working + 3 vacuous-only + 39 none.)

## Summary: gates that cannot move or read internal fields

**14** checks read an internal field or state (partly or wholly):

- EV-C-text — harness constants only (no product output read).
- P9-04 — `unique_hatch` computed from a literal palette list in the harness.
- P9-11 — the greyscale proof PNG is never read; `min_sep` defaults to 1.0 with fewer than two fills.
- P10-01 — `glyph_missing` / per-text `glyph_missing` (product's own glyph count); layout font metrics from the product layout.
- P10-02 — manifest `effective_camera` / `pick.world_m`; the two `Positive control:` strings and the seven required test names in tests/phase10_tests.blood (string presence).
- P10-03 — manifest `measured.frame_times_ms` (self-reported timing).
- P10-05 — `VIEWER_HOVER` / `VIEWER_SELECTED` constants for `hover_not_selected`; `labels_ok` existence.
- P10-08 — manifest `scene.register_clause`, `design_hash`, `design_prefix` (expected strings built from the same manifest).
- P10-10 — `VIEWER_HOVER`, `VIEWER_SELECTED`, `VIEWER_CLIP`, `VIEWER_FIELD` constants for every contrast/luminance gate.
- P10-12 — picks summary `agree` / `non_edge`; `drop_control` arithmetic.
- P10-13 — DLL bench `sync_readback_count`, `pick_latency_*` (self-reported bench counters).
- P10-14 — DLL bench `coverage_err_*`, `controls.*.flagged`, `predicate_pass` (self-reported bench metrics and flags).
- P10-15 — `sync_waits`, `fence_waits`, `picks_requested` / `picks_resolved`, `frames_used`, `glyph_missing`, `gpu_item_index`, `hover_source`, event-log virtual clock.
- P10-16 — `host.frames_presented`, `host.readback_ok`, `host.presented_copy`, `interaction.*` before/after values (product self-reported), beside the independent PNG content checks.

**7** checks have a gate that cannot move with product output (0 / constant /
by construction), named:

1. P10-15 — `sync_waits == 0` (the counter is never incremented on the product
   path: 0 by construction) and `fence_waits >= frames_used - 1` (= 35; one
   pacing wait per frame after the first is what the host's own counter
   reports, so the floor holds by construction unless the counter breaks).
2. EV-C-text — both sides of every contrast ratio are harness constants.
3. P10-10 — the control is an identity; the token contrasts and the greyscale
   luminance separation are computed from constants.
4. P10-05 — `hover_not_selected` is `rel_lum(VIEWER_HOVER) - rel_lum(VIEWER_SELECTED) > 0.05` on constants (not pixels).
5. P10-02 — the camera invariants are gate-kept by required unit-test names
   present as strings in tests/phase10_tests.blood (and by the two
   `Positive control:` strings); a source-text search cannot move with the
   compiled product.
6. P9-04 — `unique_hatch` is true by construction from the harness list.
7. P9-11 — the saved greyscale image is never read: `min_sep` is the
   luminance separation of the emitted fill hex strings; with fewer than two
   fills `min((...), default=1.0)` passes.

Two more checks carry a constant pass condition beside movable ones: P9-15
(`min_ink_contrast >= 3.0` is computed over the literal palette16 list and
`'#20262C'`) and P10-04 (`colour_ctrl_ok` is a self-test of the tolerance
predicate on harness constants).

Also noted (not counted above): P10-03's row is replaced by `NOT IMPLEMENTED`
when the timing gate fails, so a real perf failure reads as INCOMPLETE rather
than FAIL; P9-09 and P9-02-a3 skip the legend-bottom assertion when the swatch
regex finds nothing (`legend_bottom is None`); P9-07 takes `n_pages` from the
product's own printed header.

## Cheap fixes proposed (not applied)

Each fix is described by file, line (at a4b36fcc) and the control to add; the
captain can raise them as separate oracle-change PRs.

1. **EV-C-text** (`scripts/design-eval.py` l.4842-4889): replace the two
   hard-coded tokens with the text fill colours actually emitted — parse
   `fill="#xxxxxx"` inside `<text ...>` elements of the regenerated SVGs (or
   extend the evalkit `svg-colour-scan` kernel to return text fills) and
   measure each against the backgrounds each text sits on (`#FBFAF7` sheet,
   `#F1EEE7` diagnostic, `#FFFFFF` cell). Add a positive control: an SVG copy
   with one text fill replaced by `#DDDDDD` must be flagged by the same
   function; assert the flag like P10-01 does.
2. **P10-01 glyph control** (l.2795-2799): the control assigns
   `tampered_g['glyph_missing'] = 3` and checks the assignment. Replace with a
   real predicate call: extract the loop body into `glyph_problems(layout)` and
   assert `glyph_problems(tampered_g)` is non-empty on the tampered copy and
   empty on S1.
3. **P10-08 provenance control** (l.3922-3932): run the two tampered layouts
   through a shared `provenance_problems(layout, man, building, state)` function
   (the code the loop uses) and assert the returned list is non-empty, instead
   of asserting string surgery on the copies.
4. **P10-09 determinism control** (l.3962-3967): `det_control` only proves a
   byte flip changes bytes. Replace it with a real control: take the S1 manifest
   copy, change one `counts.visible_items` and assert
   `viewer_stable_manifest(a) != viewer_stable_manifest(b)`, and change one
   `measured.*` field and assert they are still equal (the masking rule).
5. **P10-10 control and greyscale gate** (l.4041-4046, 4076-4092, 4109):
   replace `ind_control = contrast(VIEWER_FIELD, VIEWER_FIELD) < 3.0` with a
   real count-predicate control — run the indicator count on S1 (which has no
   clip and no hover pixels) and assert it is flagged; and read the saved
   greyscale PNG back with Pillow (grey level of the indicator pixels vs the
   field) instead of comparing constants.
6. **P10-11 control** (l.4197-4201): wrap the `clip.plane` text equality and
   layout-state checks in `clip_problems(rec)` and assert it flags the tampered
   copy (and accept a non-empty only when `clip.plane` is missing or differs from
   `clip: x = 6.000 m, keep negative`).
7. **P10-12 dropped-samples control** (l.4254-4258): replace the arithmetic
   `drop_control` with a real one: tamper one non-edge sample's `gpu.item_id` in
   a copy of the B1 picks and assert the recomputed sample-by-sample agreement
   falls below 99 %.
8. **P10-05 constants** (l.3494): `hover_not_selected` compares
   `VIEWER_HOVER` and `VIEWER_SELECTED` constants. Measure the rendered outline
   colours from the S5 / S6 PNGs instead (or mark the check as a constants
   check in the requirement text).
9. **P10-02 unit tests** (l.2899-2918): the required camera tests are matched by
   name in the test source. Run `blood test --list` (or check the committed
   test-run summary) for the names, or at minimum require the tests to carry
   the positive-control assertions inside the same test bodies.
10. **P9-11** (l.5861-5873): read the saved greyscale PNG back and assert the
    fills stay separable in the image, and fail when fewer than two fills are
    found (replace `default=1.0` with a failure).
11. **P9-09 / P9-02-a3 legend anchor** (l.5136-5144, 5201-5202, 5237): when
    `sw` is empty, `legend_bottom is None` skips the anchor assertion; require
    `legend_bottom is not None` (the sheets do carry swatches).
12. **P9-07** (l.5624-5628, 5660-5668): take `n_pages` from the schedule's own
    row count and page capacity (or require `n_pages >= 2` for a schedule whose
    rows cannot fit one page) instead of trusting the printed header only.
13. **P9-09 / P10-03 reporting** (l.2975-2988): emit a FAIL row (not
    `NOT IMPLEMENTED`) when the perf gate fails so a regression is a FAIL in the
    summary; keep NOT IMPLEMENTED for a missing capture.
14. **P10-13 / P10-14** (l.4316-4345, 4396-4435): the bench records are trusted
    as reported; consider recomputing `pick_flagged`'s `triangles` floor from the
    bench's declared instance count (already in the record) and recording the
    golden card diff in the row (it already does) — no change needed if the
    bench stays the declared instrument.
15. **P9-03 / P9-06 / P9-09** (l.4986-5148): add positive controls like P9-15's
    (a synthetic plan polygon set with a high neutral share, a witness with a
    wrong overshoot, a sheet with a 70 mm titleblock gap) run through the same
    predicates and asserted.

