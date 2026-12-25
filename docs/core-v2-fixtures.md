# Scarpa core v2 fixtures and acceptance contract

**Status:** benchmark contract, independent of the core implementation. Executable
fixtures under `tests/core-v2-fixtures/` are written against the validated
`scarpa-core-v2` public checkpoint; until that checkpoint is merged, this file and
the pure-data fixtures under `examples/core-v2-fixtures/` are the deliverable.
No core source, schema writer, existing test, existing example or existing docs are
modified by this work.

This fixture suite exercises the **public contract** of core v2. It is deliberately
not another set of schema writers and not a physics solver. It checks that the
implementation preserves the meaning of the contract and rejects invalid inputs
explicitly, quickly and without fabricating topology or physics.

## Non-claims

- **These are acceptance targets, not measured results and not product/code
  certification.** Every number below is derived independently in closed form
  from the fixture inputs before running the implementation. The implementation
  is the function under test; its output is never used to define an oracle.
- **Only static one-dimensional serial-resistance quantities are evaluated**:
  projected gross/opaque/opening areas, layer volumes, layered R, U, area-weighted
  U, cost, embodied-carbon factors, and the declared steady heat flow. These are
  not thermal bridges (no psi/chi), not moisture, not air infiltration, not
  annual or monthly energy and not a code-compliance result.
- **Prismatic/rectangular backend is not a curved BREP.** The analytic spherical
  patch exists only as a source/data spec with analytic sample targets; the
  unsupported evaluation must report an explicit capability error and must not
  return a box or a bounding-prism approximation.
- **Scenarios are data, not physics results.** A cold design case, a solar
  noon case, a hot-arid declared time axis, and a wind/snow design case test
  labels, units, provenance, time axes, validation and separation from the design
  hash. They do not claim transient conduction, annual energy, solar/glazing
  optics, airflow, thermal bridges or structural analysis were executed.
- **Multiscale instancing is bounded.** The high-rise fixture stores a prototype
  plus placement field and samples selected stable addresses by view; it never
  eagerly expands all instances into entities. A pattern spec on the spherical
  shell is declarative data only, never an evaluated curved BREP binding.
- **No random library was invented** while waiting for the public property
  testing API. Deterministic bounded case enumeration is used.

## Independent oracle derivation

All arithmetic below is closed-form from the fixture inputs. Tolerances in tests
compare implementation output to these targets; they are not tuned to output.

Common units: integer micrometres (`_um`, 1 m = 1,000,000 um), micrometres for
thickness, m2 for areas, m3 for volumes, W/(m.K) for conductivity, W/(m2.K) for
U, m2.K/W for R, Pa for pressure, millicelsius for temperatures, millidegrees
for azimuth.

The 1D transmission oracle is

```
R = Rsi + sum(thickness_m / conductivity_W_mK) + Rse
U = 1 / R
UA = opaque_area * U_opaque + opening_area * U_opening
U_area_weighted = UA / gross_area
```

For a nonuniform stack sampled at `patch_u x patch_v`, each patch `i` with area
`A_i`, midpoint surface coordinates `(u_i, v_i)` in normalized 0..1, and samples
`thickness_um(i)`, `conductivity(i)`:

```
R_i = Rsi + Rse + sum_layers(thickness_um(i) / 1e6 / conductivity(i))
UA = sum_i A_i / R_i
R_effective = total_opaque_area / UA
U_area_weighted = UA / total_opaque_area
```

The sign of steady heat flow follows the core contract published in the
checkpoint's API summary; this document records the magnitude target and the
test asserts the documented sign rather than assuming one.

## Fixture inventory

### 1. `legacy-wall.v1.json` — v1 migration without fabricated topology

Schema v1, building `scarpa-fixture-legacy-wall`, one space, one `wall-north`
boundary and one opening.

Inputs:

| Item | Value |
|---|---|
| wall profile rectangle | x 0..4.0 m, y 0..0.315 m |
| extrusion / host height | 2.8 m |
| layers (outer to inner) | brick 0.120 m @ 0.77 W/(m.K); wool 0.180 m @ 0.035; gypsum 0.015 m @ 0.25 |
| wall Rsi / Rse | 0.13 / 0.04 m2.K/W |
| opening `window-north-01` | width 1.2 m, height 1.3 m, sill 0.9 m |
| opening layer | clear glass 0.024 m @ 0.96 W/(m.K) |
| cost factors (per m2) | brick 18.0, wool 9.5, gypsum 6.0, glass 42.0 (example units) |
| carbon factors (kg CO2e/m2) | brick 4.8, wool 1.5, gypsum 2.7, glass 8.5 |
| outdoor / ground | -5 C / 6 C (declared cold design inputs) |
| legacy indoor (migration) | 21 C |

Independent targets:

| Target | Value |
|---|---|
| gross area | 4.0 x 2.8 = **11.2 m2** |
| opening area | 1.2 x 1.3 = **1.56 m2** |
| opaque area | 11.2 - 1.56 = **9.64 m2** |
| opaque R | 0.13 + 0.04 + 0.12/0.77 + 0.18/0.035 + 0.015/0.25 = **5.528701298701298 m2.K/W** |
| opaque U | **0.1808743041037326 W/(m2.K)** |
| glass R | 0.13 + 0.04 + 0.024/0.96 = **0.195 m2.K/W** |
| glass U | **5.128205128205128 W/(m2.K)** |
| UA (opaque + opening) | **9.743628291559983 W/K** |
| area-weighted U | **0.8699668117464271 W/(m2.K)** |
| brick volume | 9.64 x 0.120 = **1.1568 m3** |
| wool volume | 9.64 x 0.180 = **1.7352 m3** |
| gypsum volume | 9.64 x 0.015 = **0.1446 m3** |
| glass volume | 1.56 x 0.024 = **0.03744 m3** |
| total cost | 9.64 x (18+9.5+6) + 1.56 x 42 = **388.46** |
| total embodied carbon | 9.64 x (4.8+1.5+2.7) + 1.56 x 8.5 = **100.02 kg CO2e** |
| steady heat flow magnitude at 21 - (-5) = 26 K | 9.743628291559983 x 26 = **253.33433558055955 W** |

Migration assertions:

- `Building.from_json` produces `schema_version == 2` and the same IDs. The
  wall becomes one geometry component, one assembly and one material stack. The
  `window-north-01` opening becomes a declared opening component plus one
  material stack; it gets **no independent geometry component** (matching
  section 2 above). The space is one `DeclaredBoundaries` space. Inferred order
  exists only where v1 explicitly encoded it (layer order). **No Port, Relation,
  Adjacent/Attached/Hosts/FlowsTo edge, and no InstanceField is fabricated:**
  their lengths are 0 after migration.
- The migrated geometry is the explicit v1 rectangle/extrusion; datum is the
  legacy `NegativeY` vertical face, growth `Inward`, `EnvelopeCoupled`; frame is
  the local right-handed Z-up frame. No other world frame or curved recipe is
  invented.
- Material properties receive explicit versioned `Conductivity` (unit `W/(m.K)`),
  `Cost` and `EmbodiedCarbon` metadata with `legacy-v1-migration` provenance and
  revision `1`; uncertainty is 0.0 because no confidence is added. Scenario
  `legacy-steady` is `Steady`, instant time, with explicit legacy provenance,
  conditions from the v1 environment and the migration indoor value.
- `quantity_report` matches the targets above. Native JSON encode -> decode
  -> encode is byte-identical, and the migrated model equals a second decode.
- Migration control: v1 with `host_edge != 0` is a **valid v0-baseline input**
  (the v0 host-edge rule would select the remaining edge, giving
  0.315 x 2.8 = 0.882 m2 for this fixture), but the **current v2 conversion
  deliberately rejects it as `Unsupported`** rather than guessing a named host
  reference face. It is therefore an unsupported-migration fixture, not an
  invalid v1/v0 input. See `unsupported/v1-host-edge.v1.json`.
- Negative controls: a non-corner profile is rejected without replacing it by
  a bounding rectangle; schema version 99 is rejected.

### 2. `layered-wall.v2.json` — v2 components, opening preservation, reference layer policy

Schema v2 building `scarpa-fixture-layered-wall` with two boundaries:

**`wall-south`** (vertical wall, opening, variable-quantities baseline):

- geometry: rectangular extrusion x 0..4.0 m, y 0..0.300 m, z 0..2.8 m; frame
  local Z-up, azimuth counterclockwise from local X; datum `NegativeY`; growth
  `Inward`; build-up `EnvelopeCoupled`.
- assembly substrate `wall-south`, dense layer order: `Substrate` brick 0.120 m,
  `Bonded` wool 0.165 m, `Bonded` gypsum 0.015 m. Total layer thickness 0.300 m
  equals the substrate envelope depth; the reference face is at y = 0 and the
  inward growing stack consumes the 0.300 m depth.
- materials: brick 0.77 W/(m.K), cost 22.0, carbon 6.0; wool 0.035, cost 15.0,
  carbon 3.5; gypsum 0.25, cost 9.0, carbon 2.8; clear glass 0.96, cost 60.0,
  carbon 10.0 (example cost units and kg CO2e/m2). Every material has versioned
  conductivity/cost/carbon property metadata with nonempty provenance.
- thermal Rsi 0.13, Rse 0.04; optics all finite in 0..1
  (visible 0.0, solar 0.0, visible reflectance 0.55, roughness 0.85).
- opening `window-south-01`: vertical host `wall-south`, min_u 1.4 m, min_v 0.9 m,
  width 1.2 m, height 1.3 m (fits within u 0..4.0, v 0..2.8), stack clear glass
  0.024 m (on opening materials only; 1 layer, patch 1x1). Opening geometry is
  represented by the declared opening component and subtracted once from both
  opaque quantities and material quantities; it is never double-counted as a wall
  layer or as an extra CSG solid.

Independent targets for `wall-south` (opaque area 9.64 m2, opening 1.56 m2,
gross 11.2 m2):

| Target | Value |
|---|---|
| opaque R | 0.13 + 0.04 + 0.12/0.77 + 0.165/0.035 + 0.015/0.25 = **5.10012987012987 m2.K/W** |
| opaque U | **0.1960734384151155 W/(m2.K)** |
| glass R | **0.195 m2.K/W** (glass U **5.128205128205128**) |
| UA | 9.64 x 0.1960734384151155 + 1.56 x 5.128205128205128 = **9.890147946321713 W/K** |
| area-weighted U | **0.8830489237787245 W/(m2.K)** |
| brick volume | 9.64 x 0.120 = **1.1568 m3** |
| wool volume | 9.64 x 0.165 = **1.5906 m3** |
| gypsum volume | 9.64 x 0.015 = **0.1446 m3** |
| glass volume | 1.56 x 0.024 = **0.03744 m3** |
| total cost | 9.64 x (22+15+9) + 1.56 x 60 = **537.04** |
| total embodied carbon | 9.64 x (6+3.5+2.8) + 1.56 x 10 = **134.172 kg CO2e** |
| steady heat flow at 26 K | **257.14384660436457 W** (sign per contract) |

**`wall-field`** (normalized UV, striped material and property distribution):

- geometry: x 0..6.0 m, y 0..0.300 m, z 0..3.0 m, vertical, datum `NegativeY`;
  no opening; gross = opaque = **18.0 m2**.
- assembly policy `FixedEnvelope` (an explicitly authored surface/layer recipe
  is projected for quantities; no coupled envelope-thickness claim is made for a
  nonuniform field). The substrate envelope is 0.300 m; layer 1 varies around a
  0.140 m mean and the total at a patch is not asserted to equal the substrate
  thickness for a `FixedEnvelope` policy.
- stack `patch_u = 4`, `patch_v = 1`, giving four equal 4.5 m2 patches with
  normalized midpoint coordinates u = 0.125, 0.375, 0.625, 0.875 and v = 0.5:
  - layer 0 brick 0.100 m constant;
  - layer 1 base wool 0.140 m, thickness expression
    `sinusoid(base=140000, amplitude=30000, period=0.5)`:
    t(u) = 140000 + 30000 sin(2*pi*u/0.5); at the four patch midpoints the
    sine is +1, -1, +1, -1, so thickness = **170000, 110000, 170000, 110000 um**
    (mean 140000 um); material distribution `Striped{first="brick",
    second="wool", frequency_u=2.0}`: `fract(u*2)` at the midpoints is
    0.25, 0.75, 0.25, 0.75, so material = **brick, wool, brick, wool**; cost
    property distribution `constant(19.0)` overrides material cost per m2 for
    this layer;
  - layer 2 gypsum 0.060 m constant.
- thermal Rsi 0.13, Rse 0.04; `Energy` kernel is not registered for `wall-field`,
  so `quantity_report(wall-field).energy` must be `.None` even though thermal
  resistances are present (per-kernel optional result; no default energy claim).

Independent per-patch targets:

| Patch | u | material | thickness um | R_i m2.K/W | U_i W/(m2.K) |
|---|---|---|---|---|---|
| 0 | 0.125 | brick | 170000 | 0.7606493506493507 | 1.314666211371009 |
| 1 | 0.375 | wool | 110000 | 3.6827272727272726 | 0.2715378918785485 |
| 2 | 0.625 | brick | 170000 | 0.7606493506493507 | 1.314666211371009 |
| 3 | 0.875 | wool | 110000 | 3.6827272727272726 | 0.2715378918785485 |

Aggregate targets:

- `UA = 4.5 x (U0+U1+U2+U3) = 14.275836929246017 W/K`
- `opaque U = area-weighted U = 14.275836929246017 / 18.0 = 0.7931020516247788 W/(m2.K)`
- effective R = 18.0 / UA = **1.260871785606105 m2.K/W**
- layer 0 brick: area 18.0 m2, mean 100000 um, volume **1.8 m3**, cost 18 x 22 = **396.0**, carbon 18 x 6 = **108.0**
- layer 1 brick (patches 0,2): area 9.0 m2, mean 170000 um, volume 9 x 0.170 = **1.53 m3**, cost 9 x 19 = **171.0**, carbon 9 x 6 = **54.0**
- layer 1 wool (patches 1,3): area 9.0 m2, mean 110000 um, volume 9 x 0.110 = **0.99 m3**, cost 9 x 19 = **171.0**, carbon 9 x 3.5 = **31.5**
- layer 2 gypsum: area 18.0 m2, mean 60000 um, volume **1.08 m3**, cost 18 x 9 = **162.0**, carbon 18 x 2.8 = **50.4**
- total cost **900.0**; total embodied carbon **243.9 kg CO2e**
- patch material grouping/order follows first occurrence in declared patch order
  (layer 1 brick before layer 1 wool); no hash iteration order may leak into
  quantities or JSON bytes.

`wall-field` also serves as the negative/valid boundary for variable fields:
invalid fixtures include a thickness expression that becomes non-positive at a
midpoint (must fail evaluation with `InvalidModel`, not clamp), a scalar input
that refers forward or divides by a zero constant, and a conductivity property
distribution that becomes non-positive (must reject).

### 3. `nordic-envelope.v2.json` — cold Nordic envelope, solar facade and hot-arid scenario data

One representative cold Nordic building envelope, reused unchanged by several
scenarios (the design hash excludes scenarios and solver state):

- `facade-south`: vertical wall 6.0 m x 3.0 m, envelope depth 0.335 m; layers
  brick 0.120 m, wool 0.200 m, gypsum 0.015 m (`EnvelopeCoupled`, substrate
  thickness equals stack total 0.335 m); opening `window-south-01` width 2.0 m,
  height 1.8 m, sill 0.8 m (u 0..2.0, v 0.8..2.6 inside 3.0 m wall), area 3.6 m2.
- opening stack, explicitly a **homogeneous 1D conduction approximation** of a
  triple-pane unit: pane 0.004 m @ 1.0 W/(m.K), air-gap 0.016 m @ 0.025,
  pane 0.004, air-gap 0.016, pane 0.004 (5 layers; total 0.044 m). It is not
  EN 673 glazing, gas convection, solar optics or angular/spectral glass.
- materials with conductivity/example-cost/carbon metadata and provenance:
  brick 0.77 (cost 22, carbon 6), wool 0.035 (15, 3.5), gypsum 0.25 (9, 2.8),
  pane 1.0 (60, 10), air-gap 0.025 (1, 0.1).
- thermal Rsi 0.13, Rse 0.04; optics valid 0..1; site declared
  (e.g. 60.00 N, 10.75 E, north azimuth convention ClockwiseFromNorth with
  north_azimuth 0 for north).
- facade orientation port `facade-south:exterior` with `NegativeY` reference
  face, outward normal (0,-1000,0), frame yaw 180000 millidegrees (south-facing
  when azimuth is clockwise from north), owner `facade-south`. This is an
  explicit authored port, not an inferred load path.

Independent 1D targets (gross 18.0, opening 3.6, opaque 14.4 m2):

| Target | Value |
|---|---|
| wrapping wall R | 0.13 + 0.04 + 0.12/0.77 + 0.20/0.035 + 0.015/0.25 = **6.10012987012987 m2.K/W** |
| wrapping wall U | **0.16393093610951437 W/(m2.K)** |
| triple-pane stack R | 0.13 + 0.04 + 3 x 0.004/1.0 + 2 x 0.016/0.025 = **1.462 m2.K/W** |
| triple-pane stack U | **0.6839945280437757 W/(m2.K)** |
| combined UA | **4.8229857809346 W/K** |
| area-weighted U | **0.26794365449636665 W/(m2.K)** |
| wall layer volumes (opaque 14.4) | brick **1.728**, wool **2.88**, gypsum **0.216 m3** |
| opening layer volumes (opening 3.6) | each pane **0.0144 m3** (3 pane entries), each air gap **0.0576 m3** (2 gap entries) |
| total cost | **1317.6** |
| total embodied carbon | **285.84000000000003 kg CO2e** |
| winter design heat flow magnitude at (21 - (-15)) = 36 K | **173.6274881136456 W** (sign per contract) |

Scenarios (all carry `schema_version`, SI units, explicit analysis kind, time,
conditions with `InputProvenance`, and an analysis graph with explicit kernel
dependencies, versions and numeric tolerances):

1. `nordic-winter-design`: kind `DesignLoadCase`, instant UTC epoch
   1704067200 (2024-01-01T00:00:00Z), condition `winter-design` with indoor
   21000 millic, outdoor -15000, ground 5000, RH 850000 ppm, DNI/DHI 0,
   incoming longwave 220 W/m2, wind pressure 1200 Pa, wind direction 270000,
   rain 0, snow load 2500 Pa, wetness/dust/occupancy 0; provenance
   `source="synthetic benchmark fixture (not measured weather)"`,
   `revision="fixture-1"`, explicit applicability text, uncertainty 0.0.
2. `solar-noon-facade`: kind `DesignLoadCase`, instant UTC epoch 1718971200
   (2024-06-21T12:00:00Z), condition with outdoor 18000, indoor 21000, ground
   12000, DNI 800, DHI 120, longwave 310, wind pressure 0, wind direction 180000,
   occupancy gain 0; provenance same form. Inputs are declared facade solar
   data; the static 1D kernel does **not** compute solar gain, daylight, glare or
   cooling, and tests assert neither.
3. `hot-arid-time-axis`: explicit hot-arid time axis over 72 hours using the
   Scenario API's discrete time when supported: start 2024-07-01T00:00:00Z
   (1719792000), duration 259200 s, step 3600 s (integer seconds, never
   floating accumulation), timezone `Africa/Cairo`, nonempty explicit DST rule
   string. Named conditions `hot-arid-day` (outdoor 48000, indoor 24000, ground
   30000, DNI 950, DHI 120, RH 120000 ppm, wind pressure 0, longwave 340, dust
   extinction 0.35) and `hot-arid-night` (outdoor 24000, indoor 24000, ground
   30000, DNI 0, DHI 0, RH 250000, longwave 320, dust 0.35). If the checkpoint
   exposes a per-tick series type, the same 72 hourly samples are encoded with
   the 48 C/24 C day/night cycle; otherwise this is only a declared time axis
   plus named boundary states and the suite asserts metadata, not transient
   temperatures or energy. Analysis kind is declared (`Transient` only as a
   declaration of intent; no transient kernel is claimed to run). Dust is an
   explicit boundary state, never a different wall/material.
4. `tower-wind-design` (also used by the high-rise topology case below): kind
   `DesignLoadCase`, instant UTC epoch 1704067200, wind pressure 2400 Pa at a
   declared 100-year design case, wind direction 270000, snow load 1000 Pa,
   indoor 21000, outdoor -10000. No structural solver is claimed.

Testing scenario separation and provenance:

- Each scenario validates; decoded -> encoded -> decoded is equal and bytes are
  stable. Missing/invalid scenario fields (zero step, empty timezone/DST rule,
  humidity > 1000000 ppm, negative wind/rain/snow/irradiance, wetness/dust
  outside 0..1, non-finite, duplicate condition/scenario IDs, dependency on a
  later/absent analysis node, invalid tolerance units) are rejected explicitly.
- `design_hash` depends on design ingredients/provenance (id, name, materials
  with property metadata and provenance, entity/component store, site, budget)
  and **not** on scenarios or solver runs. Replacing the scenario list or adding a
  valid solver run changes the scenario hash/canonical scenario bytes but leaves
  the design hash exactly equal. A checkpoint that adds a paired design hash
  helper is tested against the same invariant.
- A `SolverRun` with complete state and `Resumable` status validates and
  round-trips; `Resumable` with `complete_checkpoint = false` and state kind/
  scenario-id mismatch are rejected. State values carry units and finite numbers.
- Provenance results (when the checkpoint exposes a result type): analysis kind,
  model hash, scenario hash, solver version, discretization, numeric tolerance
  with units, assumptions and warnings all present; a steady result's warnings
  explicitly exclude annual energy, transient, moisture, airflow, thermal
  bridges and structural claims.

### 4. High-rise topology, typed connections, instancing and static wind load

Constructed from public typed API in the separate test module and round-tripped
through native JSON. It is a tiny representative topology, not a 50-storey
building database and not an eager expansion:

- prototype owners: `foundation-pad` (plan, datum `PositiveZ`, slab 30 m x 30 m x
  0.5 m with an `EnvelopeCoupled` enclosure stack whose total is 500000 um),
  `slab-01` (typical floor slab), `facade-panel-01` (vertical faceted panel, 6.0
  m wide x 3.2 m high x 0.3 m deep, layered brick/wool/gypsum total 0.300 m,
  substrate datum `NegativeY`, inward growth). All are explicit entities with
  geometry, material stacks, assemblies; no load path is inferred from CSG.
- typed ports with `ReferenceFace`, `Position`, `Normal`, `Frame`:
  - `foundation-pad:top` at (15.0, 15.0, 0.0) m, `PositiveZ`, normal (0,0,1000),
    frame local Z-up; owner `foundation-pad`.
  - `slab-01:bottom` at the same position, `NegativeZ`, normal (0,0,-1000);
    owner `slab-01`.
  - `slab-01:top` at (15.0, 15.0, 3.2) m, `PositiveZ`, normal (0,0,1000).
  - `facade-panel-01:bottom` at the same position, `NegativeZ`, normal
    (0,0,-1000), frame yaw 0; owner `facade-panel-01`.
  - `facade-panel-01:anchor` at the panel side with a `Hosts`/`AttachedTo`
    relation to a distinct slab port on a separate interface pair, used to check
    opposite normals and coincident positions.
- relations: `foundation-slab-connects` (`Connects`) and
  `slab-facade-connects` (`Connects`) between the coincident opposing ports;
  plus one explicit `Hosts`/`AttachedTo` relation with distinct owners. Relation
  IDs are unique and reference existing declared ports; connect/attach relations
  require distinct owners, coincident positions and opposing outward normals.
  Relations do not authorize inferred supports or load paths beyond their typed
  declaration.
- multiscale instance field `tower-typical`: host = typical floor slab source
  recipe (30 m x 30 m footprint source), detail = 6.0 m x 3.2 m x 0.3 m facade
  panel source with local acceleration bounds (0,0,0)..(6000000,300000,3200000)
  um, grid origin (0,0,3600000) um, column step (6000000,0,0), row step
  (0,0,3200000), rows = 50, columns = 5 => **250 stable addresses**
  `tower-typical/<row>/<column>` for row 0..49, col 0..4. Only selected
  addresses are sampled: e.g. row 0 col 0 -> origin (0,0,3.6) m; row 24 col 2 ->
  (12.0, 0, 80.4) m; row 49 col 4 -> (24.0, 0, 160.4) m; addresses remain exact
  strings. The field is one component record; the entity count stays bounded
  (does not grow to 250). Out-of-range row/column (e.g. row 50, col 5) and
  zero/overflowing grids are rejected with `InvalidModel`, never silently
  clipped or expanded.
- acceleration bounds are rotated/translated by the detail frame (including a
  90-degree yaw case whose min/max are checked independently by corner
  transformation) and remain an acceleration cache, not curved-solid geometry.
- the static wind design scenario `tower-wind-design` from fixture 3 carries
  wind pressure 2400 Pa, direction 270000 and snow load 1000 Pa with provenance.
  Arithmetic acceptance note only: a 6.0 m x 3.2 m panel under uniform 2400 Pa
  would see 19.2 x 2400 = **46080 N = 46.08 kN**; this is a declared target for
  a future structural kernel, not computed structural analysis and not claimed
  as a result.
- missing-field rejection: JSON missing required fields (`owner_id`,
  `outward_normal`, `from_port`/`to_port`, or a required building/scenario field)
  must fail with `std.json.Bad`/`ModelError`, never default silently to a zero
  vector or empty connection list; a connect relation with non-coincident
  positions or non-opposing normals, a port whose normal contradicts its face, a
  dangling entity owner or missing relation endpoint are rejected.

### 5. `spherical-shell.spec.json` — illustrative trimmed analytic spherical assembly

Pure data/source spec for one illustrative trimmed analytic spherical patch
(Sydney Opera House shell rib segment inspiration) and a declarative tile
pattern. It is **not** an evaluated solid, not a CAD model and not an
implementation claim:

- source recipe node `SphericalPatch { center=(0,0,0), radius_um=20,000,000,
  longitude_min_microrad=0, longitude_max_microrad=300,000,
  latitude_min_microrad=350,000, latitude_max_microrad=600,000 }`, local
  right-handed Z-up frame, datum `NegativeY`, representation `Nominal`.
- closed-form analytic targets for λ ∈ [0, 0.300] rad, φ ∈ [0.350, 0.600] rad,
  R = 20 m:
  - outward normal n(λ,φ) = (cosφ cosλ, cosφ sinλ, sinφ), point p = R n.
  - area A = R^2 (λmax - λmin)(sin φmax - sin φmin) =
    **26.609359912750083 m2**.
  - independent sample targets (m):
    - (λ=0.15, φ=0.475): p = (17.586138459200335, 2.657884870834612,
      9.146768943579108), n = (0.8793069229600168, 0.1328942435417306,
      0.45733844717895544)
    - (λ=0.0, φ=0.35): p = (18.787454256947576, 0.0, 6.857956149109027),
      n = (0.9393727128473789, 0.0, 0.34289780745545134)
    - (λ=0.30, φ=0.60): p = (15.769464573962704, 4.8780670296614375,
      11.292849467900707), n = (0.7884732286981352, 0.24390335148307188,
      0.5646424733950354)
  - pattern is declarative only: illustrative nominal grid 25 rows x 40
    columns = 1000 tiles, nominal tile 0.12 m x 0.22 m (0.0264 m2), nominal
    coverage area 26.4 m2 and coverage ratio 26.4 / 26.609359912750083 =
    **0.9921320951185388**. This ratio is arithmetic only; no tile placement on
    a curved surface is evaluated, and no planar instance grid is asserted to
    bind to the sphere. Post-tensioned ribs and ceramic interfaces remain
    reserved contracts; no averaged ceramic/concrete material is claimed.
- executable checks once the checkpoint exposes the source types: the spec
  decodes (standalone or as a SourceRecipe), `validate_metadata` accepts it,
  spherical samples match the closed-form targets within a declared tolerance,
  any source evaluation attempt returns an explicit `.Unsupported` capability
  error (never a box/prism approximation or fabricated mesh), and the invalid
  negative-radius / unordered-trim variants are rejected.

### 6. `invalid/*.json` — deliberate rejection fixtures

Separate **unsupported-migration** fixture (not an invalid input):
`unsupported/v1-host-edge.v1.json` has v1 `host_edge = 1`. The v0 baseline
accepts this input and derives 0.882 m2 from the remaining configured profile
edge (0.315 m x 2.8 m); the current v2 migration explicitly rejects it with
`Unsupported` because it will not guess a named reference face. Assertions must
scope that rejection to the v2 conversion path, never claim the v1/v0 input is
itself invalid or malformed.

Every negative fixture must return a typed error (`std.json.Bad` or
`ModelError.InvalidModel/UnknownId/Unsupported`) within normal bounded time; none
may crash, panic, time out, silently drop a field, or fabricate a repaired model.
The executable test determines the exact error variant from the published API
where needed; the fixture intent is fixed here:

| Fixture | Deliberate defect | Required behavior |
|---|---|---|
| `invalid/v1-nonrect-profile.json` | v1 4-point non-corner trapezoid profile | reject; no bounding-rectangle fabrication |
| `invalid/schema-v99.json` | building `schema_version = 99` | reject unsupported version before decoding |
| `invalid/empty-stack.v2.json` | material stack with no layers | reject `InvalidModel` |
| `invalid/negative-resistance.v2.json` | thermal interior R = -0.01 | reject `InvalidModel` |
| `invalid/negative-thickness-field.v2.json` | variable layer thickness constant -1 or negative at midpoint | reject at validate/evaluate, no clamping |
| `invalid/bad-expression.v2.json` | scalar node references forward / divides by constant zero | reject scalar program |
| `invalid/opening-overlap.v2.json` | two openings on one host with overlapping rectangles | reject overlap |
| `invalid/opening-host-overflow.v2.json` | opening extends beyond vertical host | reject; full coverage required, no clipping |
| `invalid/opening-repeated-id.v2.json` | duplicate opening entity/component ID | reject duplicates |
| `invalid/unknown-material.v2.json` | stack references missing material | reject `UnknownId` |
| `invalid/assembly-unordered.v2.json` | layer indices non-dense / substrate not first / second substrate | reject assembly order |
| `invalid/unknown-kernel-prereq.v2.json` | kernel registered without its typed component (e.g. `.Energy` with no thermal or `.Custom` pretending to supply load-bearing physics) | reject `InvalidModel`/`UnknownId`, annotations never satisfy prerequisites |
| `invalid/optics-out-of-range.v2.json` | optical transmittance 1.2 | reject |
| `invalid/large-json-fields-missing.json` | valid structure missing required field (`owner_id` / `outward_normal` / `windspeed` etc.) | decode fails, never defaults silently |
| `invalid/port-normal-mismatch.v2.json` | port normal contradicts reference face | reject |
| `invalid/relation-not-coincident.v2.json` | `Connects` ports at different positions | reject |
| `invalid/relation-same-normal.v2.json` | `Connects` ports have same rather than opposing normals | reject |
| `invalid/scenario-bad-time.v2.json` | discrete duration/step ≤ 0 or empty timezone/DST rule | reject |
| `invalid/scenario-bad-sample.v2.json` | RH > 1000000 ppm, negative wind pressure, wetness > 1 | reject |
| `invalid/resumable-incomplete.v2.json` | `Resumable` run with `complete_checkpoint = false` | reject |
| `invalid/agent-outside-envelope.v2.json` | agent position 4.0 m outside every evaluated solid | reject |
| `invalid/duplicate-entity-id.v2.json` | repeated entity ID | reject |
| `invalid/spherical-negative-radius.spec.json` | spherical patch radius ≤ 0 | reject without samples |

Fixtures in the scratch-plan that depend on exact v2 JSON field spelling are
materialized after the validated checkpoint's public API summary, then verified
by decoding; the pure v1 and data-spec negative fixtures are already authored
independently of the core code.

### 7. Deterministic bounded generated checks

No PRNG library is invented. In-test closed-form enumeration covers:

- wall scale sweep: width/height/insulation thickness scaling over a bounded
  integer-derived set (e.g. 6 scales) checks gross/opaque area, R, U, volume,
  cost and carbon against formulas recomputed in the test from scale factors.
- CSG volume conservation sweep over a fixed set of offsets: union of two
  overlapping boxes = sum − intersection, subtraction = left − overlap,
  intersection volume, and Z-clipped subtraction; sum of returned disjoint prism
  volumes equals the closed-form target, pairwise prism interiors do not overlap,
  and projected surface patches create no unexpected extra area (for example a
  union of adjacent 10 m-wide boxes has vertical patch total equal to the
  union extent, not the sum of overlapping footprints). Height-cell/wave volume
  equals sum of cell areas x heights; CSG over height cells is an explicit
  capability error rather than a fake result.
- squared material field integration on a fixed small patch grid (values
  computed from expression algebra in the test, independent of implementation).
- instance address/bounds sampling at selected rows/columns; no eager expansion.

## Planned test layout and validation gates

- New files only under `tests/core-v2-fixtures/` (Blood discovers nested
  `*_tests.blood`; verified with a scratch project that a test under
  `tests/sub/probe_tests.blood` is listed by `blood test --list`).
  Files that *use* core v2 will be created only after merging the validated
  public checkpoint into this non-default feature branch.
- Shared fixture-building helpers live in a new non-test support file or a
  test-namespace helper; no existing source/test/example/doc file is touched.
- Validation to record with the exact base checkpoint SHA (honestly reporting
  exit codes, including the known pre-alpha `blood test` exit-status quirk):
  - `blood check` (whole package plus new tests)
  - `blood test` (all tests, including existing core/M2 tests, native engine)
  - `blood lint` on the new files and full project lint with zero findings
  - `blood build` native executable and CLI load/run/replay diagnostics insofar
    as the CLI exposes them; JSON round-trip and byte-stability checks
  - deliberate invalid fixtures produce typed rejections, not crashes/timeouts.
- API-status/base SHA and pass/failure results are added here after actual
  execution; no validation result is asserted before it runs.

## Reference context (not executed by this suite)

The direction comes from the user-commissioned architect/civil-engineering
review brief (core v2: hard climates and high-rise). External references such as
EnergyPlus engineering reference, WUFI EN 15026 benchmark and high-rise
deformation guidance are background for future kernel validation. **This suite
does not run EnergyPlus, WUFI, CFD, Radiance, FEA, a CAD kernel or code
compliance software**, and no result here should be cited as such.
