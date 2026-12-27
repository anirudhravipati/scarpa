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
| `SceneQuad`, `SceneFace` | View-neutral flat draw artifact in world micrometres |
| `MaterialSwatch`, `material_palette`, `swatch_colour`, `neutral_colour` | Material palette and role colours |
| `SceneBounds`, `AccuracyRecord`, `GeometryRegister` | Bounds and accuracy/provenance |
| `CaptionFacts`, `DatumFaceFact`, `GlazingFact` | View-neutral caption facts |
| `Scene`, `build_scene` | The built Scene |
| `visible_face_indices`, `visible_quads`, `legend` | View selection and legend facts |
| `caption`, `orientation_text`, `ensure_view_supported` | Core-owned vocabulary and view validation |

## View ontology

`ViewKind` names the architectural view kinds the core owns:

| Kind | Meaning | Status |
| --- | --- | --- |
| `Axonometric` | Orthographic isometric view (viewer at +X, -Y, +Z) | implemented |
| `TopProjection` | Uncut straight-down projection looking down -Z; `cut = None` | implemented |
| `DirectionalElevation` | Elevation named by viewing direction; the implemented one views from -Y toward +Y (direction -Y, south side when +Y is north; no surveyed-north compass claim) | implemented |
| `Plan` | Reserved horizontal cut at a level datum + cut height | reserved, not implemented |
| `Section` | Reserved vertical cut plane | reserved, not implemented |

`ViewDefinition` carries `view_id`, `kind`, the orthographic basis (`direction`
from the scene toward the viewer, `up`, `right`), `projection: Orthographic`,
`cut: Option<CutPlane>`, `level_id`, `cut_height_um` and `scale_denominator`.
Phase 0 implements three definitions (`view_axonometric`,
`view_top_projection`, `view_directional_elevation_negative_y`) and two
reserved cut requests (`view_plan_reserved`, `view_section_reserved`).

`ensure_view_supported` rejects reserved `Plan` and `Section` requests with a
typed `Unsupported` error. No cut plane is faked and an uncut projection is
never presented as a plan or section cut.

The CLI labels map into the ontology as:

| CLI label | `ViewKind` | Notes |
| --- | --- | --- |
| `axonometric` | `Axonometric` | isometric (default) |
| `top` | `TopProjection` | uncut straight-down top projection, never labelled as an architectural plan and never a cut |
| `elevation` | `DirectionalElevation` | direction -Y (south side when +Y is north) |
| `plan` | `Plan` | reserved cut request: fails typed as not implemented, writes no file |
| `section` | `Section` | reserved cut request: fails typed as not implemented, writes no file |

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
| `BeyondCut` | Reserved for future cut views | never produced in Phase 0 |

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
  upper bound, and whether numeric absolute/relative tolerances are zero.
- `Scene.register` is derived from the geometry source representation:
  `Nominal` (no surveyed claim) or `AsBuilt` (surveyed representation present).

## Caption facts and core vocabulary

`CaptionFacts` carries building identity, design digest, counts (geometry
entities, prisms, height cells, evaluated material patches), bounds, flags
(`coupled_any`, `fixed_any`, `has_openings`, `has_prisms`, `has_height_cells`),
per-entity datum axis/sign facts (`datum_faces`), evaluated glazing
composition (`glazing`), register and accuracy. `GlazingFact` records the
infill layer materials, layer count, total thickness when constant, whether it
is a single homogeneous layer, and evaluated flushness at the datum
(`flush_at_datum`, `datum_offset_um`) from the pane and host geometry, plus
whether the opening cut is attributed in the host subtract chain.

`caption(scene, view, visible_face_count, drawn_polygon_count)` is the single
place where caption and legend wording is produced. Backends only lay out the
strings. Caption clauses are conditional on Scene facts:

- the model-register sentence comes from `register` (`nominal — not a surveyed
  building`, or `as-built survey geometry`);
- glazing sentences are built from each `GlazingFact`: material ids, total
  thickness when constant, whether it is a single homogeneous conduction layer
  (a 1D conduction proxy, not a glazed-unit specification), evaluated flushness
  (`flush at exterior datum (<axis>)` iff the evaluated datum offset is 0;
  otherwise the offset is stated as not flush), cut attribution, and always
  `no frame, sill, head, jamb or reveal modelled`;
- opening-cut wording appears only when openings and prisms exist; flat-cell
  wording appears only when height cells exist;
- legend notes appear only for coupled assemblies (`Coupled datum face = first
  declared layer`, the shared outward datum direction when unique, `opposite
  face = last declared layer`, `EnvelopeCoupled cut faces show the evaluated
  layer build-up as bands`) or FixedEnvelope fields (`FixedEnvelope: projected
  fields, not a coupled build-up; cut faces stay neutral`);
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

1. checks the view kind, selects visible faces and quads;
2. projects world quads with the view basis into the fixed 1120 px wide layout
   (760 px tall for the committed examples; the height grows deterministically
   when caption or legend-note lines would otherwise fall outside the canvas);
3. orders axis-aligned colour quads exactly far-to-near with the BSP over quad
   planes (split pieces keep parent identity and only stroke sides on the
   parent face outline);
4. writes flat material/role colours, the legend, scale cue, triad and the
   core-produced caption text.

Any future backend (interactive viewport, raster/GPU) consumes the same
in-memory Scene; pixels and layout are never part of `design_hash`.

## Phase 0 limits

- Axis-aligned rectangular faces from evaluated prisms and flat height cells
  only; no triangle mesh, curved tessellation or general 3D visibility.
- Three implemented orthographic view definitions; `Plan` and `Section` cut
  kinds are reserved types that fail typed.
- No annotations, levels/grids, cut-plane clipping, beyond-cut styling or
  selection UI yet; `BeyondCut` is reserved and never produced.
- EnvelopeCoupled cut-face bands are sampled at the face centre; they are not
  a spatially varying layer solid.
- No JSON serialization of the Scene; JSON stays Building persistence.
