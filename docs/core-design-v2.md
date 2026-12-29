# Scarpa core v2 — implemented contract and boundaries

Scarpa stores an agent-native **design**, not a prepared answer from a general engineering solver. Source primitives, interfaces, properties, and analysis inputs have distinct owners and versions. Derived geometry, quantities, and steady thermal views are recomputed from those owners. The current implementation is a bounded native core, not an architectural authoring suite or a replacement for EnergyPlus, ETABS, Radiance, WUFI, or CFD.

## 1. Store and lookup

`Building` contains:

- Stable ID metadata, named materials with versioned property provenance, site conventions, and a host resource budget.
- An ECS-lite `Store` with typed component tables for geometry, material stacks, optics, thermal requirements, structural properties, openings, agent state, spaces, assemblies, ports, relations, and instance fields.
- Multiple reusable `Scenario` values. Dynamic `SolverRun` state is deliberately separate from the building design.
- A derived, versioned `StoreIndex`. Deterministic vectors retain record order; maps index entity/component IDs, annotation keys, opening hosts, and ports' relations.

All built-in kernel prerequisites are typed and checked at load. `Geometry`, `Quantities`, `Energy`, `Appearance`, `Structure`, `Openings`, and `Agents` are explicit registrations, not capabilities inferred from a label. Quantities and energy require geometry, a material stack, and a layer/reference assembly; energy additionally requires a thermal component. Unsupported inputs generate `ModelError.InvalidModel` or `ModelError.Unsupported` with a detail string instead of being normalized away.

For raw bulk edits of table vectors, call `Store.reindex()` before validation. Candidate edits in transactions preserve or revalidate the cache. A stale cache is a rejected derived artifact, never trusted as a second model. Budgets cover entities, records, recipe nodes, evaluated solids, and material-patch work. `ResourceBudget.max_recipe_nodes` is enforced against each building geometry and instance source recipe; the value is a configurable host policy, not a geometry fact. These budgets are not a claim that an architecture has an intrinsic entity limit. Current backend-specific limits remain explicit: integer-micrometre coordinates, dimensions, and derived results are bounded to `±10^15` (positive heights/widths up to `10^15`); cell counts are bounded; and geometry programs require dense topologically ordered node IDs with every node reachable from the declared root. A supported `SourceRecipe` never silently discards an unreachable node.

## 2. Source recipes versus evaluated geometry

A `SourceRecipe` owns:

- An ordered pure program/tree, its `program_version`, and stable node IDs.
- A right-handed Z-up local `Frame`, origin, azimuth convention, and quarter-turn yaw. Local geometry frames currently support only `CounterclockwiseFromLocalX`; `ClockwiseFromNorth` local frames are rejected as `Unsupported` rather than silently applying the opposite rotation. `Site` metadata may retain `ClockwiseFromNorth` for declared orientation.
- A named host `datum` and `Representation`: nominal, as-built with survey/provenance, or documented reconstruction with a published-source citation (schema v5). A documented reconstruction is never reported nominal: the building declares a `source_facts` provenance ledger of authored values tagged `PublishedFact` (each cited to its published source) or `Estimate` (each with its derivation rule), and validation fails closed on a reconstruction without at least one published fact or on a nominal model that declares facts. Register lines then print `FACTS k / DERIVED m / ESTIMATES e; reconstruction from published dimensions — not a survey; not the real building`; see [docs/phase3-p1-exit.md](phase3-p1-exit.md).
- A bounded host projection (`Vertical` or `Plan`) for the present quantity evaluator.

A derived `EvaluatedGeometry` owns the evaluated backend shape, the source/frame fingerprints, face/edge topology, outward world-space normals, and `EvaluationTolerance`. Topology describes prismatic-cell decomposition with shared vertex/edge indices. It is **not** proof of a closed room, structural support, valid solid manifold, or coupled mechanical contact.

Supported evaluation:

- `Extrusion`, `Mesh`, and `ParametricSurface` source leaves.
- Rectangular union, subtraction, and intersection, including clipped Z intervals. Difference results use disjoint pieces; union does not double-count intersections.
- A `Wave` modifier producing midpoint height cells.
- Positive homogeneous serial U/R, projected layer quantities, and explicitly positioned apertures in the supported host frame.

Mesh source retains its actual triangles and source frame. Current mesh evaluation and mesh CSG return `Unsupported`; no bounding prism is substituted. A planar XZ mesh is still source data, not an invalid 2D footprint requiring a nonzero Y extent.

Analytic `SphericalPatch` sources retain center/radius, integer-microradian longitude/latitude trims, local axes, and outward-normal definitions. `analytic_sample` evaluates a point within the named trim. There is no spherical-solid CSG, shell-mechanics solver, or implicit conversion into a height field. As-built survey inputs are not silently reconciled against nominal geometry.

Exact integer prismatic coordinates and quarter-turn transforms are labeled as such. Source coordinates and frame origins are checked against the bounded micrometre domain before addition or rotation; transformed vertices and v2 instance acceleration bounds use checked arithmetic too. Wave evaluation uses midpoint flat-top cells on the **local source X axis**. The tolerance reports the cell count and a local-unit `height_error_upper_bound_um` of `amplitude_um * 2π * cell_width_um / (2 * period_um) + 0.5` (the `0.5 µm` rounding term); both width and period use micrometres. This bound uses local wave cells, not world-transformed X widths. Arbitrary parametric surfaces report an unspecified error bound, not false exactness. Coordinate-only or fitted-height inputs outside the bounded domain return explicit capability errors rather than trapping.

## 3. Assemblies, layers, and interfaces

`Assembly.substrate_id` (schema field `substrate_id`), ordered `LayerReference` entries, attachment kind, and `LayerPolicy` make the substrate/build-up/reference relationship explicit. The first attached layer identifies the substrate; following references are bonded, attached, or an explicitly named air gap.

Two policies are intentional:

- `EnvelopeCoupled`: the supported `-Y` exterior/+Y inward rectangular layered family. Uniform base thickness or a literal uniform thickness expression must match primitive depth. Base thickness and uniform expressions must lie in `1..10^15` micrometres; expression results are validated before integer conversion, and the cumulative layer thickness uses checked arithmetic with `Unsupported` on overflow. A coupled spatial thickness field requests a capability this backend does not implement.
- `FixedEnvelope`: explicitly authored geometry whose surface-field projection is being evaluated without a claim that those varying layers have generated a coupled solid.

`Sense`, `Move`, `Wait`, `EmitMetric`, and `ProgramEdit` are the typed agent services. A `ProgramEdit.assembly` transaction accepts outer and aperture geometry-node formulas plus a material target formula. It validates a candidate world, then logs one `EditAssembly` event with each node's program version, the layer policy, and mesh/volume fingerprints. Only then does it commit. An inconsistent standalone geometry or material edit is rejected before both the journal append and state mutation. Repeated nodes are rejected.

A legacy window is an actual subtraction in the host recipe, with a `cut_node_id` link in `Opening`. Its glazing has a separate source/extrusion and assembly. The inspector widens the outer rectangle and the cutter's Y extent by the same thickness delta; glazing depth does not change. Host containment, aperture dimensions, referenced cut node, and empty opaque coverage are validated together. `EnvelopeCoupled` uses the outer extrusion reached from the actual source root through its explicit subtract chain, not an arbitrary node zero. Every opening cut must be active in a `Subtract` reachable from that root; unreachable source nodes are rejected at source validation. Local versus world aperture coordinates are deliberately restricted: openings on a translated/rotated host frame are unsupported until an explicit transformed aperture recipe exists, rather than mixing local rectangles with world evaluated patches.

Openings are accounted against a strict bounded aperture-host contract: a host with openings must be a single outer prism minus a left-nested subtract chain whose right operands are prism cut leaves. Every active subtraction must be the declared `cut_node_id` of exactly one opening, each opening cut must appear once in that chain, and declared opening rectangles must be distinct and non-overlapping. A subtracted prism that is not an attributed opening cut—such as an explicitly modeled larger cavity/void enclosing a window—is rejected with named `Unsupported` diagnostics (`unattributed host subtraction or cavity`) rather than counted as an opening or silently folded into gross area; general host cavities/voids are outside this accounting contract. Malformed chains such as reused cut nodes or missing active cuts are `InvalidModel`. Under the validated contract `gross_area = opaque_area + opening_area`; the report never adds a declared aperture to a gross area from which it was not actually removed.

Ports name `owner_id`, kind, reference face, position, and owner-local frame. A supported `Connects`/`AttachedTo` relationship requires distinct owners, coincident points, opposing outward world normals, and points on evaluated faces. `FlowsTo` requires compatible declared transport kinds. These declarations do not assign capacity, infer structural support, infer room topology, or create air paths from CSG overlap.

## 4. Fields, properties, and instances

A material stack is a base list of `MaterialLayer` references plus optional pure distributions. Scalar `Expression` is a versioned DAG with constants, normalized `u` and `v`, arithmetic, `Sine`, `Fract`, and `LessThan`. Inputs must precede consumers. Division by zero, non-finite values, non-positive thickness/conductivity, invalid costs/carbon, and non-finite base resistance are rejected. Base layer thicknesses are bounded to `1..10^15` micrometres at validation. Thickness expressions are sampled at representative coordinates and checked before any `i64` conversion; oversized constants/results (including a literal `1e300`) become `Unsupported` errors, while nonpositive evaluated thickness remains invalid. `EnvelopeCoupled` accumulates each layer with checked layer-total arithmetic capped at `10^15` micrometres.

Examples are:

```text
thickness(u) = base + amplitude * sin(2 * pi * u / period)
material(u) = first if fract(u * frequency) < 0.5 else second
property(u) = base + amplitude * sin(2 * pi * u / period)
```

The quantity kernel integrates fields at named midpoints of evaluated patches. Constant one-by-one stacks retain the original rectangular fixture's values. Field coordinates, sampling strategy, units, and tolerances are explicit. Cost and embodied carbon remain user-supplied area-normalized factors, not financial-grade accounting or certification.

Every material property schema names its version, unit string, and `InputProvenance`. Current scalar structural fields are nominal inputs only; creep, shrinkage, fatigue, connectivity analysis, and anisotropic/time-dependent constitutive behavior need a future solver. They do not become valid merely by having an elastic modulus.

`InstanceField` retains host and detail recipes, a deterministic row/column grid, stable `pattern/row/column` addresses, and acceleration bounds. Bounds are an indexing aid, not a curved-shape assertion. `InstanceBounds` coordinates must be within the bounded domain and ordered min/max before any rotation or addition, including zero yaw. `InstanceField.validate_grid` validates every origin, row-step and column-step component and the actual extreme allowed cell placement before sampling; the three guarded terms are summed before checking the final coordinate, so compensated origins/steps that remain in domain are accepted while out-of-domain placements reject. Large grid origins/strides are rejected at building load. Row and column counts are `u64`, so zero is rejected and negative counts are not representable. `sample(row,column)` checks a bounded detail volume and evaluated placement, using checked grid offsets and frame transformations. The native report preflights all instance samples before printing quantities, so an invalid placement cannot produce a confident partial report; it emits a detailed `scarpa invalid model in instance coverage/sample` diagnostic instead of a generic error. The representative test allocates one million logical cells and samples bounded endpoints instead of creating one million generic entities. Full analytic coverage, per-tile physical solves, or actual Opera House construction is not claimed.

Custom components are namespaced annotations (`Int`, `Float`, `Bool`, `Text`, `Unit`) with unique entity/namespace/name keys. They are not hidden authoritative physics.

## 5. Scenarios, analysis, and solver state

A `Building` has reusable site metadata and named reusable `Scenario` records. A scenario has `AnalysisKind`, units, time axis, boundary conditions, provenance, and an explicit dependency graph.

`Steady`, `PeriodicSteady`, `DesignLoadCase`, `QuasiSteadyTimeSeries`, and `Transient` are input labels, not solver assignments. `Instant` uses integer UTC epoch seconds and supports the static `Steady`/`DesignLoadCase` cases. A discrete axis declares integer start/duration/step seconds, timezone and DST rule. It requires positive, divisible step/duration values and an indexed series with explicit units, interpolation, provenance and a contiguous inclusive index `0..(duration/step)`. Series length must cover exactly `duration/step + 1` samples. `Steady` with a discrete axis is rejected, and time-dependent kinds without the series are unsupported. The `AnalysisGraph` declares dependencies and versions; it is not a solver scheduler, and these time inputs do not implement transient physics.

Boundary samples can declare indoor/outdoor/ground temperatures, relative humidity, direct/diffuse/longwave radiation, wind pressure/direction, rain, snow, wetness, dust, and occupancy gains. Temperatures use signed milli-Celsius in the supported building/weather boundary range **-100..+100°C** (`-100000..100000` millicelsius); outside values are rejected as `Unsupported` with the role/value in the detail and are never clamped. Legacy v1 outdoor/ground values pass through the same validation after migration; ordinary negative outdoor and ground values such as `-25°C` and `-12°C` remain valid. Humidity uses ppm, the fluxes their named SI units, and fractions `[0,1]`. This is input structure, not an implemented transient weather solver.

The present quantity path supports only the explicit steady/static 1D case. `quantity_report` is convenient only with exactly one scenario. `quantity_report_for_scenario` resolves an explicit scenario always for a multi-scenario building. Energy computation resolves the thermal component's `condition_id`; missing references fail at load, and a named thermal condition requires at least one scenario/condition to resolve rather than silently skipping validation with zero scenarios. Steady temperature delta is computed as a validated floating-point Celsius conversion (`air_temperature_delta_c`), not raw integer subtraction on untrusted temperatures. Heat flow is positive outdoor-to-indoor when the outdoor air is warmer than indoor air.

Each `BoundaryReport` carries a scenario ID and `analysis::Provenance` with separate `analysis_kind` (the computation actually performed, `Steady` or `DesignLoadCase`) and `input_scenario_kind` (the scenario label that supplied conditions), plus model/scenario hashes, solver version, discretization string, numeric tolerances with units, assumptions, and warnings. Non-steady scenario kinds are rejected consistently before the quantity path, whether or not an `Energy` kernel is registered; a weather-series input never makes a static U report appear transient. A static U-value is not a yearly energy result, a room energy balance, an infiltration result, or a code-compliance claim.

`SolverRun` binds design and scenario hashes, solver/discretization versions, owner/layer/node/depth indices, and typed physical/controller state. Declarative state lives only in run tables, never overwrites the building design. Run IDs must be unique. Static `Defined` state is supported as metadata. `Resumable` additionally requires a nonempty state, checkpoint step, iteration and named integrator history. A dynamic `Resumable` or `complete_checkpoint=true` is explicitly unsupported until the corresponding solver preserves complete layer/time/controller residual state. These flags are not proof of checkpoint sufficiency, and design replay does not create solver checkpoints.

## 6. Journal and deterministic replay

Journal schema is version **2**, separate from version-1 design/building migration. A journal has `schema_version`, `start_tick`, and an ordered vector with one-based sequence, integer tick, stable agent ID, and an effect payload.

The implemented deterministic inspection round is six events:

1. `Sense`: recompute the named opaque U-value from shared components.
2. `Move`: update an agent position through the validated primitive envelope.
3. `Wait`: record a simulated duration, without sleeping.
4. `EmitMetric`: record the sensed numerical metric.
5. `EditAssembly`: atomically author outer/cutter geometry formulas and material formula, with layer policy and hashes.
6. `Sense`: recompute the changed value.

Requested no-op ticks do not add journal events. The scripted inspection is explicitly **one edit round per nominal building**: a second `scarpa.sim.run` on an already-edited material stack returns `Unsupported { feature: "repeated inspection edit" }` rather than deriving a new edit from the nominal base value. It is not a general multi-round agent scheduler. Replay requires a complete six-event inspection with a checked non-overflowing range through `start_tick + 5`, and one fixed scripted inspector. A building without exactly one inspector is explicitly unsupported. Empty and truncated 1-, 3-, or 5-event prefixes are not accepted as completed runs. `scarpa.sim.Journal.from_json` is the public typed JSON decoder/validator, and `scarpa.sim.replay_json` decodes through it and executes replay; the native replay command uses that route. `scarpa.cli.load_journal_diagnostic` is a file-path diagnostic wrapper over the same parser for programmatic/fixture use. One `validate_journal` implementation owns structural validation; native run/replay diagnostics include detailed model reasons and malformed journal JSON byte/field/expected/found context. Malformed journal JSON is attributed to the journal path; replay/model diagnostics name both building and journal paths. Divergent/truncated journals, invalid versions, changed waits/formulas/hashes and incomplete event comparisons fail. Serialized replayed buildings and journals are compared exactly on the tested native platform.

Mesh/volume hashes are deterministic replay fingerprints, not a cryptographically secured authority channel. Exact event equality is not a physical convergence proof. Geometry tolerances, analysis tolerances, warnings, and acceptance references remain visible so same-machine replay is not mistaken for engineering validation.

## 7. Legacy migration

The original rectangular v1 example is explicitly converted, not dual-stored:

- A four-corner, ordered, distinct, axis-aligned profile becomes the supported outer prism. Other formerly representable polygon profiles return named `Unsupported`; an unordered diagonal sequence cannot silently become its min/max bounding rectangle.
- Nonzero legacy host edges need their reference-face migration rather than being flattened to the default.
- The example reuses integer micrometres and a local right-handed Z-up frame with a negative-Y outward datum, inward layer order, and nominal provenance.
- Old boundaries become typed entities/components and a coupled assembly. The inspector preserves the explicit link between total layer depth and outer depth: `262.5 mm → 312.5 mm` with the `150 mm → 200 mm` insulation formula, not a report-only correction.
- Legacy openings have no horizontal placement field. Their origin-aligned behavior is preserved with the explicit `LegacyOriginDefault` policy. This is a declared migration assumption, not a reconstructed original location. New records need an explicit host-frame position and cut-node reference.
- Legacy spaces become `DeclaredBoundaries`. No enclosure is invented. Agent containment is a deliberately limited evaluated-prism check, not room membership, navigation, collision, or architectural occupancy validation.
- Stable IDs and property schemas carry source, revision, applicability and optional uncertainty. Missing uncertainty is serialized as `null` and means unknown—not zero. Legacy conversion does not add the old indoor/outdoor data into permanent material primitives; it creates a named steady scenario and marks the old input assumptions as migrated values with unknown uncertainty.
- Old data gains static property provenance and a named steady scenario. The example's modeled indoor `21°C` and old outdoor/ground inputs are marked `legacy-v1-migration`; they are not a measured or annual climate dataset.

See `BUILD.md` for current native gates and `examples/wave-field-roof.scarpa.json` for the rectangle-plus-wave and material-field example.

## 8. Explicit non-capabilities

- General curved-solid CSG, NURBS, freeform-solid booleans, and general arbitrary-mesh CSG.
- Certified watertight topology extraction, complete room closure, navigation, or an occupant/evacuation model.
- Curved or spatially varying layer-generation coupled solids. Such fields require an explicitly documented projection or a later geometry generator.
- General host cavities/voids in an opening-bearing wall: current opening accounting supports only the outer prism/minus-declared-opening-cuts chain; explicitly modeled larger cavities are rejected as unsupported rather than mislabeled as openings.
- Full curtain-wall engine, 3D heat bridges, thermal mass, moisture, infiltration, airflow, storage, daylight, spectral optics, structural FE, staging, or coupled thermo-hygro-mechanical simulation.
- Runtime production equivalence across operating systems, native backends, or future Blood releases.
- Viewer/WASM viewer, IFC, network service, or interoperability with a certified engineering engine.
- Repeated scripted edits on an already-edited building; the fixed one-shot inspector is not a general agent loop or stage scheduler. Use a fresh nominal building for another authored round.

These are bounded capabilities and contracts to build on, not completed engineering proof for Nordic buildings, hot-arid courtyards, towers, curtain walls, or freeform landmarks.

## 9. Phase 1 ordinary-building geometry, datums and cut views

Phase 1 extends the same design-first contract without changing any
pre-Phase-1 evaluated result:

- **Schema version 3 and migration.** `Building` gains optional `levels` and
  `grids`; `Store` gains optional element-to-level (`level_refs`) and
  element-to-grid-axis (`grid_refs`) reference tables. All are omitted from
  JSON when empty and excluded from the design fingerprint when empty, so a
  migrated v2 building persists without them and keeps its design hash.
  `Building.from_json` migrates v1 → v2 → v3 and v2 → v3 through the explicit
  `migrate_v2_to_v3` function (it requires a schema-2 input and validates the
  v3 result); schema version 3 is the current persisted version. Nothing is
  inferred during migration: levels, grids and references stay absent.
- **First-class 2D profiles (`scarpa.profile`).** `Profile2D` is one closed
  counterclockwise outer ring plus clockwise holes; ring segments are lines or
  circular arcs given by endpoint + signed millidegree sweep (|sweep| < 360°).
  Validation rejects open rings, degenerate arcs, self-intersecting or
  self-touching rings, wrong orientation, holes outside/on/crossing the outer
  ring, nested holes and rings exceeding the chord budget. Areas, perimeters
  and extruded volumes are closed-form in the arc geometry (exact up to f64
  rounding of integer micrometre edges). Drawing, triangulation and planar
  clipping use a conforming chord tessellation with sagitta at most 500 µm
  plus 1 µm endpoint rounding, at most 1024 chords per ring; larger arcs
  reject typed `Unsupported` instead of being approximated silently.
- **Arbitrary yaw about +Z.** Local frames accept any yaw. Quarter turns keep
  the exact integer quarter-turn transform and zero numeric tolerance. Other
  angles rotate by f64 cos/sin and round to the nearest micrometre (declared
  numeric absolute tolerance 1e-6 m); `Frame.world_normal` returns the rotated
  normal quantized to milli-units. Clockwise-from-north local frames stay
  typed `Unsupported`. A rectangular prism extrusion under a non-quarter-turn
  frame evaluates to an exact rectangular profile region in the rotated frame
  instead of a bounding box; sampled wave/parametric height cells under such a
  frame remain typed `Unsupported`.
- **Levels and grids (`scarpa.datums`).** Levels are an ordered stack with
  unique ids, strictly increasing elevations and optional storey heights that
  must equal the elevation difference to the next level. Grids are named
  families of labelled parallel axes with a normalized direction, origin and
  optional positive spacing that must divide every axis offset exactly.
  Elements may reference one level and one grid axis; dangling references are
  typed `UnknownId` and nothing is inferred.
- **Profile extrusion elements.** `Operation.ProfileExtrusion` (and the
  matching `Formula` variant) extrudes a profile along `VerticalZ`,
  `HorizontalX` or `HorizontalY` from a bounded integer-micrometre base for a
  positive length. A tree containing a profile extrusion evaluates only as an
  outer `Extrusion`/`ProfileExtrusion` with a left-nested subtract chain of
  explicit `Extrusion`/`ProfileExtrusion` leaves: full-height cuts become
  clockwise holes (authored holes plus cuts both supported), partial-height,
  horizontal, boundary-crossing, overlapping or nested cuts reject typed
  `Unsupported`. `Union`, `Intersect` and general mixed CSG over profile
  geometry reject typed `Unsupported`. Declared door/window `Opening` entities
  cannot host on profile extrusions, and `EnvelopeCoupled` stacks cannot host
  on profile extrusions (typed `Unsupported`); profile faces use the first
  declared stack material or the neutral role colour. `mesh_hash` /
  `volume_hash` include profiles and are unchanged when profiles are empty.
- **Derived element reports (`scarpa.quantities`).** `element_report` and
  `element_reports` report exact evaluated volumes (`gross` = outer leaf only,
  `removed = gross - net` covers every authored hole, subtract cut and declared
  opening), the exact **exposed boundary surface** (prism/height-cell
  fragments dissolve shared contact patches: sum of faces minus twice the
  shared area; a single profile extrusion is `2*area + perimeter*length` with
  hole walls in the perimeter and excluded from caps), the exact **projected
  footprint** (union of overlapping prism/height-cell footprints; profile area
  for vertical extrusions; extruded length times horizontal profile extent for
  horizontal extrusions — never a room or inferred space), declared openings
  (exact removed rectangular cut volume; authored profile holes and profile
  subtract-chain cuts listed separately with exact area/volume), arc count,
  chord sagitta bound, material ids and geometry hashes. An opening that
  reaches an element edge removes the adjacent edge strip and has no reveal on
  that side; the boundary formula for a strictly interior opening is
  `box surface - 2*opening area + reveal perimeter * thickness`. The projected 1D thermal
  `quantity_report` rejects profile-extruded hosts with a typed `Unsupported`
  pointing at `ElementReport`; rectangular hosts keep their Phase 0 reports
  unchanged. No emergent room detection exists: `Space` stays a declared
  boundary list.
- **Cut-plane Plan and Section views (`scarpa.scene`, `scarpa.render`).** The
  core Scene keeps the view-neutral artifact: axis-aligned faces/quads plus
  general convex `ScenePolygon` faces (profile side quads and triangulated
  caps, rotated rectangles), solid boxes, profile regions and declared
  datum/grid annotations. `view_draw(scene, view)` selects what a view draws:
  a horizontal plan cut (`view_plan_cut`) omits everything above the plane,
  keeps evaluated top faces below it and draws cut poche at the plane; an
  axis-aligned vertical section (`view_section_cut_x/y`) has `direction`
  pointing from the scene toward the viewer: looking toward -X puts the viewer
  on the +X side, so the viewer side is removed and the looked-toward side
  (x <= plane for -X, x >= plane for +X) is kept, with cut faces drawn (layer
  bands for coupled stacks, profile poche or clipped faces for profile
  regions). Incomplete plan/section
  requests, oblique section planes and an oblique plane through a horizontal
  profile extrusion stay typed `Unsupported`; a cut leaving no visible
  geometry fails typed. Axis-only scenes render cut views through the exact
  integer quad BSP; general scenes render through exact screen-space
  occlusion removal (far polygons clipped against the projections of nearer
  planar faces, depth decided by ray-plane comparison at an interior overlap
  point) with bounded face/fragment budgets. Uncut `axonometric`, `top` and
  `elevation` geometry output for scenes without general geometry or
  annotations is unchanged from Phase 0 (same solids, order and palette); the
  only byte difference on the rectangular wall fixture is one glazing caption
  line per SVG, reworded from `flush at exterior datum` to `flush at declared
  host datum` so a declared datum face is never presumed exterior. Wave-field
  SVGs are byte-identical to Phase 0.

## 10. Phase 2 documentation: declared spaces, takeoff, schedules and sheets

Phase 2 adds a documentation minimum over the same design-first contract.
Nothing is inferred and no pre-Phase-2 design hash changes (wall
`6b222819a37c`, wave `7577213a4a30`, layered `12c091dbb8d0`, highrise
`eb6bdb1c8aa1`).

- **Schema version 4 and explicit migration.** `Space` gains two optional,
  declared-only fields: `footprint: Option<Profile2D>` (an authored closed 2D
  floor footprint in world XY integer micrometres: counterclockwise outer
  ring, clockwise holes) and `level_id: Option<str>`. Both are omitted from
  JSON when absent, so migrated v1/v2/v3 buildings persist without them and
  keep their hashes. `migrate_v2_to_v3` returns a schema-3 building validated
  against the content contract, `migrate_v3_to_v4` returns schema 4 and
  validates it; `Building.from_json` migrates v1 → current, v2 → v3 → v4 and
  v3 → v4. Migration invents nothing: no footprint, level or area appears.
- **Declared spaces, no emergent rooms (`scarpa.spaces`).** Floor area and
  perimeter are claimed only when the author declares a footprint profile on
  the space; they are closed-form in the arc geometry (`Profile2D.area_m2`,
  `perimeter_um`). A boundary list without a footprint reports
  `floor_area_m2 = None` and the basis `no declared footprint: boundary list
  only (no floor area claimed)`. For a declared footprint every listed
  boundary is evaluated and the footprint bounds must lie inside their
  combined world XY bounds — a containment sanity check, never room
  detection, flood fill, wall-loop tracing or area inference. Typed failures:
  unknown boundary entity (`UnknownId { kind: "entity" }`), unknown level
  (`UnknownId { kind: "level" }`), footprint with an empty boundary list,
  open/incomplete or self-intersecting rings, wrong orientation, crossing or
  nested or stray holes (`InvalidModel` prefixed with the space id),
  out-of-domain or over-budget arcs (`Unsupported`), footprint outside the
  declared boundary bounds (`InvalidModel`), no evaluable boundary geometry
  (`Unsupported`), unsupported boundary geometry (its own `Unsupported`).
  Reports carry the honesty vocabulary `declared space, not an inferred
  room`.
- **Element takeoff (`scarpa.schedules.takeoff_schedule`).** One row per
  declared boundary element owning geometry (opening infill panes are not
  element rows; they are opening-schedule infill layers): `gross_elevation_area_m2`
  is the largest vertical outer face of a rectangular vertical outer leaf
  (walls and partitions only — rectangular prism outer leaf or four-line
  rectangular profile outer leaf, adjacent sides perpendicular at a declared
  1e-9 relative tolerance), `None` for curved/non-rectangular profiles and
  non-wall elements; `opening_area_m2` sums declared door/window rectangles;
  `profile_cut_area_m2` sums authored profile holes and full-height profile
  cuts; `net_elevation_area_m2 = gross − opening − profile cut`; volumes,
  removed volume and plan area are the exact `ElementReport` values.
  Per-level totals follow declared level order with an unassigned `""`
  bucket and equal the row sums exactly. Declared openings on profile hosts
  are already typed `Unsupported` at load (aperture-host contract), so the
  takeoff never claims an opening deduction against a profile host.
- **Schedules as queries (`scarpa.schedules`).** `space_schedule`,
  `opening_schedule` (host, host kind, host declared level, width, height,
  area, sill/head from the host's evaluated base z, cut attribution, infill
  layer count and materials) and `takeoff_schedule` are typed records
  computed from the evaluated model. `render_schedule_text` and
  `render_schedule_svg` emit deterministic tables carrying the building
  identity, schema version, 12-hex design digest, units, printed precision,
  basis and the register line `FACTS 0 / DERIVED n / ESTIMATES 0; derived
  from the declared nominal model — not a survey and not the real building`,
  where `n` is the number of numeric model-derived values printed on that
  output (documented per schedule in docs/phase2-documentation.md).
- **Sheets (`scarpa.sheet.render_sheet`).** A fixed A2 landscape (594 × 420
  mm, 1 unit = 1 mm) deterministic SVG: 1–6 panels (views at exact scale
  1:N drawn through `scarpa.render.render_view_panel` over the same core
  Scene, or compact embedded schedule tables) and a 128 mm titleblock with
  SCARPA mark, sheet id and title, project/building, model schema + digest +
  units, exact scales, declared level datums, panel list, register line,
  notes and a material colour key. Register: `FACTS 0 / DERIVED n / ESTIMATES
  0; model-derived drawing from the declared nominal model — not a surveyed
  drawing` (an as-built representation reads `model includes as-built survey
  representation; model-derived drawing, surveyed facts not counted`, and the
  titleblock Model value uses the same branch instead of claiming a nominal
  source); `n` = one per view panel plus embedded schedule numeric cells and
  totals. No wall clock, date, randomness or external asset: the same
  building and sheet spec produce byte-identical SVG. Every text width is
  measured deterministically with `scarpa.scene.text_width_em`: titleblock
  values wrap inside the column (long tokens hard-wrapped by code point)
  and any line that cannot fit fails typed; table cells and panel captions
  are width-checked the same way. Typed failures: empty id/title/no panels or
  zero scale (`InvalidModel`), more than 6 panels (`sheet panel count`), a
  view not fitting at the requested scale (`sheet view scale`), a schedule
  too tall for its panel (`sheet schedule fit`), a caption wider than its
  cell (`sheet panel caption fit`), a table cell wider than its column
  (`sheet table cell fit`), titleblock horizontal or vertical overflow
  (`sheet titleblock fit`), unknown plan level (`UnknownId`). Nothing is
  written to the output path before the whole sheet is computed; a
  schedule-only sheet builds no Scene and works without evaluable geometry.
  Datum labels never cover evaluated geometry: a section/elevation view in
  the diagnostic render reserves a left gutter for its level labels (the fit
  rectangle shifts right by the widest label plus gaps, bounded to 360 px of
  the 720 px fit width) and sheet panel labels are right-aligned into the
  left panel margin; a panel whose labels would still cover geometry reserves
  a left gutter instead (panel_datum_gutter, Phase 4 successor: the geometry
  shifts right, labels fall back to the left clip edge when the right-aligned
  candidate cannot fit, typed sheet view scale if no gutter fits). No mask
  or knockout rectangle is drawn. A level label
  wider than the gutter budget fails typed `Unsupported` (`datum label gutter
  width`) with no output file, and the view fit refuses a non-positive scale
  (`non-positive view fit scale`) so mirrored or degenerate geometry is never
  emitted.
- **CLI and SDK.** `scarpa schedule BUILDING.json OUTPUT.(txt|svg)
  spaces|openings|takeoff` and `scarpa sheet BUILDING.json OUTPUT.svg
  SHEET_ID TITLE PANEL...` (PANEL = `VIEW[@<scale_denominator>]` or
  `schedule:spaces|openings|takeoff`; usage errors exit 2, typed failures
  exit 1 with no output file). The SDK adds read-only queries `SpaceReport`,
  `SpaceSchedule`, `OpeningSchedule`, `TakeoffSchedule` and `Sheet`; sheets,
  schedules and space reports are query results, never persisted model state
  and never part of `design_hash`.
- **Still out of contract:** emergent room detection, auto-derived zones,
  surveyed-fact accounting (`FACTS` stays 0), non-rectangular elevation
  takeoff, other elevation directions, dimension/annotation authoring beyond
  declared datum lines, paper-size selection, PDF export, and every solver
  or exchange capability listed in section 8.

## 11. Phase 6 families: declared types and instances (schema v6)

Phase 6 adds authored parametric families over the same design-first
contract — no new kernel and no new evaluation path. The full contract is in
[docs/phase6-families.md](phase6-families.md); in short:

- **Schema version 6.** `Building` gains optional `types: Vec<ElementType>`
  (wall, column, slab, opening, room records of named bounded micrometre
  parameters) and `instances: Vec<FamilyInstance>` (`type_id`, `level_id`,
  origin + yaw `frame`, opening `host_id`, nullable `overrides`), both omitted
  from JSON when empty. `migrate_v5_to_v6` is explicit and adds nothing; the
  chain is v1 → current and v2/v3/v4/v5 → … → v6. Every pre-v6 design digest
  and render is unchanged.
- **Resolution reuses the existing store.** `scarpa.families.resolve`
  materialises each instance into ordinary typed entries (geometry
  `Component`, `MaterialStack`, `Assembly`, `Opening` + host cut + infill
  pane, declared `Space`) marked `Entity.family_instance_id`; the entity id is
  the instance id. `Building.validate` recomputes the derived tables and fails
  typed when they are stale. A `Building` value in memory is always resolved;
  `Building.to_json` writes the declared projection (authored entities plus
  types and instances) and `from_json` resolves after decoding.
- **No formulas.** A type parameter is a declared value: there are no
  expressions, no constraints, no nested families and no expression-driven
  parameters in v6. A wall/column/slab stack sums to its thickness; openings
  host only on earlier wall-family instances with identity (0) or half-turn
  (180°) placement (quarter-turn and oblique hosts fail typed `Unsupported`
  "opening on rotated host"); room footprints are identity/quarter-turn
  placements. Unsupported combinations fail typed
  `Unsupported`; unknown references fail `UnknownId`; invalid values fail
  `InvalidModel`.
- **Queries and edits.** `type_schedule` (type → instances → closed-form
  total area/volume with a stated per-kind basis) and `instances_by_type` /
  `instance_list` are core functions, SDK queries (`TypeSchedule`,
  `InstancesByType`) and CLI schedule kinds (`types`, `instances`).
  `scarpa.families.set_type_parameter` (SDK `edit-type` v1, CLI
  `scarpa edit-type`) edits one type parameter and re-resolves every instance
  deterministically; a direct assembly edit of an instance-derived element
  fails typed `Unsupported`.
- **Still out of contract:** formulas/expressions, constraints, nested
  families, type inheritance, direct editing of instance-derived elements,
  and every capability listed in section 8.

## 12. Phase 7 assemblies and materials depth (schema v6, additive)

Phase 7 deepens materials and assemblies over the same design-first contract
— no new kernel, no new evaluation path and no schema bump. The full contract
is in [docs/phase7-assemblies.md](phase7-assemblies.md); in short:

- **Declared material properties.** `Material.density_kg_m3: Option<f64>`
  (finite, 1..30000 kg/m³, typed `InvalidModel` otherwise; omitted from JSON
  when absent, so every pre-Phase-7 digest and artifact is unchanged) and
  free-text `Material.classification: Option<str>` (never validated, never a
  compliance claim). `MaterialProperty.Density` gives a `.Density`
  `PropertyMetadata` row with units `kg/m3` (mirrors Conductivity); a
  distributed density field is refused typed `Unsupported`.
- **Mass.** `ElementReport.mass_kg: Option<f64>` = net element volume ×
  Σ(layer thickness / stack thickness × declared density) over a uniform
  constant stack; `None` when any layer's material declares no density or the
  stack is non-uniform. Never guessed; the `report` line prints only when
  `Some` and the `takeoff` schedule is unchanged.
- **Materials schedule.** New kind `materials` (text + SVG, `schedule:materials`
  sheet panel): per declared material `id | conductivity | density | total
  volume | mass | cost | embodied carbon`, totals line, `not claimed` for
  every missing declared value and never a silently summed total; total
  volume = Σ element net volumes of uniform constant stacks + opening infill
  panes, rooms excluded, and equals Σ rows.
- **Coupled layer edits.** `scarpa.assemblies.set_layer_thickness` /
  `set_layer_material` (SDK `edit-layer` v1, CLI `scarpa edit-layer`) are
  pure validated candidate buildings: type targets (wall/column/slab types)
  set thickness := Σ layers and re-resolve every instance; element targets
  (authored `EnvelopeCoupled` Boundary, datum NegativeY, growth Inward,
  identity local frame, uniform stack, declared through-depth prism opening
  cuts) move the outer prism and every declared opening cut by the stack
  delta on the inward side with the datum face fixed. FixedEnvelope/projected
  stacks, profile/curved elements, rotated frames, non-tiling stacks,
  instance-derived elements and opening/room types fail typed `Unsupported {
  feature: "layer edit" }`; out-of-range indexes, nonpositive thickness, an
  ambiguous target and a tampered stack ≠ depth fail `InvalidModel`;
  undeclared materials fail `UnknownId { kind: "material" }`.
- **Still out of contract:** formulas linking thickness to layers (thickness
  is Σ layers), auto-resizing declared rooms, moisture/coatings/hardware in
  mass, curtain-wall units, composite mechanics, variable-thickness layers,
  `set_material_property`, gated cost/carbon, and every capability listed in
  section 8.


## 13. The persisted model file — SCMB v1 (schema v6, digests unchanged)

The authored model file is **SCMB v1** (Scarpa Compact Model Binary, extension
`.scarpa`): a flat, typed, Scarpa-owned binary envelope with one canonical
byte form. [docs/scmb-format.md](scmb-format.md) is the byte-level
specification; its §4a is the generated payload record schema (every struct's
ordered fields and enum variants) emitted by `scripts/scmb_codegen.py` from
the same declared records as the codec. What this section fixes as contract:

- **Header and layout.** A 32-byte little-endian header (`SCMB` magic,
  `format_version 1`, `schema_version 6`, `flags 0`, `header_size 32`,
  `payload_length`, a CRC-32C over the payload, `section_count 20`,
  `file_length`), a 20 × 12-byte section table (ids 1..20 ascending,
  contiguous absolute offsets, ending exactly at `file_length`), section 1 the
  one deduplicated UTF-8 string table (count u32, n+1 u32 offsets, blob;
  index 0 = `""`; first-use order), and one section per declared `Building`
  field in declared order. Values are written with no keys and no field tags:
  minimal LEB128 varints (zigzag for signed µm), finite IEEE-754 f64
  little-endian only (`−0.0` written as `+0.0`, refused on read), a one-byte
  presence tag for every `Option`, a one-byte variant tag for every enum
  (unknown tags refused), and `Store.index` is derived — rebuilt on decode,
  never written.
- **Strictness.** Canonical ordering: the same `Building` encodes to the same
  bytes and `encode(decode(x)) == x` is enforced on read. Trailing bytes, a
  CRC mismatch, non-minimal varints, out-of-range indices, unknown tags,
  non-monotone string offsets, an unsorted/overlapping section table, a
  declared length beyond the file, an absurd count and a file above the
  256 MiB maximum are typed refusals that never return a partial or defaulted
  model; every error names the section and the absolute byte offset. Bad
  magic is the typed `not a Scarpa model file`; `format_version > 1`,
  `schema_version > 6`, unknown flags and unknown section ids are typed
  `Unsupported`; **SCMB v1 begins at schema 6** — older models arrive as
  legacy JSON and migrate to it through the JSON reader; the decoder's
  binary `schema_version` 2..5 branch is a relabel test of the same v6
  payload (it runs the same typed migration functions, never through JSON).
- **JSON stays as legacy import and debug export only.** `*.scarpa.json`
  trees and fields keep loading through `Building.from_json` with the v1…v6
  migration chain, and `scarpa export-json FILE OUT.json` writes a pretty JSON
  debug export that re-reads to the same design digest. Every command that
  authors or saves a model (`example`, `load … SAVED`, `import-ifc`,
  `edit-layer`, `edit-type`, `run`/`replay` saved models) writes binary only
  through the self-checked encoder (`encode_checked`: validate → encode →
  decode again → compare the design digest and model) and an atomic
  sibling-temp + rename write. The `run`/`replay` journals and the viewer
  manifest/layout/picks files remain JSON audit/interchange artefacts.
- **Invariance.** The design hash is blake3 over the typed model, never the
  file bytes: all 13 design digests (`6b222819a37c` wall through
  `c70e51e7cc26` edited detail) are unchanged from binary-loaded models, and
  the evaluated geometry, quantities, schedules, journals and rendered bytes
  are identical to the JSON-loaded models. `Building.to_scmb` /
  `Building.from_scmb` / `Building.from_bytes` (leading-byte sniffing) live in
  `src/model.blood`; `src/scmb.blood` and the generated `src/scmb_types.blood`
  implement the format. 20 committed `.scarpa` binaries mirror the authored
  fixtures, with the SHA-256 of every binary and its design digest pinned in
  `tests/scmb_tests.blood`.
- **Honest limits.** No compression in v1 (the reserved flags bit is refused
  when set), no unknown forward-compatible sections, no binary schema 1 (the
  legacy v1 shape is JSON-only), no random access, and the measured size
  table including the two fixtures that sit below the ≥ 3× floor
  (`insulated-wall` against its pre-migration v1 JSON, and the near-empty
  `long-names-empty` stress fixture) is in
  [docs/scmb-format.md](scmb-format.md) §10.
