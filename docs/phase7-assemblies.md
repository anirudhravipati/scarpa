# Phase 7 — assemblies and materials depth (schema v6, additive)

**Status:** Phase 7, one bounded milestone on `main`
`32431268746b4f8f66cc581d5be82b2b647f0e58` (Phase 6), branch
`feature/scarpa-phase7-material-assembly`. Schema stays **v6**: every addition
is an optional field that is omitted from JSON when absent, so every
pre-Phase-7 design digest, saved JSON file and committed artifact is
unchanged (`insulated-wall 6b222819a37c`, `wave-field 7577213a4a30`,
`layered-wall 12c091dbb8d0`, `highrise eb6bdb1c8aa1`,
`ordinary-house 13be9e55ca69`, `HAPCo 5edc9313d1a6`, `school 4f44c95cbe1a`,
`office 5fe6c2ea5e38`, `office-archetype-families a968fd79f198`). No migration
step was added: nothing in v6 proved non-additive. (The office and families
digests — and the two materials-fixture digests in §7 — are the values
re-pinned by the later Phase 8b N1 datum correction; Phase 7 itself changed
no digest. See [docs/phase8b-n1-datum-fix.md](phase8b-n1-datum-fix.md).)

This milestone lifts **D5 (materials, assemblies, interfaces)** by adding
declared material density and classification, per-element and per-material
mass, a `materials` takeoff schedule, and a coupled layer-edit surface
(`set_layer_thickness`, `set_layer_material`, SDK `edit-layer` v1, CLI
`scarpa edit-layer`). Nothing is guessed, clamped or silently summed: a
missing declared value prints `not claimed` and a refused edit is typed.

| Item | What landed | Where |
| --- | --- | --- |
| 1 | `Material.density_kg_m3: Option<f64>` (finite, 1..30000 kg/m³, `InvalidModel` otherwise) and free-text `Material.classification: Option<str>` (never validated, never a compliance claim); both `omit_empty`; `MaterialProperty.Density` metadata variant (units `"kg/m3"`, mirrors `Conductivity`) | `src/fields.blood`, `src/model.blood` |
| 2 | `ElementReport.mass_kg: Option<f64>` = net element volume × Σ(layer thickness / stack thickness × declared density); `None` when any layer's material declares no density or the stack is non-uniform; the default `report` prints a mass line only when `Some`; the `takeoff` schedule is byte-identical (no new column) | `src/quantities.blood`, `src/main.blood` |
| 3 | New schedule kind `materials` (text + SVG, sheet panel `schedule:materials`): per declared material in declaration order `id | conductivity | density | total volume | mass | cost | embodied carbon`, totals line, `not claimed` for every missing declared value | `src/schedules.blood`, `src/sheet.blood`, `src/main.blood` |
| 4 | Coupled layer-edit surface `scarpa.assemblies.set_layer_thickness` / `set_layer_material` (pure, returns a validated `Building`), type targets (Wall/Slab/Column types, every instance re-resolves) and element targets (authored `EnvelopeCoupled` walls) | `src/assemblies.blood` |
| 5 | SDK `Command.EditLayer` v1 (preview/commit) with `ChangeDetail.EditLayer { target_id, target_kind, layer_index, before, after, affected_instances }`; CLI `scarpa edit-layer` | `src/sdk.blood`, `src/main.blood` |
| 6 | Parallel fixture `examples/office-archetype-families-materials.scarpa.json` (the families fixture with worked example densities on its 7 materials) and its committed edited state (external-wall wool 75 → 100 mm) | `src/examples.blood`, `docs/fixtures/office-archetype-families-materials.md` |
| 7 | D7 ride-along: `edit-layer` and materials-schedule timings in [docs/performance.md](performance.md) § Phase 7 | `scripts/performance-layer-edits.ps1` |

---

## 1. Schema: additive density and classification, unchanged digests

`scarpa.fields.Material` gains two optional fields, declared after the existing
factor fields and **omitted from JSON when absent**:

| Field | Meaning | Validation |
| --- | --- | --- |
| `density_kg_m3: Option<f64>` | Declared bulk density in kg/m³ | finite and `1 ≤ ρ ≤ 30000`, else typed `InvalidModel` "`<id>` declared density must be finite and in 1..30000 kg/m3"; absent is valid and means *not declared* |
| `classification: Option<str>` | Free-text declared material code (for example an authored product or fire class) | never validated, never a compliance claim, omitted when absent |

`scarpa.fields.MaterialProperty` gains a `.Density` variant so a material may
declare a `PropertyMetadata { property: .Density, units: "kg/m3", provenance }`
row exactly like `.Conductivity`; a `.Density` metadata row with any other
unit fails typed `InvalidModel` "`<id>` density uses incompatible units". A
*distributed* density field (`PropertyDistribution { property: .Density, .. }`)
is refused typed `Unsupported { feature: "distributed material property" }`:
density is a declared material value only.

Because both fields encode no bytes when absent, every pre-Phase-7 material
encodes exactly as before, and `materials` is part of the design fingerprint,
so a declared density or classification changes the design hash
deterministically (the materials fixture has its own digest, `68bb92cbe527`).

## 2. Mass: declared density only, never guessed

`ElementReport.mass_kg: Option<f64>` (omitted from JSON when absent) is

```
mass_kg = net_volume_m3 × Σ_i (thickness_i / Σ_j thickness_j × density_i)
```

over a **uniform constant material stack** — every layer a base thickness or
a literal constant thickness expression (1..1e15 µm), no striped material
distribution and no distributed property field — where **every** layer's
material declares a `density_kg_m3`. Otherwise `mass_kg` is `None`:

- any layer's material has no declared density → `None` (never 0, never
  inferred from conductivity, cost or carbon);
- a non-uniform stack (distributed thickness, striped material or property
  field — e.g. the wave-field roof) → `None` (a single layer share is not
  claimed);
- an element with no material stack → `None`.

`net_volume_m3 × thickness_i / Σ thickness` is the layer's volume share of
the evaluated element (openings already removed; an opening's infill pane is
its own element and gets its own mass). The default CLI `report` prints

```
  mass <kg> kg (declared density x layer volume share)
```

only when `mass_kg` is `Some`; models without densities print no mass line,
so every existing `report`/`run` output is byte-identical. The `takeoff`
schedule is unchanged: no column and no byte differs.

## 3. The `materials` schedule

`scarpa schedule BUILDING.json OUTPUT.(txt|svg) materials` and the sheet panel
`schedule:materials` print one row per **declared material in declaration
order** (`scarpa.schedules.materials_schedule`):

| Column | Value |
| --- | --- |
| `material_id` | declared material id |
| `conductivity_w_mk` | declared conductivity (0.001 precision) |
| `density_kg_m3` | declared density, or `not claimed` |
| `total_volume_m3` | Σ over geometry elements of `net volume × layer thickness / stack thickness`, or `not claimed` |
| `mass_kg` | `total volume × declared density`, or `not claimed` |
| `cost` | Σ over geometry elements of `(net volume / stack thickness) × declared cost_per_m2`, or `not claimed` |
| `embodied_carbon_kg_co2e` | likewise from the declared per-m² carbon factor, or `not claimed` |

Every geometry element is counted — opening infill panes are geometry
elements, so their volumes (and glass mass) are included; declared rooms own
no geometry and no layers, so they are excluded. `net volume / stack
thickness` is the element's spread face area — for a rectangular wall it is
the opaque elevation area (gross minus openings), for a slab its plan area —
the same projected area the 1D quantity kernel integrates, so the per-material
cost equals the quantity kernel's layer cost (`area × cost_per_m2`).

Totals line:

```
Totals: 7 declared materials; total volume 5049.196 m3; total mass 9533385.595 kg; total cost 1493543.715; total embodied carbon 471904.246 kg CO2e
```

- **Total volume** = Σ element net volumes over every element with a uniform
  constant stack + opening infill panes (rooms excluded); it equals Σ of the
  row volumes.
- **Total mass** = Σ of the row masses, and prints `not claimed` whenever
  *any* row's mass is `not claimed` — a density-less material is never
  treated as zero and the total is never silently summed over a hole. The
  negative control: the families fixture (no densities) prints `not claimed`
  for every row mass and for the total mass; a copy where only
  `insulation-wool` loses its density prints `not claimed` for that row and
  for the total mass, never the partial sum of the other six rows.
- A non-uniform stack (distributed thickness, striped material or property
  field) marks every material named in it — base and both stripe materials —
  `not claimed` for volume, mass, cost and carbon; the wave-field roof
  therefore prints `not claimed` for all five of its materials and for every
  total.
- **Cost and carbon** are the declared per-m² example factors, printed and
  never gated. `classification` is never printed as a compliance result.
- **Register line**: the same register machinery as every schedule
  (`FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared nominal
  model — not a survey and not the real building` on nominal models);
  `DERIVED` counts every numeric value actually printed: per row
  conductivity plus each claimed density, volume, mass, cost and carbon;
  plus the declared material count and each claimed total. Materials fixture
  with all densities: 47; families fixture without densities: 32; wave-field
  roof (non-uniform stacks): 6.
- **SVG**: the same deterministic table layout as the other schedules (header
  block, measured columns, totals footer, row-basis legend).
- **Sheet panel** `schedule:materials`: seven columns
  (`material_id | cond W/mK | density | vol m3 | mass kg | cost | carbon kg`)
  and a compact totals cell; the panel's derived count equals the standalone
  schedule's (47 on the materials fixture, so the materials A101 sheet —
  three view panels plus the materials panel — prints `DERIVED 50`).

## 4. Coupled build-up and the edit surface

A **coupled build-up** is one source of truth:

- for a **wall / column / slab type**: `type.thickness_um == Σ layers` and the
  derived geometry depth of every resolved instance equals that thickness
  (`scarpa.families.validate_types`, `scarpa.families.resolve`);
- for an authored **`EnvelopeCoupled`** element: Σ of its uniform material
  layer thicknesses equals its outer prism depth (validated in
  `scarpa.relations.assembly`, `InvalidModel` "coupled substrate depth and
  ordered material thickness disagree"); the assembly's layer references name
  the same materials as the stack.

`scarpa.assemblies.set_layer_thickness(building, target_id, layer_index,
thickness_um)` and `set_layer_material(building, target_id, layer_index,
material_id)` are pure: they return a new, validated `Building` and never
mutate the input. One call moves geometry, stack and assembly references, and
with them the takeoff, type schedule, materials schedule, renders and
sheets; on an authored `EnvelopeCoupled` element it also moves the evaluated
U-value, cost/carbon and the drawn layer bands (coupled cut faces show layer
bands). Family types resolve to `FixedEnvelope` assemblies whose cut faces
draw neutral poche (`#B9C0C7`), so no layer-band colour appears in any of
their cut views (plans and sections) and a family type thickness edit changes
its committed renders only in drawn geometry, dimensions and caption/digest
numbers; a material swap leaves the cut views neutral too, and additionally
recolours the datum-face surface patches that the `elevation:-y` view draws
(each family wall's −Y datum face is coloured by its layer-0 material; the
opposite `elevation:+y` draws neutral faces and does not recolour — see
§4.2).

### 4.1 Target resolution

`target_id` resolves to a **type target** when it names a declared type, an
**element target** when it names an entity, and is refused typed
`InvalidModel` "target id … is ambiguous: it names both a declared type and
an entity" when it names both (in the families fixture `door-entrance` is both
a door type id and the ground-floor instance id — a real ambiguous id). An id
that names neither fails `UnknownId { kind: "target", id }`.

### 4.2 Type target — Wall / Slab / Column types carrying layers

- `layer i` thickness `thickness_um` → `type.layers[i].thickness_um` changes,
  `type.thickness_um := Σ layers` (checked, bounded), and every instance of
  the type is re-resolved through `scarpa.families.resolve`.
- Derived geometry depth = the new thickness: the datum face is fixed and the
  wall/column/slab grows or shrinks on its inward side. Hosted opening cuts on
  identity / half-turn wall instances follow (`scarpa.families.derive_opening`
  cuts across the host's outer prism), so removed host volume, net volume and
  type rows move together. Slabs hang from their `LevelTop` datum; columns
  stay centred on their placement origin.
- `set_layer_material` swaps `layers[i].material_id` (thickness unchanged):
  the resolved material stack and assembly reference change, so mass,
  cost/carbon and the materials schedule follow the new declared material.
  Geometry and volumes do not change. A family type resolves to a
  `FixedEnvelope` assembly, so all its cut faces stay neutral poche
  (`#B9C0C7`): a committed plan or section render changes only in its
  digest/caption line. The `elevation:-y` view draws the wall's −Y datum face
  as a surface patch coloured by the layer-0 material, so the face colour
  follows the new layer-0 material — measured on the materials fixture,
  swapping `external-wall` layer 0 from `precast-concrete` to `concrete`
  recolours 61 of the 75 `precast-concrete` elevation polygons (`#76B7B2`
  75 → 14, `#5B8FC7` 343 → 404; 61 of 617 polygons, the same 61 in an A101
  elevation panel) with no geometry or volume change; the opposite
  `elevation:+y` draws neutral faces and changes only in its model line. An
  authored `EnvelopeCoupled` element's cut faces show layer bands, and
  swapping its layer material changes the evaluated U-value through the same
  kernel. (The 61-of-75 recount is unchanged after the Phase 8b N1 correction:
  the resolved boxes and world −Y datum faces are the same; the swapped
  families digest is now `6ffc99cd040d`, it was `f70e6cd822db`.)
- Opening types and room types have no coupled envelope stack (an opening's
  infill stack has no envelope thickness; a room type has no layers): both
  refuse typed `Unsupported { feature: "layer edit" }`.

### 4.3 Element target — authored `EnvelopeCoupled` wall (the legacy inspector contract)

The element target is the authored counterpart of the scripted inspector's
`EditAssembly` round. It requires **all** of:

- an authored entity (not instance-derived — a family instance refuses typed
  and names its type to edit instead);
- `EntityKind.Boundary` with a geometry component, a material stack and an
  assembly;
- `Assembly.policy`: `build_up == EnvelopeCoupled`, `datum == NegativeY`,
  `growth == Inward`;
- the identity local frame (yaw 0, zero origin, right-handed Z-up,
  counterclockwise-from-local-X);
- a geometry tree that is a left-nested `Subtract` chain of prismatic cuts
  over one rectangular outer `Extrusion` (no profile extrusion, no curved or
  non-prismatic cut);
- every hosted opening declares a `cut_node_id` that is an active cut in the
  chain, every active cut belongs to exactly one declared opening, and every
  cut spans the full envelope depth (`cut.min.y == outer.min.y` and
  `cut.max.y == outer.max.y`);
- a uniform constant stack (a base thickness or literal constant expression
  per layer; no striped material, no distributed property field).

On `set_layer_thickness`:

1. `layer i` base thickness becomes `thickness_um` (a constant expression on
   that layer is canonicalised to the base value; no expression remains);
2. `Δ = new Σ layers − old Σ layers`; the outer prism's **max y** moves by
   `Δ` (the datum face at min y stays fixed, growth inward), z extents and x
   extents unchanged;
3. every declared opening cut's **max y** moves by the same `Δ`, so every cut
   stays through-depth and `validate_opening`'s exact cut-rectangle contract
   holds;
4. the candidate is validated: the stack still sums to the outer depth, the
   assembly references match the stack, the openings still fit and do not
   overlap, the aperture-host accounting holds.

On `set_layer_material`: `stack.layers[i].base.material_id` and the assembly
layer reference `i` both take the new material (thickness unchanged), so the
stack and the assembly stay the same source of truth. U-value/cost/carbon
move through the existing projected 1D kernel (`quantity_report`) and mass
through the declared density; the drawn result follows the material palette
— an authored `EnvelopeCoupled` element's cut faces show its layer bands and
change colour with the layer material, while a `FixedEnvelope` family element
keeps neutral cut faces and recolours only the datum-face surface patches
drawn in the `elevation:-y` view.

### 4.4 Typed refusals

| Refusal | Error |
| --- | --- |
| FixedEnvelope / projected stack | `Unsupported { feature: "layer edit" }` naming the projected build-up |
| datum/growth other than NegativeY/Inward | `Unsupported { feature: "layer edit" }` |
| profile-extruded or curved element | `Unsupported { feature: "layer edit" }` |
| rotated or transformed frame | `Unsupported { feature: "layer edit" }` |
| non-tiling stack (non-constant thickness field, striped material, distributed property field) | `Unsupported { feature: "layer edit" }` |
| instance-derived element (edit the type instead) | `Unsupported { feature: "layer edit" }` |
| opening type / room type | `Unsupported { feature: "layer edit" }` |
| non-Boundary entity or an entity without geometry/stack/assembly | `Unsupported { feature: "layer edit" }` |
| layer thickness or stack total beyond 1e15 µm | `Unsupported { feature: "layer edit" }` |
| opening cut not spanning the envelope depth, or unattributed cavity | `Unsupported { feature: "layer edit" }` |
| layer index out of range | `InvalidModel` "layer index N is out of range for … (M layers)" |
| thickness ≤ 0 | `InvalidModel` "layer … must be positive; got … um" |
| ambiguous target id (names both a type and an entity) | `InvalidModel` "target id … is ambiguous: …" |
| post-edit sum mismatch / tampered stack ≠ depth / assembly reference mismatch | `InvalidModel` "coupled build-up invariant violated …" (or the existing validation diagnostic) |
| undeclared material id | `UnknownId { kind: "material", id }` |
| target id naming neither a type nor an entity | `UnknownId { kind: "target", id }` |

### 4.5 The scripted inspector oracle (acceptance A)

`scarpa edit-layer examples/insulated-wall.scarpa.json wall-south 1 thickness
200000 out.json` edits wool 150 → 200 mm (stack 100000 / 200000 / 12500 =
312500 µm). The edited geometry tree is **identical** to the scripted
inspector's (`scarpa.sim.run`, six-tick round: same outer prism and cut
rectangles, hence equal `evaluate()` mesh/volume hashes); only the stack
representation differs (the inspector stores a constant thickness expression,
`edit-layer` the canonical base value). Numbers, unedited digest staying
`6b222819a37c`:

| Quantity | Before | After |
| --- | ---: | ---: |
| wall depth (outer prism, µm) | 262 500 | **312 500** |
| window cut depth (µm) | 262 500 | 312 500 |
| gross elevation area (m²) | 15.000 | 15.000 |
| opening area (m²) | 2.100 | 2.100 |
| net elevation area (m²) | 12.900 | 12.900 |
| gross volume (m³) | 3.9375 | **4.6875** |
| removed volume (m³) | 0.55125 | **0.65625** |
| net volume (m³) | 3.38625 | **4.03125** |
| plan area (m²) | 1.3125 | **1.5625** |
| exposed boundary surface (m²) | 30.7875 | **31.7375** |
| opaque R (m²K/W) | 4.635584415584415 | **6.064155844155844** |
| opaque U (W/(m²K)) | 0.2157225303972657 | **0.16490341371482417** |
| area-weighted U (W/(m²K)) | 0.9034700940903666 | **0.8597656537434668** |

(The R/U values are exactly the scripted inspector's own post-edit report on
this build; the last-digit tails quoted in the commission —
0.21572253039726566 / 0.9034700940903664 / 0.8597656537434666 — differ from
the inspector's printed f64 by 1–2 ulp; the test asserts equality with the
inspector's result, not with a rounded literal.)

The edit is idempotent: editing the edited output to the same thickness yields
byte-identical JSON. A wall whose stack disagrees with its depth (tampered) is
refused typed `InvalidModel` both by `Building.validate` ("coupled substrate
depth and ordered material thickness disagree") and by the edit ("coupled
build-up invariant violated on wall-south: its material stack sums to 262501
um but its outer prism depth is 262500 um…").

**Legacy specimen position (thinning limit).** The insulated-wall fixture
carries one scripted inspector agent at `agents[0].position.y = 200000 µm`,
and the edit re-validates the whole candidate, where
`Store.validate_agent_position` requires the agent to lie inside evaluated
geometry. Thinning `wall-south` below that position — for example wool
150 → 60 mm (depth 172.5 mm) — is therefore refused typed `InvalidModel`
"agent position is outside the evaluated M2 building envelope", while wool
150 → 90 mm (depth 202.5 mm) succeeds. The limit is the fixture's authored
agent position, not the edit surface.

### 4.6 Families type target (acceptance B)

`scarpa edit-layer examples/office-archetype-families.scarpa.json
external-wall 1 thickness 100000 out.json` (wool 75 → 100 mm; thickness
300 000 → **325 000 µm**; 14 instances re-resolved; design
`a968fd79f198 → 5cbad119c428`; editing twice is byte-identical; the unedited
fixture keeps `a968fd79f198`):

| Check | Before | After |
| --- | ---: | ---: |
| per wall plan (m²) | 11.400 | **12.350** |
| per wall gross volume (m³) | 37.620 | **40.755** |
| `wall-s-ground` gross / openings / net elevation (m²) | 125.400 / 72.000 / 53.400 | unchanged |
| `wall-s-ground` gross / net / removed volume (m³), plan (m²) | 37.620 / 16.020 / 21.600 / 11.400 | **40.755 / 17.355 / 23.400 / 12.350** |
| `wall-n-ground`, `wall-s-l1`… gross / net / removed / plan | 37.620 / 10.080 / 27.540 / 11.400 | **40.755 / 10.920 / 29.835 / 12.350** |
| ground level net volume (m³) / plan (m²) | 659.375 / 1531.382 | **661.550 / 1533.282** |
| l1–l6 level net volume (m³) / plan (m²) | 653.435 / 1531.382 | **655.115 / 1533.282** |
| roof level | 433.200 / 1444.000 | unchanged |
| type row `external-wall` | 14 \| 1755.600 \| 147.060 | 14 \| 1755.600 \| **159.315** |
| type row `ribbon-window` | 15 \| 1258.200 \| 377.460 | 15 \| 1258.200 \| **408.915** |
| type row `door-entrance` | 1 \| 7.200 \| 2.160 | 1 \| 7.200 \| **2.340** |
| all other type rows | — | unchanged |
| declared floor area (m²) | 9510.3225 | unchanged (rooms are authored footprints) |

Type targets also cover slabs and columns: editing `roof-slab` layer 2
(waterproofing 20 → 25 mm) gives a 305 mm slab hanging from its LevelTop datum
(plan 1444 m² unchanged, net volume 1444 × 0.305 = 440.420 m³, type row
`roof-slab | slab | 1 | 1444.000 | 440.420`); editing `interior-column` layer 0
(500 → 600 mm) moves all 56 columns (0.36 m² plan, 1.188 m³ each; type row
`interior-column | column | 56 | 20.160 | 66.528`).

**Geometry consequences of the acceptance B edit, stated exactly** (see the
fixture doc for the full corner analysis; **after the Phase 8b N1 correction**
the edit grows inward on all four sides): every `external-wall` instance
keeps its exterior datum face fixed and grows 25 mm on its local inward side.
`wall-s-*` (origin (0, 0), yaw 0) grow inward to y 0..0.325 and `wall-n-*`
(origin (38.0, 38.0), yaw 180 — the type datum is its exterior north face at
y = 38.0) grow inward to y 37.675..38.0, so the overall bbox stays
**38 × 38 × 25.5 m** (both dimensions read 38.000 m) and the thickened south
and north walls each overlap the return-wall ends at both corners of every
storey: four 0.30 m × 0.025 m × 3.3 m corner prisms per storey (0.02475 m³
each, 0.099 m³ per storey, 0.693 m³ over seven storeys). The walls are not
mitred or joined; each element's own taken-off volume counts its thickened
prism once, so a corner prism is counted twice in the level totals. Before
the N1 correction `wall-n-*` sat at y = 37.7 yaw 0 with the type's −Y datum
face on the room side and grew outward to y 37.7..38.025 — protruding 25 mm
past the 38 m plate (bbox 38 × 38.025 m, Y dimension 38.025 m) with overlap at
the two south corners only. The corrected edit's quantities are identical to
that pre-N1 edited state (only the model digest line of every edited schedule
changed). No other solid moves or is duplicated.

## 5. SDK `edit-layer` v1

```blood
pub enum EditLayer {
    Thickness { target_id: str, layer_index: u64, thickness_um: i64 },
    Material  { target_id: str, layer_index: u64, material_id: str },
}
Command.EditLayer { edit: EditLayer }        // name "edit-layer", version 1
```

`ChangeDetail.EditLayer { target_id, target_kind, layer_index, before, after,
affected_instances }`:

- `target_kind` is `"type"` or `"element"`;
- `before` / `after` are the layer thickness in integer micrometres as decimal
  text for a thickness edit, or the material id for a material edit;
- `affected_instances` is the number of declared instances re-resolved for a
  type target (14 for `external-wall`), 0 for an authored element target;
- the before/after design digests are on the enclosing `ChangeSummary`.

`preview` / `commit` clone the building, resolve the target, read the before
value, apply `scarpa.assemblies.set_layer_thickness` /
`set_layer_material`, re-validate the candidate, enforce the capability budget
and record before/after design hashes. The input building is untouched; a
failed command returns a typed `SdkError` and no state.

## 6. CLI `edit-layer`

```
scarpa edit-layer BUILDING.json TARGET_ID LAYER_INDEX thickness VALUE_UM SAVED.json
scarpa edit-layer BUILDING.json TARGET_ID LAYER_INDEX material MATERIAL_ID SAVED.json
```

- `TARGET_ID`: a wall/column/slab type id (every instance re-resolves) or an
  authored `EnvelopeCoupled` element id.
- `LAYER_INDEX`: non-negative integer; out of range is a typed `InvalidModel`.
- `thickness VALUE_UM`: integer micrometres (`1..1e15`; `≤ 0` is
  `InvalidModel`, above `1e15` and stack totals above `1e15` are typed
  `Unsupported { feature: "layer edit" }`).
- `material MATERIAL_ID`: a declared material id (unknown is typed
  `UnknownId { kind: "material" }`).
- On success it writes the declared projection of the validated candidate to
  `SAVED.json` and prints one line:
  `Edited <building>: <type|element> <target> layer <i> thickness <before> ->
  <after> um; <n> affected instances; design <before> -> <after>; wrote
  <path>` (or `material <before> -> <after>`).
- A typed failure prints `scarpa edit-layer for <path>: <detail>` and writes
  no file. Wrong arity, a field other than `thickness|material`, a
  non-integer layer index, a non-integer thickness or an empty material id
  are usage errors (exit 2).

## 7. D5 evidence and the materials fixture

`examples/office-archetype-families-materials.scarpa.json` is the families
fixture (39 types / 479 instances, identical values) with declared densities
on its 7 materials: precast-concrete 2400, concrete 2400, insulation-wool 30,
gypsum 850, clear-glass 2500, screed 2100, waterproofing 1100 kg/m³ (worked
example values with the example provenance and a `.Density` `PropertyMetadata`
row with units `kg/m3`; illustrative, not product data). Its own digest is
`68bb92cbe527`. See
[docs/fixtures/office-archetype-families-materials.md](fixtures/office-archetype-families-materials.md)
for the committed renders, schedules, sheets, the edited state and the exact
before/after mass and volume deltas.

**D5 evidence.** Declared material counts and property values match the
reference (7 materials, conductivity/density per material); layer stacks and
assemblies are counted and matched for 39 types / 479 instances plus the
authored coupled wall; takeoff areas and volumes match the closed-form
reference exactly (acceptance A/B tables above) and mass matches
`net volume × layer share × density` to 1e-9 relative for all 360 geometry
elements of the materials fixture (wall-s-ground 26886.900 kg before → 26926.950 kg after the edit); the materials schedule total
volume equals Σ element net volumes and total mass equals Σ rows; an edited
layer changes geometry, quantities, schedules and renders atomically; and
every unsupported assembly is reported typed (table in §4.4). D5 moves to
**3**; D7 stays 3.

## 8. Honest limits

- **No formulas or expressions link thickness to layers.** A type's thickness
  *is* the sum of its layers; there is no parametric relation
  (`thickness = f(layers)` stays absent). Use `edit-layer`, not `edit-type`,
  to change a layer — `edit-type` still refuses `thickness`.
- **Only coupled build-ups are editable.** Wall/column/slab types with
  constant tiling stacks, and authored `EnvelopeCoupled` `Boundary` elements
  with datum NegativeY, Inward growth, the identity local frame and
  rectangular through-depth opening cuts. `FixedEnvelope` stacks, profile
  extrusions, curved elements, rotated frames and non-tiling stacks remain
  projected and refuse typed `Unsupported { feature: "layer edit" }`.
- **Declared room footprints do not auto-resize when a wall thickens.**
  Declared spaces are authored, not inferred (D3 unchanged): the families
  fixtures' 9510.3225 m² declared floor area is identical before and after
  the external-wall edit.
- **Mass uses declared density only.** No moisture, coatings, hardware,
  fixings, real product data or compliance classification is modelled; a
  material without a declared density has `not claimed` mass and the total
  mass is `not claimed`, never 0 and never a partial sum. Density is a
  declared material value — distributed density fields are refused typed.
- **No curtain-wall units, composite mechanics or variable-thickness layers.**
  A layer is one constant thickness; `MaterialStack` patch sampling and
  stripe/property fields stay outside the coupled edit surface.
- **U-value is the existing projected 1D kernel.** Family-resolved walls
  carry no thermal record or scenario in the fixtures, so the U-value check
  is on the coupled insulated-wall element (whose edit reproduces the
  scripted inspector's U exactly); a material swap changes U through the same
  kernel, never an annual-energy, moisture or thermal-bridge claim.
- **Cost and carbon are declared example factors, printed not gated.** There
  is no `set_material_property` in Phase 7 (bounded); cost/carbon stay as
  they are and print `not claimed` when a stack cannot be claimed.
- **Timings are one host's recording, not a benchmark claim** (see
  [docs/performance.md](performance.md) § Phase 7).
- **No new schema version and no migration.** The added fields are optional
  and omitted from JSON when absent, so every pre-Phase-7 model loads with an
  unchanged digest and byte-identical artifacts. A model that *declares* a
  density or classification is a Phase 7 (schema v6) model; there is no
  back-compat promise for older binaries reading it. Reading is asymmetric and
  fail-closed only through the metadata row: a Phase 6 binary refuses the
  committed materials fixture because its materials carry the `.Density`
  `PropertyMetadata` row (a `MaterialProperty` variant the older decoder does
  not know), whereas a schema-v6 file that declared `density_kg_m3` *without*
  that row would be accepted by the older binary and its density silently
  dropped — so declare the `.Density` metadata row whenever a density is
  declared (the generator does; `validate_material` enforces the row's units
  when present but does not yet require the row).
- **`classification` is free text.** It is never validated and never a
  compliance claim; no output presents it as a code-compliance result.

## 9. Validation

Native gates (see `BUILD.md` for exact commands):

- `blood pkg fetch` → 2 verified dependencies;
- `blood check --all-errors` → ok;
- `blood lint src tests` → 0 findings;
- `blood build -o build\scarpa-phase7.exe` → ok;
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 300`
  → **224 of 224 passed** (208 pre-existing + 16 Phase 7 tests; no pre-existing
  test weakened — the one existing assertion touched is the CLI `example`
  usage message in `tests/core-v2-fixtures/cli_fixture_tests.blood`, which
  gained the new `office-archetype-families-materials` example name, exactly
  as Phase 6 added `office-archetype-families`).

The sixteen Phase 7 tests cover: additive density/classification schema, unchanged
pre-Phase-7 digests and encodings, density bounds and non-finite rejection,
the `.Density` metadata units rule and distributed-density refusal; the
insulated-wall element edit against the scripted inspector oracle (geometry
tree, report equality, R/U exact, takeoff rows, repeat-edit byte identity,
tampered-stack and tampered-assembly refusals); the element material swap
(stack + assembly + U + mass); the families type edit (all acceptance B rows,
level totals, type rows, declared-floor invariance, byte-identical repeat,
CLI); slab and column type edits and a type material swap (stack, assembly,
mass, schedule, changed plan render); declared-density mass per element (1e-9
relative over all 360 geometry elements), wall-s-ground 26886.900 kg, panes included,
materials schedule totals reconciling to Σ element volumes and Σ rows, and the
`not claimed` negative controls (families fixture, one material missing, the
non-uniform wave-field roof); the materials schedule CLI/SVG/sheet panel
register counts (47 / 32 / 6) and fit; the committed Phase 7 artifacts
byte-identical to regeneration (renders, sheets, schedules, both JSONs, the
families A301 types sheet) with the existing families artifacts untouched;
typed refusals (instance-derived, ambiguous, opening/room types, unknown
target, out-of-range index, nonpositive and >1e15 thickness, unknown material,
FixedEnvelope, slab, profile, curved, rotated frame, non-constant thickness,
striped material, property field, literal-constant acceptance, non-Boundary,
through-depth cut, unattributed cavity); the SDK `edit-layer` v1 preview and
commit records, capability and budget refusals, CLI usage errors and typed
failures writing no file; and the layer read views.
