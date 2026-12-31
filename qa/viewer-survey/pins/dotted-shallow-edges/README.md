# Viewer edge lines on the shallow isometric (30°) edges render dotted at dpr 1 — they are solid at dpr 2

Confirmed on main `60782a6`, 2026-12-31, from the principal's look at the ordinary-house in the
viewer window ("the lines seem to not render fully in some cases"). **Severity: medium** — the
default example's home view has visibly broken (dashed) outlines along the shallow edges at the
default 1× capture; the real window on this 125 % display shows it too; a 2× capture does not.

## What a person sees

In the home axonometric of `examples/ordinary-house.scarpa` the edges that are close to horizontal
on screen — the roof slab's eave line and the slab-upper top edge on the east side — are broken
into dark dashes with gaps, while the steeper edges (vertical wall corners) and the other edges
are solid. The slope of the affected edges is **−0.577** (= −tan 30°), the isometric horizontal
edge slope at yaw 45°, pitch 35.264°.

Pictures: `evidence/viewer-1600x1000-home.png` (1600×1000 capture, dpr 1, on `60782a6`),
`evidence/viewer-1600x1000-east-8x.png` (8× crop: the upper line is a row of dots, the lower line
under it is solid), `evidence/viewer-1600x1000-east-3x.png` (3× crop, context),
`evidence/real-window-01-open.png` + `evidence/real-window-east-8x.png` (the real interactive
window on this laptop, desktop dpi 1.25 — the same dotted line), and
`evidence/viewer-800x500-dpr2.png` (the same view at 800×500 logical, dpr 2 = 1600×1000 device
pixels: the same lines are **solid**).

The diagnostic SVG render of the same view (`docs/renders/ordinary-house-axonometric.svg`) draws
these edges as continuous vector strokes — this is only the viewer's edge rasteriser.

## Measurement

`evidence/measure-ink-per-column.ps1` follows one edge line (`y = y0 + m·(x − x0)`, m = −0.57735)
and sums the ink weight of the rows within ±3 px: `w = clamp((bg − lum)/(bg − ink), 0, 1)` with
bg 133 (#5B8FC7) and ink 37 (#20262C). For a 0.9 px pen at 30° the analytic box-filter coverage
`cov = clamp(half_px + 0.5 − d, 0, 1)` gives the **same total ink in every column**:
`(0.95 − d) + (0.95 − (0.866 − d)) = 1.034`.

| line (1600×1000 capture, dpr 1) | columns | full ink (≥ 0.9) | weak columns |
| --- | --- | --- | --- |
| upper east slab edge, x 876..1000 (`measure-dpr1-east-line.txt`) | 125 | 104 (1.03–1.04 each) | **21 at 0.16–0.35** |
| roof-slab top silhouette edge, x 530..700 | 171 | 123 (1.2–1.5 each) | 37 at 0.19–0.49 |

Ink per column of the upper east line, first 30 columns (x 876..905):

```
0.16 1.04 0.18 0.35 0.32 0.22 1.04 0.16 1.04 0.22 0.31 1.03 0.18 1.03 0.17 1.03 0.26 0.28 1.03
0.17 1.03 0.17 1.03 1.04 0.24 1.04 0.16 1.04 0.19 1.04 …
```

So ~17 % of the line's columns carry a fifth of the ink they should — that is the dash. The same
line further right (x 1005..1031) is full ink 1.03–1.11 in all 27 columns, so the dash is local
to the stretch over the east side.

**dpr 2 is solid:** `evidence/viewer-800x500-dpr2.png` (800×500 logical → 1600×1000 device px),
the same 30° line (its own coordinates) is 2.07–2.15 ink in all 29 measured columns
(`measure-dpr2-east-line.txt`); the pen there is 1.8 device px (width_logical 0.9 × dpr 2).
At dpr 1 the pen is 0.9 device px.

Row detail of one weak column (dpr 1, x = 900, line at y ≈ 480.75): row 480 (0.25 px from the
line, coverage predicted **0.74**) has **no ink at all**; row 481 (0.65 px, predicted 0.30) has
0.24. At x = 896, where the line runs midway between rows (0.43 px each, predicted 0.52), both
rows have ink (0.52 / 0.51). So the fragments that should carry the *largest* coverage — the row
whose centre is ~0.15–0.3 px from the line — are **absent**, not faint. The same happens at the
x = 888 and x = 884 columns.

## Code location (what I think is responsible)

- `viewer/src/render.rs` `fs_edge` (lines 258–283): the analytic coverage
  `cov = clamp(i.half_px + 0.5 − d, 0, 1)` with `d = length(q − (seg_a + ab·t))`, and the
  `discard` when `cov <= 0`. The formula as written predicts a solid 0.9 px line at 30°
  (1.034 ink per column, never below 0.52 per row) — so the formula is not producing the gap;
  the fragment is missing before/around it.
- `viewer/src/render.rs` `edge_vertex` (lines 134–194): the quad is widened by
  `quad_half = width_px * 0.5 + 1.0` (line 158) on each side, and its **depth is the centre-line
  depth carried across the whole width**: `z = mix(za, zb, alc)` (lines 172–181) — it does not
  vary with the perpendicular offset. The depth bias is `G.screen.z = 0.0005` m (`params` at
  line 1334; bias at line 171).
- Leading hypothesis: **the depth test** against the face on the near side. A pixel whose centre
  is 0.2–0.3 px off the edge line is over the coplanar face, whose depth differs from the
  centre-line depth by (offset × the face's depth gradient). At 1600×1000 the ortho view spans
  ~19.3 m over ~850 px (≈ 0.023 m/px), and with the 35.26° pitch the depth gradient along the
  roof plane is ~0.013 m/px, so 0.25 px ≈ 0.003 m — larger than the 0.0005 m bias — so the
  fragment can lose the Less test to the face it is the outline of. When the line sits midway
  between rows (both rows ≥ 0.43 px away) the test result differs, which matches the observed
  "weak only when the line is near a row centre" pattern. This is a hypothesis from reading and
  measuring; a debug run (e.g. disabling the bias or logging the test) would confirm it.
- Note for the fix: `docs/phase10-viewer.md` / P10-14's linework card only exercises strokes at
  horizontal / vertical / 45° / 135°, so a 30° isometric edge is not in the card.

## Lines it touches

- `docs/phase10-viewer.md` § "linework" / the edge rendering description: edges draw as an
  analytic box-filter coverage of the stroke — a stroke with holes is not that.
- `docs/phase10-viewer.md` §7 picks agree with what is drawn (the pick agrees; the drawn line
  is just incomplete).
- RQ-172 (linework), RQ-037 (the window).

## Reproduce

```
# the dotted capture (dpr 1, 1600x1000)
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric --script qa\viewer-survey\pins\dotted-shallow-edges\evidence\open.scenario.json --out OUT --size 1600x1000 --dpr 1 --adapter cpu
# the solid dpr 2 capture
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric --script qa\viewer-survey\pins\dotted-shallow-edges\evidence\open.scenario.json --out OUT2 --size 800x500 --dpr 2 --adapter cpu
# measure
powershell -File evidence\measure-ink-per-column.ps1 -Png OUT\b00-open.png -X0 876 -X1 1000 -YAtX0 494 -Slope -0.57735
```

## Evidence (in this PR)

- `evidence/viewer-1600x1000-home.png`, `…-east-8x.png`, `…-east-3x.png`.
- `evidence/viewer-800x500-dpr2.png` — the dpr 2 capture (lines solid).
- `evidence/real-window-01-open.png`, `real-window-east-8x.png` — the real window on this laptop.
- `evidence/measure-ink-per-column.ps1`, `measure-dpr1-east-line.txt`, `measure-dpr2-east-line.txt`, `open.scenario.json`.

No product source is changed in this PR.
North-star: not consulted — every choice was forced by the task.
