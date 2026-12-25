# Scarpa core v2 fixtures and acceptance contract

**Status:** executable benchmark suite merged with committed core
`71b1b86ec35800465d2c5ac97f027c705964c70c` at `7fe801e`, followed by test-only
core successor `12328bdd34ceccda69dc626e167a4a754e06e36e` merged at `ebfeb8b`
(only `tests/contract_fix_tests.blood` changed; source/package/schema untouched;
under independent review, no final merge claim). Prior sampled core gates
`eb9db9fdd9ea311562303b236deaa8cb37540193` (merged at `5d520be`),
`dc9a9aaed4e9ce1e690711ecd6bb235b4c921295` (merged at `16d8ce7`),
`78ac61102241b922a815165f869ac275c90d9be6` (merged at `778f472`) and
`dd1c4797e4ad1f7dda966345e9194b873338f0b8` (merged at `49a7083`) remain
editorial history only. Fixture commits `99d0ec0`, `a1c90fb`, `b54f77f`,
`7ec49a3`, `343d9d1`, `69f4782`, `8d77a73` and `02cf757` are preserved on this
feature branch. Executable tests live in `tests/core-v2-fixtures/*_tests.blood`
with shared helper `tests/core-v2-fixtures/support.blood`; data fixtures live
under `examples/core-v2-fixtures/`. No fixture-owned core source, schema writer
or existing test/example/existing doc is modified; the only core/doc changes
are the committed 71b merge. This is the fixture worker's own branch
(`feature/scarpa-core-v2-fixtures`), not an opened standalone PR.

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
  wall becomes one geometry component (explicit outer extrusion plus the
  synthetic cutter extrusion and `Subtract` node), one `EnvelopeCoupled`
  assembly and one material stack. `window-north-01` becomes a declared opening
  component (`LegacyOriginDefault`, `cut_node_id = 1`) plus its own explicit
  **pane geometry component** (pane width x sum-of-opening-layer-thicknesses
  pane depth at the sill v, local Z-up frame, `NegativeY` datum) and its own
  `EnvelopeCoupled` assembly and material stack. The fixture therefore has
  geometry count 2, material-stack count 2 and assembly count 2: geometry and
  assembly are distinct owned records, not one shared pair. The direct schema-v2
  fixture in section 2 instead authors one host cutter without a separate pane
  geometry/assembly (only a component stack), so the two paths are deliberately
  different and both explicit. The space is one `DeclaredBoundaries` space.
  Inferred order exists only where v1 explicitly encoded it (layer order).
  **No Port, Relation, Adjacent/Attached/Hosts/FlowsTo edge, and no
  InstanceField is fabricated:** their lengths are 0 after migration.
- The migrated geometry is the explicit v1 rectangle/extrusion; datum is the
  legacy `NegativeY` vertical face, growth `Inward`, `EnvelopeCoupled`; frame is
  the local right-handed Z-up frame. No other world frame or curved recipe is
  invented.
- Material properties receive explicit versioned `Conductivity` (unit `W/(m.K)`),
  `Cost` and `EmbodiedCarbon` metadata with `legacy-v1-migration` provenance and
  revision `1`. Migrated legacy provenance uses `InputProvenance.legacy()`, whose
  `uncertainty_fraction` is `.None` (serialized as `null`), meaning uncertainty is
  **unknown**, not zero and not added confidence. Scenario `legacy-steady` is
  `Steady`, instant time, with explicit legacy provenance (also `.None`
  uncertainty), conditions from the v1 environment and the migration indoor
  value. The explicit `.Some(0.0)` uncertainty in this suite's authored
  synthetic v2 fixtures (`layered-wall`, `nordic-envelope`, `highrise`) is a
  separate benchmark-input confidence choice, not a guarantee of migration and
  not a measurement claim.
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
  0.024 m (on opening materials only; 1 layer, patch 1x1). This directly authored
  schema-v2 opening is represented by the declared opening component plus its
  component stack; the host recipe carries the explicit cutter+`Subtract` nodes
  and the opening is subtracted once from both opaque and material quantities.
  This fixture intentionally authors no separate pane geometry or assembly
  (unlike the legacy migration's pane geometry component and pane assembly in
  section 1); it is never double-counted as a wall layer or as an extra CSG
  solid.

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
  (e.g. 60.00 N, 10.75 E, `Site.azimuth_convention = ClockwiseFromNorth` with
  north_azimuth 0 for north). `Site` metadata is a separate field from local
  `Frame.azimuth_convention`; fixture local frames use
  `CounterclockwiseFromLocalX`. (At the dc9 gate `Frame.validate` does not yet
  reject `ClockwiseFromNorth`; the later eb9 contract explicitly rejects it as
  `Unsupported` for local frames while continuing to accept it on `Site`.)
- facade orientation port `facade-south:exterior` with `NegativeY` reference
  face, outward normal (0,-1000,0), owner-local frame yaw 180000 millidegrees
  in its `CounterclockwiseFromLocalX` frame (the site separately declares
  clockwise-from-north metadata; a local frame convention is not implicitly
  inherited from `Site`), owner `facade-south`. This is an explicit authored
  port, not an inferred load path.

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
   `revision="fixture-1"`, explicit applicability text, uncertainty 0.0
  (authored explicit `.Some(0.0)` benchmark-input confidence; migrated legacy
  fixture provenance instead uses `.None` unknown, as noted in section 1).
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

Encoded in `examples/core-v2-fixtures/highrise-topology.v2.json` and exercised
through the public typed API and native JSON round-trip in its test module. It
is a tiny representative topology, not a 50-storey building database and not an
eager expansion:

- prototype owners in `highrise-topology.v2.json`: `foundation-pad` (plan,
  datum `PositiveZ`, slab 30 m x 30 m x 0.5 m, Geometry only), `slab-01`
  (typical floor slab 30 m x 30 m x 0.3 m starting at 0.5 m, Geometry only),
  `facade-panel-01` (vertical panel 6.0 m wide x 3.2 m high x 0.3 m deep,
  layered brick/wool/gypsum total 0.300 m, substrate datum `NegativeY`, inward
  growth; Geometry, Quantities, Appearance). All are explicit entities with
  geometry/material/assembly records; no load path or support is inferred from
  CSG.
- typed ports with `ReferenceFace`, `Position`, `Normal`, `Frame`:
  - `foundation-pad:top` at (3.0, 1.5, 0.5) m, `PositiveZ`, normal (0,0,1000),
    frame local Z-up; owner `foundation-pad`.
  - `slab-01:bottom` at the same position, `NegativeZ`, normal (0,0,-1000);
    owner `slab-01`.
  - `slab-01:top` at (3.0, 1.5, 0.8) m, `PositiveZ`, normal (0,0,1000).
  - `facade-panel-01:bottom` at the same position, `NegativeZ`, normal
    (0,0,-1000), owner-local panel frame (origin (0,1.35,0.8) m, yaw 0).
- relations: `foundation-slab-connects` (`Connects`) and
  `slab-facade-connects` (`Connects`) join the coincident opposing ports.
  Relation IDs are unique and reference existing declared ports; connect/attach
  relations require distinct owners, coincident positions, opposing outward
  normals and evaluated host faces. Relations do not authorize inferred
  supports or load paths beyond their typed declaration. Programmatic guard
  tests additionally exercise `Hosts`, `Bounds`, `AdjacentTo`, `FlowsTo`
  (matching transport kinds only) and malformed relation variants; removing a
  declared relation leaves a valid but unlinked building rather than creating a
  connection by inference.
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
| `invalid/v1-nonrect-profile.json` | v1 4-point non-corner trapezoid profile | reject `Unsupported`; no bounding-rectangle fabrication |
| `invalid/schema-v99.json` | building `schema_version = 99` | reject `InvalidModel` before decoding |
| `invalid/empty-stack.v2.json` | material stack with no layers | reject `InvalidModel` |
| `invalid/negative-resistance.v2.json` | thermal interior R = -0.01 | reject `InvalidModel` |
| `invalid/negative-thickness-field.v2.json` | variable layer thickness constant -1 | rejected early at model load/validation with `InvalidModel` detail `layer thickness must remain positive at every patch`; no clamping and no late-report-only acceptance; wall-south remains valid |
| `invalid/bad-expression.v2.json` | scalar forward reference / constant division by zero | reject `InvalidModel` |
| `invalid/opening-overlap.v2.json` | two openings on one host with overlapping rectangles | reject `InvalidModel` |
| `invalid/opening-host-overflow.v2.json` | opening and cut node extend beyond vertical host | reject `InvalidModel`; no clipping |
| `invalid/opening-repeated-id.v2.json` | duplicate opening entity/component ID | reject `InvalidModel` |
| `invalid/unknown-material.v2.json` | stack references missing material | reject `UnknownId` |
| `invalid/assembly-unordered.v2.json` | first layer attachment not `Substrate` | reject `InvalidModel` |
| `invalid/unknown-kernel-prereq.v2.json` | `wall-field` registers `.Energy` but its required thermal record is absent (wall-south thermal remains) | reject `UnknownId` detail `unknown thermal component: wall-field`; annotations never supply prerequisites |
| `invalid/optics-out-of-range.v2.json` | visible transmittance 1.2 | reject `InvalidModel` |
| `invalid/port-normal-mismatch.v2.json` | port normal contradicts its reference face | reject `InvalidModel` |
| `invalid/port-frame-mismatch.v2.json` | port frame is not its owner component frame | reject `InvalidModel` |
| `invalid/relation-not-coincident.v2.json` | `Connects` ports at different positions | reject `InvalidModel` |
| `invalid/relation-same-normal.v2.json` | `Connects` ports have same rather than opposing normals | reject `InvalidModel` |
| `invalid/relation-same-owner.v2.json` | `Connects` ports share one owner | reject `InvalidModel` |
| `invalid/relation-dangling-port.v2.json` | relation endpoint port does not exist | reject `UnknownId` |
| `invalid/duplicate-global-id.v2.json` | duplicate global entity ID across types (boundary and space) | reject `InvalidModel` |
| `invalid/missing-required-field.v2.json` | port missing required `outward_normal` | decode rejects (`std.json.Bad`); never defaults |
| `invalid/scenario-bad-time.v2.json` | discrete scenario with step 0 | reject `InvalidModel` |
| `invalid/scenario-bad-sample.v2.json` | RH > 1000000 ppm, negative wind pressure, wetness > 1 | reject `InvalidModel` |
| `invalid/scenario-steady-discrete.v2.json` | `Steady` scenario with discrete time | reject `InvalidModel` |
| `invalid/scenario-bad-graph.v2.json` | analysis node depends on a later node | reject `InvalidModel` |
| `invalid/legacy-height-overrange.v1.json` | v1 extrusion height beyond bounded coordinate limit | reject `Unsupported`, no fabricated geometry |
| `invalid/legacy-position-overrange.v1.json` | v1 positioned coordinate sum beyond limit | reject `Unsupported`, no fabricated geometry |
| `invalid/legacy-opening-sill-overrange.v1.json` | v1 opening sill pushes cut beyond limit | reject `Unsupported`, no fabricated geometry |
| `invalid/spherical-negative-radius.spec.json` | spherical patch radius -20,000,000 um | reject `InvalidModel` on validation/evaluate/sample |

Additional invalid-domain cases that are constructed programmatically in tests
(not stored as separate JSON files) include: incomplete `Resumable` runs,
out-of-envelope agent positions, duplicate entity/kernel/relation/port/custom
annotation registrations, non-finite state numbers and unit labels, analysis
graph/version/tolerance corruption, time-series coverage/index errors, field
coordinate/division-by-zero runtime errors, and relation kind/owner mismatches.

### 6b. Core `dc9a9aae`/`eb9db9f` hardening semantics exercised externally

These are measured policies of the current gate, not assumptions that bounded
operands imply a legal result:

- Integer-micrometre arithmetic is **effectively bounded on both operands and
  results**. `checked_add_um` rejects an operand outside ±1e15 um with
  `Unsupported`, and also rejects a sum that leaves ±1e15 um (for example
  `checked_add_um(limit, 1)`), retaining valid in-range additions such as
  `limit + (-1)`. `checked_offset_um` separately bounds step and index and
  rejects a product outside the bounded result domain.
- `checked_opening_rectangle(min_u, min_v, width, height)` checks input
  extremes and positive dimensions before deriving maximum coordinates, classifies
  out-of-domain values as `Unsupported` and nonpositive dimensions as
  `InvalidModel`, and returns inclusive edge results at 1e15 um.
- At eb9, variable/constant layer thickness expressions are validated at
  `MaterialStack.validate` endpoints and corners: nonpositive values reject
  early as `InvalidModel { detail: "layer thickness must remain positive at
  every patch" }`, oversized/nonfinite values as `Unsupported`; a load of the
  negative-thickness fixture exits 1 with that model diagnostic rather than
  loading and failing only in a report.
- At eb9, local `Frame.validate` explicitly rejects
  `Frame.azimuth_convention = ClockwiseFromNorth` as `Unsupported` while
  `Site.azimuth_convention = ClockwiseFromNorth` metadata remains accepted.
  All fixture local frames/ports use `CounterclockwiseFromLocalX`; tests assert
  both the rejected local-clockwise case and the valid counterclockwise local
  frame plus retained clockwise site metadata.
- At eb9, `InstanceField.validate_grid` range-checks grid origins/steps and
  extreme grid placements before sampling; replay exposes public
  `scarpa.sim.Journal.from_json` and `scarpa.sim.replay_json`, and CLI replay
  diagnostics use the wired `replay_json_diagnostic` route.
- Geometry validation rejects source nodes unreachable from the tree root,
  enforces `budget.max_recipe_nodes` on reachable geometry/instance recipes at
  building load, and classifies a non-prismatic coupled-host root as
  `Unsupported` while checking that an opening cut node is an active
  `Subtract` reachable from the root.
- Openings are local to the host frame; a transformed host frame origin or
  rotation rejects opening validation/quantities as `Unsupported` instead of
  mixing local and world coordinates.
- Wave height tolerance is reported in local micrometres with the method
  string `midpoint local-X height with rounded flat-top cell caps` and the
  same bound under quarter-turn rotation; rotated host frames stay accounted.
- `BoundaryReport.analysis.analysis_kind` is the computation actually performed
  (`Steady` or `DesignLoadCase`), while `input_scenario_kind` preserves the
  supplying scenario classification. A legal discrete series does not enable a
  transient solver; even a `Quantities`-only entity without `Energy` rejects a
  non-steady scenario as `Unsupported`.
- `scarpa.sim.run` is explicitly one-shot: a second scripted inspection on an
  already-edited building returns `Unsupported { feature: "repeated inspection
  edit", ... }`. Repeated deterministic recomputation remains valid, and
  explicit further consistent `ProgramEdit.assembly` transactions remain
  supported.
- Journal decode/replay fixtures use the public typed
  `scarpa.sim.Journal.from_json` and `scarpa.sim.replay_json` entry points;
  malformed/invalid CLI stderr is asserted through the wired CLI replay route
  (`replay_json_diagnostic`), not by calling an unwired helper. Malformed JSON
  reports `scarpa invalid journal JSON ... at byte ...`; a six-event incomplete
  journal reports `scarpa inspection replay for ...: journal must be a complete
  six-event inspection through start_tick + 5, not a prefix`. CLI run/replay
  without an inspection agent report `scarpa inspection run/replay for ...:
  unsupported inspection requires exactly one agent...` instead of only a
  generic blood failure. Instance acceleration-bounds arithmetic rejects
  frame-shifted out-of-domain results as `Unsupported` before
  rotation/placement.

### 6c. Rejection-helper remediation and negative canaries

The earlier helper implementation in `tests/core-v2-fixtures/support.blood`
was vacuous for negative checks: a parse helper returned `true` on success
before its `catch`, so `rejects_model_error`, `rejects_invalid_model`,
`rejects_unsupported` and `rejects_unknown_id` returned true even for valid
files. That undermined prior negative-fixture evidence and has been replaced,
not merely inverted:

- `parse_success_label` returns the literal outcome `"ok"` only after a
  successful `Building.from_json`; `parse_class_text` maps real failures to
  exact labels (`invalid`, `unknown`, `unsupported`, `json`, `sequence`,
  `tick`), and `parse_detail_text` maps real failures to their actual detail
  strings. A valid building therefore classifies as `ok`, details as `ok`, and
  every rejection guard is false. `rejects_any` is true only when the class is
  not `ok`.
- `tests/core-v2-fixtures/rejection_canary_tests.blood` proves for valid
  `layered-wall.v2.json`, `legacy-wall.v1.json` and
  `nordic-envelope.v2.json` that all six guards are false and both class/detail
  are `ok`; then proves exact category behavior: `empty-stack`/negative
  thickness/assembly/optics/opening overlap/port frame are `InvalidModel`,
  `unknown-material` and `unknown-kernel-prereq` are `UnknownId`,
  `unsupported/v1-host-edge`/`v1-nonrect-profile`/legacy height/position/sill
  are `Unsupported`, and `missing-required-field` is portable `std.json.Bad`.
  Each positive category assertion is paired with false assertions for other
  categories and an exact detail-string assertion.
- `invalid/unknown-kernel-prereq.v2.json` was corrected to actually remove the
  `wall-field` thermal entry (keeping the `wall-south` thermal record and
  reindexing the store) so `.Energy` on `wall-field` truly lacks its required
  thermal prerequisite. CLI load now exits 1 with `scarpa unknown thermal
  component in ...unknown-kernel-prereq.v2.json: wall-field` instead of exit 0;
  the fixture/docs/test expectation is the actual `UnknownId` path.
- Journal/replay guard helpers in `edit_replay_tests.blood` were also written
  with explicit success label `"ok"` and failure-category classification, and
  canaried: valid journal class is `ok` while malformed is `json` and empty
  events is `invalid`; replay-json classes are checked for both positive and
  wrong-category negatives. No failure/exception is swallowed to make a valid
  file look negative.
- No production source was altered to make any fixture pass; the only core
  merge is eb9 itself.

### 6d. Core `71b1b86e` review-fix semantics exercised externally

Added at the 71b merge (owned tests, no fixture-specific weakening):

- **Temperature bounds and ordinary negative values:** boundary temperatures
  are validated in -100000..100000 mC (`Unsupported` outside) before any
  subtraction; ordinary negative outdoor/ground values remain accepted with
  finite deltas. The scenario fixture test verifies `-25000` outdoor and
  `-12000` ground produce `temperature_delta_c = -46.0` and heat flow
  `-221.85734592299158 W` for the fixture UA; boundary the `100000` boundary value validates and
  the `100001` boundary value rejects `Unsupported`.
- **Journal path labels:** malformed journal JSON error names the journal path
  (`scarpa invalid journal JSON in build/... at byte 3`); invalid completed
  journal diagnostics name both building and journal
  (`scarpa inspection replay for examples/...legacy-inspection.v1.json with
  journal build/...invalid-journal.json: ...`). Fixture assertions were updated
  to require these exact new labels rather than the old single-path format.
- **Bounded aperture-host accounting:** fixtures keep one outer prism with
  explicit reachable `Subtract` leaves attributed one-to-one to declared
  openings; the valid layered fixture asserts `prism_subtract_trace` = `[1]`
  and successful `validate_aperture_host`. A programmatic extra unattributed
  whole-width cut added in the same test is rejected `Unsupported` with detail
  `outside the supported aperture-host accounting domain` instead of inflating
  gross area or changing opaque U. Core-owner contract tests additionally
  cover two declared openings and larger enclosing cavities.
- **Compensated instance grids:** the 71b grid check allows compensated
  origin/steps whose actual coordinate sum stays within bounds; existing grid
  fixtures and arithmetic bounds tests remain valid under this corrected sum
  rule.
- **Test-only successor 12328bdd:** core's vacuous v1 rejection oracle was
  corrected to explicit parse outcome codes with positive controls (accepted v1
  text and ordinary negative temperatures are `V1_ACCEPTED` and
  `rejects_unsupported_v1` false; extreme values are `V1_UNSUPPORTED` and true
  with detail assertions). Fixture-owned code unchanged; the corrected core
  test passes and existing fixture canaries remain true/false as expected.
- **Dependency pin:** `package.blood`/`package.lock` pin hemostat
  `88920b37b4d49ffcb9f0023375c912fa30352205` (blake3
  `0c6f1543...`); `blood pkg why hemostat` reports `rev=88920b37b4d4` and the
  six `tests/property_tests.blood` cases run genuine `hemostat.check`/
  `hemostat.replay` trials against it.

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

## Executable test layout and validation evidence

New files only: `tests/core-v2-fixtures/support.blood` and
`tests/core-v2-fixtures/*_tests.blood` (Blood discovers nested
`tests/**/*_tests.blood`; verified in a scratch project and in this repository).
Modules:

- `legacy_migration_tests.blood` — v1 migration topology/fields/cut, independent
  v1 oracle, unsupported host-edge/nonrect/schema controls, byte-stable JSON.
- `layered_contract_tests.blood` — layered wall and wall-field oracles, opening
  preservation, normalized UV/materials, reference policy, coupled/field
  invariants, active reachable Subtract/outer-root classification, transformed
  host rejection, invalid fixture rejections, duplicate component/port/relation/
  annotation index guards.
- `edit_replay_tests.blood` — atomic assembly edit oracle, glazing depth
  preservation, repeated recompute invariant, explicit second atomic edit,
  deterministic repeat run/replay/20-tick no-ops, one-shot repeated inspection
  `Unsupported`, truncated/divergent/subset/overflowing journal rejection,
  production diagnostic journal loading, rollback on failed geometry/material/
  duplicate edits.
- `scenario_time_tests.blood` — Nordic scenario inputs, indexed 73-sample
  hot-arid time axis, 1D/static energy targets, design/scenario hash separation,
  performed `analysis_kind` versus `input_scenario_kind`, non-steady rejection
  even without an Energy kernel, unit/guard rejections (boundary, graph,
  discrete time, series, nested fields), material property/optics/structural/
  custom annotation validation.
- `highrise_topology_tests.blood` — fixture topology/ports/connections, no
  inferred links, panel/slab/foundation projections, wind design inputs,
  250-address instance sampling, rotated acceleration bounds, grid bounds,
  interface relation validation (`Connects`/`Hosts`/`AdjacentTo`/`FlowsTo`),
  missing-field/mismatch rejections.
- `spherical_analytic_tests.blood` — spec decode, exact analytic area/sample/
  normal targets, trim rejection, explicit `Unsupported` solid evaluation,
  planar-mesh source honesty, declarative pattern arithmetic, negative-radius
  rejection.
- `provenance_solver_tests.blood` — hash-bound static runs, design/scenario hash
  separation, typed state domains/owner indexing, resumable/complete/dynamic
  checkpoint guards, budgets including `max_recipe_nodes`, tolerance and
  provenance unit guards.
- `arithmetic_overflow_tests.blood` — bounded-result `checked_add_um`/
  `checked_offset_um`/rectangle/extrusion/parametric/wave bounds,
  `checked_opening_rectangle` domain/edge cases, unreachable-node rejection,
  frame origin bounds, instance offset and frame-shifted acceleration-bounds
  traps, legacy height/position/sill overrange fixtures.
- `generated_checks_tests.blood` — bounded deterministic CSG sweeps (5 union/
  subtract/intersect offsets + 4 clipped-Z subtract cases), pairwise disjoint
  volumes, projected-area conservation, wave/height-cell conservation, local-X
  wave tolerance bound and rotation invariance, CSG refusal, 17-sample
  material-field sweep, 6-width extrusion scaling sweep.
- `cli_fixture_tests.blood` — public dispatch help/report/load diagnostics,
  multi-scenario CLI behavior, and detailed no-inspector run/replay diagnostics
  through captured stdio.

Validation recorded on this branch after merging core `71b1b86e` (`7fe801e`)
and test-only successor `12328bdd` (`ebfeb8b`), with fixture-owned assertions:

- `blood check --all-errors`: `ok: check`, exit 0.
- `blood test`: 101 picked, 101 passed, 0 failed, 0 refused, 0 skipped, native
  engine, exit 0 (observed runs 83 executed + 18 cached after merge and 71
  executed + 30 cached after fixture assertions; includes the 65 core tests from
  71b plus the 36 external fixture tests, including the two rejection canary
  tests). `tests/property_tests.blood --all-reaching -k property` freshly
  executed 6/6 hemostat tests, exit 0, at the pinned 88920b37 hemostat.
- `blood lint` across all `src/**/*.blood` and `tests/**/*.blood` (including all
  new fixture files): `ok: 0 lint findings`, exit 0.
- `blood build -o build/scarpa-core-v2-fixtures.exe`: `ok: built
  scarpa.cli.main`, exit 0.
- Native CLI evidence against 71b (captured build logs ignored by git):
  - `help` -> exit 0, 584 bytes stdout, no stderr; unknown command with operand
    -> exit 2 with `scarpa: unknown command unknown; run scarpa help`.
  - `load examples/core-v2-fixtures/layered-wall.v2.json` -> exit 0 with the
    oracle quantities (`Opaque R 5.10012987012987`, `U 0.19607343841511546`,
    total cost 537.04, carbon 134.172; wall-field total cost 900.0, carbon
    243.89999999999998); highrise fixture load -> exit 0.
  - `load` negative-thickness-field -> exit 1 with `scarpa invalid model in
    examples\core-v2-fixtures\invalid\negative-thickness-field.v2.json: layer
    thickness must remain positive at every patch`; empty-stack -> exit 1
    `material stack must contain at least one layer`; unknown-kernel-prereq ->
    exit 1 `scarpa unknown thermal component in ...unknown-kernel-prereq.v2.json:
    wall-field`; unsupported v1 host-edge -> exit 1 `scarpa unsupported input
    ...: legacy nonzero host edges...`.
  - `load`/`run`/`replay` legacy inspection fixture -> exits 0; replayed journal
    and saved building SHA-256 compare byte-identical to run artifacts (journal
    SHA-256 `FA44780A5A56D1009950D5A6692F8272A10E88A029E06B9F1E682B2E50DDF4F6`).
  - `example wave-field-roof ...` -> exit 0, regenerated file byte-identical to
    committed `examples/wave-field-roof.scarpa.json`; report load exit 0.
  - `run` wave-field roof (no inspection agent) -> exit 1 with detailed stderr
    `scarpa inspection run for build\c71-wave-field-regenerated.json: unsupported
    inspection requires exactly one agent: ...`.
  - Malformed existing journal via CLI replay -> exit 1 with
    `scarpa invalid journal JSON in build\c71-malformed-journal.json at byte 3:
    ...`; empty-events schema-2 journal -> exit 1 with
    `scarpa inspection replay for examples\core-v2-fixtures\legacy-inspection.v1.json
    with journal build\c71-empty-journal.json: journal must be a complete
    six-event inspection through start_tick + 5, not a prefix`.
  - Multi-scenario CLI `load` of `nordic-envelope.v2.json` prints supported
    winter/solar reports, then surfaces
    `scarpa quantity report for facade-south / hot-arid-time-axis: unsupported`
    and exits with the typed model failure rather than inventing a steady
    result for the declared discrete scenario.

Core semantics and remaining gaps at the current 71b gate (no fixture-owned
core source edited here):

- Scripted `scarpa.sim.run` is documented and tested as one-shot: a second
  round on an already-edited building returns `Unsupported { feature:
  "repeated inspection edit", ... }`. Repeated recomputation of quantities and
  hashes is valid, and further consistent explicit `ProgramEdit.assembly`
  transactions are supported and tested.
- CLI run/replay without an inspection agent now prints detailed diagnostics.
  A missing journal file at CLI replay still fails with `std.sys.IoError`
  before journal parsing; malformed/invalid existing journal files through the
  wired CLI replay path carry detailed errors.
- Malformed/empty journal CLI diagnostics now name the journal path and both
  building/journal paths as fixed in `71b1b86e` (the earlier eb9 label-only
  path issue is closed and asserted by the fixture tests).
- Larger unrecorded host cavities/subtractions around declared openings are
  explicitly `Unsupported` under the bounded aperture-host accounting contract
  rather than included in misleading gross/U results; two declared opening cuts
  remain supported. No arbitrary mesh/curved CSG, full coupled spatial-layer
  solids, arbitrary frame transforms, certified enclosure/topology inference,
  structural/daylight solvers, transient physics or dynamic resumable
  checkpoints are claimed or tested as implemented.

## Core follow-ups status

The earlier `dd1c4797`/`dc9a9aae`/`eb9db9f` follow-ups - opening bounds/reachability,
local-X wave tolerance, transformed-host and aperture-host classification,
performed versus input analysis kind, `max_recipe_nodes`, one-shot repeated
inspection wording, missing-inspector diagnostics, early negative-thickness
validation, local `ClockwiseFromNorth` rejection, public
`Journal.from_json`/`replay_json` routes and instance bounds/grid arithmetic -
are closed or superseded across the sampled core gates and exercised by the
external fixture assertions and bounded sweeps above. The `71b1b86e` fixes for
temperature range/difference, journal path labels and bounded aperture-host
accounting are covered by core-owner contract tests and external fixture
assertions/canaries listed above.

No known unresolved fixture-uncovered core follow-up remains from this suite at
71b; watcher/reviewer adversarial cases remain external. The current branch
merge incorporates committed 71b source/docs/tests plus owned fixture updates;
no owned core source was edited.

## Reference context (not executed by this suite)

The direction comes from the user-commissioned architect/civil-engineering
review brief (core v2: hard climates and high-rise). External references such as
EnergyPlus engineering reference, WUFI EN 15026 benchmark and high-rise
deformation guidance are background for future kernel validation. **This suite
does not run EnergyPlus, WUFI, CFD, Radiance, FEA, a CAD kernel or code
compliance software**, and no result here should be cited as such.
