# Scarpa Phase 9 design eval report

- commit: `8e91deaed974c9f813eb9710533decd5c4b3e9b5` (branch `feature/scarpa-phase9-issuable-set`)
- built binary: `C:\Users\ravip\River Pilot\scarpa-phase9\build\scarpa-phase9.exe` sha256 `5461320ff987b3c1b790c413641ba480ece488b75d131f9f91c68ef03e9e60f9`
- blood: blood 0.0.23 (#5451f8f8, store vintage #ce5d0f30); OS: Windows-11-10.0.26300-SP0; Edge: 159.0.4402.78; font: 'Segoe UI' (pinned stack first family; system font, no downloads); Python 3.14.5 + Pillow 12.3.0
- overall: **INCOMPLETE (NOT IMPLEMENTED checks)** — 19 checks, 15 passed, 0 failed, 4 NOT IMPLEMENTED, 0 waived

## Checks

| id | requirement | observed | expected | result | evidence |
| --- | --- | --- | --- | --- | --- |
| P9-14 | EV-H / P9-14 artifact byte identity | 106 of 106 committed artifacts regenerate byte-identically | every committed render, sheet and schedule byte-identical to regeneration | PASS | report.json:regen_mismatches |
| EV-H | EV-H determinism | re-render of the A101 sheet and the instances schedule byte-identical: True | byte-identical | PASS | report.json:determinism |
| P9-01 | EV-B / P9-01 / TY-1 / AC-8 header and text fit | worst measured text right overrun 0.00 px (none); 25537 texts measured; outside-canvas texts 0 | zero text right edge beyond the canvas (<= 0.5 px) | PASS | metrics/text-fit.json |
| EV-B-clearance | EV-B text/text clearance | 0 text/text box overlaps (>0.3 unit both axes) | 0 overlaps | PASS | metrics/text-fit.json |
| TY-1 | TY-1 diagnostic type floor | minimum diagnostic/schedule text 10.00 px | >= 10 px | PASS | metrics/text-fit.json |
| P9-02 | P9-02 / TY-3 sheet type floor | minimum sheet text 2.50 mm (docs/renders/ordinary-house-sheet-a101.svg); 2729 sheet texts | >= 2.5 mm | PASS | metrics/text-fit.json |
| EV-C-text | EV-C / CO-1 text contrast | minimum text token contrast against its backgrounds 6.55:1 | >= 4.5:1 | PASS | metrics/contrast.json |
| CO-2 | EV-C / CO-2 non-text structural contrast | minimum structural stroke contrast 3.00:1 over 4 structural colours (#20262C, #7B8590, #857F72, #8F897B) | >= 3:1 | PASS | metrics/contrast.json |
| P9-03 | P9-03 layer-band cuts | neutral-role polygon share in canonical plans/sections: ordinary-house-plan-ground 0.00% (7 fills), school-archetype-plan 0.00% (5 fills), office-archetype-plan-ground 0.00% (5 fills), office-archetype-families-plan-ground 0.00% (5 fills), office-archetype-families-materials-plan-ground 0.00% (5 fills), school-archetype-section-cross 0.00% (11 fills), office-archetype-section-y19m 17.34% (6 fills), office-archetype-section-x13m5 0.00% (12 fills), office-archetype-families-section-x13m5 0.00% (13 fills), office-archetype-families-section-y19m 2.84% (10 fills) | neutral share <= 5% in every canonical plan; >= 3 distinct fills in every plan and section | PASS | metrics/layer-bands.json |
| P9-06 | P9-06 / LW-5 dimension extension lines | witness lines = 2 x dimension labels with 0.18 mm / 0.6 px stroke and measured overshoot 2.0 mm / 4.0 px: ordinary-house-plan-ground.svg 4/4 over [4.0], ordinary-house-section-x6m.svg 2/2 over [4.0], school-archetype-plan.svg 4/4 over [4.0], ordinary-house-sheet-a101.svg 6/6 over [2.0], school-archetype-sheet-a101.svg 8/8 over [2.0] | two per dimension, gap 1.0-1.5 mm, overshoot 1.5-2.5 mm (2-3 px / 3-5 px) | PASS | metrics/extension-lines.json |
| P9-08 | P9-08 opening storey column | text + schedule SVG + embedded A101 panel carry the storey column: ordinary-house 5 rows (5 claimed, 0 not claimed), office-archetype 121 rows (121 claimed, 0 not claimed), office-archetype-families 121 rows (121 claimed, 0 not claimed), school-archetype 57 rows (57 claimed, 0 not claimed); panel header True | storey column with declared level + elevation or not claimed; text rows = SVG rows | PASS | metrics/storey-column.json |
| P9-09 | P9-09 titleblock vertical composition | largest empty vertical gap per sheet: ordinary-house a101 51.0 mm, hapco-house-26-4 a101 51.7 mm, hapco-house-26-4 a201 51.9 mm, school-archetype a101 50.9 mm, school-archetype a201 51.1 mm, school-archetype a301 58.0 mm, office-archetype a101 49.5 mm, office-archetype a201 50.4 mm, office-archetype-families a101 49.5 mm, office-archetype-families a201 50.4 mm, office-archetype-families a301 58.0 mm, office-archetype-families-materials a101 47.8 mm, office-archetype-families-materials-edited a101 47.8 mm; legend bottom anchors: 410.0, 410.0, 410.0, 410.0, 410.0, None, 410.0, 410.0, 410.0, 410.0, None, 410.0, 410.0 | <= 60 mm on A2; legend bottom-anchored at page_h - 10 mm +/-0.1 mm; shared left margin | PASS | metrics/titleblock.json |
| P9-12 | EV-E / P9-12 goldens | 13 canonical sheet captures compared with the committed goldens; max differing px 0.0% | diff budget 0.10% at DPR 1 with per-channel tolerance 2 | PASS | metrics/goldens.json |
| P9-11 | P9-11 greyscale proof | greyscale proof saved at docs/design-eval/phase9/greyscale-ordinary-house-a101.png; plan fills 7 colours, minimum luminance separation 0.0129 | bands and fills distinguishable in greyscale (nearest two plan fills differ by >= 0.01 relative luminance; distinct hatch patterns back the palette) | PASS | metrics/greyscale.json |
| P9-04 | P9-04 / CO-6 hatch | 13 unique hatch signatures over the 16-slot palette (neutral none); hatch lines in 6 artifacts, clipped inside fill polygons, ink coverage <= 35%, vector only: ordinary-house-plan-ground 0.1%, school-archetype-plan 0.5%, office-archetype-plan-ground 0.7%, office-archetype-families-plan-ground 1.0%, ordinary-house-sheet-a101 0.6%, office-archetype-families-sheet-a101 0.5% | unique signatures; hatch clipped inside polygons; coverage <= 35%; vector only; legend swatch carries hatch | PASS | metrics/hatch.json |
| P9-05 | P9-05 PDF export | NOT IMPLEMENTED: no vector PDF writer in this PR; sheets and schedules are SVG only | implemented check | NOT IMPLEMENTED | - |
| P9-07 | P9-07 paginated schedule sheets | NOT IMPLEMENTED: schedules remain single-document SVG tables in this PR (no fixed page size, no page k of N) | implemented check | NOT IMPLEMENTED | - |
| P9-10 | P9-10 state matrix (EV-F) | NOT IMPLEMENTED: stress fixtures under examples/design-eval/ are not added in this PR | implemented check | NOT IMPLEMENTED | - |
| P9-13 | P9-13 cross-output consistency sweep | NOT IMPLEMENTED: register/title/page-tag consistency is spot-checked in the unit tests, not asserted here | implemented check | NOT IMPLEMENTED | - |

## Captures

| id | input | viewport | dpr | png | sha256 | bytes | ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ordinary-house-sheet-a101 | docs/renders/ordinary-house-sheet-a101.svg | 2245x1587 | 1 | captures/ordinary-house-sheet-a101.png | `c6e5185930127cd3` | 159320 | 923 |
| hapco-house-26-4-sheet-a101 | docs/renders/hapco-house-26-4-sheet-a101.svg | 2245x1587 | 1 | captures/hapco-house-26-4-sheet-a101.png | `3b494a2c23224503` | 154494 | 852 |
| hapco-house-26-4-sheet-a201 | docs/renders/hapco-house-26-4-sheet-a201.svg | 2245x1587 | 1 | captures/hapco-house-26-4-sheet-a201.png | `6f7060382cfa8cb9` | 143972 | 833 |
| school-archetype-sheet-a101 | docs/renders/school-archetype-sheet-a101.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a101.png | `42484302e66e27c0` | 206673 | 932 |
| school-archetype-sheet-a201 | docs/renders/school-archetype-sheet-a201.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a201.png | `2408a31790d2845a` | 112395 | 901 |
| school-archetype-sheet-a301 | docs/renders/school-archetype-sheet-a301.svg | 2245x1587 | 1 | captures/school-archetype-sheet-a301.png | `8c9a5b02447cd191` | 254882 | 857 |
| office-archetype-sheet-a101 | docs/renders/office-archetype-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-sheet-a101.png | `e6718876119abe28` | 255825 | 911 |
| office-archetype-sheet-a201 | docs/renders/office-archetype-sheet-a201.svg | 2245x1587 | 1 | captures/office-archetype-sheet-a201.png | `3ad22ad5c8ef503d` | 277803 | 1055 |
| office-archetype-families-sheet-a101 | docs/renders/office-archetype-families-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a101.png | `3efadde5ecb09015` | 294961 | 1004 |
| office-archetype-families-sheet-a201 | docs/renders/office-archetype-families-sheet-a201.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a201.png | `f92551d1ed33c9ba` | 207517 | 1047 |
| office-archetype-families-sheet-a301 | docs/renders/office-archetype-families-sheet-a301.svg | 2245x1587 | 1 | captures/office-archetype-families-sheet-a301.png | `8944efd4a1586fbd` | 116146 | 901 |
| office-archetype-families-materials-sheet-a101 | docs/renders/office-archetype-families-materials-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-materials-sheet-a101.png | `28372d6d2804f7cc` | 276145 | 871 |
| office-archetype-families-materials-edited-sheet-a101 | docs/renders/office-archetype-families-materials-edited-sheet-a101.svg | 2245x1587 | 1 | captures/office-archetype-families-materials-edited-sheet-a101.png | `c20b75da106f9631` | 276954 | 979 |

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
```

Environment: Windows, Blood 0.0.23, Edge 159 headless, Python 3.14.5 + Pillow 12.3.0, Segoe UI

