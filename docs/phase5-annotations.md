# Phase 5 — documentation completion: annotation and drawing-convention layer

**Status:** Phase 5, one bounded milestone on `main` `1f5ba4eb3737ce21ab0c24dfbeb7ee3ebeb57d32`
(branch `feature/scarpa-phase5-annotations`). Schema stays **v5**; every
committed model digest is unchanged.

This milestone adds the drawing conventions that separate a BIM-derived sheet
from a raw projection, without moving the Scene, the renderer or the model
into new territory: the Scene stays core-owned and typed, `src/render.blood`
stays a backend over the Scene, every added declaration is anchored to a
stable ID, every displayed value is computed from the evaluated geometry, and
everything that is not modelled stays a typed `Unsupported` limit.

| Item | What landed | Where |
| --- | --- | --- |
| 1 | Dimensions as Scene annotations anchored to stable IDs (entity face, grid axis, level datum, port) with computed values | `src/annotations.blood`, `src/scene.blood`, `src/render.blood` |
| 2 | Section/elevation markers on plans referencing real core view ids | `src/annotations.blood`, `src/scene.blood`, `src/render.blood` |
| 3 | Grid bubbles on plans and declared grid lines with bubbles on elevations/sections | `src/scene.blood`, `src/render.blood` |
| 4 | Door swings (leaf + arc) for declared `Door` openings and window reveal lines for `Window` openings | `src/annotations.blood`, `src/scene.blood`, `src/render.blood` |
| 5 | Space tags (name and area at the declared-footprint anchor) with a deterministic fit fallback | `src/scene.blood`, `src/render.blood` |
| 6 | Real `BeyondCut` Scene role (faded, never dropped), lineweight hierarchy by drawn role, `CutPoche`/`SectionLayer` cut faces heaviest | `src/scene.blood`, `src/render.blood` |
| 7 | Roof level kind (`Roof (TOS)`), exterior/interior assembly designation, multi-layer poche for layered profile extrusions, sheet sizes A3/A2/A1/A0 | `src/datums.blood`, `src/contracts.blood`, `src/scene.blood`, `src/sheet.blood` |
| 8 | Honest limits: typed `Unsupported` for every unimplemented case (listed in §12) | this document |

PDF export is **not** implemented and is not claimed (typed deferral, §12).

---

## 1. Schema: additive optional fields, v5, digests unchanged

No schema version bump was needed. The new data is optional, omitted from JSON
when empty/undeclared, and excluded from the design fingerprint:

| Declaration | Location | JSON |
| --- | --- | --- |
| `dimensions: Vec<DimensionSpec>` | `Building` | `"dimensions": [...]` when non-empty |
| `view_markers: Vec<ViewMarkerSpec>` | `Building` | `"view_markers": [...]` when non-empty |
| `door_swings: Vec<DoorSwingSpec>` | `Building` | `"door_swings": [...]` when non-empty |
| `Level.kind: Option<LevelKind>` (`RoofTopOfStructure`) | `scarpa.datums.Level` | `"kind": ...` when declared |
| `Assembly.environment: Option<Environment>` (`Exterior` / `Interior`) | `scarpa.contracts.Assembly` | `"environment": ...` when declared |

`Building.design_hash` covers evaluated geometry and provenance. It projects
the level stack (`fingerprint_levels`) without the datum-role `kind` and the
store (`fingerprint_store`) without the assembly `environment`; the new
`Building` annotation lists are not fingerprint fields at all. Declaring,
changing or removing any of this drawing metadata therefore never changes a
design hash — verified by test — while the full JSON (and `to_json()`) carries
the declarations. The committed digests are unchanged:

`insulated-wall 6b222819a37c`, `wave-field 7577213a4a30`,
`layered-wall 12c091dbb8d0`, `highrise eb6bdb1c8aa1` (file
`highrise-topology.v2.json`), `ordinary-house 13be9e55ca69`,
`HAPCo 5edc9313d1a6`, `school 4f44c95cbe1a`, `office d9cc30dad950`.

No migration function changes: a pre-v5 JSON decodes through the existing
v1→v5 / v2→v5 / v3→v5 / v4→v5 steps and gains no declaration; a v5 JSON
written by Phase 5 with the optional keys loads directly.

## 2. Declarations are validated fail-closed

`scarpa.annotations.validate_annotations` runs inside `Building.validate`, so
every `from_json`, `example`, `render`, `sheet` and `schedule` path enforces:

- dimension, marker and swing IDs are non-empty and unique;
- a dimension's `direction` is `0` (X), `1` (Y) or `2` (Z) and its `offset_um`
  lies in the bounded micrometre domain;
- each dimension anchor resolves: a missing entity is `UnknownId { kind:
  "entity" }`, a missing grid `UnknownId { kind: "grid" }`, a missing grid axis
  `UnknownId { kind: "grid axis" }`, a missing level `UnknownId { kind:
  "level" }`, a missing port `UnknownId { kind: "port" }`;
- both anchors measure on `direction` on an **exact world axis**: a rotated
  entity face, a rotated port normal or a non-axis-aligned grid is typed
  `Unsupported { feature: "oblique dimension anchor" }`; an anchor whose axis
  is a different world axis is typed `Unsupported { feature: "dimension anchor
  mismatch" }`;
- a section marker's `axis` is `0` or `1` (`Unsupported { feature: "oblique
  section marker" }`); a plan marker's `level_id` exists (`UnknownId { kind:
  "level" }`);
- a door swing names a declared opening (`UnknownId { kind: "opening" }`),
  that opening is a `Door` (`InvalidModel`, "window openings never carry a
  swing") and no opening carries two swings.

A dangling or oblique declaration never reaches the Scene silently.

## 3. Dimensions

`DimensionSpec { id, from, to, direction, offset_um }`.

**Anchors** (`DimensionAnchor`) are stable IDs, never display indices:

| Anchor | Measured coordinate | Axis |
| --- | --- | --- |
| `EntityFace { entity_id, face }` | the evaluated extent plane of that entity on the side named by `face`: the evaluated solids' maximum coordinate along the face's world normal when it points positive, the minimum when negative | the face's world normal axis (must be an exact world axis) |
| `Grid { grid_id, axis_label }` | the declared axis line on the grid normal: `origin + offset × n` (axis-aligned grids only) | the grid normal axis |
| `LevelDatum { level_id }` | the declared elevation | Z |
| `Port { port_id }` | the port position on its outward normal axis | the port's outward normal axis (exact) |

**Value** = `|coord(to) − coord(from)|` in integer micrometres, computed when
the Scene is built and stored on `Scene.dimensions[i].value_um`; the label is
`"<value in m, 3 decimals> m"` (for example `12.000 m`). Values are never
hard-coded text: the tests compare each against a closed-form oracle from the
evaluated entity extents (±0.5 mm, in fact 0 µm) and re-render after a
one-edit wall change (east wall outer face 12.0 → 13.0 m) to prove the label
updates to `13.000 m` while the other dimensions stay put.

**Placement** is view-relative, in the core (`view_annotations`):

- a **horizontal (X/Y) dimension** draws in a **plan cut** at that plane: the
  dimension line runs along `direction` from the `from` coordinate to the `to`
  coordinate, at `mean(anchor base) + offset_um` along the perpendicular world
  axis (the anchor base is the entity bounds centre, the grid origin on the
  perpendicular axis, or the bounds centre for a level). The value text is
  centred below the line; end ticks are perpendicular strokes. No extension
  lines are drawn: an anchor chord starts at a bounds centre that is not a
  corner, and a line from there would cross the building;
- a **vertical (Z) dimension** draws in **elevations and sections**: the line
  is parallel to screen up, `|offset_um|` beyond the projected left edge of
  the model bounds, spanning the two anchor elevations; the value text is
  right-aligned just left of the line above its top end. `offset_um` is a gap
  from the drawing edge so the same declaration renders consistently in all
  four elevations and in sections;
- the uncut `top` projection and the axonometric carry no dimensions.

## 4. Section and elevation markers

`ViewMarkerSpec { id, view: MarkerView }` with `MarkerView.Elevation { side }`,
`MarkerView.Section { axis, position_um, look }` or `MarkerView.PlanCut {
level_id, cut_height_um }`. The marker's label is the referenced view's **core
view id** (`view_directional_elevation(side).view_id`, `view_section_cut_x` /
`view_section_cut_y(...).view_id`, `view_plan_cut(...).view_id`): `elevation`,
`elevation:+y`, `elevation:+x`, `elevation:-x`, `section:x=44.5m`,
`section:y=5m`, `section:x=6m`, `section:y=19m`, `section:x=13.5m`,
`section:x=4.45m`, `section:y=1m`. The tests resolve the actual committed
views (`View.resolve`) and assert a declared marker exists for each id.

Drawn on **plans only** (`view_annotations`):

- a **section marker** draws a dash-dot cut line where the plane crosses the
  plan, extended 3 % of the model depth/width beyond the bounds, with a look
  arrow (shaft plus two barbs) at each end pointing toward the kept side. The
  two-line label (`section` / `x=44.5m`, split at the first `:` by
  `marker_label_lines`; never truncated) sits below the lower end of a vertical
  cut line or left of the left end of a horizontal one;
- an **elevation marker** draws an arrow outside the plan edge on that
  elevation's side, pointing at the plan (viewer outside, looking inward),
  with the two-line label above the arrow, running outward from the tail so
  it never crosses the tail toward the drawing;
- a plan-cut marker is not drawn on a plan (it would reference the view it
  sits in); elevations and sections carry no markers.

## 5. Grid bubbles and declared grid lines

- **Plans**: each declared grid axis line is drawn dashed as before, and its
  label now sits inside a **grid bubble** (a circle in the panel background
  colour, ink stroke, carrying the axis label). The bubble is placed one
  radius beyond the clipped line end at `a` and clamped inside the clip
  rectangle, so a short declared line overhang can never let it cover drawn
  geometry. The renamed annotation kind is `GridBubble` (a `GridAxis` line
  carries linework only).
- **Elevations and sections**: a grid family is projected when its axis
  direction is parallel to the view direction (the family recedes into the
  page; the other family is edge-on or parallel to the view plane and is not
  fabricated) **and** the axis plane crosses the projected model extent. Each
  applicable axis draws a vertical dashed line from `min_z − 6 %` to
  `max_z + 6 %` of the model height, with a bubble one radius beyond its top
  end. The ordinary house section at x = 6 m shows only the y = 0.15 m grid
  line (the others lie outside the sectioned depth); the school cross section
  shows grid 1–4 and the long section shows grid A–L.

## 6. Door swings and window reveal lines

- **Door swing** (`DoorSwingSpec { opening_id, hinge_at_max_u,
  toward_positive_y }`): declared per `Door` opening in the host frame — the
  hinge jamb and the side the leaf swings to. Both the leaf length (= the
  opening width) and the quarter turn are closed-form: hinge on the declared
  swing face at the declared jamb, closed tip across the opening at the other
  jamb, open tip one width into the swing side; `arc_turn` is
  `+1` counterclockwise or `-1` clockwise. A plan cut draws the leaf line and
  the quarter arc when the cut plane lies in the opening band
  `[min_v, min_v + height]`. A `Door` with no declared swing draws **nothing**
  and the caption states the honest count ("swing side: 0 declared"). Door
  swings appear only for `Door` openings — declaring one for a `Window` is
  refused typed (§2).
- **Window reveal lines**: for every declared `Window` opening, two jamb lines
  across the host wall thickness from the declared datum face (`outer`) to the
  opposite face (`inner`), drawn in plan cuts that cross the opening band.
  Window openings never produce a swing; doors never produce reveal lines.
- Openings on rotated or profile hosts fail typed `Unsupported` (`opening
  graphic on a rotated host`, `opening graphic on a profile host`).

## 7. Space tags

Declared spaces **only**, never inferred rooms: a space is tagged when it has
an authored `footprint` profile and a declared `level_id`; a plan cut tags the
spaces bound to its level. The area is the same closed-form `floor_area_m2` the
space report and schedule use (arc-exact). The anchor is the midpoint of the
interior span along X at the footprint's bounding-box mid-height (the interval
containing the horizontal centre, else the widest), found with
`scarpa.profile.line_intervals`; the vertical interior span at that anchor is
measured the same way. The Scene stores anchor, spans, `area_m2`,
`area_text` (`"36.000 m²"`) and `full_text` (`"Entrance foyer (36.000 m²)"`).

The renderer picks one of three levels by fit against the measured interior
spans (never against room guesses): the full `name (area m²)` label, else the
declared space id, else a bare anchor dot (`class="ann-tag-dot"`). A tag is
**never dropped** — the tests count texts plus dots against the tagged spaces
(school 31, office 17 per storey, ordinary house 3 ground + 2 upper, HAPCo 1
per zone) — and every printed tag text is one of the declared spaces' full
label or id. A full or short tag draws a plate in the panel background colour
behind its text, **inside its own declared footprint**: a room tag, not a mask
over linework. Spaces without a footprint (a boundary list alone) or without a
declared level are not tagged; a dangling level binding is refused typed (§2).

## 8. BeyondCut, lineweights and multi-layer profile poche

- **BeyondCut** is now a real Scene role: in a section view every solid wholly
  on the kept side is drawn with `role = BeyondCut` and its evaluated colour
  faded 55 % toward white (`fade_colour`: `#000000 → #8C8C8C`, `#FFFFFF →
  #FFFFFF`), for axis quads and general polygons alike, with a fresh item id
  carrying the `beyond-cut` role token. Nothing is dropped and nothing is drawn
  at full strength beside the cut poche. Plans, elevations and axonometric
  views never carry `BeyondCut`. The section caption and legend say so
  (`BeyondCut = wholly beyond the cut plane, drawn faded…`).
- **Lineweight hierarchy** (deterministic, by drawn role and only in cut
  views): cut faces — cut caps (`face_group == Cut`) and `CutPoche` /
  `SectionLayer` — are heaviest (1.2 px diagnostic, 0.34 mm sheet); evaluated
  surface outlines 0.9 px / 0.24 mm; `BeyondCut` hairlines 0.5 px / 0.14 mm.
  Uncut views keep their previous weights, so the committed wall, wave-field,
  axonometric and top renders are byte-identical to `main`. Hatch patterns are
  **not** implemented (see §12); the lineweight hierarchy is the implemented
  half of item 6.
- **Multi-layer poche** for profile extrusions: where an element declares a
  constant material stack of two or more layers whose thicknesses sum exactly
  to the extrusion length, its cut faces show the evaluated layer bands like a
  coupled wall — the plan cut shows the single band the plane slices (its
  material, colour and layer index), and a vertical section shows one quad per
  layer band stacked along the extrusion. In the ordinary house `slab-upper`
  and `slab-roof` (concrete / insulation / screed, concrete / insulation /
  waterproofing, 300 mm stacking to the 300 mm extrusion) band into three
  quads in the x = 6 m section. A stack that has one layer, has a distributed
  thickness expression, or does not tile the extrusion length is **not**
  banded: the poche stays the single first-declared-layer colour (the curved
  screen's 150 mm plaster on a 2.7 m extrusion) — nothing is faked.

## 9. Data semantics

- **Roof level kind**: `Level.kind = .Some(.RoofTopOfStructure)` renders the
  level label as `Roof (TOS) +5.700 m` (`Level.display_name`). Declared on the
  ordinary house, school and office roof levels (each is the top of the roof
  slab). HAPCo's `Roof ridge` level is the ridge height, not a top-of-structure
  datum, and is left undeclared.
- **Exterior/interior designation**: `Assembly.environment` — `Exterior` for
  envelope walls, roofs, ground slabs, columns/beam and the garden-room walls;
  `Interior` for partitions, the upper slab, the curved screen, the garden slab
  and the HAPCo garage slab; opening infill panes stay undeclared (they are
  placeholders, not envelope elements). The office's four facade walls, floor
  slabs and roof slab are `Exterior`, its core walls and partitions `Interior`.
- **Sheet sizes**: `SheetSpec.page: SheetPage = .A2` selects A3 (420 × 297 mm),
  A2 (594 × 420 mm, the default and byte-identical to the Phase 2–4 sheets when
  selected explicitly), A1 (841 × 594 mm) or A0 (1189 × 841 mm), landscape.
  Border, drawing region, titleblock column height and the legend anchored to
  the bottom of the column are derived from the page. Exact-scale panels are
  never rescaled: a panel that no longer fits the smaller page fails typed
  (`sheet view scale`, or `sheet view annotations` when the annotation margins
  do not fit).

## 10. Annotation clearance discipline

The Phase 4 datum-label gutter is generalised to every annotation kind:

- labels of dimensions, grid bubbles, view markers and level datums are **never
  allowed to cover drawn geometry**: the tests scan the 37 annotation-bearing committed diagnostics and sheets
  (every Phase 3–5 fixture render and sheet; the wall, wave-field, ordinary-house
  axonometric/top and schedule SVGs carry no annotations and are covered by the
  existing byte-identity tests) and assert zero label/polygon box intersections,
  zero out-of-panel labels, and non-vacuity counts for each kind; the same
  scanner is exercised by a positive control (an overlapping dimension label
  is flagged, a touching box is not);
- the diagnostic reserves the annotation margin it needs (`annotation_overhang`
  measured with the emitter's own placement arithmetic and `text_width_em`
  table): marker arrows and their two-line labels, dimension lines and their
  value text. Only views whose annotations exceed the free plot margin shrink
  the fit from that side — every other view keeps its exact previous fit and
  bytes, which is why the datum label positions in the Phase 2/3 tests are
  unchanged where no new annotation is drawn there;
- a sheet panel can shift its geometry (the datum gutter) but never rescale;
  an annotation that does not fit the panel clip rectangle fails typed
  (`sheet view annotations`);
- a grid bubble sits outside the clipped line end, clamped inside the clip
  rectangle; a space tag is placed by its own interior-span fit rule, and its
  plate lies inside its own declared footprint (§7).

## 11. Which committed artefacts changed, and why

Every changed file is a regenerated artefact of the four fixtures; every digest
is unchanged; the schedules and the wall / wave-field renders are
byte-identical.

| Artefact | Change |
| --- | --- |
| `examples/{ordinary-house,hapco-house-26-4,school-archetype,office-archetype}.scarpa.json` | regenerated JSON carrying the new optional declarations (`dimensions`, `view_markers`, `door_swings`, level `kind`, assembly `environment`); design digest unchanged |
| `ordinary-house-plan-ground.svg` | grid bubbles, the declared door swings and window reveal lines, three space tags, the five view markers, the X/Y dimensions; geometry fit shrinks for the annotation margin |
| `ordinary-house-section-x6m.svg`, `-elevation*.svg` (four) | section: grid line 1 only, Z dimension, BeyondCut faded polygons and hairlines, multi-layer slab poche; the four elevations: grid lines A–D with bubbles, Z dimension, `Roof (TOS)` label |
| `ordinary-house-sheet-a101.svg` | plan and section panels gain the annotations above (bubbles, tags, markers, dimensions) |
| `hapco-house-26-4-plan-living.svg` | bubbles, declared door swing (lanai door) and window reveals, one zone tag, five markers, X/Y dimensions |
| `hapco-house-26-4-section-*.svg`, `-elevation-*.svg` | projected grid lines with bubbles, Z dimension (garage → plate, 3.569 m), BeyondCut faded surfaces in the sections |
| `hapco-house-26-4-sheet-a101.svg`, `-a201.svg` | panels gain the annotations above |
| `school-archetype-plan.svg` | 12 + 4 grid bubbles, 31 + reveals/swings, 31 space tags, 6 markers, X/Y dimensions |
| `school-archetype-section-cross.svg`, `-long.svg`, `-elevation-*.svg` | projected grid lines with bubbles (4 and 12 lines in the sections; 4 or 3 in the elevations), Z dimension, `Roof (TOS)` labels, BeyondCut faded surfaces, heavy cut-face weights |
| `school-archetype-sheet-a101.svg`, `-a201.svg` | as above; `-a301.svg` changes only in the titleblock datum list (`Roof (TOS) +4.200 m`) |
| `office-archetype-plan-*.svg`, `-section-*.svg`, `-elevation-*.svg`, `-sheet-a10*.svg`, `-sheet-a20*.svg` | grid bubbles (5 × 5 families), 121 door/openings graphics per storey, 119 space tags across the three plans (small rooms fall back to ids or dots), 6 markers, X/Y/Z dimensions, BeyondCut sections, `Roof (TOS)` |
| `ordinary-house-axonometric.svg`, `ordinary-house-top.svg`, all `wall-*.svg`, `wave-field-*.svg` | **unchanged** |

## 12. Honest limits and typed `Unsupported`

Not modelled in this milestone, and stated as such:

- **Oblique anchors**: a dimension anchored to a rotated entity face or port
  normal, a rotated grid, or across two different axes is typed `Unsupported`
  (`oblique dimension anchor`, `dimension anchor mismatch`) — never
  approximated.
- **Extension lines** are not drawn (see §3); the dimension line itself ends on
  the anchor coordinates at the declared offset.
- **Dimensions draw in plans (X/Y) and in elevations/sections (Z)** only; the
  uncut top projection and the axonometric carry none.
- **Markers appear on plans only**; a `PlanCut` marker is not drawn on a plan.
- **Grid projection on elevations/sections** covers axis-aligned grid families
  parallel to the view direction whose planes cross the projected model; the
  edge-on family is not projected.
- **Door swings** require a declared swing on a `Door` opening; a door with no
  declaration draws nothing (the caption says so). Openings on rotated or
  profile hosts are typed `Unsupported`.
- **Space tags** cover declared spaces with an authored footprint and a
  declared level; no room detection, adjacency, served/servant or daylight
  value is claimed.
- **Hatch patterns** are not implemented (lineweight hierarchy and BeyondCut
  are); a cut plane still shows flat colour or layer bands.
- **PDF export** is not implemented — the SVG backend is the only output;
  PDF is deferred as a typed not-implemented feature rather than faked.
- **Multi-layer poche** applies to constant stacks that tile the extrusion
  length; distributed thicknesses, single layers and non-tiling stacks stay a
  single poche band.
- **Still not modelled** (unchanged from Phase 4): families/types/instances
  (schema v6, the next milestone), emergent rooms, stairs/lifts/sanitary
  fixtures, ceiling and finish graphics, general geometry/curved solids/B-rep,
  physics kernels, IFC/DWG exchange, CI, a GPU viewer.

## 13. Validation

Native gates (see `BUILD.md` for the exact commands): `blood pkg fetch` →
2 verified dependencies; `blood check --all-errors` → ok; `blood lint src tests`
→ 0 findings; `blood build -o build\scarpa-phase5.exe` → ok;
`BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout
120` → **195 of 195 passed** (186 pre-existing + 9 Phase 5 tests; no existing
test weakened — three Phase 2/4 assertions were re-pinned to the new annotation
geometry with their properties intact: datum labels still sit left of the
geometry, the sheet panel labels still clear the polygons).

The nine Phase 5 tests cover: dimension oracles and one-edit propagation; typed
refusals (oblique, mismatched, dangling anchors; swing and marker
declarations); markers referencing resolved committed view ids; swings only for
Door openings and reveals only for Window openings; space tags (closed-form
areas, interior anchors, never dropped); zero annotation/geometry overlaps
across the 37 annotation-bearing committed SVGs with a positive control; BeyondCut, the
lineweight hierarchy and multi-layer profile poche; roof level kind,
environments, sheet pages and unchanged digests; byte-determinism of the
annotation layer.

## 14. Rides folded in

- **Consultant D7 pack performance table**: `docs/performance.md` (p50/p95/p99
  and peak working set on this host for wall, ordinary house, HAPCo, school and
  office across load/report, elevation, plan, takeoff schedule and sheet, plus
  the branch-vs-`main` comparison on the shared workloads). One host's
  recording, not a benchmark claim.
- **Archivist Metric Handbook wording**: `docs/fixtures/school-archetype.md`
  A6 row now reads "BB103 rules are page-verified; the office fixture uses RICS
  6th ed. (p.15, p.19) and the BCO 2019 concertina summary (p.2, p.3, p.6), both
  page-verified; the Metric Handbook is not verified and is not cited. No
  standard is claimed as a gate unless its page is cited."
- **Consultant cheap doc notes**: the uniform Annex A asterisk rule is in
  `docs/fixtures/school-archetype.md` (§ BB103 table note, hall `0.3*` vs basic
  teaching `2*` both treated as indicative-only), the BCO core row is worded
  "different metric, for scale only" and the daylight face is stated as 13.0 m
  outer / 12.7 m internal in `docs/fixtures/office-archetype.md` — verified
  present; the "no D7 table" note is resolved by `docs/performance.md`.
