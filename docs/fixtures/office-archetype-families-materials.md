# Phase 7 parallel fixture: families re-expression with declared material densities — declared nominal model

**Status:** an **authored archetype — not a real named building and not a
survey** — the [families fixture](office-archetype-families.md) with **worked
example material densities** declared on its seven materials (schema v6,
additive). The densities are illustrative worked example values, not product
data and not compliance claims. It is a **parallel fixture**: the families
fixture (`a968fd79f198`), the authored office fixture (`5fe6c2ea5e38`) and
every other committed model and digest are re-pinned together by the Phase 8b
N1 datum correction (see [docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md));
quantities are unchanged. Consultant D-scoring is recorded: materials 3.00 (pack 2.56).

- Generator: `scarpa.examples.office_archetype_families_materials()`
  (`src/examples.blood`), emitted by
  `scarpa example office-archetype-families-materials examples/office-archetype-families-materials.scarpa.json`.
- Committed model: [`examples/office-archetype-families-materials.scarpa.json`](../../examples/office-archetype-families-materials.scarpa.json),
  schema version 6, design digest **`68bb92cbe527`** (re-pinned by the
  Phase 8b N1 correction; it was `8e51b9dae22a`).
- Committed **edited state**: [`examples/office-archetype-families-materials-edited.scarpa.json`](../../examples/office-archetype-families-materials-edited.scarpa.json),
  design digest **`b2d33cbd2e55`** (re-pinned; it was `76b900dadaa8`), produced by the one command
  `scarpa edit-layer examples/office-archetype-families-materials.scarpa.json external-wall 1 thickness 100000 examples/office-archetype-families-materials-edited.scarpa.json`.
- Declared content: **39 types and 479 instances**, identical to the families
  fixture type-for-type, instance-for-instance and value-for-value (the same
  generator output, the same resolved geometry, schedules and reports); only
  the seven materials declare `density_kg_m3`, a matching
  `PropertyMetadata { property: .Density, units: "kg/m3" }` row (the same
  example provenance as the conductivities) and the building id/name differ.
- Representation: every geometry source is **Nominal**; every register line
  is the nominal register (`FACTS 0 / DERIVED n / ESTIMATES 0; derived from
  the declared nominal model — not a survey and not the real building`).

## 1. Declared material densities (worked example values)

| Material | Conductivity W/(m·K) | Density kg/m³ | | Material | Conductivity W/(m·K) | Density kg/m³ |
| --- | ---: | ---: | --- | --- | ---: | ---: |
| `precast-concrete` | 1.400 | 2400 | | `concrete` | 1.600 | 2400 |
| `insulation-wool` | 0.035 | 30 | | `screed` | 0.900 | 2100 |
| `gypsum` | 0.250 | 850 | | `waterproofing` | 0.200 | 1100 |
| `clear-glass` | 0.960 | 2500 | | | | |

Every density is a declared material value only: never inferred from
conductivity, cost or carbon, never a moisture/product/compliance claim.

## 2. Committed outputs

All byte-checked against regeneration by `tests/phase7_tests.blood`:

- **Before the edit** (`office-archetype-families-materials-*`):
  - renders under [`docs/renders/`](../renders/):
    `office-archetype-families-materials-plan-ground.svg` (`plan:ground:1200`),
    `-section-y19m.svg` (`section:y:19000:-y`),
    `-elevation-minus-y.svg` (`elevation`, direction −Y),
    `-sheet-a101.svg` (A2, 1:250: ground plan, section y = 19 m, elevation −Y
    and the `schedule:materials` panel; register `DERIVED 50` = 3 view panels
    + 47 materials values);
  - schedules under [`docs/schedules/`](../schedules/):
    `office-archetype-families-materials-materials.{txt,svg}`
    (`DERIVED 47`), `-takeoff.txt` (`DERIVED 1840`), `-types.txt`
    (`DERIVED 119`, identical rows to the families type schedule).
- **After the edit** (`office-archetype-families-materials-edited-*`):
  - renders: `-plan-ground.svg`, `-section-y19m.svg`, `-sheet-a101.svg` (the
    same panels; after the Phase 8b N1 correction the 25 mm thicker wall bands
    grow **inward** — the plan stays on the 38 × 38 m frame with the Y
    dimension at 38.000 m and differs from the unedited plan on 50 of 575
    lines (100 diff entries); the section is unchanged apart from its model
    line, and the sheet's ground-plan bands, entrance swing leaf and arc,
    materials panel, title and model line change — no layer-band colour
    appears, see §4);
  - schedules: `-materials.{txt,svg}`, `-takeoff.txt` (identical rows to the
    pre-N1 edited state; only the model digest line differs).

The families fixture's A301 types schedule sheet
([`docs/renders/office-archetype-families-sheet-a301.svg`](../renders/office-archetype-families-sheet-a301.svg),
one `schedule:types` panel, 39 rows, register `DERIVED 119`) is committed as a
new artifact in the same pass; the existing families A101/A201 sheets and
schedules are untouched.

## 3. Materials takeoff — both fixtures, before the edit

`docs/schedules/office-archetype-families-materials-materials.txt` lists the
seven declared materials in declaration order and reconciles exactly:

| Material | Density kg/m³ | Total volume m³ | Mass kg | Cost | Embodied carbon kg CO2e |
| --- | ---: | ---: | ---: | ---: | ---: |
| `precast-concrete` | 2400.000 | 443.616 | 1064678.400 | 155265.600 | 48797.760 |
| `insulation-wool` | 30.000 | 942.814 | 28284.420 | 136890.535 | 21614.295 |
| `gypsum` | 850.000 | 125.792 | 106922.775 | 17145.180 | 7715.331 |
| `clear-glass` | 2500.000 | 36.014 | 90036.000 | 63025.200 | 12755.100 |
| `concrete` | 2400.000 | 3067.760 | 7362624.000 | 950825.200 | 321817.760 |
| `screed` | 2100.000 | 404.320 | 849072.000 | 141512.000 | 50540.000 |
| `waterproofing` | 1100.000 | 28.880 | 31768.000 | 28880.000 | 8664.000 |
| **Totals** | | **5049.196** | **9533385.595** | **1493543.715** | **471904.246** |

- Total volume 5049.196 m³ equals the sum of the 360 geometry elements' net
  evaluated volumes (opening infill panes are elements and included: the
  36.014 m³ `clear-glass` row is exactly the 121 panes; declared rooms own no
  geometry and contribute nothing). Total mass, cost and embodied carbon equal
  the sums of the rows.
- Per element, `ElementReport.mass_kg` equals Σ(layer volume × declared
  density) to 1e-9 relative for all 360 geometry elements (239 walls, columns and slabs plus 121 opening panes; 617 evaluated solids); `wall-s-ground` is
  `16.020 × (200/300 × 2400 + 75/300 × 30 + 25/300 × 850) = 26886.900 kg`.
- On the families fixture (no densities) every element `mass_kg` is absent,
  the mass column prints `not claimed`, the totals line prints
  `total mass not claimed` (never 0, never a partial sum) and the register
  reads `DERIVED 32`.

## 4. The edit: external-wall wool 75 → 100 mm

Command (the acceptance B edit, applied to the materials fixture):

```
scarpa edit-layer examples/office-archetype-families-materials.scarpa.json external-wall 1 thickness 100000 examples/office-archetype-families-materials-edited.scarpa.json
```

It prints `Edited office-archetype-families-materials: type external-wall
layer 1 thickness 75000 -> 100000 um; 14 affected instances; design
68bb92cbe527 -> b2d33cbd2e55`. Re-running the edit is byte-identical.

**Why this edit.** It is the same type-target edit the commission specifies
for acceptance B: one layer of the `external-wall` type changes (wool 75 →
100 mm), the type thickness becomes the layer sum (300 → **325 mm**), and all
14 instances re-resolve in one operation. Every coupled quantity moves
together with no second record: derived geometry depth, hosted ribbon-window
and door cuts, takeoff rows, level totals, type rows, materials volumes and
masses, and the drawn geometry and dimension numbers in the renders and
sheets (§"What the committed edited outputs show" below lists exactly what
changes in each committed file).

**Mass and volume deltas (materials fixture).**

| Quantity | Before | After | Delta |
| --- | ---: | ---: | ---: |
| `wall-s-ground` net volume (m³) | 16.020 | 17.355 | +1.335 |
| `wall-s-ground` concrete share (m³) | 10.680 | 10.680 | 0 (constant) |
| `wall-s-ground` wool share (m³) | 4.005 | 5.340 | +1.335 |
| `wall-s-ground` mass (kg) | 26886.900 | 26926.950 | +40.050 |
| `insulation-wool` total volume (m³) | 942.814 | 955.069 | +12.255 |
| `insulation-wool` mass (kg) | 28284.420 | 28652.070 | +367.650 |
| Total volume (m³) | 5049.196 | 5061.451 | +12.255 |
| Total mass (kg) | 9533385.595 | 9533753.245 | +367.650 |
| Total cost / total embodied carbon | 1493543.715 / 471904.246 | unchanged | 0 |

The `wall-s-ground` mass after is
`17.355 × (200/325 × 2400 + 100/325 × 30 + 25/325 × 850) = 26926.950 kg`:
the concrete and gypsum shares of the wall are constant (10.680 m³ and
1.335 m³) and only the wool share grows. The wool row grows by 12.255 m³, the
`external-wall` net volume delta of the 14 instances (159.315 − 147.060 m³),
and mass grows by 12.255 × 30 = 367.650 kg. Total cost and carbon are
per-face-area factors and the opaque face area (gross minus openings) is
unchanged, so they stay exactly as before.

**Takeoff rows that move** (`office-archetype-families-materials-edited-takeoff.txt`
differs from the before file on exactly 22 lines: the digest line, the 14
`external-wall` rows and the 7 level totals):

| Row | Before (gross / net / removed m³, plan m²) | After |
| --- | --- | --- |
| `wall-s-ground` | 37.620 / 16.020 / 21.600 / 11.400 | **40.755 / 17.355 / 23.400 / 12.350** |
| `wall-n-ground` and `wall-s-l1`…`wall-n-l6` | 37.620 / 10.080 / 27.540 / 11.400 | **40.755 / 10.920 / 29.835 / 12.350** |
| Level ground | net 659.375 m³, plan 1531.382 m² | **661.550 m³, 1533.282 m²** |
| Level l1–l6 | net 653.435 m³, plan 1531.382 m² | **655.115 m³, 1533.282 m²** |
| Level roof | 433.200 m³, 1444.000 m² | unchanged |

Type rows: `external-wall` 14 | 1755.600 | 147.060 → **159.315**;
`ribbon-window` 15 | 1258.200 | 377.460 → **408.915** (removed host volume);
`door-entrance` 1 | 7.200 | 2.160 → **2.340**; every other type row is
unchanged (the unedited takeoff and type rows are identical to the families
fixture's own). Declared room footprints do **not** auto-resize: the declared
floor area stays 9510.3225 m² (declared spaces are authored, not inferred —
D3 unchanged).

**What the edit does to the solids, stated exactly.**

- `external-wall` layer 1 is the type's second layer; the type's datum face is
  its local −Y face (the `precast-concrete` outer leaf), which stays fixed.
  All 14 instances grow by 25 mm on their local inward (+y) side; no element
  is moved, deleted or duplicated, and each thickened wall is still one
  convex rectangular prism whose own taken-off volume counts the extra
  25 mm once.
- The envelope instances carry their type datum at the **exterior** face on
  every side (Phase 8b N1, see [office-archetype-families.md](office-archetype-families.md)
  and [docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md) §2.2):
  `wall-s-*` at origin (0, 0) yaw 0 (datum y = 0), `wall-n-*` at origin
  (38.0, 38.0) yaw 180 (datum y = 38.0, local +v grows −y), `wall-w-*` at
  (0, 37.7) yaw 270 (datum x = 0), `wall-e-*` at (38.0, 0.3) yaw 90 (datum
  x = 38.0). The correction moved no world box: the edited-state volumes and
  areas are identical to the pre-N1 edited state.
- `wall-s-*` grow inward into the plate: outer footprint y 0..0.300 →
  y 0..0.325. The `external-return-wall` instances are not edited and still
  run y 0.3..37.7 at x 0..0.3 (`wall-w-*`) and x 37.7..38.0 (`wall-e-*`), so at
  the two **south** corners each return-wall end now lies 25 mm inside the
  thickened south wall's footprint — a 0.30 m × 0.025 m × 3.3 m per-storey
  overlap of the two wall solids at each south corner (they remain
  face-coincident at the outer corner planes).
- `wall-n-*` grow **inward** from the exterior north face: outer footprint
  y 37.700..38.000 → **y 37.675..38.000** — no protrusion past the 38 m plate.
  The two **north** corners now overlap the return-wall ends by the same
  0.30 m × 0.025 m × 3.3 m prism (y 37.675..37.700 at x 0..0.3 and
  x 37.7..38.0). The walls are not mitred or joined: the four corner
  overlaps are 0.02475 m³ each per storey (0.099 m³ per storey, 0.693 m³ over
  seven storeys), each wall's own taken-off volume counting its prism once, so
  a corner prism is counted twice in the level totals. (Before the N1
  correction the edited state overlapped at the two south corners only and
  left `wall-n-*` face-coincident with the return ends while protruding 25 mm
  past the plate; the unedited fixture has no overlaps — the walls meet
  face-to-face.)
- No other solid is affected: slabs, columns, partitions, core, openings,
  panes and rooms are identical, and wall/slab faces remain coincident at the
  storey datums. The renderer's axis-path BSP is exact for axis-aligned
  overlapping projections, so intersecting wall solids still draw in the
  correct visibility order.

**What the committed edited outputs show (and do not show).** The family
walls come from a `FixedEnvelope` (projected) type, so every wall cut face
draws in the neutral cut-poche colour `#B9C0C7` (74 of the 75 plan polygons;
the ground slab is the 75th) and the plan legend lists one material only
(`concrete`, the slab): **no layer-band colour exists in any committed
Phase 7 render**, so nothing in them displays the 200 / 75 / 25 →
200 / 100 / 25 mm build-up. (The committed edited state is a thickness edit;
note that a type *material* swap leaves cut faces neutral too but recolours
the −Y datum face in the `elevation:-y` view, which is drawn as a surface
patch coloured by layer 0 — see [docs/phase7-assemblies.md](../phase7-assemblies.md)
§4.2 for the measured numbers.) What changes in the committed files is
geometry and the numbers that follow it (one diff convention throughout: a
changed line is one removed + one added line entry, quoted as changed lines of
total lines (diff entries)):

- `-plan-ground.svg`: the fitted plan keeps its frame and scale (bbox
  38 × 38 × 25.5 m before and after; both dimension labels read `38.000 m`;
  scale 10 m = 120.4 px, i.e. 12.04 px/m); it differs from the unedited plan
  on **50 of its 575 lines** (100 diff entries): the 10 cut polygons and 38
  edge lines of the thickened south and north wall bands (each band 0.325 m
  instead of 0.300 m, **3.61 → 3.91 px** at the fitted scale — north band
  y 136.42..140.03 → 136.42..140.33, south inner outline y 590.39 → 590.09,
  +0.30 px = 0.025 m × 12.04 px/m), the entrance door's swing arc path
  (0.30 px: the swing hinges on the south wall's inner face, which moves
  25 mm inward) and the model line (digest `b2d33cbd2e55`, bbox). Before the
  N1 correction the edited plan re-centred and rescaled around a
  38 × 38.025 m bbox, so 517 of 575 lines differed (1034 diff entries) and the
  Y dimension read `38.025 m`.
- `-section-y19m.svg`: 1 of its 2236 lines differs (2 diff entries) — the
  model line (digest `b2d33cbd2e55` and bbox); the drawn section is unchanged,
  because `wall-n-*` lies on the viewer side of the y = 19 m plane (looking
  toward −Y) and is removed.
- `-sheet-a101.svg` (A2, 1:250): differs from the unedited materials sheet on
  **56 of its 5941 lines** (112 diff entries): the ground-plan panel's
  thickened wall bands (1.2 → 1.3 mm on paper), the entrance door's swing leaf
  and arc (the south wall's inner face moves 25 mm inward, 0.1 mm on paper),
  the materials panel rows and totals (wool 942.814 → 955.069 m³ and 28284.420
  → 28652.070 kg; totals 5049.196 → 5061.451 m³ and 9533385.595 →
  9533753.245 kg; cost and carbon unchanged), the title and the model line
  (digest `b2d33cbd2e55`). The section and elevation panels are byte-identical
  and the Y dimension cell reads `38.000 m` (before the correction the whole
  ground-plan panel re-centred 0.05 mm — 510 of 5941 lines differed, 1020 diff
  entries — and the Y dimension cell read `38.025 m`).

## 5. Honest limits

- **Illustrative densities.** The seven values are worked example inputs with
  the example provenance, not manufacturer/product data, not a fire or
  environmental classification (`classification` is a free-text declared
  code, never a compliance claim) and not a moisture/coatings/hardware model.
- **Mass and volumes are closed-form layer shares of uniform constant
  stacks.** Distributed thickness, striped material or property fields (a
  non-uniform stack) are not claimed: the wave-field roof prints `not claimed`
  for every material and every total.
- **No constraints.** The return walls do not move when the south wall
  thickens (see §4); declared room footprints do not resize; the edit moves
  exactly what the type owns.
- **This fixture has no thermal record or scenario**, so no U-value is
  claimed here; the U-value edit check is on the coupled insulated-wall
  element ([docs/phase7-assemblies.md](../phase7-assemblies.md) §4.5).
- **One host's timing recording** for the edit and the materials schedule is
  in [docs/performance.md](../performance.md) § Phase 7 — not a benchmark
  claim.
