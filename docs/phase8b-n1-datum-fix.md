# Phase 8b (N1): envelope wall datum orientation correction — GP-03 office, families and materials fixtures

**Status:** one bounded fixture correction (the Staff Architect's N1 finding,
brief §8.2(d)). **Schema stays v6; no engine code changes** — the only source
change is example data in `src/examples.blood`. The four GP-03 digests and
every dependent committed artifact are re-pinned; quantities are unchanged
(proof in §4). **Staff Architect A7 review: re-affirmed** for the re-pinned
digests at the PR #14 review (head `b09fdf11`; N1 closed), after the earlier
A7 ACCEPTs recorded against the previous digests (see
[docs/fixtures/office-archetype.md](fixtures/office-archetype.md) §4 and
[docs/fixtures/office-archetype-families.md](fixtures/office-archetype-families.md));
Consultant D-scoring is recorded (materials 3.00, office 2.63, families 2.89, pack 2.56). The successor commit after that review is
documentation-only (numeric and wording corrections in the docs; no code,
fixture, artifact or test change).

## 1. The finding (N1)

The GP-03 authored office and its families / materials siblings placed
`wall-n-*` at y = 37.7 with yaw 0 and `wall-e-*` at x = 37.7 with yaw 270 with
the wall-type datum (local −Y face; first declared layer =
`precast-concrete` cladding) on the **room** side:

- the north and east envelope stacks read **inside-out** — cladding on the
  room side, gypsum lining on the exterior side;
- the north windows' infill panes sit at the room-side face while the south
  panes sit at the exterior face;
- the Phase 7 acceptance-B edit (external-wall wool 75 → 100 mm) grew
  `wall-n-*` **outward**, 25 mm past the 38 m plate (the "north wall protrudes
  25 mm" note was the symptom).

The layer materials and thicknesses are unchanged (the same 200 / 75 / 25 mm
layers); what was wrong was where the declared datum face and the growth
direction sat. The authored `wall-n-*` / `wall-e-*` stacks are re-declared
lining-first and the family envelope instances are re-placed (§2).

## 2. The fix

### 2.1 The authored office — `office_archetype()` (`src/examples.blood`)

The authored `FixedEnvelope` vertical host datum is the wall box's **local −Y
face** (`SourceRecipe.datum = NegativeY`, frame identity; schema v6 accepts
only a −Y vertical host datum — `InvalidModel` "host datum/surface mismatch"
for anything else, `Unsupported` "non-default host-face quantities" for a
non-−Y datum). The layers are declared from that datum inward (+Y).

| Wall | World box | −Y datum face | Exterior face | Stack (datum → inward) |
| --- | --- | --- | --- | --- |
| `wall-s-*` | x 0..38, y 0..0.3 | y = 0 (exterior south) | the datum face | `precast-concrete 200 / insulation-wool 75 / gypsum 25` (unchanged) |
| `wall-w-*` | x 0..0.3, y 0.3..37.7 | y = 0.3 (its south end) | x = 0 (−x elevation side, neutral) | `precast-concrete 200 / insulation-wool 75 / gypsum 25` (unchanged) |
| `wall-n-*` | x 0..38, y 37.7..38.0 | y = 37.7 (**room side**) | y = 38.0 (the opposite face) | **reversed:** `gypsum 25 / insulation-wool 75 / precast-concrete 200` |
| `wall-e-*` | x 37.7..38.0, y 0.3..37.7 | y = 0.3 (its south end) | x = 38.0 (+x elevation side, neutral) | **reversed:** `gypsum 25 / insulation-wool 75 / precast-concrete 200` |

So from the datum face the north stack now reads lining → wool → cladding
(gypsum at the room-side −Y datum, `precast-concrete` last on the exterior
side), and the east stack carries the same lining-first declaration; the
south and west stacks keep the cladding first at the −Y face, which for the
south wall *is* the exterior face. The assembly layer references and the
material stack carry the same order; the material multiset and every volume
and area are unchanged.

Honest limit (unchanged engine rule): a `FixedEnvelope` stack colours only its
declared −Y datum face; a vertical host datum can be **only** −Y. For the
Y-long return walls (`wall-w-*`, `wall-e-*`) that datum face is the wall's
south end face, not a facade face, so their stacks run along the wall length
(from the south end), not across the 0.3 m thickness: the east reversal is a
declaration-order change only, and no through-thickness return-wall stack
exists in v6. The faces at x = 0 and x = 38.0 (the −x and +x elevation sides,
by the `ElevationSide` outward-normal convention) are ±X cut faces and draw
neutral in every committed view (Phase 4 recorded limit).

### 2.2 The families and materials fixtures — placements in `office_archetype_families()`

The family wall type's datum is its local −Y face (local v = 0) with the
thickness growing along local +v; the type stack is cladding-first
(`precast-concrete 200 / insulation-wool 75 / gypsum 25`, unchanged). The
envelope instances are re-placed so the datum face is the exterior face on
every side and the thickness grows inward:

| Instance | Origin (x, y) | Yaw (millidegrees) | Local +u / +v map to | Re-placed world box | Datum face | Grows |
| --- | --- | --- | --- | --- | --- | --- |
| `wall-s-*` | (0, 0) | 0 | +X / +Y | x 0..38.0, y 0..0.300 | y = 0 (south exterior) | +y (inward) |
| `wall-n-*` (was (0, 37.7), yaw 0) | **(38.0, 38.0)** | **180000** | −X / −Y | x 0..38.0, y 37.700..38.000 | **y = 38.0 (north exterior)** | −y (inward) |
| `wall-w-*` | (0, 37.7) | 270000 | +Y / +X | x 0..0.300, y 0.3..37.7 | x = 0 (west exterior) | +x (inward) |
| `wall-e-*` (was (37.7, 37.7), yaw 270) | **(38.0, 0.3)** | **90000** | +Y / −X | x 37.700..38.000, y 0.3..37.7 | **x = 38.0 (east exterior)** | −x (inward) |

- The **world boxes are identical** to the Phase 6 placements
  (`scarpa.contracts.rotate_xy_um`: yaw 180 maps (u, v) → (−u, −v); yaw 90
  maps (u, v) → (−v, u); yaw 270 maps (u, v) → (v, −u)), so every resolved
  prism, opening cut, pane, volume, area and schedule row is unchanged.
- `wall-e-*` is placed at origin (38.0, 0.3) with **yaw 90**, not yaw 270 at
  x = 38.0 as the brief's shorthand suggested: under the engine's rotation
  convention yaw 270 maps local +v (the growth axis) to world +X, so origin
  (38.0, 37.7) yaw 270 would give the box x 38.0..38.3 (outside the plate) and
  a thickness edit would grow it further outward. Yaw 90 at (38.0, 0.3) gives
  the committed box x 37.7..38.0, datum x = 38.0 and inward growth.
- `wall-n-*` at yaw 180 is a half-turn host: allowed to carry opening
  instances (`validate_instances`: normalized host yaw 0 or 180 only). The
  opening cut and the infill pane derive from the baked world box, so they
  are unchanged.
- Quarter-turn placements (0/90/180/270) are baked into exact world
  rectangles with the identity local frame (`scarpa.families.derive_wall`, a
  Phase 6 property unchanged here). The **placement frame** is the wall
  type's datum; the resolved component's declared datum stays the world −Y
  face. A future layer-band cut (Phase 9) must therefore anchor on the
  instance placement frame to draw the north/east bands from the exterior
  face. This is recorded as a Phase 9 consideration, not a change here.
- The types, counts (39 types / 479 instances), openings (121), declared
  spaces (119) and the materials fixture's densities are unchanged. The
  materials fixture calls `office_archetype_families()`, so it inherits the
  placements; its committed edited state is the same one-command edit of the
  new unedited fixture.

### 2.3 What did not change (the residual, stated honestly)

- **The north window glass is still at the room-side face.** The infill pane
  sits flush at the host prism's world −Y face (`derive_opening` and
  `apex_wall` both place the pane at the host box's min-y face): south glass
  y 0..0.024 (exterior), north glass y 37.700..37.724 (the room side of
  wall-n). The caption therefore reads `flush at declared host datum (-Y)`
  for both — evaluated, never presumed exterior (Phase 1 honesty rule).
  Moving the north panes is an engine pane-rule change and is **out of N1
  scope** (no engine changes); recorded as a follow-up.
- **The committed elevations draw the same polygons and colours as before.**
  A `FixedEnvelope` face carries a projected-field patch on its declared −Y
  datum face, coloured by the **thickest layer** at the patch midpoint (the
  caption legend reads `FixedEnvelope datum = thickest layer`), so the
  stack-order reversal leaves the drawn colours unchanged (the 200 mm precast
  leaf is the thickest layer on every envelope wall, before and after).
  Measured in the committed office, families and materials
  `elevation-minus-y` SVGs — byte-identical to `main` apart from the model
  line: 617 visible polygons, `precast-concrete` 75, `gypsum` 70,
  `clear-glass` 121 (the opening infill panes), `concrete` 343 and 8 neutral
  (`#B9C0C7`, the slab edges); the legend lists only those emitted colours —
  **no `insulation-wool` colour is emitted**. The `+y`, `+x` and `-x`
  elevations are entirely neutral `#B9C0C7` (617 visible faces each) before
  and after; all four elevations change only in the model
  line (digest). The inside-out N/E stacks were a declared-stack / placement
  defect that would have surfaced in the Phase 9 layer-band cuts — which is
  why §8.2(d) sequenced N1 before Phase 9.
- No schema change; no change to `scarpa.families` (`validate_instances`,
  `derive_wall`, `derive_opening`, `resolve`), `scarpa.scene`,
  `scarpa.render`, `scarpa.sheet`, `scarpa.quantities`, `scarpa.assemblies`,
  `scarpa.schedules`, `scarpa.sdk`, `scarpa.main` or `scarpa.ifc`; the IFC
  import is untouched. The only source file changed is `src/examples.blood`
  (example generators).

## 3. Digests re-pinned

| Fixture / state | Old digest | New digest |
| --- | --- | --- |
| `examples/office-archetype.scarpa.json` | `d9cc30dad950` | **`5fe6c2ea5e38`** |
| `examples/office-archetype-families.scarpa.json` | `af1bf84b6a8b` | **`a968fd79f198`** |
| `examples/office-archetype-families-materials.scarpa.json` | `8e51b9dae22a` | **`68bb92cbe527`** |
| `examples/office-archetype-families-materials-edited.scarpa.json` | `76b900dadaa8` | **`b2d33cbd2e55`** |
| families after `external-wall` wool 75 → 100 mm edit (not committed) | `6597577c9b3f` | **`5cbad119c428`** |
| families after `external-wall` layer 0 precast-concrete → concrete swap (not committed, not quoted in the repo) | `f70e6cd822db` | **`6ffc99cd040d`** |
| insulated-wall after the element edit (`wall-south` wool 200 mm) | `40d53fa47d5c` | `40d53fa47d5c` (unchanged — insulated-wall is not touched) |

Every other committed digest is unchanged: `insulated-wall 6b222819a37c`,
`wave-field 7577213a4a30`, `layered-wall 12c091dbb8d0`,
`highrise eb6bdb1c8aa1`, `ordinary-house 13be9e55ca69`, `HAPCo 5edc9313d1a6`,
`school 4f44c95cbe1a`.

## 4. Quantity invariance — proof

All four fixtures were regenerated from the edited generators and compared,
row for row, against the committed main (`9dc3606`) models:

| Fixture | spaces | openings | takeoff | types | materials | instances |
| --- | --- | --- | --- | --- | --- | --- |
| office | identical except the model digest line | identical except the model line | identical except the model line | — | identical except the model line (generated check) | — |
| families | identical except the model line | identical except the model line | identical except the model line | identical except the model line | identical except the model line | **only** the 14 `wall-n-*` and 14 `wall-e-*` rows differ, in the origin and yaw columns only (area / volume columns identical) |
| materials | identical except the model line | identical except the model line | identical except the model line | identical except the model line | identical except the model line | same 28 rows |
| materials-edited | identical except the model line | identical except the model line | identical except the model line | identical except the model line | identical except the model line | same 28 rows |

("identical except the model line" = one changed line: `Model: schema v6 |
design <digest> | units …`.)

Element reports (`scarpa.quantities.element_report`) for all 360 geometry
elements of the authored office and the families fixture are equal field for
field — volume, removed volume, plan area, surface area, openings, hashes —
with exactly one declared difference: the `material_ids` **order** of the 14
authored north/east envelope walls (`wall-n-*`, `wall-e-*`), which the
authored fixture declares lining-first at its −Y datum while the families
type stack is cladding-first at the placed exterior datum. `tests/phase6_tests.blood`
asserts that declared difference and equality of every other field;
`tests/phase8b_tests.blood` asserts the stack orders and placements and
re-checks the key quantities.

Invariants compared and found identical:

- Declared floor area **9510.3225 m²** (119 spaces, 17 per storey);
  GIA **9791.320**, NIA **8671.7225**, NIA:GIA **88.57 %**.
- Openings: 121 rows (15 windows, 106 doors, 1500.600 m²), every row
  identical.
- Takeoff: all element rows and level totals identical (including
  `wall-s-ground` 37.620 / 16.020 / 21.600 / 11.400, `wall-n-ground`
  37.620 / 10.080 / 27.540 / 11.400, level ground net 659.375 m³ / plan
  1531.382 m², l1–l6 653.435 / 1531.382, roof 433.200 / 1444.000).
- Types (39 rows): `external-wall 14 | 1755.600 | 147.060`,
  `ribbon-window 15 | 1258.200 | 377.460`, doors 49/28/7/21/1, rooms,
  columns, slabs — identical.
- Materials (7 rows): `precast-concrete 443.616 m³ / 1064678.400 kg`,
  `insulation-wool 942.814 / 28284.420`, `gypsum 125.792 / 106922.775`,
  `clear-glass 36.014 / 90036.000`, `concrete 3067.760 / 7362624.000`,
  `screed 404.320 / 849072.000`, `waterproofing 28.880 / 31768.000`; totals
  **5049.196 m³ / 9533385.595 kg / 1493543.715 / 471904.246 kg CO2e**.
- Edited state rows: `external-wall 14 | 1755.600 | 159.315`,
  `ribbon-window 15 | 1258.200 | 408.915`, `door-entrance 1 | 7.200 | 2.340`;
  wool **955.069 m³ / 28652.070 kg**; totals **5061.451 m³ / 9533753.245 kg**
  (cost and carbon unchanged); level ground 661.550 m³ / 1533.282 m²,
  l1–l6 655.115 / 1533.282; declared floor 9510.3225 m² unchanged.

## 5. Geometry consequences of the Phase 7 B-edit after the fix

The acceptance-B edit `scarpa edit-layer examples/office-archetype-families-materials.scarpa.json
external-wall 1 thickness 100000 …` now grows **inward on all four sides**
(`external-wall` instances are `wall-s-*` and `wall-n-*`; the return walls are
the unedited `external-return-wall` type):

| Instance | Before the edit | After the edit | Growth |
| --- | --- | --- | --- |
| `wall-s-*` | y 0..0.300 | y **0..0.325** | +y, inward |
| `wall-n-*` | y 37.700..38.000 | y **37.675..38.000** | −y, inward (no protrusion) |
| `wall-w-*`, `wall-e-*` | x 0..0.300 / 37.700..38.000, y 0.3..37.7 | unchanged | — |

- **Overall bbox after the edit: 38 × 38 × 25.5 m** (it was 38 × 38.025 ×
  25.5 m: the north wall protruded 25 mm). Both overall dimensions read
  `38.000 m` (the Y dimension read 38.025 m before).
- **Corner overlaps (edited state), stated exactly.** The walls are not
  mitred or joined; each instance is its own rectangular prism. After the
  edit the thickened `wall-s-*` and `wall-n-*` overlap the return-wall ends
  at all four corners of every storey, each a 0.30 m × 0.025 m × 3.3 m prism
  (0.02475 m³):

  | Corner | Overlap prism (per storey) | Volume per storey |
  | --- | --- | ---: |
  | SW (`wall-s` × `wall-w`) | x 0..0.300, y 0.300..0.325, z 0..3.3 | 0.02475 m³ |
  | SE (`wall-s` × `wall-e`) | x 37.700..38.000, y 0.300..0.325, z 0..3.3 | 0.02475 m³ |
  | NW (`wall-n` × `wall-w`) | x 0..0.300, y 37.675..37.700, z 0..3.3 | 0.02475 m³ |
  | NE (`wall-n` × `wall-e`) | x 37.700..38.000, y 37.675..37.700, z 0..3.3 | 0.02475 m³ |

  That is 0.099 m³ double-counted per storey, 0.693 m³ over the seven
  storeys: each wall's own taken-off volume counts its prism once, so a
  corner prism is counted twice in the level totals. The unedited fixture
  has no overlaps (the walls meet face-to-face). Before this correction the
  edited state overlapped at the two south corners only and left the north
  wall face-coincident with the return ends while protruding 25 mm.
- **Committed edited renders.** Line-diff counts below use one convention: a
  changed line is one removed + one added line entry (a positional compare
  with no sync window), quoted as changed lines of total lines (diff entries).
  `…-materials-edited-plan-ground.svg` now differs from the unedited plan on
  **50 of its 575 lines** (100 diff entries; before the correction: 517 of
  575 lines, 1034 entries, because the fitted plan re-centred and rescaled
  around the 38 × 38.025 m bbox): the fitted frame does not move (geometry
  x 235.70..693.29, y 136.42..594.00 px; scale 10 m = 120.4 px, i.e.
  12.04 px/m); 10 cut polygons and 38 edge lines of the thickened south and
  north wall bands change — each band 0.300 → 0.325 m, i.e. **3.61 → 3.91 px**
  (north band y 136.42..140.03 → 136.42..140.33; south inner outline
  y 590.39 → 590.09; +0.30 px = 0.025 m × 12.04 px/m) — the entrance door's
  swing arc path moves 0.30 px (the swing hinges on the south wall's inner
  face, which moves 25 mm inward), and the model line carries digest
  `b2d33cbd2e55` and `bbox 38 x 38 x 25.5 m`. Both dimension labels read
  `38.000 m`.
- `…-materials-edited-section-y19m.svg`: 1 of its 2236 lines differs (2 diff
  entries) — the model line (`wall-n-*` lies on the viewer side of the y = 19 m
  plane and is removed; the drawn section is unchanged).
- `…-materials-edited-sheet-a101.svg` (A2, 1:250): differs from the unedited
  materials sheet on **56 of its 5941 lines** (112 diff entries; before the
  correction: 510 of 5941 lines, 1020 entries): the ground-plan
  panel's thickened wall bands (1.2 → 1.3 mm on paper) and the entrance
  door's swing leaf and arc (the south wall's inner face moves 25 mm inward,
  0.1 mm on paper), the materials panel rows and totals (insulation-wool
  942.814 → 955.069 m³ and 28284.420 → 28652.070 kg; totals 5049.196 →
  5061.451 m³ and 9533385.595 → 9533753.245 kg; cost and carbon unchanged),
  the title and the model line (digest `b2d33cbd2e55`). The section and
  elevation panels are unchanged; the Y dimension cell reads `38.000 m`.

## 6. Regenerated artifacts (57 files, byte-identical to regeneration)

- **Examples (4):** `office-archetype`, `office-archetype-families`,
  `office-archetype-families-materials` (generator output) and
  `office-archetype-families-materials-edited` (the one-command edit of the
  new unedited fixture).
- **Renders and sheets (30: 23 diagnostic renders + 7 sheets):** office × 9
  renders + 2 sheets (`A101`, `A201`); families × 9 renders + 3 sheets
  (`A101`, `A201`, `A301`); materials × 4 (plan-ground, section-y19m,
  elevation-minus-y, sheet-a101); materials-edited × 3 (plan-ground,
  section-y19m, sheet-a101).
- **Schedules (23):** office spaces/openings/takeoff × {txt, svg} (6);
  families spaces/openings/takeoff/types/instances × {txt, svg} (10);
  materials materials × {txt, svg} + takeoff.txt + types.txt (4);
  materials-edited materials × {txt, svg} + takeoff.txt (3).

4 examples + 30 renders and sheets + 23 schedules = **57 files** (measured
with `git diff --name-only 9dc3606..HEAD -- examples docs/renders
docs/schedules`).

Every other committed artifact in `docs/renders/` and `docs/schedules/` is
unchanged (the school, HAPCo, ordinary-house, wave-field, wall, layered,
highrise renders/schedules/sheets).

## 7. Tests

- Digests re-pinned in `tests/phase5_tests.blood`, `tests/phase6_tests.blood`,
  `tests/phase7_tests.blood`, `tests/phase8_tests.blood` (the four fixtures
  and the families edit digest).
- `tests/phase6_tests.blood`: the element-for-element comparison keeps every
  field equal and now asserts the one declared difference (the 14 north/east
  envelope stacks' `material_ids` order — authored lining-first at the −Y
  datum, families cladding-first at the exterior datum).
- `tests/phase7_tests.blood` acceptance-B edit test: wall-n-ground now grows
  inward (y 37.675..38.0), wall-e-ground is asserted untouched, and the
  baked quarter-turn component frame (identity local frame) is asserted
  separately from the unchanged placement frame (wall-s-* yaw 0, wall-n-*
  yaw 180).
- **New `tests/phase8b_tests.blood` (3 tests):**
  1. authored office: wall-n-*/wall-e-* stacks are `gypsum, insulation-wool,
     precast-concrete` (cladding last on the exterior side), wall-s-*/wall-w-*
     keep the cladding first at the −Y datum face; assembly references agree;
     volumes unchanged; the north/south pane positions are recorded as
     measured;
  2. families and materials: every envelope instance's placement frame puts
     the type datum (local v = 0, layer 0 `precast-concrete`) on the exterior
     plane of the 38 × 38 m plate — south (0, 0) yaw 0 / north (38, 38) yaw
     180 / west (0, 37.7) yaw 270 / east (38.0, 0.3) yaw 90 — and the
     thickness grows inward; placed boxes equal the Phase 6 world boxes;
     volumes, takeoff rows, declared floor 9510.3225 m², 121 openings
     unchanged;
  3. the committed edited fixture is the one-command edit of the committed
     materials fixture; wall-s grows to y 0..0.325, wall-n inward to
     y 37.675..38.0, wall-e untouched at x 37.7..38.0; the scene bbox stays
     0..38 × 0..38 × −0.3..25.2 m (38 × 38 × 25.5 m); both dimensions read
     38.000 m; the Phase 7 edited quantities are unchanged.

## 8. Verification

- `blood check --all-errors` → `ok: check`
- `blood lint src tests` → `ok: 0 lint findings`
- `blood build -o build\scarpa-n1.exe` → `ok: built scarpa.cli.main`
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 300`
  → **238 of 238 passed** (the 235 pre-existing tests plus 3 new
  `tests/phase8b_tests.blood` tests); the committed renders, schedules,
  sheets and examples are byte-checked against regeneration inside the suite.
- `insulated-wall` run/replay byte-identical (journal sha256 `895777CDB97D38FB…`,
  saved building `A7E16233E6B800AE…`; replay reproduces both; a repeat run is
  byte-identical).
- All 7 committed examples regenerate byte-identical through `scarpa example`
  (wave-field-roof, ordinary-house, hapco-house-26-4, school-archetype,
  office-archetype, office-archetype-families,
  office-archetype-families-materials) and the edited materials state through
  the one `scarpa edit-layer` command.

The exact head SHA and the full gate table are in the PR body.
