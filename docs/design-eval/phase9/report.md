# Scarpa Phase 9 design eval report

- commit: `194e734` (branch `feature/scarpa-phase9-issuable-set`)
- built binary: `C:\Users\ravip\River Pilot\scarpa-phase9\build\scarpa-phase9.exe` sha256 `ed102ad27c94ba3f9c5c762a915645520c5dc2fd820cad8da194c777c5147c84`
- blood: blood 0.0.23 (#5451f8f8, store vintage #ce5d0f30); OS: Windows-11-10.0.26300-SP0; Edge: 159.0.4402.78; font: 'Segoe UI' (pinned stack first family; system font, no downloads); Python 3.14.5 + Pillow 12.3.0
- overall: **PASS** — 23 checks, 23 passed, 0 failed, 0 NOT IMPLEMENTED, 0 waived

## Checks

| id | requirement | observed | expected | result | evidence |
| --- | --- | --- | --- | --- | --- |
| P9-14 | EV-H / P9-14 artifact byte identity | 141 of 141 committed artifacts regenerate byte-identically | every committed render, sheet and schedule byte-identical to regeneration | PASS | report.json:regen_mismatches |
| EV-H | EV-H determinism | re-render of the A101 sheet and the instances schedule byte-identical: True | byte-identical | PASS | report.json:determinism |
| P9-01 | EV-B / P9-01 / TY-1 / AC-8 header and text fit | worst measured text right overrun 0.00 px (none); 26607 texts measured; outside-canvas texts 0 | zero text right edge beyond the canvas (<= 0.5 px) | PASS | metrics/text-fit.json |
| EV-B-clearance | EV-B text/text clearance | 0 text/text box overlaps (>0.3 unit both axes) | 0 overlaps | PASS | metrics/text-fit.json |
| TY-1 | TY-1 diagnostic type floor | minimum diagnostic/schedule text 10.00 px | >= 10 px | PASS | metrics/text-fit.json |
| P9-02 | P9-02 / TY-3 sheet type floor | minimum sheet text 2.50 mm (docs/renders/ordinary-house-sheet-a101.svg); 2729 sheet texts | >= 2.5 mm | PASS | metrics/text-fit.json |
| EV-C-text | EV-C / CO-1 text contrast | minimum text token contrast against its backgrounds 6.55:1 | >= 4.5:1 | PASS | metrics/contrast.json |
| CO-2 | EV-C / CO-2 non-text structural contrast | minimum structural stroke contrast 3.00:1 over 4 structural colours (#20262C, #7B8590, #857F72, #8F897B) | >= 3:1 | PASS | metrics/contrast.json |
| P9-15 | P9-15 renderer fragment fidelity (A facet seams, B clip seams, C fill-seam weights) | ordinary-house elevation round timber column (x 487.46..494.88): 2 silhouette lines, 0 interior facet seams; ordinary-house axonometric at x=226.37: 1 ink line(s), 0 outside the 8.47 px source edge; fill-seam strokes at face weight: elevation True (69 polygons), sheet True (1716 polygons); min ink-vs-fill contrast 3.03:1; positive controls: facet seam True, clip stub True, light fill seam True | zero stroked facet seams inside the curved column (silhouettes only), zero stroked clip seams at the x=226.37 repro, fill seams at the face weight; positive controls flagged | PASS | metrics/fragment-fidelity.json |
| P9-03 | P9-03 layer-band cuts | neutral-role polygon share in canonical plans/sections: ordinary-house-plan-ground 0.00% (7 fills), school-archetype-plan 0.00% (5 fills), office-archetype-plan-ground 0.00% (5 fills), office-archetype-families-plan-ground 0.00% (5 fills), office-archetype-families-materials-plan-ground 0.00% (5 fills), school-archetype-section-cross 0.00% (11 fills), office-archetype-section-y19m 17.34% (6 fills), office-archetype-section-x13m5 0.00% (12 fills), office-archetype-families-section-x13m5 0.00% (13 fills), office-archetype-families-section-y19m 2.84% (10 fills) | neutral share <= 5% in every canonical plan; >= 3 distinct fills in every plan and section | PASS | metrics/layer-bands.json |
| P9-06 | P9-06 / LW-5 dimension extension lines | witness lines = 2 x dimension labels with 0.18 mm / 0.6 px stroke and measured overshoot 2.0 mm / 4.0 px: ordinary-house-plan-ground.svg 4/4 over [4.0], ordinary-house-section-x6m.svg 2/2 over [4.0], school-archetype-plan.svg 4/4 over [4.0], ordinary-house-sheet-a101.svg 6/6 over [2.0], school-archetype-sheet-a101.svg 8/8 over [2.0] | two per dimension, gap 1.0-1.5 mm, overshoot 1.5-2.5 mm (2-3 px / 3-5 px) | PASS | metrics/extension-lines.json |
| P9-08 | P9-08 opening storey column | text + schedule SVG + embedded A101 panel carry the storey column: ordinary-house 5 rows (5 claimed, 0 not claimed), office-archetype 121 rows (121 claimed, 0 not claimed), office-archetype-families 121 rows (121 claimed, 0 not claimed), school-archetype 57 rows (57 claimed, 0 not claimed); panel header True | storey column with declared level + elevation or not claimed; text rows = SVG rows | PASS | metrics/storey-column.json |
| P9-09 | P9-09 titleblock vertical composition | largest empty vertical gap per sheet: ordinary-house a101 51.0 mm, hapco-house-26-4 a101 51.7 mm, hapco-house-26-4 a201 51.9 mm, school-archetype a101 50.9 mm, school-archetype a201 51.1 mm, school-archetype a301 58.0 mm, office-archetype a101 49.5 mm, office-archetype a201 50.4 mm, office-archetype-families a101 49.5 mm, office-archetype-families a201 50.4 mm, office-archetype-families a301 58.0 mm, office-archetype-families-materials a101 47.8 mm, office-archetype-families-materials-edited a101 47.8 mm; legend bottom anchors: 410.0, 410.0, 410.0, 410.0, 410.0, None, 410.0, 410.0, 410.0, 410.0, None, 410.0, 410.0 | <= 60 mm on A2; legend bottom-anchored at page_h - 10 mm +/-0.1 mm; shared left margin | PASS | metrics/titleblock.json |
| P9-02-a3 | P9-02 / TY-3 A3 capture (420 x 297 mm): type floor, titleblock gap cap, legend anchor | ordinary-house-a3 viewBox A3, min font 2.50 mm (measured 2.50 mm), titleblock largest gap 26.4 mm (cap 42.4), legend bottom 287.0 mm, capture [1587, 1122]; school-archetype-a3 viewBox A3, min font 2.50 mm (measured 2.50 mm), titleblock largest gap 27.9 mm (cap 42.4), legend bottom 287.0 mm, capture [1587, 1122]; office-archetype-a3 viewBox A3, min font 2.50 mm (measured 2.50 mm), titleblock largest gap 27.2 mm (cap 42.4), legend bottom 287.0 mm, capture [1587, 1122] | three A3 sheets: viewBox 0 0 420 297; min text >= 2.5 mm (font-size and measured); titleblock largest gap <= 60 x 297/420 = 42.4 mm; legend bottom-anchored at 287.0 mm; text inside the canvas; Edge capture at 1587 x 1122 | PASS | metrics/a3-capture.json |
| P9-05 | P9-05 vector PDF | sheet PDFs: 13/13 page box = paper mm +/-0.1, 1 page, text = SVG text set, Title/Subject, no timestamps, byte-identical re-run; schedule PDFs: 19, page count = schedule pages, A2 box, text covered; raster parity at 150 dpi (3508 x 2480, WinRT rasterised at 300 dpi and box-filtered; text boxes masked for the declared Helvetica-vs-Segoe-UI font substitution): ordinary-house-sheet-a101 0.000%, school-archetype-sheet-a101 0.000%, office-archetype-families-sheet-a101 0.000% | page box = paper mm +/-0.1; one PDF page per sheet/schedule page; extracted text = SVG text; differing pixels <= 0.5% outside substituted-font glyph boxes; deterministic; metadata; no timestamps; no /Image | PASS | metrics/pdf.json, metrics/pdf-parity.json |
| P9-05-vector | P9-05 vector-content equality with the SVG (DC brief rev 3): arcs, sweeps and element counts | 13 sheet PDFs: 128 SVG arcs, 128 matched to a PDF stroked polyline, 0 missing, 0 wrong sweep (>7.5 deg), 0 wrong radius (>0.02 mm); max /sweep error/ 0.01 deg; element counts (rect/line/polygon/circle/path) equal: True | every SVG arc has a matching PDF stroked polyline with the same endpoints, constant radius and exact sweep (<= 7.5 deg); PDF element counts equal the SVG element counts | PASS | metrics/pdf-vector-equality.json |
| P9-05-sensitivity | P9-05 sensitivity controls (one deleted 0.13 mm hatch stroke; one deleted arc) — opt-in -SensitivityProbe | parity: deleted one 152.00 mm 0.13 mm hatch stroke (stroke block 8672) from a copy of the office-archetype-families-sheet-a101 PDF: differing pixels outside the text mask rose from 0.000% to 0.010% (+889 px = +0.0102% of the page); vector: deleted one arc stroke polyline from a copy of the same PDF: arc missing count 0 -> 1 (matched 31 -> 30) of 31 SVG arcs, so the vector-equality check catches a deleted arc | the box-filtered parity measure responds to one missing 0.13 mm hairline (rise >= 0.005% of the page; one missing hairline on A2 is far below the 0.5% budget) and the vector-equality check catches a deleted arc | PASS | metrics/pdf-parity-sensitivity.json |
| P9-07 | P9-07 paginated schedule sheets | 19 schedules: fixed page frame (height = width * 420/594), page k of N once per page, totals once on the last page, every text-schedule row present exactly once; multi-page schedules: school-archetype-spaces 2 pages / 31 rows, school-archetype-openings 3 pages / 57 rows, school-archetype-takeoff 2 pages / 36 rows, office-archetype-spaces 5 pages / 119 rows, office-archetype-openings 5 pages / 121 rows, office-archetype-takeoff 9 pages / 239 rows, office-archetype-families-spaces 5 pages / 119 rows, office-archetype-families-openings 5 pages / 121 rows, office-archetype-families-takeoff 9 pages / 239 rows, office-archetype-families-types 2 pages / 39 rows, office-archetype-families-instances 18 pages / 479 rows | fixed page size; repeated header and register on every page; totals once; rows cover the source exactly once; page k of N; zero-row page explicit | PASS | metrics/pagination.json |
| P9-10 | P9-10 / EV-F stress state matrix | 14 states across 6 stress fixtures (empty, long names + CJK/emoji, 18 materials, missing claims, 121 openings, 5-12 mm layers): empty-building/schedule_svg=PASS, long-names/render=PASS, long-names/schedule_svg=PASS, long-names/schedule_pdf=PASS, many-materials/render=PASS, many-materials/schedule_svg=PASS, missing-claims/render=PASS, missing-claims/schedule_svg=PASS ... | each state passes for its output kind or fails typed (exit 1, typed message, no output file) | PASS | metrics/state-matrix.json |
| P9-13 | P9-13 cross-output consistency sweep | fact ground-south-interior floor area 44.969 m2 equal across plain render tag, spaces schedule text, spaces schedule SVG, sheet A101 panel and extracted PDF text; register clause present on every output kind | the same fact equals across render caption, sheet, schedule text, schedule SVG and PDF | PASS | metrics/cross-output.json |
| P9-12 | EV-E / P9-12 goldens | 13 canonical sheet captures compared with the committed goldens; max differing px 0.0% | diff budget 0.10% at DPR 1 with per-channel tolerance 2 | PASS | metrics/goldens.json |
| P9-11 | P9-11 greyscale proof | greyscale proof saved at docs/design-eval/phase9/greyscale-ordinary-house-a101.png; plan fills 7 colours, minimum luminance separation 0.0129 | bands and fills distinguishable in greyscale (nearest two plan fills differ by >= 0.01 relative luminance; distinct hatch patterns back the palette) | PASS | metrics/greyscale.json |
| P9-04 | P9-04 / CO-6 hatch | 13 unique hatch signatures over the 16-slot palette (neutral none); hatch lines in 6 artifacts, clipped inside fill polygons, ink coverage <= 35%, vector only: ordinary-house-plan-ground 0.1%, school-archetype-plan 0.5%, office-archetype-plan-ground 0.7%, office-archetype-families-plan-ground 1.0%, ordinary-house-sheet-a101 0.6%, office-archetype-families-sheet-a101 0.5% | unique signatures; hatch clipped inside polygons; coverage <= 35%; vector only; legend swatch carries hatch | PASS | metrics/hatch.json |

## Captures

| id | input | viewport | dpr | png | sha256 | bytes | ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ordinary-house-sheet-a101 | docs/renders/ordinary-house-sheet-a101.svg | 2245x1587 | 1 | captures/ordinary-house-sheet-a101.png | `ce51a1cd89da15e4` | 156882 | 1001 |
| hapco-house-26-4-sheet-a101 | docs/renders/hapco-house-26-4-sheet-a101.svg | 2245x1587 | 1 | captures/hapco-house-26-4-sheet-a101.png | `797ea8f91c021182` | 154210 | 1005 |
| hapco-house-26-4-sheet-a201 | docs/renders/hapco-house-26-4-sheet-a201.svg | 2245x1587 | 1 | captures/hapco-house-26-4-sheet-a201.png | `700bfd14d09adee4` | 143513 | 987 |
| school-archetype-sheet-a101 | docs/renders/school-archetype-sheet-a101.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a101.png | `43c6045086baca59` | 206171 | 1054 |
| school-archetype-sheet-a201 | docs/renders/school-archetype-sheet-a201.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a201.png | `54cee1a0495f1071` | 111941 | 1035 |
| school-archetype-sheet-a301 | docs/renders/school-archetype-sheet-a301.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a301.png | `8c9a5b02447cd191` | 254882 | 1060 |
| office-archetype-sheet-a101 | docs/renders/office-archetype-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-sheet-a101.png | `b299a32175904f14` | 254451 | 1141 |
| office-archetype-sheet-a201 | docs/renders/office-archetype-sheet-a201.svg | 2245x1587 | 1 | captures/office-archetype-sheet-a201.png | `41ffc24acf077353` | 273934 | 1286 |
| office-archetype-families-sheet-a101 | docs/renders/office-archetype-families-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a101.png | `97940bca1192155a` | 291684 | 1187 |
| office-archetype-families-sheet-a201 | docs/renders/office-archetype-families-sheet-a201.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a201.png | `b97da1426d4080a5` | 204629 | 1237 |
| office-archetype-families-sheet-a301 | docs/renders/office-archetype-families-sheet-a301.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a301.png | `8944efd4a1586fbd` | 116146 | 991 |
| office-archetype-families-materials-sheet-a101 | docs/renders/office-archetype-families-materials-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-materials-sheet-a101.png | `1f603796cca4ea2f` | 273836 | 1142 |
| office-archetype-families-materials-edited-sheet-a101 | docs/renders/office-archetype-families-materials-edited-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-materials-edited-sheet-a101.png | `cef5e10a32fdf9c1` | 274647 | 1132 |

## Pixel diffs (goldens)

- ordinary-house-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- hapco-house-26-4-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- hapco-house-26-4-sheet-a201: 0 differing px (0.0%), boxes [] — PASS
- school-archetype-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- school-archetype-sheet-a201: 0 differing px (0.0%), boxes [] — PASS
- school-archetype-sheet-a301: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-sheet-a201: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-families-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-families-sheet-a201: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-families-sheet-a301: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-families-materials-sheet-a101: 0 differing px (0.0%), boxes [] — PASS
- office-archetype-families-materials-edited-sheet-a101: 0 differing px (0.0%), boxes [] — PASS

## Re-run

```
pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out -Commit <sha>
pwsh -NoProfile scripts/design-eval.ps1 -Out design-eval-out -Commit <sha> -SensitivityProbe   # adds the opt-in 23rd check P9-05-sensitivity (one deleted 0.13 mm hatch stroke + one deleted arc)
```

This report was produced with `-SensitivityProbe` (23 checks, 23 passed).

Environment: Windows, Blood 0.0.23, Edge 159 headless, Python 3.14.5 + Pillow 12.3.0, Segoe UI

