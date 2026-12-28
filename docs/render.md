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
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa.json build\wall-axonometric.svg

# Top projection (uncut straight-down) and direction-named elevation (direction -Y).
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa.json build\wall-top.svg top
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa.json build\wall-elevation.svg elevation

# Render the post-inspection wall: run first, then render the saved building.
.\build\scarpa-phase2.exe run examples\insulated-wall.scarpa.json build\journal.json build\after.scarpa.json
.\build\scarpa-phase2.exe render build\after.scarpa.json build\wall-after-axonometric.svg axonometric
.\build\scarpa-phase2.exe render build\after.scarpa.json build\wall-after-top.svg top

# Generate and render the synthetic wave-field roof fixture.
.\build\scarpa-phase2.exe example wave-field-roof examples\wave-field-roof.scarpa.json
.\build\scarpa-phase2.exe render examples\wave-field-roof.scarpa.json build\wave-field-axonometric.svg
```

Exit codes keep the existing CLI contract: `0` on success; `2` for a usage
error, wrong argument count, unknown view name or unknown command; `1` for a
malformed/unsupported model, I/O failure or render failure. `VIEW` is one of:

- `axonometric` (default), `top`, `elevation`, `elevation:<+x|-x|+y|-y>` —
  uncut projections. Bare `elevation` is the direction −Y view (unchanged
  since Phase 1); the explicit forms name the **side seen** (its outward
  normal = the view direction): `elevation:+x` looks toward −X from the +X
  side, `elevation:-x` looks toward +X from the −X side, `elevation:+y` looks
  toward −Y from the +Y side and `elevation:-y` is the same core view as bare
  `elevation` (same label `elevation`, byte-identical output);
- `plan:<level_id>[:<cut_height_mm>]` — horizontal plan cut at the named
  declared level plus cut height (default `1200` mm);
- `section:<x|y>:<offset_mm>:<+x|-x|+y|-y>` — axis-aligned vertical section
  cut at `x` or `y` = offset (millimetres, signed) looking toward the named
  direction (the viewer is on the opposite side; that side is removed as
  beyond-cut).

Bare `plan` or `section` (no resolved cut plane) and an unknown `level_id`
in `plan:<level>` fail typed (`unsupported plan cut view` /
`unsupported section cut view` / `unknown level: <id>`) with exit `1`, a
clear message and no output file. Unknown or malformed elevation directions
(`elevation:+z`, `elevation:up`, `elevation:`, `elevation:+y:+x`, …) parse to
`None` and fail as a CLI usage error (exit `2`, no output file). `front` is no
longer a view name (exit `2`). A hand-built `ViewDefinition` whose
`DirectionalElevation` direction is not an exact horizontal cardinal axis, or
whose right vector is not `up × direction`, or which carries a cut plane, fails
typed `Unsupported` (feature `elevation view`) through `ensure_view_supported`
and is never drawn.
A failed render writes a `scarpa render for <path>: ...` diagnostic to stderr
and does not write the output file; a missing or unreadable input names the
path and the I/O reason, and a model/XML rejection names the path with the
typed reason. `help` lists the `render` command and its arguments;
`render VIEW` syntax is parsed only by `scarpa.render.parse_view_spec`.

### Deliberate vocabulary change

The previous release labelled an uncut straight-down projection `plan` and the
direction −Y view `front`. Those names were pre-architectural: a plan is a
horizontal section cut (implemented in Phase 1) and an elevation is named by
its direction. The honest names are now:

- `axonometric` — isometric axonometric (`ViewKind.Axonometric`);
- `top` — uncut straight-down top projection (`ViewKind.TopProjection`), never
  labelled as an architectural plan and never a cut;
- `elevation` — direction-named elevation looking toward +Y from −Y
  (`ViewKind.DirectionalElevation`; direction −Y, south side when +Y is north,
  no surveyed-north compass claim). Phase 3 adds the other three cardinal
  sides (`elevation:+y`, `elevation:+x`, `elevation:-x`); all four are named by
  world direction only (+X/−X/+Y/−Y). The model carries no interpreted site
  north (`Site.north_azimuth_millidegrees` is retained legacy metadata that
  no kernel reads), so compass names are never derived: a compass word appears
  only inside the conditional bracket `(… side when +Y is north)`.

`plan` and `section` now name **cut** views (`ViewKind.Plan`, `ViewKind.Section`):
Phase 0 reserved them and failed typed; Phase 1 implements horizontal plan cuts
(`plan:<level>[:<height_mm>]`) and axis-aligned vertical section cuts
(`section:<x|y>:<offset_mm>:<look>`), while incomplete bare requests still
fail typed and are never drawn as uncut projections. The committed SVGs under
`docs/renders/` were renamed with the vocabulary change (`wall-plan.svg` →
`wall-top.svg`, `wall-front.svg` → `wall-elevation.svg`, and the wave-field
equivalents). The three wave-field renders are byte-identical to their Phase 0
bytes; the four wall renders differ from their Phase 0 bytes in exactly one
glazing caption line each (see the Example notes below).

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
- Counts: geometry entities, prisms, height cells, profile regions (when
  present), evaluated material patches, drawn polygons/fragments, faces and
  `bbox W x D x H m`. The axis path reports `N drawn polygons after coalescing
  and exact visibility splitting | M visible faces`; the general path reports
  `N drawn visible fragments after exact occlusion clipping | M viewer-facing
  faces` because its faces are counted before occlusion clipping.
- Core-owned scope caption, generated from Scene facts only:
  - evaluated-geometry diagnostic, orthographic, not a photoreal render and not
    an interactive viewer;
  - model register from geometry representation (`nominal — not a surveyed
    building` when every source is nominal; `as-built survey geometry` when a
    source declares an as-built survey; `documented reconstruction from
    published dimensions — not a survey; not the real building (declared
    provenance ledger: k published facts, e estimates)` when a source
    declares a documented reconstruction — never a nominal claim);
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
| `elevation` (direction -Y) | `DirectionalElevation` | Looking toward +Y from -Y; direction -Y | +X right, +Z up, Y into page |
| `elevation:+y` | `DirectionalElevation` | Looking toward -Y from +Y; direction +Y | -X right, +Z up, Y into page |
| `elevation:+x` | `DirectionalElevation` | Looking toward -X from +X; direction +X | +Y right, +Z up, X into page |
| `elevation:-x` | `DirectionalElevation` | Looking toward +X from -X; direction -X | -Y right, +Z up, X into page |
| `plan:<level>[:<mm>]` | `Plan` | Horizontal cut at the declared level + height, looking down -Z | +X right, +Y up; cut poche at the plane |
| `section:<x\|y>:<off_mm>:<look>` | `Section` | Axis-aligned vertical cut looking toward `<look>` | +Z up; cut poche at the plane, beyond-cut geometry kept |
| `plan`, `section` | `Plan`, `Section` | Incomplete cut requests (no resolved plane) | typed `Unsupported`, no drawing |

`scale: <n> m along <axis> (<px> px)` is chosen deterministically as the
largest 1/2/5 x 10^n metre length whose projected screen-right length fits the
strip. The axis is the world horizontal axis that projects most strongly onto
screen right: `+X` for the uncut views (the axis choice is unchanged from
Phase 0; the wall SVGs differ from their Phase 0 bytes only in one glazing
caption line, see the Example notes), `+Y` or `-Y` for a section looking along
±X, `-X` or `+X` for a section looking along ±Y, so the bar never degenerates
to zero pixels.

## Cut views (Phase 1)

A plan cut (`plan:<level_id>[:<cut_height_mm>]`) resolves the level from the
building's declared `levels` (unknown id → typed `UnknownId { kind: "level" }`)
and cuts at `level.elevation_um + cut_height_um` (default cut height 1200 mm).
Everything above the plane is omitted; solids below keep their evaluated top
surfaces; solids crossing the plane draw a cut cap at the plane cloned from
their evaluated top-face style (coupled layer bands, FixedEnvelope projected
fields, or neutral). Profile-extruded elements crossing the plane draw
triangulated poche at the plane in their first declared layer colour
(`CutPoche`) or the neutral poche colour `#3E4752` when unlayered. Dashed grid
axis lines from declared `grids` are drawn over the plan.

A section cut (`section:<x|y>:<offset_mm>:<+x|-x|+y|-y>`) is an axis-aligned
vertical plane. The viewer stands on the side opposite the look direction
(`ViewDefinition.direction` points from the scene toward the viewer), so
"looking toward -X" puts the viewer on the +X side, removes the viewer side
and keeps the looked-toward side (`x <= plane`; `x >= plane` when looking
toward +X). It draws a cut cap at the plane: a single evaluated layer band when the plane slices a coupled
stack along its layer axis, the layer bands of the wall-end face otherwise,
and profile poche (triangulated caps for a vertical profile extrusion,
profile line intervals for a horizontal beam whose plane is parallel or
perpendicular to its axis). Dashed level datum lines from declared `levels`
are drawn across elevations and sections.

Honest limits: cut caps are flat planes at the cut; openings declared as
full-height profile holes/cuts are genuinely absent from the cut, while
partial-height openings on rectangular walls are absent only where the cut
plane crosses them because the evaluated solids are the real CSG fragments.
Oblique section planes and an oblique plane through a horizontal profile
extrusion return typed `Unsupported` rather than an approximated cut. A cut
that leaves no visible geometry fails typed (`cut plane leaves no visible
geometry for this view`).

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
  coupled build-up; cut faces stay neutral.` **Non-datum faces draw neutral:**
  only the declared datum face of a FixedEnvelope stack carries a material
  colour; its opposite and side faces have no evaluated material mapping and
  draw in the neutral role colour (`unmapped / neutral face`). A vertical wall
  declares its local −Y face as datum, so an elevation that sees the opposite
  side of a FixedEnvelope wall reads neutral grey while profile-extrusion
  elements in the same view keep their first declared layer colour (for example
  the HAPCo fixture: neutral wall faces beside teal `wood-cladding` gable
  triangles in the +X/−X elevations). Colouring the opposite face from the
  declared stack is a later-phase change; until then the neutral face is the
  honest statement that no build-up is claimed on that surface.
- **General geometry (Phase 1)**: profile extrusions (lines, arcs, holes),
  arbitrary-yaw boxes and cut faces become convex planar Scene polygons (side
  quads per tessellated ring edge, triangulated caps, rotated rectangles).
  Hidden surfaces are removed exactly for non-intersecting planar faces by
  clipping each far polygon in screen space against the projection of every
  nearer polygon (ray-plane depth compared at an interior point of their
  overlap). Visible fragments keep the source identity/colour; surviving
  original outline edges are stroked and clip seams are not. There is no
  z-buffer, no transparency and no depth fade. The general path is used for any
  scene containing profile regions or a non-quarter-turn frame; the axis path
  is unchanged byte-for-byte for rectangular scenes. Bounded budgets: at most
  4096 general faces and 8192 visible fragments per view (`Unsupported`
  otherwise).
- **Edges/order (axis path)**: visible world-axis face outlines are stroked; axis-aligned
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

- **Glazing / door infill**: the wall fixture's 24 mm `clear-glass` infill is
  one homogeneous conductive layer (a 1D conduction proxy), not a glazed-unit
  specification; the caption says so, says it is **flush at the declared host
  datum** (evaluated from the pane and host geometry; the datum is a declared
  face, never presumed exterior), and states `no frame, sill, head, jamb or
  reveal modelled` — none of those exist in the model. Declared `Door` infills
  are worded `Door infill layer ... not a door-leaf specification` rather than
  glazing. Identical glazing sentences from repeated openings are deduplicated
  once per distinct composition.
- **Legend wording**: `datum face = first declared layer`, `opposite face =
  last declared layer`.
- **Phase 1 caption clauses** (only when the Scene/view contains them): a
  plan cut states its plane `z = <v> m` and cut height and that poche is drawn
  at the plane; a section states its plane, look direction and that the viewer
  side is removed; general profile geometry reports its profile-region count
  and that far faces are clipped against nearer planar faces exactly for
  non-intersecting faces; circular arcs report their chord tessellation
  sagitta bound and that areas/perimeters/volumes stay closed-form; arbitrary
  yaw states the 1 µm rotation rounding tolerance; declared datums report
  level and grid counts; the legend notes explain `CutPoche`/`SectionLayer`
  poche colour sources and that dashed lines are declared levels/grids.
- **Conditional clauses**: scope caption clauses and legend notes are emitted
  only for features the Scene actually contains (height cells, openings,
  coupled layers, FixedEnvelope fields, glazing, profiles, arcs, rotations,
  levels/grids, cuts).
- **Examples**: names describe exactly what the synthetic fixtures contain. The
  wave-field demo uses neutral material identifiers (`field-material-a` ...
  `field-material-e`, names `Field material A` ... `E`); no construction
  assembly, real building, place or architect name is claimed.

## Phase 5 annotations, lineweights and sheet pages

The annotation layer draws, from the core Scene (see
[docs/phase5-annotations.md](phase5-annotations.md) for the full declaration
model and honesty limits):

- **level datum lines** (unchanged placement and wording since Phase 1/2);
- **grid axis lines** — dashed lines clipped to the plot or panel; on plans each
  axis label sits inside a **grid bubble** at the line end (a circle in the
  panel background colour, ink stroke, placed one radius outside the clipped
  end and clamped inside the clip rectangle); on elevations and sections a grid
  family parallel to the view direction whose plane crosses the projected model
  draws a vertical dashed line with a bubble at its top;
- **dimensions** — the line between the two anchor coordinates at the declared
  offset with perpendicular end ticks, and the computed value text placed as a
  movable label (see **Clearance** below: beside the line's left end above it
  for a horizontal span, below the lower tick for a vertical span, then
  alternate candidates). **Phase 9 extension (witness) lines:** two per
  dimension (class `ann-witness`), each running perpendicular to the
  dimension line from its anchor to the dimension-line end and past it —
  sheet gap 1.25 mm, overshoot 2.0 mm, 0.18 mm stroke; diagnostic gap 2.5 px,
  overshoot 4.0 px, 0.6 px stroke (LW-5). A witness line is not drawn when
  the anchor sits closer than the gap. Horizontal (X/Y)
  dimensions appear in plan cuts; vertical (Z) dimensions in elevations and
  sections at a gap left of the drawing;
- **view markers** — section cut lines (dash-dot) with look arrows at both
  ends, or elevation arrows outside the plan edge pointing at the plan, with a
  two-line label carrying the referenced core view id (split at the first `:`);
- **door swings** (leaf line + quarter arc) and **window reveal lines** for the
  openings that cross the cut plane;
- **space tags** — the declared `name (area m²)` label, else the space id, else
  a bare anchor dot, chosen by fit against the measured interior spans; a full
  or short tag draws a small plate in the panel background colour behind its
  text, inside its own declared footprint (a room tag, never a mask over
  linework).

**Clearance.** A movable annotation label is placed clear of the drawn
geometry **and** clear of every other label whenever such a position exists,
and when none exists the view fails typed instead of overprinting. Fixed labels
— level datums, grid bubbles, space-tag texts (plus the static `axes` triad
label of the diagnostic) — are placed once and recorded as boxed obstacles;
every movable label (a dimension value, every view-marker label) then walks a
deterministic candidate list in fixed order (beside the dimension line's left
end above it for a horizontal span, below the lower tick for a vertical span;
below, above and beside the marker line or arrow for a marker; each also tried
clamped inside the clip) and takes the **first** candidate that lies inside the
clip rectangle (with the label-edge pad 0.2, then at its exact edge 0.0),
covers no part of the projected geometry rectangle and intersects no label
already placed. If no candidate passes, the label has **no clear position**:
the render fails typed `Unsupported` `annotation label fit`, whose detail names
the label(s) — `"4.000 m" (dimension dim-interior-x)` — and no drawing is
written. No label is ever drawn over drawn geometry or over another label. (An
interior dimension such as grids B→C at offset 0 therefore needs its offset
moved outside the projected geometry; space-tag dots and plates inside their
own declared footprint are a room tag, not a label placement.) The diagnostic
reserves an annotation margin (`annotation_overhang`, measured from the layout
the emitter actually produces at the fit projector, with its own `text_width_em`
table) for marker arrows and labels and for dimension lines, ticks and text,
shrinking the fit from that side only when the annotations exceed the free plot
margin; a sheet panel shifts its geometry (datum gutter) but never rescales and
fails typed `sheet view annotations` (or `sheet view scale`) when a panel or an
annotation cannot fit, and fails typed `annotation label fit` for a label with
no clear position. The scanner in `tests/phase5_tests.blood` asserts zero
label/polygon overlaps, zero **label/label** overlaps and zero out-of-panel
labels across the committed SVGs, with positive controls for both kinds, and
pins the typed refusal on both no-clear sites (an interior dimension, a dense
marker set).

**Lineweights (Phase 9, ISO 128 series, LW-1 … LW-3).** Sheet strokes are
only {0.13, 0.18, 0.25, 0.35, 0.50} mm: cut faces (cut caps with face group
`Cut`, `CutPoche`, `SectionLayer`) 0.35 mm, evaluated surface outlines
0.25 mm, annotation lines (datums, grids, dimension lines, witness lines,
ticks, bubbles, markers, swings, reveals), layer-band boundaries on fills
and table rules 0.18 mm, `BeyondCut` hairlines and hatch lines 0.13 mm,
panel frames 0.25 mm, titleblock border 0.35 mm, sheet border 0.50 mm.
Diagnostic pixel weights: cut 1.2 px (dark edge `#20262C`), evaluated face
0.9 px, annotation 0.6–0.8 px, `BeyondCut` 0.5 px; polygon fill-seam strokes
at the face weight — 0.9 px diagnostic / 0.25 mm sheet (the polygon's own
fill colour), confirmed on every committed polygon (`src/render.blood` emits
face weight for the fill seam; ordinary-house-plan-ground 1 698 polygons at
0.9 px, ordinary-house-sheet-a101 1 716 polygons at 0.25 mm). The former
0.10 / 0.12 / 0.14 / 0.20 / 0.22 / 0.24 / 0.28 / 0.30 / 0.34 / 0.45 mm
widths are gone.

**BeyondCut.** In a section view, solids wholly on the kept side draw with the
`BeyondCut` role in their evaluated colour faded 55 % toward white; the caption
and legend note say so.

**Sheets.** `SheetSpec.page` selects A3/A2/A1/A0 landscape (A2 default); the
`<title>` metadata names the page, so even an explicitly selected A2 sheet
differs from the Phase 4 sheets in that title line. **Phase 9** adds the
material hatch convention, the titleblock vertical composition (P9-09),
paginated schedule sheets (P9-07) and vector PDF export (P9-05;
docs/phase9-issuable-set.md). A `sheet` or `schedule` output path ending in
`.pdf` writes a deterministic vector PDF of the same document instead of the
SVG (`src/pdf.blood`): every drawing element becomes a PDF path, text is
real extractable text in the standard-14 Helvetica / Helvetica-Bold with
WinAnsi encoding (not embedded, no PDF/A claim; a code point outside WinAnsi
fails typed `pdf text encoding`), the page box is the paper size in points,
`/Title` and `/Subject` are written, there are no timestamps and no image
XObjects, and the output is byte-identical on re-run. `scarpa schedule …
<out>.pdf` writes one PDF page per paginated schedule page.

## Phase 6 — instance-derived elements render like authored ones

Family instances (schema v6, [docs/phase6-families.md](phase6-families.md))
are resolved into ordinary store entries before the Scene is built, so the
renderer needs no family-specific code: an instance-derived wall, column,
slab, opening cut, infill pane or declared space appears in every diagnostic
view, plan cut, section, elevation and sheet panel exactly as the equivalent
authored element does, with the same evaluated faces, palette, roles,
dimensions, door swings, reveals and space tags. The re-expressed office
fixture renders the same 617 visible faces in its elevation as the authored
office fixture (same evaluated geometry and entity order; the model title and
design digest in the caption differ, and the polygon emission order can
differ within baked solids); its own
committed renders are `docs/renders/office-archetype-families-*.svg`,
byte-checked against regeneration by `tests/phase6_tests.blood`. The type
schedule and instance list are schedule outputs (`scarpa schedule …
types|instances`, `schedule:types`/`schedule:instances` sheet panels), not
rendered views. Phase 7 adds the `materials` schedule kind (`scarpa schedule …
materials`, `schedule:materials` sheet panel) — a declared-material takeoff,
not a rendered view — and the materials fixture's own committed renders under
`docs/renders/office-archetype-families-materials-*.svg` (byte-checked by
`tests/phase7_tests.blood`). Family walls are `FixedEnvelope` (projected); until Phase 9 their cut faces
drew neutral poche (`#B9C0C7`) and no Phase 7 render showed layer-band
colour. **Phase 9** draws declared layer bands on every cut face and wall
end of a `FixedEnvelope` element whose stack is a constant tiling stack
(authored and family-resolved), anchored on the placement-frame datum, so
the committed families and materials plans and sections now show the
precast/insulation/gypsum bands. After the Phase 8b N1 datum correction the
edited state's committed ground plan draws the 325 mm wall bands growing
**inward** on the 38 × 38 m frame (3.61 → 3.91 px at the fitted scale of
12.04 px/m; 1.2 → 1.3 mm at 1:250 on the A101 sheet) with both dimensions
reading 38.000 m, the plan differing from the unedited plan on 50 of its 575
lines (100 diff entries; before the correction: 517 of 575, 1034 entries),
and the edited section differing only in its model line, while its committed
section and elevation panels are unchanged (wall-n lies on the viewer side
of the y = 19 m section and is removed). Before the correction the edited
plan re-centred around a 38 × 38.025 m bbox (the north wall protruding
25 mm). See
[docs/phase7-assemblies.md](phase7-assemblies.md) and
[docs/fixtures/office-archetype-families-materials.md](fixtures/office-archetype-families-materials.md).

## Examples

Committed small SVGs live under [`docs/renders/`](renders/):

- [`wall-axonometric.svg`](renders/wall-axonometric.svg) —
  `examples/insulated-wall.scarpa.json` (`Insulated wall with window
  (benchmark fixture)`); shows the through-cut opening with the glazing layer
  **flush at the declared host datum** (y = 0..24 mm, wall growing inward), brick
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
- [`ordinary-house-axonometric.svg`](renders/ordinary-house-axonometric.svg),
  [`ordinary-house-top.svg`](renders/ordinary-house-top.svg),
  [`ordinary-house-elevation.svg`](renders/ordinary-house-elevation.svg)
  (direction −Y, unchanged since Phase 2),
  [`ordinary-house-elevation-plus-y.svg`](renders/ordinary-house-elevation-plus-y.svg),
  [`ordinary-house-elevation-plus-x.svg`](renders/ordinary-house-elevation-plus-x.svg),
  [`ordinary-house-elevation-minus-x.svg`](renders/ordinary-house-elevation-minus-x.svg)
  (the other three principal elevations, added in Phase 3 — the four
  cardinal sides together are the four principal elevations),
  [`ordinary-house-plan-ground.svg`](renders/ordinary-house-plan-ground.svg),
  [`ordinary-house-section-x6m.svg`](renders/ordinary-house-section-x6m.svg) —
  the authored synthetic ordinary-house example
  (`examples/ordinary-house.scarpa.json`; "authored synthetic example,
  not a surveyed building"): two storeys with declared levels/grids, coupled
  and projected wall stacks with openings and 24 mm glazing panes, a
  circular-hole upper slab, a curved screen wall, circular columns, a
  horizontal porch beam and a 30° rotated garden room. The plan cut is at
  ground level + 1.200 m with dashed grid lines A–D / 1–3; the section cuts at
  x = 6 m looking toward −X with dashed level datum lines (Ground floor
  +0.000 m, Upper floor +3.000 m, Roof +5.700 m). The caption states the
  profile/arc/rotation tolerances. The three wave-field SVGs above are
  byte-identical to their Phase 0 bytes; the four wall SVGs differ from their
  Phase 0 bytes in exactly one glazing caption line each (see below).

Phrase-level successor changes (Phase 1 review fixes): the wall renders
(`wall-axonometric.svg`, `wall-top.svg`, `wall-elevation.svg`,
`wall-after-axonometric.svg`) were regenerated once so the glazing sentence
reads `flush at declared host datum (-Y)` instead of presuming an exterior
datum; one `<text>` line per SVG changed and every geometry line and hash is
unchanged. The wave-field renders are byte-identical. The committed
`examples/wave-field-roof.scarpa.json` was regenerated at schema version 3 (one
changed line: `schema_version` 2 → 3; geometry, digests and renders unchanged).
The five `ordinary-house-*.svg` renders are regenerated after the Phase 1
review fixes (correct section keep side, scale cue axis, glazing/door wording,
general-path captions, moved garden room, renamed grids).

Phase 2 note: the five ordinary-house renders were regenerated for schema v4
declared space footprints and the phase-neutral building name — the title,
name and facts-line design digest lines (`5a7fb77380a2` → `d0e3ad6c57bc` →
`13be9e55ca69`). Geometry, annotations, captions and every other line are
unchanged; the wall and wave-field SVGs are untouched. Phase 2 documentation
outputs — committed text/SVG schedules under
[`docs/schedules/`](schedules/) and the A101 sheet with exact-scale panels
(`scarpa.render.render_view_panel` over the same Scene) — are listed in
[docs/phase2-documentation.md](phase2-documentation.md); the diagnostic
document layout described above is unchanged and byte-frozen for the same
building input.

Datum label placement (Phase 2 review successors): dashed level-datum
labels in sections and elevations are long strings and must never cover the
evaluated geometry the diagnostic exists to show — no mask, knockout or
background rectangle is ever drawn over geometry.

- **Standalone diagnostic document.** When a view carries level datum
  annotations (`LevelDatum`, i.e. sections and elevations of a building with
  declared levels), the fit rectangle is shifted right by a left gutter equal
  to the widest datum label (measured with `scarpa.scene.text_width_em` at
  the 9.5 px annotation font) plus a 4 px label gap and a 12 px plot-edge
  margin; for the ordinary house that is 103.17 + 16 = 119.17 px, so the drawn
  geometry starts at `FIT_X + gutter` = 189.17 px and every datum label is
  right-aligned in the gutter, ending 4 px left of its dashed line start
  (which itself begins slightly left of the drawn geometry). Nothing is masked
  or severed: the porch column and the wall base are drawn in full. Views
  without level annotations (plans with grid labels, uncut axonometric/top
  views) keep gutter 0 and their exact previous fit, so the plan and uncut
  renders are byte-identical.
- **The gutter is bounded, and the fit scale is guarded.** The gutter may
  take at most 360 px of the 720 px fit width (`MIN_DATUM_FIT_WIDTH = 360`),
  so the drawing always keeps at least 360 px. A level label so wide that the
  gutter would exceed that budget (roughly 36 em, e.g. a 35-character
  all-capital level name) fails typed `Unsupported` (feature `datum label
  gutter width`) with the measured label width and the 360 px minimum in the
  detail, exits non-zero and writes no output file — the fit never goes
  negative, geometry is never squeezed to a sliver, mirrored or masked, and
  the scale bar never goes negative. Inside the budget the gutter grows with
  the label and the drawing keeps the full remaining fit width (a 30-character
  all-capital level name gives a 308.18 px label, a 324.18 px gutter and a
  395.82 px fit width; the drawing starts at x = 394.18 px).
  Independently, the view fit refuses a non-positive or non-finite scale
  (`Unsupported`, feature `non-positive view fit scale`) so a negative-scale
  fit can never emit mirrored geometry or a negative-pixel scale bar.
- **Sheet panels.** The same `annotation_label_position` places a horizontal
  datum label right-aligned 1.2 mm before its datum line start; the sheet's
  panel margin is wide enough for the section labels, which therefore sit in
  the left margin, clear of the section geometry, with no mask rectangle.
  (If a panel margin were ever too narrow for a label, the label falls back to
  the datum line start; text may then sit over the drawing, but geometry is
  never erased or masked. A panel caption or table cell wider than its cell
  fails typed `Unsupported` — `sheet panel caption fit`, `sheet table cell
  fit` — and an over-wide level label reaches that path in the sheet before
  any drawing is produced.)
- **Plan grid labels** are single characters at the line ends and unchanged.

The section and elevation renders and the A101 sheet were regenerated for
this placement: `ordinary-house-section-x6m.svg` and
`ordinary-house-elevation.svg` now show the gutter fit (geometry from x =
189.17 px, labels at x = 45.95 / 51.46 / 81.67 px, datum lines from x = 153.12
px, scale cue 2 m = 146.5 px and 5 m = 167.2 px) with the two former knockout
rectangles removed; their geometry is drawn at the gutter-reduced scale
rather than masked. The A101 sheet stays
byte-identical (its section labels were already in the left margin).

Phase 3 GP-01b fixture renders under [`docs/renders/`](renders/):
[`hapco-house-26-4-plan-living.svg`](renders/hapco-house-26-4-plan-living.svg)
(`plan:living:1200`),
[`hapco-house-26-4-section-cross-x4m45.svg`](renders/hapco-house-26-4-section-cross-x4m45.svg)
(`section:x:4450:-x`),
[`hapco-house-26-4-section-long-y1m.svg`](renders/hapco-house-26-4-section-long-y1m.svg)
(`section:y:1000:-y`) and the four principal elevations
[`hapco-house-26-4-elevation-minus-y.svg`](renders/hapco-house-26-4-elevation-minus-y.svg),
[`-plus-y.svg`](renders/hapco-house-26-4-elevation-plus-y.svg),
[`-plus-x.svg`](renders/hapco-house-26-4-elevation-plus-x.svg),
[`-minus-x.svg`](renders/hapco-house-26-4-elevation-minus-x.svg) — the HAPCo
House, 644 Lanai Avenue documented reconstruction (HABS HI-547; not a survey, not the
real building; captions state the representation and the 15 published facts +
7 estimates ledger). Sheets: `hapco-house-26-4-sheet-a101.svg` and
`hapco-house-26-4-sheet-a201.svg` (four principal elevations). See
[docs/fixtures/hapco-house-26-4.md](fixtures/hapco-house-26-4.md).

Phase 2 documentation sheet under [`docs/renders/`](renders/):
[`ordinary-house-sheet-a101.svg`](renders/ordinary-house-sheet-a101.svg) —
A2 landscape sheet `A101` "General arrangement: plan, section and door/window
schedule" composed by `scarpa.sheet` from the ordinary-house
model: plan cut `plan:ground:1200` and section `section:x:6000:-x` at exact
1:100, the door/window schedule, titleblock and register line. It is a
model-derived documentation sheet, not a diagnostic render and not a surveyed
drawing; see [docs/phase2-documentation.md](phase2-documentation.md).

Temporary renders from tests/builds stay under the ignored `build/` directory
(for example `build/wall-axonometric.svg`, `build/wave-field-axonometric.svg`).

## Scope limits

- Orthographic projections only; no perspective, arbitrary camera, animation,
  interactive UI, raster/GPU engine, external assets or lighting.
- Uncut `axonometric`, `top` and the four cardinal directional elevations
  (`elevation` = −Y, `elevation:<+x|-x|+y|-y>`) plus horizontal `plan:<level>`
  cuts and axis-aligned vertical `section:x|y:` cuts; oblique section planes,
  an oblique plane through a horizontal profile extrusion and non-cardinal or
  malformed elevation definitions return typed `Unsupported`. Only the four
  horizontal cardinal elevations exist: there are no tilt, perspective or
  compass-named views and no interpreted site north.
- Axis-only scenes draw world-axis rectangles with an exact integer BSP;
  scenes with profile extrusions or rotated frames draw general convex planar
  faces with exact screen-space occlusion clipping (bounded at 4096 faces and
  8192 visible fragments). Coplanar overlapping faces keep deterministic
  Scene order and are never blended. There is no general mesh,
  curved-surface tessellation beyond the declared arc chord sagitta, or NURBS.
- Beyond-cut geometry is drawn opaque with no depth fade (`BeyondCut` is
  reserved and never produced); cut caps are flat planes at the cut.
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
- **Phase 9 header fit:** the diagnostic title (21 px bold), header line,
  facts and faces lines, caption sentences and legend notes wrap at the
  1120 px canvas width with the deterministic em estimate; the drawing
  area, legend, strip and caption shift down by the extra header lines and
  the canvas grows with them (P9-01 / AC-8). Nothing is clipped, ellipsised
  or scaled down. The former unwrapped-title overrun is fixed.
- `render` is a command on the existing CLI, not a new application.
- Phase 2 sheets and schedules are separate documentation outputs
  (`scarpa.sheet`, `scarpa.schedules`); this diagnostic renderer is unchanged
  and does not draw schedules, titleblocks or sheet layout. A sheet view
  panel uses the same Scene selection through
  `scarpa.render.render_view_panel` at an exact scale 1:N in millimetres.

## Phase 8 imported IFC models

An imported IFC file is saved as an ordinary schema-v6 building JSON, so the
diagnostic renderer and sheets draw it unchanged (walls/slabs/roofs/columns
with their frames and opening cuts, declared space footprints, placeholder
opening material). IFC itself carries no Scarpa views or sheets: D4 on
imported files is Scarpa-generated only (IFC presentation styles, colours,
annotations and views are not imported). Rendering an element whose IFC
geometry was typed `Unsupported` simply omits it — the disposition report,
not the SVG, is where the loss is recorded.

## Phase 9b — leader notes, layer-boundary dimensions and the titleblock fields

- **Leader notes** (`AnnotationKind.Leader`, class `ann-leader`). A declared
  `LeaderSpec` anchored on a material layer band attaches to the centre of the
  first drawn cut band of that entity and layer (`a` = `b` = the anchor point
  in world micrometres); the label is the declared material wording plus the
  evaluated thickness (`Mineral-wool batt insulation — 100 mm`). The note text
  is placed as a movable label in a column just right of the projected
  geometry rectangle, in rows stepping from the anchor's own height
  (offset 0, +1, -1, +2, -2 … rows); the leader line runs from the anchor to
  an elbow on the label's own row with a short shoulder to the label and an
  arrowhead at the anchor end. Clearance is the Phase 5 rule plus the Phase 9b
  obstacle: the label box lies inside the clip rectangle, covers no projected
  geometry, hits no other label and is not crossed by a witness line, or the
  view fails typed `annotation label fit`. (Honest note: the leader line and
  arrowhead themselves are not collision-checked, only the note text.) A view
  that draws no cut band of the anchored layer fails typed `Unsupported`
  `leader note anchor` (`view_draw`), never drawing a floating note.
- **View-scoped dimensions (fail-closed).** A dimension may declare `view` (a
  core view id such as `section:x=1.2m`); it is then drawn only in that view,
  and in a vertical view it draws as a horizontal dimension line when its
  direction is the view's screen horizontal (the 1:10 wall-layer chain). The
  id is parsed and canonicalised at validation (`1.20m` = `1.2m`); an id that
  names no core view fails typed `Unsupported` `unknown dimension view`, a
  `plan:<level>` that is not a declared level fails `UnknownId`, and a view
  that cannot draw the declared axis fails typed `Unsupported` `dimension view
  mismatch` (a plan cut draws X and Y; a section at x = const draws Y and Z;
  a section at y = const draws X and Z; an elevation draws Z only; `top` and
  `axonometric` draw no dimensions). An undeclared dimension keeps the Phase 5
  candidates in their original order and gains stepped beside-the-end
  candidates up to four rows further out when a candidate is blocked (see the
  witness-line obstacle bullet below); its refusal behaviour is the same typed
  `annotation label fit` when none is clear.
- **Crowded-chain placement (P9b-1, successor).** A dimension that declares
  its view is a detail dimension: its value is **always centred over its own
  span** (so the printed number reads against the span it measures), on rows
  stepped above the dimension line — clear of the witness-line overshoot —
  one label per row; the Phase 5 end-beside candidates are not used for it, so
  a label is never pushed to an arbitrary clear position and a chain of thin
  layers stacks its labels. A vertical declared-view dimension is centred
  beside its line on rows stepped above its top end. A dimension that
  declares no view keeps its Phase 5 candidates in their original order and
  convention, and when a witness line (now a label obstacle) or another label
  blocks the near candidates the same beside-the-line-end candidates are tried
  up to four rows further out from the line — still beside the line's end,
  never an arbitrary position; if none is clear the view fails typed
  `annotation label fit`.
- **Witness-line anchor base (correction).** A witness line starts on the
  measured plane: an `EntityFace` anchor base is the face centre (the measured
  coordinate on the face's normal axis, the entity bounds centre on the other
  two axes); a `LayerBoundary` anchor base lies on the boundary plane when the
  layer axis is vertical (a slab stack), and for a horizontal layer axis (a
  wall stack measured across its thickness) it rises from the **top of the
  stack drawn over the anchor** — the highest evaluated element whose world
  bounds cover that X/Y point (the roof top over the wall), never lower than
  the element's own top. So a wall's top-of-wall chain sits above the roof and
  its witness lines never cross the roof bands. Previously every dimension of
  one entity shared the entity bounds centre, so a Z dimension between a
  slab's two faces drew two identical witness lines at mid-thickness and a
  wall chain started inside the wall/roof. Declared effect: the two witness
  lines of `dim-house-height-z` move onto the slab top (z = 0) and roof top
  (z = 5.7 m) on `ordinary-house-section-x6m.svg`, the four ordinary-house
  elevations and the ordinary-house A101 sheet's embedded section panel; the
  detail chain witnesses base at the roof top (z = 1.75 m).
- **Witness lines are label obstacles (P9b-1, successor).** Every extension
  (witness) line drawn in a view is kept as an obstacle box (its stroke
  extent), and a movable annotation label never sits on one — for every label
  kind, not only declared-view dimensions. Labels of the Phase 5 fixtures that
  had touched a witness line move clear: the school plan `15.000 m`, the
  office plans' `38.000 m`, the `office-archetype-families*` plans and their
  A101 sheets, and `hapco-house-26-4-plan-living.svg` (its annotation
  overhang grows 3.5 px, shifting the drawing 3.5 px up). If no candidate is
  clear the view still fails typed `annotation label fit`.
- **Titleblock fields (AD-S9).** The sheet titleblock prints three further
  blocks after Panels: `Paper` (`A3 — 420 x 297 mm landscape`),
  `Revision` (the declared `SheetSpec.revision`, else `not claimed`) and
  `Date` (the declared `SheetSpec.date`, else the word `undated` — never a
  generated or implied date). `SheetSpec` gains `revision: Option<str>` and
  `date: Option<str>`; the CLI accepts `rev:<TEXT>` and `date:<TEXT>` sheet
  tokens. The Notes line states that the date is printed only when the author
  declares one, otherwise `undated`.
- **Material key thickness.** A material key row prints the declared layer
  thickness beside the material id (`insulation-batt — 100 mm`) when the model
  uses that material as a layer at exactly one uniform thickness, and the id
  alone when it is unused as a uniform layer or appears at several different
  thicknesses (no ambiguous single number).
- **The 1:10 A3 detail sheet** is `docs/renders/archdetail-detail-sheet-a501.svg`
  (`.pdf` twin), composed by `scarpa sheet examples/archdetail-detail.scarpa.json
  OUT A501 "<title>" section:x:1200:-x@10 page:A3 rev:A` — see
  [docs/phase9b-archdetail-benchmark.md](phase9b-archdetail-benchmark.md).
