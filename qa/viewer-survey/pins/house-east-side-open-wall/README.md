# The ordinary-house east side reads as an open frame: the east wall face is not drawn (since Phase 9)

Confirmed on main `60782a6` (also on `a4b36fc`), 2026-12-31, from the principal's own look at the
default example in the viewer window. **Severity: medium-high** — the default example
(`examples/ordinary-house.scarpa`), its default home view (axonometric), and its committed
`docs/renders/ordinary-house-axonometric.svg` all show the house with its east side open.

## What a person sees

In the home axonometric view the south wall is brick (purple `#8E7CC3`), but the east side (the
right-hand wall) is a **big teal field** (`#2F8E8E`, the insulation-wool legend colour) with the
slab edges crossing it and thin layer strips at the corner. The east wall's exterior is missing:
you are looking into the house.

Pictures: `evidence/viewer-1600x1000-home.png` (the viewer capture at 1600×1000 on `60782a6`),
`evidence/viewer-1600x1000-east-2x.png` (2× crop), `evidence/axonometric-committed-svg-now.png`
(the committed SVG rasterised), `evidence/axonometric-east-2x-now.png` (2× crop).

## What the teal actually is (pick probe)

`evidence/pick-probe.scenario.json` moves the pointer over three points of the teal field
(640×400 capture, window px):

| point | hover item (GPU) | CPU item |
| --- | --- | --- |
| (325, 215) — a layer strip at the corner | `east-wall/s0/cut/a0+/section-layer/insulation-wool/1/1` | `east-wall/s0/cut/a0+/section-layer/brick/0/0` at world (12.000, 0.344, 4.983) |
| (360, 230) | `partition-ground/s1/datum/a1-/projected-field/insulation-wool/-/0` | same |
| (355, 200) | `partition-upper/s0/datum/a1-/projected-field/insulation-wool/-/0` | same |

So the big teal fields are **not the east wall**: they are the interior partition walls'
datum faces (`partition-ground` / `partition-upper`, `FixedEnvelope`, thickest layer =
insulation-wool 150 mm = the teal "projected field"), seen **through the missing east wall**.
The east wall itself shows only a 0.26 m band at its south end (`east-wall … section-layer
insulation-wool/1/1` at y = 0.34 m). (The GPU/CPU pick also disagree at the band boundary —
`hover_agree: false` on the first point; a side observation.)

## Before Phase 9 vs now

| | `docs/renders/ordinary-house-axonometric.svg` fills | rasterised 1400×1100 px (drawing area) |
| --- | --- | --- |
| before `366c185` (Phase 9) | neutral `#B9C0C7` ×55, insulation-wool `#2F8E8E` ×3 (legend), brick ×105; 144 polygons | neutral **30 837 px**, brick 49 885, wool **0** |
| at `60782a6` | neutral **0**, insulation-wool **×61**, brick ×117; 277 polygons | neutral **0**, brick 50 409, wool **11 358 px** |

Before Phase 9 the east wall drew as a flat neutral grey face (the recorded limit of the day:
`docs/phase8b-n1-datum-fix.md` §2.1 "±X cut faces draw neutral"). Since Phase 9 the neutral face
is gone and the wall face is mostly undrawn, so the interior shows. The 640×400 viewer home shot
on `a4b36fc` had 879 teal px (bbox x 322..367, y 191..277) against 6 274 brick px on the south
wall; `evidence/axonometric-committed-svg-before-phase9.png` is the same view before Phase 9.

## The house's wall data

`examples/ordinary-house.scarpa.json`:

| wall | build_up | datum | stack (datum → inward) | box |
| --- | --- | --- | --- | --- |
| `south-wall` | **EnvelopeCoupled** | NegativeY | brick 100 / wool 150 / gypsum 12.5 mm | x 0..12, y 0..0.2625 |
| `east-wall` | **FixedEnvelope** | NegativeY | brick 100 / wool 150 / gypsum 12.5 mm | x 11.75..12.0, **y 0.2625..6.75** |
| `north-wall` | **FixedEnvelope** | NegativeY | same | x 0..12, y 6.75..7.0 |
| `west-wall` | **FixedEnvelope** | NegativeY | same | x 0..0.25, y 0.2625..6.75 |

The stack sums to 0.2625 m — the wall's **thickness** (x for east/west, y for south/north).
For the east wall the declared world datum is the −Y face, which is its **south end** (the end
of its 6.5 m length), so the declared build-up runs along the wall's length from that end.
The coupled `south-wall` (whose datum face is its exterior) draws correctly as brick.

## Root cause (the same as pin #39, not a separate cause)

`src/scene.blood` `build_face_quads` → `add_family_band_quads` (Phase 9 `banded` path, lines
~1609-1652, set up at ~2739-2762): a constant-tiling `FixedEnvelope` stack draws layer bands
**along the band axis from the datum plane inward**; the authored element uses its declared world
datum (`placed = Some((datum_axis, datum_sign))`, line ~2749). For `east-wall` that axis is world
−Y, so the band loop emits brick 0.1 / wool 0.15 / gypsum 0.0125 m for y = 0.2625..0.525 m only
(the 0.26 m strip at the south end), and the rest of the face (y 0.525..6.75 m, the whole exterior
elevation) gets **no quad and no neutral fallback** — the neutral fallback at line ~1689 fires
only when the band loop produced nothing at all.

Pin #39 (`qa/pin-return-wall-elevation`, `ed59f7c`) pinned the same mechanism on the
`office-archetype` ±X elevations (walls `wall-e-*`, `wall-w-*`, a 0.3 m strip left). This pin
is the **same root cause seen in the default example's axonometric** — the most visible view
in the product — and adds: the interior partition datum faces become visible through the hole;
`north-wall` and `west-wall` are the same `FixedEnvelope` + length-datum pathology (not visible in
this view; the +X elevation shows the same strips at the wall's ends). The fix for one should be
verified against both fixtures (`ordinary-house` axonometric and `office-archetype` `elevation:+x`).

## Lines it touches

- `docs/phase9-issuable-set.md` §8 "Layer-band cuts": bands on "its faces other than the datum and
  opposite faces … instead of neutral" — it does not say a face may be left undrawn.
- `docs/phase8b-n1-datum-fix.md` §2.1: "±X cut faces … draw neutral in every committed view".
- `docs/render.md` § "What is drawn": visible faces are the evaluated faces; neutral fallback for
  an unmapped face — none of this allows a face to be missing.
- `docs/phase1-ordinary-house.md`: `north-wall`, `east-wall`, `west-wall` are FixedEnvelope
  projected-field stacks (thickest layer on the datum face).

## What a person expects

The east elevation of the house is a wall (as it was before Phase 9: a neutral face; at best a
material-coloured face). Where the declared stack does not reach across the face, the remaining
face should be drawn in the neutral role colour (or the bands should follow the wall's thickness
axis); the renderer should never leave the whole exterior elevation undrawn and expose the
interior.

## Reproduce

```
.\build\scarpa-phase10.exe render examples\ordinary-house.scarpa out.svg axonometric   # same as docs/renders/ordinary-house-axonometric.svg
.\build\scarpa-phase10.exe view examples\ordinary-house.scarpa axonometric --script qa\viewer-survey\pins\house-east-side-open-wall\evidence\pick-probe.scenario.json --out OUT --size 640x400 --dpr 1 --adapter cpu
```

## Evidence (in this PR)

- `evidence/viewer-1600x1000-home.png`, `…-east-2x.png` — the viewer on `60782a6`.
- `evidence/axonometric-committed-svg-now.png`, `…-before-phase9.png`, `…-east-2x-now.png`.
- `evidence/elevation-plusx-strips-zoom.png` — `elevation:+x` on the same fixture: the wall shows
  as three narrow strips at the ends, not a face.
- `evidence/pick-probe.scenario.json`, `pick3-h01..h05.json` — the pick results quoted above.

No product source is changed in this PR.
North-star: not consulted — every choice was forced by the task.
