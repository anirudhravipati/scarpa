# Core Scene (`scarpa.scene`)

The Scene is Scarpa's core-owned, typed, in-memory description of **what the
evaluated model draws** and **how it is described honestly**. It is derived
from the shared evaluated data only:

- `SourceRecipe.evaluate()` for solids (prisms or flat height cells);
- `quantities.evaluated_material_patches()` for face material fields (the same
  projected patches and field evaluations the quantity kernel integrates);
- `FieldLayer.evaluate` at the face centre for EnvelopeCoupled cut-face bands.

The Scene never re-evaluates a source formula, never re-interprets recipe
geometry, never reads or writes JSON and is **not** part of
`Building.design_hash`. JSON remains Building persistence only; there is no
JSON transport between core and renderer. `src/render.blood` is the first
backend consuming the Scene (`render_scene(scene, view)`); `render_building`
remains a compatibility wrapper that builds the Scene and renders one view.

## Module layout

| Item | Responsibility |
| --- | --- |
| `ViewKind`, `ViewDefinition`, `CutPlane`, `Projection` | View ontology and orthographic basis |
| `FaceGroup`, `MaterialRole` | Semantic face and material/layer roles |
| `SceneQuad`, `SceneFace` | View-neutral flat draw artifact in world micrometres (axis path) |
| `ScenePolygon`, `SceneBox`, `SceneProfileRegion`, `SceneAnnotation`, `ViewDraw` | General planar artifact, solid boxes, cut regions, datum/grid annotations and per-view selection |
| `MaterialSwatch`, `material_palette`, `swatch_colour`, `neutral_colour` | Material palette and role colours |
| `SceneBounds`, `AccuracyRecord`, `GeometryRegister` | Bounds and accuracy/provenance (`GeometryRegister` is `Nominal`, `AsBuilt` or `DocumentedReconstruction`; an as-built claim dominates a reconstruction claim and a reconstruction is never reported nominal) |
| `CaptionFacts`, `DatumFaceFact`, `GlazingFact` | View-neutral caption facts (`DatumFaceFact` carries the nearest axis/sign, `exact_axis` — true when the quantized `world_normal` is exactly one signed unit axis at 1 milli-unit resolution, so a rotated frame whose normal quantizes to an axis also reads true; `world_normal` always carries the true quantized normal — and `GlazingFact` carries the declared opening kind) |
| `Scene`, `build_scene` | The built Scene |
| `visible_face_indices`, `visible_quads`, `legend` | View selection and legend facts |
| `caption`, `orientation_text`, `ensure_view_supported` | Core-owned vocabulary and view validation |

## View ontology

`ViewKind` names the architectural view kinds the core owns:

| Kind | Meaning | Status |
| --- | --- | --- |
| `Axonometric` | Orthographic isometric view (viewer at +X, -Y, +Z) | implemented |
| `TopProjection` | Uncut straight-down projection looking down -Z; `cut = None` | implemented |
| `DirectionalElevation` | Elevation named by viewing direction; the four cardinal horizontal sides are implemented: `elevation` (direction -Y), `elevation:+y`, `elevation:+x`, `elevation:-x`. Named by world direction only; the model carries no interpreted site north (compass words appear only inside the conditional bracket "(… side when +Y is north)") | implemented |
| `Plan` | Horizontal plan cut at a level datum + cut height; `cut` is the plane z = elevation + cut height looking down -Z | implemented with a resolved `CutPlane`; incomplete request fails typed |
| `Section` | Vertical cut plane; `cut` is an axis-aligned plane x = const or y = const | implemented with a resolved `CutPlane`; incomplete or oblique request fails typed |

`ViewDefinition` carries `view_id`, `kind`, the orthographic basis (`direction`
from the scene toward the viewer, `up`, `right`), `projection: Orthographic`,
`cut: Option<CutPlane>`, `level_id`, `cut_height_um` and `scale_denominator`.
Constructors: `view_axonometric`, `view_top_projection`,
`view_directional_elevation(side: ElevationSide)` (the four cardinal sides),
`view_directional_elevation_negative_y` (the original -Y view),
`view_plan_cut(level_id,
cut_height_um, level_elevation_um)`, `view_section_cut_x(position_um, look)`,
`view_section_cut_y(position_um, look)`; `view_plan_reserved` and
`view_section_reserved` build the incomplete requests that fail typed.
`view_plan_cut` adds the level elevation and cut height with checked
arithmetic and fails typed `Unsupported` when the sum overflows or leaves the
bounded ±1e15 micrometre domain (never an integer-overflow trap); through
`View.resolve`, an unknown level id fails typed `UnknownId { kind: "level" }`.

**Cardinal elevations (Phase 3).** `ElevationSide` is `NegativeX`,
`PositiveX`, `NegativeY` or `PositiveY`; `ElevationSide.tag()` gives the CLI
token (`-x`, `+x`, `-y`, `+y`) and `parse_elevation_side` accepts those tokens
(axis letter in either case) and nothing else. `direction` is the side's
outward normal (the side the view sees), `up` is +Z and `right = up ×
direction` keeps a right-handed basis: -Y sees +X right, +Y sees -X right, +X
sees +Y right, -X sees -Y right. `NegativeY` stays the original `elevation`
view (`view_id: "elevation"`); the other sides carry their CLI token as
`view_id` (`elevation:+y`, `elevation:+x`, `elevation:-x`).
`elevation_side_of(view)` reads the side back from the definition (exact
cardinal direction, +Z up, right = up × direction); anything else returns
`None` and `ensure_view_supported` fails typed `Unsupported` (feature
`elevation view`) for a non-cardinal or mirrored definition or one carrying
a cut plane — elevations are uncut projections, never a compass guess. No
interpreted site north exists: `Site.north_azimuth_millidegrees` is retained
legacy metadata no kernel reads, so `orientation_text` names the direction
(+X/-X/+Y/-Y) and states the conditional compass bracket `(… side when +Y is
north)`.

`ensure_view_supported` rejects incomplete `Plan`/`Section` requests (no
resolved cut plane), a plan cut that is not z = const looking down, and an
oblique or out-of-axis section plane with typed `Unsupported` errors. No cut
plane is faked and an uncut projection is never presented as a plan or
section cut.

`cut_kept_positive_side(cut)` fixes the keep convention: `ViewDefinition.direction`
points from the scene toward the viewer, i.e. opposite the look direction.
Looking toward -X puts the viewer on the +X side; the viewer side is removed
and the looked-toward side stays (`x <= plane` for -X, `x >= plane` for +X;
likewise for Y). A plan cut keeps geometry at or below the plane (looking
down -Z).

The CLI labels map into the ontology as:

| CLI label | `ViewKind` | Notes |
| --- | --- | --- |
| `axonometric` | `Axonometric` | isometric (default) |
| `top` | `TopProjection` | uncut straight-down top projection, never labelled as an architectural plan and never a cut |
| `elevation` | `DirectionalElevation` | direction -Y (the original view id `elevation`; `elevation:-y` resolves to the same core view) |
| `elevation:+y` / `elevation:+x` / `elevation:-x` | `DirectionalElevation` | the +Y, +X and -X sides, named by viewing direction (direction +Y / +X / -X); `elevation:+x` looks toward -X from +X |
| `plan:<level_id>[:<cut_height_mm>]` | `Plan` | horizontal plan cut at the declared level plus cut height (default 1200 mm); unknown level id fails typed `UnknownId` |
| `section:<x\|y>:<offset_mm>:<+x\|-x\|+y\|-y>` | `Section` | axis-aligned vertical section cut looking toward the named direction |
| `plan`, `section` | `Plan`, `Section` | incomplete cut requests: fail typed, write no file |

## Cut views, general geometry and annotations

The Scene stays view-neutral. `build_scene` keeps the axis-aligned
`SceneFace`/`SceneQuad` artifact for rectangular prisms and height cells and
adds, for Phase 1 geometry:

- `SceneBox` — the world box of each prism/height-cell solid (cut
  classification and clamping never re-evaluate a recipe);
- `ScenePolygon` — general convex planar pieces with integer world vertices,
  f64 milli-unit normal, per-edge outline flags and the same semantic
  `item_id`/role/material identity. Profile extrusions contribute lateral
  quads per tessellated ring edge and triangulated end caps (outer minus
  holes); arbitrary-yaw boxes contribute exact rotated rectangles;
- `SceneProfileRegion` — each evaluated profile region with its polygon
  range for cut poche and section cut faces;
- `SceneAnnotation` — dashed datum lines from declared levels (elevations and
  sections) and grid axis lines (plans). Nothing is inferred;
- `Scene.levels` and `Scene.grids` from the building datums.

`view_draw(scene, view)` selects what one view draws as a `ViewDraw`:

- **Uncut views**: axis scenes keep the Phase 0 selection; a scene with
  `has_general_geometry` (profile regions or any non-quarter-turn rotated
  frame) draws viewer-facing axis faces converted to polygons plus every
  viewer-facing Scene polygon.
- **Plan cuts**: solids above the plane vanish; solids wholly below keep
  their evaluated +Z faces at their own top elevation; straddling solids
  contribute a cut cap at the plane cloned from their evaluated top-face
  style (coupled layer bands, FixedEnvelope projected fields, or neutral). A
  straddling vertical profile region contributes triangulated cut poche at
  the plane; a straddling horizontal beam contributes the profile line
  intervals at the plane. Nothing above the cut plane is drawn.
- **Section cuts**: an axis-aligned plane removes the viewer side (the side
  opposite the look direction) and keeps the looked-toward side. Solids
  wholly kept keep their viewer-facing face; straddling boxes get a cut cap
  at the plane (single layer band when the plane slices a coupled stack along
  its layer axis). Straddling vertical profile regions are clipped to the
  kept half-space (seam edges are not outlines) and gain a cut face from the
  profile line intervals; a perpendicular plane caps a horizontal extrusion
  through its profile, a parallel plane extrudes the profile intervals; an
  oblique plane through a horizontal extrusion returns typed `Unsupported`.

Cut caps use `MaterialRole.CutPoche` for profile extrusions (first declared
stack material colour when the element is layered, else `POCHE_COLOUR`
`#3E4752`), `SectionLayer` for coupled layer bands, and keep
`ProjectedField`/`NeutralUnmapped` for projected fields and unlayered solids.

## Annotations (Phase 5)

`AnnotationKind` names every annotation the core emits:
`LevelDatum`, `GridAxis`, `GridBubble`, `DoorSwing`, `WindowReveal`,
`SpaceTag`, `ViewMarker`, `Dimension`, `Leader` (Phase 9b). `SceneAnnotation`
carries the primary segment `a`/`b`, the secondary points `c`/`d` (anchor
chord ends, swing tips, second reveal line), a symbol `radius_um`, `detail`
(space id, opening id, dimension id, leader id), `value_um` (measured length;
for a leader note the anchored layer's thickness) and interior spans
`span_u_um`/`span_v_um` (space tags) and `arc_turn` (±1 quarter turn for a
door arc).

The Scene also carries the evaluated data the annotations read:
`entity_bounds` (per-entity evaluated world bounds), `swings` and `reveals`
(evaluated door-swing and window-reveal geometry), `space_tags` (declared
spaces with an authored footprint and a declared level: anchor, spans,
closed-form area, label texts), `dimensions` (resolved `SceneDimension`s with
`value_um` computed from the anchors) and `markers` (validated view markers
with the referenced core view id), plus `entity_stacks` (constant declared
material stacks for multi-layer profile poche).

`view_annotations` selects per view: level datums (elevations, sections),
projected grid lines and bubbles (elevations/sections), grid axis lines and
bubbles, swings, reveals, space tags for the cut level, view markers and
horizontal dimensions (plans), vertical dimensions (elevations, sections). The
uncut `top` projection and the axonometric carry no annotations.

**Phase 9b — leader notes, layer-boundary anchors and view-scoped
dimensions.** `Scene.leaders` carries the author-declared leader notes
(`LeaderSpec { id, anchor, text }`) with their evaluated anchors
(`SceneLeader`): a `LayerBand { entity_id, layer_index }` anchor resolves per
view against the cut face that layer actually draws (`view_draw` appends one
`AnnotationKind.Leader` per note at the centre of the first drawn
`SectionLayer` quad or polygon of that entity and layer index, labelled
`<declared text> — <evaluated thickness> mm`, `value_um` = the layer
thickness); a view that draws no cut band of that layer fails typed
`Unsupported` `leader note anchor` (the note never floats). An `EntityFace {
entity_id, face }` anchor attaches to the evaluated face centre the Scene
resolved at build time. `DimensionSpec.view` (optional) names the one core
view id (`section:x=1.2m`) a dimension is drawn in; an undeclared dimension
keeps the Phase 5 rule. The id is validated fail-closed (`canonical_dimension_view`:
`1.20m` resolves to `1.2m`; an id that names no core view fails typed
`Unsupported` `unknown dimension view`; a `plan:` level that is not declared
fails `UnknownId`; a view that cannot draw the declared axis fails typed
`Unsupported` `dimension view mismatch`; a valid view the requested render
does not draw is simply not drawn there). A declared vertical view (a section
at x = const) draws horizontal dimensions whose direction is the view's screen
horizontal as a horizontal dimension line at `offset_um` in world Z.
`DimensionAnchor` gains `LayerBoundary { entity_id, boundary }`: the evaluated
boundary plane of a declared constant stack measured on the layer axis from
the declared datum face inward (boundary 0 = the datum face, boundary k =
between layer k-1 and layer k, boundary `layers` = the back face), summed with
`FieldLayer.uniform_thickness_um()` (the same evaluated thickness the drawn
bands use); a non-constant stack fails typed `Unsupported` `non-constant layer
stack`, an out-of-range boundary `InvalidModel`. Its anchor base lies on the
boundary plane for a vertical layer axis; for a horizontal layer axis the
witness lines rise from the top of the stack drawn over the anchor (the
highest evaluated element covering that X/Y point). All of it is drawing
metadata: omitted from JSON when empty and excluded from the design
fingerprint.

In a section view, solids wholly on the kept side are emitted with
`MaterialRole.BeyondCut` and `fade_colour` (55 % toward white), for axis quads
and general polygons alike; plans and elevations never emit `BeyondCut`.
Profile-extrusion cut faces whose constant declared stack has two or more
layers summing exactly to the extrusion length show evaluated layer bands
(`CutPoche` with the band's material and layer index; one quad per band on a
vertical section), like a coupled wall.

Caption clauses are added conditionally: space tags and door-swing/opening
counts on plans, the marker statement, and the BeyondCut statement plus legend
note on sections that draw beyond-cut geometry.

## Semantic face groups

Every evaluated solid contributes all six axis-aligned faces to the
view-neutral artifact. `FaceGroup` classifies each face and the world
`axis`/`sign` of its outward normal is stored alongside:

- `Datum` — the assembly reference face where the layer build-up starts
  (`axis == datum_axis`, `sign == datum_sign` when the entity carries a stack).
- `Opposite` — the far face of the build-up (`axis == datum_axis`,
  `sign == -datum_sign`).
- `Cut` — faces perpendicular to the layer axis where bands show (wall
  ends/returns, top/soffit edges, and future cut faces).
- `Top`, `Bottom`, `End` — geometric classification for solids without an
  assembly datum: `Top` is +Z, `Bottom` is -Z, `End` covers the lateral faces.

## Material and layer roles

Every drawn item carries a `MaterialRole`:

| Role | Meaning | Colour |
| --- | --- | --- |
| `SurfaceFace` | Evaluated surface material on a datum or opposite face | material palette |
| `SectionLayer` | One evaluated layer band on a `Cut` face, with `material_id` and `layer_index` | material palette |
| `ProjectedField` | FixedEnvelope datum field: thickest-layer visualisation, explicitly not a coupled solid | material palette |
| `NeutralUnmapped` | FixedEnvelope cut faces and any unmapped face | `neutral_colour()` (`#B9C0C7`) |
| `CutPoche` | Cut-plane poche of a profile extrusion: first declared stack layer colour, or the poche colour when unlayered | material palette / `POCHE_COLOUR` (`#3E4752`) |
| `BeyondCut` | Geometry wholly beyond a section cut plane: the evaluated colour faded 55 % toward white, hairline outline | material palette (faded) |

The 16-slot deterministic material palette (`material_palette`) lives in the
Scene. A material id hashes to a preferred slot and deterministic forward
probing avoids collisions for up to 16 distinct materials; with more than 16
materials hues repeat. Palette assignment depends on declared material order
and is not order-independent.

## Flat draw artifact and identity

`SceneQuad` is a world-space axis-aligned rectangle in micrometres (`lo`/`hi`,
constant coordinate on `axis`) plus:

- `item_id` — canonical semantic identity:
  `<entity_id>/s<solid_index>/<face_group>/a<axis><sign>/<role>/<material|->/<layer|->/<ordinal>`;
- `entity_id`, `solid_index`, `face_group`, `face_axis`, `face_sign`;
- `role`, `material_id`, `layer_index`, flat `colour`;
- `face_lo`/`face_hi` — parent face outline used for real-outline edge strokes.

`SceneFace` groups the quads of one face. BSP visibility splitting in a
backend copies the parent quad (including `item_id`) and only changes the split
bounds; a split never mints a new identity, so a semantic lookup by `item_id`
(selection) returns entity + face + material/layer rather than a display index.

`build_scene(building)` is deterministic: the same building produces an equal
Scene (`@derive(std.Eq)`). It is view-neutral: a `ViewDefinition` selects
which faces face the viewer (`face_toward_viewer`) and returns them in
canonical order (`visible_face_indices`, `visible_quads`).

## Bounds, design hash, accuracy and provenance

- `Scene.bounds` is the evaluated solid bounding box in integer micrometres
  (plus metre helpers).
- `Scene.design_hash` equals `Building.design_hash()`; the Scene never enters
  the hash.
- `Scene.accuracy` aggregates the evaluated tolerance records:
  `exact_prismatic`, `sampled_height_field`, the maximum recorded height error
  upper bound, whether numeric absolute/relative tolerances are zero, and the
  Phase 1 facts: `exact_profile_polygonal`, `tessellated_arc_profiles`, total
  `arc_count`, `arc_chord_segments` and the worst `arc_sagitta_upper_bound_um`.
- `Scene.register` is derived from the geometry source representation:
  `Nominal` (no surveyed claim) or `AsBuilt` (surveyed representation present).

## Caption facts and core vocabulary

`CaptionFacts` carries building identity, design digest, counts (geometry
entities, prisms, height cells, evaluated material patches, profile regions,
levels, grids), bounds, flags (`coupled_any`, `fixed_any`, `has_openings`,
`has_prisms`, `has_height_cells`, `has_profiles`, `has_general_geometry`,
`rotated_frame_any`),
per-entity datum axis/sign facts (`datum_faces`), evaluated glazing
composition (`glazing`), register and accuracy. `GlazingFact` records the
infill layer materials, layer count, total thickness when constant, whether it
is a single homogeneous layer, and evaluated flushness at the datum
(`flush_at_datum`, `datum_offset_um`) from the pane and host geometry, plus
whether the opening cut is attributed in the host subtract chain.

`caption(scene, view, visible_face_count, drawn_polygon_count)` is the single
place where caption and legend wording is produced. Backends only lay out the
strings. Caption clauses are conditional on Scene facts:

- the model-register sentence comes from `register`: `nominal — not a surveyed
  building`, `as-built survey geometry`, or `documented reconstruction from
  published dimensions — not a survey; not the real building (declared
  provenance ledger: k published facts, e estimates)` for a documented
  reconstruction; `CaptionFacts.fact_count` and `estimate_count` carry the
  declared ledger counts;
- glazing sentences are built from each `GlazingFact`: material ids, total
  thickness when constant, whether it is a single homogeneous conduction layer
  (a 1D conduction proxy, not a glazed-unit specification), evaluated flushness
  (`flush at declared host datum (<axis>)` iff the evaluated datum offset is
  0; otherwise the offset is stated as not flush — the datum is a declared
  face and is never presumed to be exterior; rotated-frame datums report their
  true quantized world normal), cut attribution, and always
  `no frame, sill, head, jamb or reveal modelled`; declared `Door` infills
  are worded `Door infill layer ... not a door-leaf specification`, identical
  sentences from repeated openings are deduplicated;
- opening-cut wording appears only when openings and prisms exist; flat-cell
  wording appears only when height cells exist;
- legend notes appear only for coupled assemblies (`Coupled datum face = first
  declared layer`, the shared outward datum direction when unique, `opposite
  face = last declared layer`, `EnvelopeCoupled cut faces show the evaluated
  layer build-up as bands`) or FixedEnvelope fields (`FixedEnvelope: projected
  fields, not a coupled build-up; cut faces stay neutral`); the cut-poche note
  appears only on views with an active cut plane; the axis-path draw-order note
  (`Draw order = exact BSP splitting ...`) is emitted only for axis scenes and
  is replaced by the screen-space occlusion note on general scenes; the faces
  line reports `drawn visible fragments ... viewer-facing faces` on the general
  path and keeps the Phase 0 `drawn polygons ... visible faces` wording on the
  axis path; a Scene with both polygonal and arc profile regions reports the
  arc tessellation clause instead of claiming straight edges only;
- sentences are word-wrapped deterministically to 200 characters per line;
- the SVG backend reserves one line per wrapped sentence (never truncating:
  `caption_canvas_height` grows the canvas height to fit every caption and
  legend-note baseline plus a descender margin when the fixed 760 px height is
  not enough).

`legend(scene, drawn_quads)` returns the materials actually drawn in
declared material order plus whether the neutral role colour was used.

## Backends

An SVG backend (`scarpa.render.render_scene`) consumes a Scene and a
`ViewDefinition` (the CLI render diagnostic reaches it through
`scarpa.sdk.query(.Render { view })`):

1. checks the view kind, selects visible faces and quads (`view_draw`);
2. projects world faces with the view basis into the fixed 1120 px wide layout
   (760 px tall for the committed examples; the height grows deterministically
   when caption or legend-note lines would otherwise fall outside the canvas);
3. axis path: orders axis-aligned colour quads exactly far-to-near with the
   BSP over quad planes (split pieces keep parent identity and only stroke
   sides on the parent face outline); general path: computes exact visible
   fragments of convex planar faces by clipping far polygons against the
   screen projections of nearer faces (ray-plane depth at an overlap sample);
4. writes flat material/role colours, the legend, scale cue (along the world
   horizontal axis that projects onto screen right), triad and the
   core-produced caption text.

Any future backend (interactive viewport, raster/GPU) consumes the same
in-memory Scene; pixels and layout are never part of `design_hash`.

## Phase 1 limits

- Rectangular prisms/height cells keep the exact axis-aligned face artifact;
  profile extrusions (lines, arcs, holes), arbitrary-yaw boxes and cut faces
  are carried as convex planar Scene polygons. There is no general triangle
  mesh, NURBS/B-rep or curved-surface tessellation beyond the declared chord
  sagitta bound (500 um, at most 1024 chords per ring); triangle-mesh
  evaluation stays typed `Unsupported`.
- `Plan` and `Section` views are implemented for horizontal plan cuts and
  axis-aligned vertical section planes with resolved cut planes; incomplete
  requests, oblique section planes and an oblique plane through horizontal
  profile extrusions fail typed. `BeyondCut` is still reserved and never
  produced: beyond-cut geometry is drawn opaque without depth fade.
- Annotations are dashed level datum lines (elevations and sections) and grid
  axis lines (plans) from declared datums only; labels are placed inside the
  plot panel. Levels/grids are never inferred.
- Plan-cut caps are flat planes cloned from the evaluated top-face style; a
  coupled stack sliced along its layer axis shows one evaluated band; a
  horizontal profile extrusion cut obliquely by a vertical plane is typed
  `Unsupported`.
- EnvelopeCoupled cut-face bands are sampled at the face centre; they are not
  a spatially varying layer solid. Profile extrusions cannot host an
  EnvelopeCoupled build-up (typed `Unsupported`); their faces use the first
  declared stack material or the neutral poche colour.
- Room detection/emergent areas are intentionally not implemented. A declared
  space is a declared boundary list that may additionally carry an authored 2D
  footprint profile and declared level (`Space.footprint`, `Space.level_id`,
  schema v4); `scarpa.spaces` reports its closed-form floor area and perimeter
  from that authored profile only, and `ElementReport.plan_area_m2` is the
  exact projected footprint union of the evaluated prism/height-cell/profile-
  extrusion solids (deduplicated overlapping fragments; wall before 1.3125 m²,
  after the inspection edit 1.5625 m²), never a room or a union of rooms.
  For a mixed entity that has both axis fragments and profile regions the two
  contributions add (they are evaluated separately, not unioned across
  types); the supported per-element arrangements keep them separate. The
  Scene itself carries no sheet, schedule or space data.
- Phase 2 documentation sheets (`scarpa.sheet`, see
  [docs/phase2-documentation.md](phase2-documentation.md)) compose the same
  Scene views into fixed-scale millimetre panels through
  `scarpa.render.render_view_panel`: the diagnostic document layout in
  `render_scene` is unchanged and byte-frozen, while a panel draws one view at
  an exact scale denominator 1:N with millimetre stroke widths and annotations.
  Schedules and space reports are typed queries over the evaluated model, not
  Scene content.
- No JSON serialization of the Scene; JSON stays Building persistence.
- **Phase 6 families (schema v6, [docs/phase6-families.md](phase6-families.md)).**
  The Scene adds no family role, vocabulary or resolver: `build_scene` reads a
  resolved `Building`, and instance-derived entities (marked
  `Entity.family_instance_id`) enter the Scene exactly like authored entities
  — same entity bounds, material/layer roles, face groups and identity, same
  dimension anchors, grid projection, door swings, window reveals and space
  tags. On the re-expressed office fixture the Scene reports the same
  annotation/content counts as the authored office fixture (106 door swings,
  15 window reveals, 119 space tags, three computed dimensions
  38.000 / 38.000 / 25.200 m). Type schedules and instance lists are typed
  queries over the resolved model, not Scene content.
