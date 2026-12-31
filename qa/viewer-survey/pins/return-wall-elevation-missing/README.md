# The office-archetype ±X elevations lost the east and west wall faces (only a 0.3 m strip is drawn)

Confirmed on main `a4b36fcc`, 2026-12-31, from the committed renders and from the window (pick probe).

## What happens

`docs/renders/office-archetype-elevation-plus-x.svg` (and `-minus-x`) — the `elevation:+x` / `elevation:-x`
view of `examples/office-archetype.scarpa`, also in the office A201 sheet — shows the building's
east elevation as an **open frame**: the slabs' edges and the columns, and the background where the
east wall (x = 38.0, 37.4 m long × 3.3 m per level) should be.

- Before Phase 9 (commit `366c185^`), the same view drew the east wall as one continuous neutral
  grey face (`#B9C0C7`; the doc of the day, `docs/phase8b-n1-datum-fix.md` §2.1: "the faces at
  x = 0 and x = 38.0 … are ±X cut faces and draw neutral").
- After Phase 9 (`366c185`), the authored office +X elevation has **0 neutral fills and 853
  polygons** (before: 1235 neutral fills, 617 polygons). A file diff of the counts:
  `elevation:+x` 1235 → 0 neutral, 617 → 853 polygons; `-x` the same; the school and the house
  also lose their neutral fills (467 → 0, 7/15 → 0) but their elevations still read as drawings.
- What is drawn of the east wall now is a **0.3 m strip at its south end** — the pick probe below
  hits `wall-e-l4/s0/cut/a0+/section-layer/precast-concrete/2/2` at world y = 0.478 m, and 3 px to
  the right there is **nothing** (hover item null).
- The families re-expression `examples/office-archetype-families.scarpa` draws the same view
  differently again: the east wall is a full opaque neutral-grey face (`docs/renders/office-archetype-families-elevation-plus-x.svg`,
  1235 → 211 neutral fills) — so the authored office and its re-expression no longer agree on the
  ±X elevations, though they are the same building.

## Reproduce

```
# the committed render (byte-identical to a fresh render at main a4b36fcc)
.\build\scarpa-phase10.exe render examples\office-archetype.scarpa out.svg elevation:+x
# compare with the pre-Phase-9 file:
git show 366c185^:docs/renders/office-archetype-elevation-plus-x.svg

# the window / pick probe
.\build\scarpa-phase10.exe view examples\office-archetype.scarpa elevation:+x ^
  --script qa\viewer-survey\pins\return-wall-elevation-missing\evidence\pick-strip.scenario.json ^
  --out OUT --size 640x400 --dpr 1 --adapter cpu
```

`evidence/pick-strip.scenario.json` moves the pointer to x = 148, 151 and 250 px (window
coordinates, y = 170): the pick lands on `wall-e-l4 … section-layer precast-concrete` at
`[38.000, 0.478, 16.111]` at 148 px, and returns `hover_item: null` at 151 px and at 250 px (the
middle of the elevation). In `elevation:+x` of the families fixture an earlier probe (the same
sort of script over three bay points, 250,150 / 300,170 / 200,200) hit `wall-e-l5`, `wall-e-l4`,
`wall-e-l3` cut faces (`neutral-unmapped`) at y = 11.46, 16.85, 6.08 m — the whole wall.

## Why in the code

- `src/scene.blood` `build_face_quads` → `add_family_band_quads` (Phase 9, `banded` path):
  a constant-tiling `FixedEnvelope` stack draws bands **along the layer axis** from the datum
  plane, and `if quads.len() == 0` then falls back to neutral. For the authored return walls
  `wall-e-*` / `wall-w-*` the datum is the wall's **south end** (−Y face, axis 1) because a vertical
  host datum can only be −Y (`docs/phase8b-n1-datum-fix.md` §2.1), and the declared stack is only
  0.3 m deep (200 / 75 / 25 mm) running along the wall's 37.4 m **length**. On the ±X face
  (normal axis 0) the band loop emits 3 quads covering y = 0.3..0.6 m; the rest of the face
  (y = 0.6..37.7) gets **no quad at all** — the neutral fallback only fires when the band loop
  produced nothing. The banded flag is set for every constant-tiling `FixedEnvelope` element
  (lines ~2739-2762), with the authored element using its world datum (line 2749).
- For the family instances the placement datum is used (`family_placement_datum`): `wall-e` yaw 90
  has its datum on +X (axis 0), so `face.axis == ctx.band_axis` returns early and the whole face is
  neutral — which is why the two fixtures differ.

## Lines it touches

- `docs/phase9-issuable-set.md` §8 "Layer-band cuts": bands on "its faces other than the datum and
  opposite faces — i.e. wall ends, top/bottom faces hence every plan cut cap and every wall-end cut
  cap — instead of neutral" — it does not say a face may be left undrawn.
- `docs/phase8b-n1-datum-fix.md` §2.1: "The faces at x = 0 and x = 38.0 … draw neutral in every
  committed view (Phase 4 recorded limit)."
- `docs/phase6-families.md`: the re-expression reproduces the authored office's schedule row-for-row
  and the same 617 visible faces; the ±X elevations now disagree.
- `docs/render.md` § "Phase 6 — instance-derived elements render like authored ones" — same view,
  two renderings.

## What a person expects

An `elevation:+x` of the office shows its east elevation as a wall — the committed render before
Phase 9 (neutral face) or, at best, the documented honest limit. A blank frame with a 0.3 m strip
is neither. Either the band path fills the remainder of the face with the neutral role colour (or
clamps the bands to the face and draws the rest neutral), or return walls keep their whole ±X
face neutral; and the authored office and its families re-expression should agree on the picture.

## Evidence (in this PR)

- `evidence/office-elevation-plus-x-now.png` — the current committed render, drawing area crop.
- `evidence/office-elevation-plus-x-before-phase9.png` — the same crop at `366c185^`.
- `evidence/families-elevation-plus-x-now.png` — the families re-expression, same crop.
- `evidence/viewer-office-elevation-plus-x-open.png`, `viewer-families-elevation-plus-x-open.png` —
  the viewer's home frames at `elevation:+x` for both fixtures (640x400).
- `evidence/pick-strip.scenario.json`, `pick-s01-strip-148px.json`, `pick-s02-just-right-151px.json`,
  `pick-s03-middle-250px.json` — the pick probe.

No product source is changed in this PR.
North-star: not consulted — every choice was forced by the task.
