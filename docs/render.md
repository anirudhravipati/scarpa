# Diagnostic renderer (SVG backend on the core Scene)

Scarpa's first verification-first renderer: a deterministic, orthographic SVG
snapshot of **the evaluated model the engine actually computed**, so a user can
visually inspect wall thickness/opening edits, sampled roof geometry, and
material fields without trusting a formula by hand.

It is a static diagnostic backend on the core-owned in-memory Scene
(`scarpa.scene`, see [docs/scene.md](scene.md)), not a photoreal renderer,
viewer application, GPU engine, rasterizer, or solver claim. SVG is the only
output backend. The core Scene selects semantic faces, material/layer roles,
palette colours, caption facts and all caption/legend wording; `src/render.blood`
only projects, orders and lays out those strings into SVG. There is no JSON
transport between the core and the renderer.

## Commands

```powershell
# Axonometric is the default view.
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-axonometric.svg

# Top projection (uncut straight-down) and direction-named elevation (direction -Y).
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-top.svg top
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-elevation.svg elevation

# Render the post-inspection wall: run first, then render the saved building.
.\build\scarpa-phase0.exe run examples\insulated-wall.scarpa.json build\journal.json build\after.scarpa.json
.\build\scarpa-phase0.exe render build\after.scarpa.json build\wall-after-axonometric.svg axonometric
.\build\scarpa-phase0.exe render build\after.scarpa.json build\wall-after-top.svg top

# Generate and render the synthetic wave-field roof fixture.
.\build\scarpa-phase0.exe example wave-field-roof examples\wave-field-roof.scarpa.json
.\build\scarpa-phase0.exe render examples\wave-field-roof.scarpa.json build\wave-field-axonometric.svg
```

Exit codes keep the existing CLI contract: `0` on success; `2` for a usage
error, wrong argument count, unknown view name or unknown command; `1` for a
malformed/unsupported model, I/O failure or render failure. `plan` and
`section` are reserved cut view kinds, not view names: requesting them fails
typed with `unsupported plan cut view` / `unsupported section cut view`
(exit `1`, clear message that cuts are not implemented, no output file).
`front` is no longer a view name (exit `2`). A failed render writes a
`scarpa render for <path>: ...` diagnostic to stderr and does not write the
output file; a missing or unreadable input names the path and the I/O reason,
and a model/XML rejection names the path with the typed reason. `help` lists
the `render` command and its arguments (`axonometric|top|elevation`).

### Deliberate vocabulary change

The previous release labelled an uncut straight-down projection `plan` and the
direction −Y view `front`. Those names were pre-architectural: a plan is a
horizontal section cut (not implemented here) and an elevation is named by its
direction. The honest names are now:

- `axonometric` — isometric axonometric (`ViewKind.Axonometric`);
- `top` — uncut straight-down top projection (`ViewKind.TopProjection`), never
  labelled as an architectural plan and never a cut;
- `elevation` — direction-named elevation looking toward +Y from −Y
  (`ViewKind.DirectionalElevation`; direction −Y, south side when +Y is north,
  no surveyed-north compass claim).

`plan` and `section` now name reserved **cut** view kinds (`ViewKind.Plan`,
`ViewKind.Section`): they fail typed as not implemented instead of drawing an
uncut projection. The committed SVGs under `docs/renders/` were regenerated and
renamed accordingly (`wall-plan.svg` → `wall-top.svg`, `wall-front.svg` →
`wall-elevation.svg`, and the wave-field equivalents).

## Output and layout

Fixed 1120 px wide vector document, 760 px tall for the committed examples.
The canvas height grows deterministically (integer px) when caption or
legend-note text needs more vertical room — the height is computed from the
emitted line counts so every text baseline stays inside the canvas; caption
lines are never truncated, dropped or wrapped off-canvas (a valid
multi-opening building, for example, grows the canvas to fit its glazing
sentences). The drawing area is a left plot panel with
the model, a right legend panel, a scale-bar strip, an orientation triad and
caption lines. Output contains no randomness, wall clock, timestamps or external
assets (no textures, fonts, images, shadows, gradients or global illumination);
the same building JSON and view produce byte-identical SVG.

Header/caption fields:

- Model identity: building `id`, `name`, a 12-hex design-fingerprint prefix and
  the view name. Identity text is XML-escaped and **valid UTF-8 is preserved**
  as whole code points (accented letters, CJK, symbols). XML 1.0-illegal control
  code points (C0 controls other than tab/newline/CR, U+FFFE/U+FFFF) are
  rejected as a typed `Unsupported` error with the path diagnostic **before any
  SVG is written**; no malformed XML is ever emitted.
- Counts: geometry entities, prisms, height cells, evaluated material patches,
  drawn polygons after coalescing and exact visibility splitting, visible faces
  and `bbox W x D x H m`.
- Core-owned scope caption, generated from Scene facts only:
  - evaluated-geometry diagnostic, orthographic, not a photoreal render and not
    an interactive viewer;
  - model register from geometry representation (`nominal — not a surveyed
    building` when every source is nominal);
  - glazing composition from evaluated opening facts (see below);
  - opening-cut clause only when the Scene has openings and prisms, flat-cell
    clause only when the Scene has height cells, so a wall caption never
    mentions sampled heights and a height-field caption never mentions opening
    cuts;
  - deterministic-output and static-field-evaluation statement.

## Views

| View | Core `ViewKind` | Basis | Screen |
| --- | --- | --- | --- |
| `axonometric` (default) | `Axonometric` | Isometric, viewer at +X, -Y, +Z | +X right-down, +Y right-up, +Z up |
| `top` | `TopProjection` | Looking down -Z, uncut; `cut = None` | +X right, +Y up, Z toward viewer |
| `elevation` | `DirectionalElevation` | Looking toward +Y from -Y; direction -Y | +X right, +Z up, Y into page |
| `plan`, `section` | `Plan`, `Section` | Reserved cut kinds; no cut plane applied | typed `Unsupported`, no drawing |

`scale: <n> m along +X (<px> px)` is chosen deterministically as the largest
1/2/5 x 10^n metre length whose projected +X length fits the strip.

## What is drawn (and from what data)

Everything comes from the shared evaluated model through the core Scene; the
renderer never evaluates source formulas independently.

- **Solids**: `source.evaluate()` returns the backend prisms and height cells
  after CSG. Opening cuts come from the evaluated subtract-chain fragments, so
  they appear as real holes/plateaus. Unsupported geometry (mesh, curved
  analytic solid) fails as `Unsupported` and is never replaced by a rectangular
  fallback; sampled wave/parametric heights stay flat cells, never a smoothed
  curve.
- **Surfaces and material identity**: opaque patches come from
  `quantities.evaluated_material_patches` — the same projected patches and
  per-patch field evaluations the quantity kernel integrates (host openings
  subtracted). Each returned patch carries compact material-role indices into
  `building.materials` (first declared layer, thickest layer at the patch
  midpoint, last declared layer) and the index of its owning evaluated solid,
  so the renderer indexes patches by solid and never rescans every patch for
  every face. Colour is keyed by material id through a stable palette: a
  deterministic hash picks a preferred slot in a fixed **16-colour palette** and
  forward probing avoids collisions for up to 16 distinct materials. With more
  than 16 distinct materials hues repeat; the legend still lists every emitted
  material identity with its colour. Palette assignment is deterministic for a
  fixed declared `materials` array order (the building JSON order), not an
  order-independent colouring; reordering a JSON materials array can change
  which colliding material takes which fallback slot.
- **EnvelopeCoupled layer build-up**: cut faces show evaluated layer bands
  sampled through `FieldLayer.evaluate` at the **face centre** along the
  validated growth axis. The bands are constant per face, not a full spatially
  varying layer distribution (and `EnvelopeCoupled` itself validates only
  uniform layer thickness), so a wall's brick/insulation/gypsum layers read on
  its side/top faces and the edit's 50 mm insulation change is visible. Legend
  wording: `datum face = first declared layer`, `opposite face = last declared
  layer`. The datum layer is never described with construction-base wording.
- **FixedEnvelope**: layers are projected surface fields, not a coupled solid;
  cut faces stay neutral and the datum face shows the evaluated thickest-layer
  material (for example the wave-field fixture's sinusoidal thickness field and
  striped neutral field materials, arriving as four flat cell-top levels and
  alternating stripes). Legend wording: `FixedEnvelope: projected fields, not a
  coupled build-up; cut faces stay neutral.`
- **Edges/order**: visible world-axis face outlines are stroked; axis-aligned
  colour quads are ordered exactly far-to-near by a deterministic **binary space
  partitioning (BSP)** over quad planes. Pivot planes are quad planes; quads
  parallel to the pivot go to the back/front subtree by side, straddling quads
  are split along the pivot plane (axis-aligned splits keep pieces rectangular),
  and the tree is emitted back subtree, coplanar quads, front subtree. Split
  pieces keep the parent Scene item identity (`item_id`); they never mint a new
  identity. For disjoint axis-aligned boxes with overlapping screen projections
  this yields the same visible result as a per-pixel nearest-face test,
  including cases a whole-face painter's key misorders (for example two
  disjoint coupled walls whose side bands and datum faces interleave). Pieces
  split from one face only stroke the sides that lie on the original face
  outline; cut seams are not stroked. Outlines are evaluated CSG fragment/face
  boundaries, not physical joints or construction seams. This is exact for the
  supported domain (axis-aligned rectangular faces of evaluated prisms/height
  cells); it is not a general triangle-mesh z-buffer or curved-surface renderer.

## Text honesty

- **Glazing**: the wall fixture's 24 mm `clear-glass` infill is one homogeneous
  conductive layer (a 1D conduction proxy), not a glazed-unit specification;
  the caption says so, says it is **flush at the exterior datum** (evaluated
  from the pane and host geometry), and states `no frame, sill, head, jamb or
  reveal modelled` — none of those exist in the model.
- **Legend wording**: `datum face = first declared layer`, `opposite face =
  last declared layer`.
- **Conditional clauses**: scope caption clauses and legend notes are emitted
  only for features the Scene actually contains (height cells, openings,
  coupled layers, FixedEnvelope fields, glazing).
- **Examples**: names describe exactly what the synthetic fixtures contain. The
  wave-field demo uses neutral material identifiers (`field-material-a` ...
  `field-material-e`, names `Field material A` ... `E`); no construction
  assembly, real building, place or architect name is claimed.

## Examples

Committed small SVGs live under [`docs/renders/`](renders/):

- [`wall-axonometric.svg`](renders/wall-axonometric.svg) —
  `examples/insulated-wall.scarpa.json` (`Insulated wall with window
  (benchmark fixture)`); shows the through-cut opening with the glazing layer
  **flush at the exterior datum** (y = 0..24 mm, wall growing inward), brick
  exterior at the datum face, and insulation/gypsum bands on the cut faces.
- [`wall-top.svg`](renders/wall-top.svg) — uncut straight-down top projection:
  layer build-up as bands across the wall thickness.
- [`wall-elevation.svg`](renders/wall-elevation.svg) — direction −Y view:
  three opaque datum patches around the real opening plus the clear-glass
  infill layer.
- [`wall-after-axonometric.svg`](renders/wall-after-axonometric.svg) — the same
  wall after the six-event inspection: insulation 150 -> 200 mm and total depth
  262.5 -> 312.5 mm, opening and 24 mm flush glazing layer unchanged.
- [`wave-field-axonometric.svg`](renders/wave-field-axonometric.svg),
  [`wave-field-top.svg`](renders/wave-field-top.svg),
  [`wave-field-elevation.svg`](renders/wave-field-elevation.svg) — synthetic
  wave-field roof fixture (12 m x 8 m wave/material-field demo, not a surveyed
  or historical building): 96 sampled height cells at four flat levels (no
  smooth curve) and evaluated striped neutral field materials on the datum
  face; neutral cut faces honest to `FixedEnvelope`.

Temporary renders from tests/builds stay under the ignored `build/` directory
(for example `build/wall-axonometric.svg`, `build/wave-field-axonometric.svg`).

## Scope limits

- Orthographic projections only; no perspective, arbitrary camera, animation,
  interactive UI, raster/GPU engine, external assets or lighting.
- Three implemented views (`axonometric`, `top`, `elevation`); `Plan` and
  `Section` cut kinds are reserved types only — no cut-plane clipping exists.
- Faces are world-axis planar rectangles from evaluated prisms/height cells;
  there is no general mesh, curved-surface or NURBS tessellation.
- Face order is exact for disjoint/overlapping axis-aligned rectangular faces
  via BSP splitting (see Edges/order above); there is no general triangle-mesh
  z-buffer, curved-surface tessellation or transparent blending.
- Stroked outlines are evaluated CSG fragment/face boundaries, not physical
  joints or construction seams; BSP split seams are not stroked.
- Coupled cut-face layer bands are sampled at each face centre; they are not a
  full spatially varying layer distribution.
- The palette has 16 colour slots. Up to 16 distinct materials get distinct
  hues; material 17 onward repeats hues while the legend still lists every
  emitted material identity with its colour. Palette assignment is deterministic
  for a fixed declared material-array order, not order-independent.
- Valid UTF-8 identity/legend text is preserved; XML 1.0-illegal control code
  points in building/material text are rejected with a typed diagnostic and no
  output file rather than written as malformed XML.
- No transparency is faked: BSP-ordered quads are painted opaque far-to-near.
  A legend may list a colour whose far faces are fully occluded.
- No agent/effect overlays, no solver fields, no annual-energy or physical
  claims; static field evaluation only.
- `render` is a command on the existing CLI, not a new application.
