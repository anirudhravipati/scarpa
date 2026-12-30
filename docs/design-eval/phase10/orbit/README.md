# RQ-037 orbit-faces evidence (P10-18)

**Defect.** The window packed one face list at open (`view_draw` for the token's fixed direction), so turning the camera on `office-archetype` showed only slab bands. **Fix** (`52881bac`, base `a4b36fcc`): uncut window views pack the full outward face set (`scene.outward_view_draw`; every face quad in canonical Scene order) and the renderer discards back faces per fragment against the live eye and depth-tests; cut tokens keep `view_draw`. Counts: office `visible_items` 2 323 → 4 646, triangles 4 646 → 9 292; house 644 → 1 292 items, 911 → 1 830 triangles. Cost (implementer, quiet GPU): WARP 640×400 frame 0.92 → 1.08 s, 26-frame ticks-only 24.03 → 28.02 s, 15-frame orbit probe 20.9 → 24.96 s.

**Predicate** (`scripts/design-eval.py::orbit_frame_problems`), over the unobstructed viewport (layout `viewport` [0,56,640,296] minus the open `legend` [368,64,264,192]; field #F1EEE7 ±20): building share ≥ 10 %; hollow (field pixels strictly between the topmost and bottommost building pixel of each unobstructed column) ≤ 0.1 %; ≥ 1 Scene colour (swatch fill ±2 or neutral #B9C0C7) ≥ 0.25 %.

| pose | fix: building % / hollow % / families | pre-fix (base build): building % / hollow % / families |
| --- | --- | --- |
| home yaw 45 | 23.22 / 0.006 / 3 | 23.22 / 0.006 / 3 |
| yaw 135 | 23.22 / 0.006 / 2 | 23.01 / 0.54 / 1 flagged |
| yaw 225 | 23.22 / 0.006 / 2 | 22.73 / 1.34 / 1 flagged |
| yaw 315 | 23.22 / 0.006 / 3 | 23.07 / 0.26 / 3 flagged |
| pitch +89 | 18.34 / 0.000 / 1 | — |
| pitch −89 | 18.34 / 0.004 / 1 (neutral 17.68 %) | 1.74 / 88.84 / 0 flagged |
| yaw 225 clicked (tooltip drawn) | 17.13 / 27.12 recorded only / 2 | — |
| perspective yaw 405 | 23.76 / 0.000 / 3 | — |

Fix run: `orbit-faces.scenario.json` exit 0, 34 frames of budget 80, 16 expects, 1 pick resolved; two runs byte-identical (the sidecars carry one build's exe hash). Pre-fix frames: `a4b36fcc` built from `git archive` in a temp folder with the same `scarpa_viewer.dll` (no Rust change in the fix), same pose order. Controls (P10-18): hollowed home copy flagged `solid body` at 17.04 %, empty viewport flagged `nearly empty`, 0 families. P10-16 real-window smoke (merged build, zoom step 7 then orbit step 8): presented frame after the 72° orbit drag at the zoom-in bound (yaw 63 → 135, perspective, D 5.422972 m), band rows 15–85 %: building 96.89 % ≥ 5 %, hollow 3.13 % ≤ 5 % — all of the hollow is the hover tooltip panel (field-coloured box over the roof); hollowed control 19.82 % flagged. Before the zoom branch merged the presented frame was the turned house: building 34.28 %, hollow 3.11 %.
**Files.** `fix-*.png` (+ `.shot.json`): home, yaw135, yaw225, yaw315, pitch-up, pitch-down, persp-yaw; `fix-yaw225-selected.png` (click selection + tooltip); `pre-fix-*.png`: home, yaw135, yaw225, yaw315, pitch-down; `smoke-presented-turned.png` (+ `.shot.json`): presented real-window frame; `orbit-evidence.json`: every stat, controls, thresholds, counts, timing.
**Reproduce.** `powershell -NoProfile -File scripts\design-eval.ps1 -Only P10-18 -Out <dir> -SkipBuild -SkipViewerBuild` (~52 s, PASS), or `build\scarpa-phase10.exe view examples/office-archetype.scarpa.json axonometric --script examples/design-eval/viewer/scripts/orbit-faces.scenario.json --out <dir> --size 640x400 --dpr 1 --adapter cpu` (~47 s, exit 0).
