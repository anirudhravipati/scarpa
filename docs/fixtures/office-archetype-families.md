# GP-03 families re-expression: authored UK mid-rise office archetype as types and instances — declared nominal model

**Status:** an **authored archetype — not a real named building and not a
survey** — re-expressed as parametric **element types and family instances**
(schema v6). It is a **parallel fixture** to the committed authored office
fixture ([office-archetype.md](office-archetype.md)); that model, its digest
`5fe6c2ea5e38` and its committed artifacts are the same parallel fixture (both
re-pinned together by the Phase 8b N1 datum correction — see
[docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md)). **Staff Architect
A7 review: ACCEPT** (stands at `main` `3243126`, digest `af1bf84b6a8b`;
**re-affirmed for the re-pinned digest `a968fd79f198`** at the PR #14 review,
head `b09fdf11`, N1 closed);
Consultant D-scoring is recorded: families 2.89 (pack 2.56). Phase 7 adds a materials-density sibling of this fixture and the
coupled layer-edit surface — see
[docs/fixtures/office-archetype-families-materials.md](office-archetype-families-materials.md)
and [docs/phase7-assemblies.md](../phase7-assemblies.md).

- Generator: `scarpa.examples.office_archetype_families()` (`src/examples.blood`),
  emitted by `scarpa example office-archetype-families examples/office-archetype-families.scarpa.json`.
- Committed model: [`examples/office-archetype-families.scarpa.json`](../../examples/office-archetype-families.scarpa.json),
  schema version 6, design digest **`a968fd79f198`** (re-pinned by the
  Phase 8b N1 datum correction; it was `af1bf84b6a8b`).
- Representation: every geometry source is **Nominal** (resolution produces
  `Nominal` geometry); no `source_facts` ledger is permitted on a nominal
  model. Every register-carrying output prints `FACTS 0 / DERIVED n /
  ESTIMATES 0; derived from the declared nominal model — not a survey and not
  the real building`.
- Declared content: **39 element types** and **479 family instances** (every
  element in the resolved model is instance-derived; the declared store is
  empty — no authored entity).
- Committed outputs (byte-checked against regeneration by
  `tests/phase6_tests.blood`):
  - renders under [`docs/renders/`](../renders/):
    `office-archetype-families-plan-ground.svg` (`plan:ground:1200`),
    `-plan-l1.svg`, `-plan-l6.svg`, `-section-y19m.svg` (`section:y:19000:-y`),
    `-section-x13m5.svg` (`section:x:13500:-x`),
    `-elevation-minus-y.svg`, `-elevation-plus-y.svg`, `-elevation-plus-x.svg`,
    `-elevation-minus-x.svg`, `-sheet-a101.svg` and `-sheet-a201.svg` (the same
    panel specs as the authored office sheets);
  - schedules under [`docs/schedules/`](../schedules/):
    `office-archetype-families-spaces.{txt,svg}`, `-openings.{txt,svg}`,
    `-takeoff.{txt,svg}`, `-types.{txt,svg}` and `-instances.{txt,svg}`.
  - Phase 7 adds one committed sheet for this fixture:
    `office-archetype-families-sheet-a301.svg` (A2, one `schedule:types`
    panel listing all 39 types and 479 instances; register `DERIVED 119` =
    3N+2). The A101/A201 sheets and every schedule above are byte-identical to
    their Phase 6 bytes.

## 1. Types (39)

Every type is a named parameter record of bounded integer micrometres (no
formulas, no expressions, no constraints — see
[docs/phase6-families.md](../phase6-families.md) §8).

### Walls and partitions (15 types, 175 instances)

All are `WallType { kind, length_um, thickness_um, height_um, layers, datum: LevelBase, environment }`
with the listed constant stack (each stack sums to the type thickness).

| Type id | Boundary kind | Length m | Thickness m | Height m | Material stack (mm) | Env | Instances |
| --- | --- | ---: | ---: | ---: | --- | --- | ---: |
| `external-wall` | Wall | 38.000 | 0.300 | 3.300 | precast-concrete 200 / insulation-wool 75 / gypsum 25 | Exterior | 14 |
| `external-return-wall` | Wall | 37.400 | 0.300 | 3.300 | precast-concrete 200 / insulation-wool 75 / gypsum 25 | Exterior | 14 |
| `core-wall` | Wall | 20.000 | 0.300 | 3.300 | concrete 300 | Interior | 14 |
| `core-wall-return` | Wall | 11.400 | 0.300 | 3.300 | concrete 300 | Interior | 14 |
| `meet-partition` | Partition | 4.700 | 0.150 | 3.000 | gypsum 110 / insulation-wool 40 | Interior | 21 |
| `meet-front-partition` | Partition | 18.450 | 0.150 | 3.000 | gypsum 110 / insulation-wool 40 | Interior | 7 |
| `core-partition-9300` | Partition | 9.300 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-8100` | Partition | 8.100 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-8800` | Partition | 8.800 | 0.200 | 3.000 | concrete 200 | Interior | 14 |
| `core-partition-4000` | Partition | 4.000 | 0.200 | 3.000 | concrete 200 | Interior | 14 |
| `core-partition-6500` | Partition | 6.500 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-5300` | Partition | 5.300 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-3800` | Partition | 3.800 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-14200` | Partition | 14.200 | 0.200 | 3.000 | concrete 200 | Interior | 7 |
| `core-partition-3100` | Partition | 3.100 | 0.200 | 3.000 | concrete 200 | Interior | 21 |

The eight interior columns per storey are 56 instances of one column type:

| Type id | Section m | Height m | Stack (mm) | Datum | Env | Instances |
| --- | ---: | ---: | --- | --- | --- | ---: |
| `interior-column` | 0.500 | 3.300 | concrete 500 | LevelBase | Interior | **56** (= 8 × 7) |

### Slabs (3 types, 8 instances)

`SlabType { kind, thickness_um, width_um, depth_um, layers, datum: LevelTop, environment }`,
plan 38.000 × 38.000 m, thickness 0.300 m, top at the level elevation.

| Type id | Boundary kind | Stack (mm) | Env | Instances |
| --- | --- | --- | --- | ---: |
| `ground-slab` | Slab | concrete 200 / insulation-wool 60 / screed 40 | Exterior | 1 |
| `floor-slab` | Slab | concrete 200 / insulation-wool 60 / screed 40 | Interior | 6 |
| `roof-slab` | Roof | concrete 180 / insulation-wool 100 / waterproofing 20 | Exterior | 1 |

### Openings (6 types, 121 instances)

`OpeningType { kind, width_um, height_um, sill_um, infill }`; every infill is
the 24 mm `clear-glass` placeholder pane and every door has sill 0.

| Type id | Kind | Width m | Height m | Sill m | Instances |
| --- | --- | ---: | ---: | ---: | ---: |
| `ribbon-window` | Window | 34.000 | 2.700 | 0.300 | **15** (13 inherit; `win-band-sw` and `win-band-se` override `width_um` to 12.000) |
| `door-900` | Door | 0.900 | 2.100 | 0.000 | 49 |
| `door-1000` | Door | 1.000 | 2.100 | 0.000 | 28 |
| `door-1200` | Door | 1.200 | 2.100 | 0.000 | 7 |
| `door-1500` | Door | 1.500 | 2.100 | 0.000 | 21 |
| `door-entrance` | Door | 3.000 | 2.400 | 0.000 | 1 |

### Rooms (14 types, 119 declared-space instances)

`RoomType { width_um, depth_um, height_um: 3.000 (declared room envelope,
FFL to partition top — no ceiling modelled), name, optional local profile }`.
Each instance overrides `name` (the authored space name) and `boundary_ids`
(the authored boundary list — declared, never inferred).

| Type id | Width m | Depth m | Footprint | Instances |
| --- | ---: | ---: | --- | ---: |
| `open-office-south` | 37.400 | 12.700 | authored local L polygon (6 vertices) | 7 |
| `open-office-west` | 8.700 | 12.000 | rectangle | 7 |
| `open-office-east` | 8.700 | 12.000 | rectangle | 7 |
| `open-office-north` | 37.400 | 12.700 | rectangle | 7 |
| `meeting-room` | 6.000 | 4.700 | rectangle | **21** (= 3 × 7) |
| `core-circulation` | 19.400 | 8.100 | authored local T polygon (12 vertices) | 7 |
| `stair-well` | 2.400 | 8.800 | rectangle | 14 |
| `lift-well` | 6.500 | 3.800 | rectangle | 7 |
| `plant-room` | 2.600 | 3.800 | rectangle | 7 |
| `it-room` | 2.500 | 3.800 | rectangle | 7 |
| `wc-male` | 3.900 | 3.100 | rectangle | 7 |
| `wc-female` | 3.900 | 3.100 | rectangle | 7 |
| `wc-accessible` | 3.000 | 3.100 | rectangle | 7 |
| `cleaner-store` | 2.800 | 3.100 | rectangle | 7 |

## 2. Instances (479) and how they reproduce the authored office

Instance ids are the authored element ids (instance id = resolved element id).
Instances are declared in authored element order: slab, south wall and its
opening(s), north wall and its ribbon window, return walls, core walls and
their doors, core partitions and their doors, meeting-room partitions and
their doors, the eight columns, then the 17 declared spaces — per storey —
and the roof slab last. Derivation appends to the ordinary store tables in
declaration order, so the resolved **entities**, **openings**, **spaces**,
**level_refs** and non-opening **geometry** orders match the authored office,
and the views open exactly as authored.

| Check | Authored office | Families re-expression |
| --- | ---: | ---: |
| Declared spaces | 119 | 119 (`meeting-room` 21 + 13 other room types) |
| Total declared floor area | 9 510.3225 m² | 9 510.3225 m² (identical rows) |
| Openings | 121 (15 windows, 106 doors) | 121 (15 window instances, 106 door instances) |
| Columns | 56 | 56 `interior-column` instances |
| GIA / NIA / NIA:GIA | 9 791.320 m² / 8 671.7225 m² / 88.57 % | same closed-form values |
| Committed spaces/openings/takeoff schedules | — | **struct-equal** to the authored office schedules, row for row |

Per element, `scarpa.quantities.element_report` on the families model equals
the authored office element's report (volume, plan area, openings, hashes) for
all 360 geometry component ids, with one declared exception after the Phase 8b
N1 correction: the `material_ids` **order** of the 14 north/east envelope
stacks (`wall-n-*`, `wall-e-*`) — the authored fixture declares them
lining-first at its −Y datum face, the families `external-wall` /
`external-return-wall` types are cladding-first at the placed exterior datum
face; every other report field is equal. The two ground windows (`win-band-sw`,
`win-band-se`) are the only width overrides in the fixture; every other
instance inherits its type value.

**Envelope wall placements (Phase 8b N1).** The wall type's datum is its local
−Y face (v = 0, layer 0 `precast-concrete`) and its thickness grows along
local +v. The envelope instances are placed so the datum face is the exterior
face on every side and the thickness grows inward:

| Instance | Origin (x, y) m | Yaw | World box (m) | Datum face |
| --- | --- | ---: | --- | --- |
| `wall-s-*` | (0.000, 0.000) | 0 | x 0..38.0, y 0..0.300 | y = 0 (south exterior) |
| `wall-n-*` | (38.000, 38.000) | 180000 | x 0..38.0, y 37.700..38.000 | y = 38.0 (north exterior) |
| `wall-w-*` | (0.000, 37.700) | 270000 | x 0..0.300, y 0.3..37.7 | x = 0 (west exterior) |
| `wall-e-*` | (38.000, 0.300) | 90000 | x 37.700..38.000, y 0.3..37.7 | x = 38.0 (east exterior) |

Before the correction `wall-n-*` sat at (0, 37.7) yaw 0 and `wall-e-*` at
(37.7, 37.7) yaw 270 — the same world boxes, but with the type datum on the
room side, so the 25 mm wool edit grew `wall-n-*` outward past the 38 m plate.
The placements are the only per-instance change: the world boxes, openings,
pane geometry and every quantity row are identical (proved in
[docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md) §4); the 14
`wall-n-*` and 14 `wall-e-*` rows of the instance list differ only in the
origin and yaw columns. Quarter-turn placements are baked into exact world
rectangles (Phase 6), so the resolved component keeps the identity local frame
and its world −Y datum face; a Phase 9 layer-band cut must anchor on the
instance placement frame.

## 3. Type schedule and instance list (committed outputs)

`docs/schedules/office-archetype-families-types.txt` (register
`FACTS 0 / DERIVED 119 / ESTIMATES 0`) lists 39 types, 479 instances:

| Type | Kind | Instances | Total area m² | Total volume m³ | Basis (area / volume) |
| --- | --- | ---: | ---: | ---: | --- |
| `external-wall` | wall | 14 | 1 755.600 | 147.060 | gross elevation area / net evaluated volume |
| `interior-column` | column | 56 | 14.000 | 46.200 | evaluated plan area / net evaluated volume |
| `ribbon-window` | opening | 15 | 1 258.200 | 377.460 | opening area / removed host volume |
| `door-900` | opening | 49 | 92.610 | 18.522 | opening area / removed host volume |
| `door-1000` | opening | 28 | 58.800 | 9.555 | opening area / removed host volume |
| `door-1200` | opening | 7 | 17.640 | 5.292 | opening area / removed host volume |
| `door-1500` | opening | 21 | 66.150 | 13.230 | opening area / removed host volume |
| `door-entrance` | opening | 1 | 7.200 | 2.160 | opening area / removed host volume |
| `meeting-room` | room | 21 | 592.200 | 1 776.600 | declared floor area / declared envelope volume |

The room rows sum to the 9 510.3225 m² declared floor area and the opening
rows sum to the 1 500.6 m² opening area; bases differ by kind and are never
summed across kinds.

`docs/schedules/office-archetype-families-instances.txt` (register
`FACTS 0 / DERIVED 2875 / ESTIMATES 0`) lists all 479 instances grouped by
type with origin (metres, z relative to the level elevation), yaw
(millidegrees), host, populated override fields and the per-instance
area/volume that sum into the type rows.

## 4. Honest limits

The limits of the family layer are those of
[docs/phase6-families.md](../phase6-families.md) §8: **no formulas, no
expressions, no constraints, no nested families, no parameters driven by
expressions**. In this fixture that means in particular:

- the meeting-room width is a type parameter of `meeting-room` alone — a
  width edit moves the 21 declared room footprints but does not restack or
  resize the 4.7 m `meet-partition` instances (there is no constraint or
  formula linking them);
- thickness and material stacks are authored together (stack sums to the
  thickness); thickness is not an editable `edit-type` parameter in v6
  (`edit-type` refuses it). A layer's thickness or material is edited through
  the Phase 7 coupled layer-edit surface (`scarpa edit-layer`, §"Phase 7"
  below) — thickness becomes the layer sum and every instance re-resolves;
- openings host only on earlier wall-family instances (all doors/windows here
  are opening instances on the wall instances listed above, every one placed
  at yaw 0 — an identity or half-turn host is required; quarter-turn and
  oblique host placements fail typed `Unsupported` "opening on rotated
  host");
- room footprints use exact quarter-turn placements only (every room instance
  here is placed at yaw 0);
- no room detection, no inferred boundaries, no stair flights/lifts/sanitary
  fixtures (unchanged from GP-03); the declared room envelope height (3.0 m)
  is used only for the type schedule volume column.

## 5. Measured timings

The Phase 6 edit→recompute→render timing and the 1k/10k/100k instance scale
sweep for this fixture are recorded in
[docs/performance.md](../performance.md) § "Phase 6 — families edit-recompute
and scale sweep" (one host's recording, not a benchmark claim). The Phase 7
`edit-layer` timing on this fixture and the materials fixture's takeoff are in
[docs/performance.md](../performance.md) § "Phase 7 — layer edits and
material takeoff".

## 6. Phase 7: coupled layer edits and the materials sibling

Phase 7 adds the coupled layer-edit surface (`scarpa edit-layer`, SDK
`edit-layer` v1 — see [docs/phase7-assemblies.md](../phase7-assemblies.md)).
On this fixture the acceptance B edit is
`scarpa edit-layer examples/office-archetype-families.scarpa.json
external-wall 1 thickness 100000 out.json` (wool 75 → 100 mm): the type
thickness becomes the layer sum 300 → **325 mm**, all 14 `external-wall`
instances re-resolve (per-wall plan 11.400 → 12.350 m², gross volume 37.620 →
40.755 m³), the `ribbon-window` (408.915 m³) and `door-entrance` (2.340 m³)
type rows move with their removed host volume, the level totals move
(ground net volume 661.550 m³ and plan 1533.282 m², l1–l6 655.115 m³ and
1533.282 m², roof unchanged), and the 9510.3225 m² declared floor area is
unchanged because rooms are authored footprints. The edit is byte-identical
when repeated; the unedited fixture keeps `a968fd79f198` and this file's
committed artifacts are untouched. After the Phase 8b N1 correction the edit
grows **inward on all four sides**: `wall-s-*` to y 0..0.325 and `wall-n-*` to
y 37.675..38.0 (bbox stays 38 × 38 m; see
[docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md) §5).

A parallel sibling fixture,
[`office-archetype-families-materials.scarpa.json`](../../examples/office-archetype-families-materials.scarpa.json)
(39 types / 479 instances, identical values, declared worked-example
densities on the 7 materials, digest `68bb92cbe527`), its edited state
(`b2d33cbd2e55`) and the materials takeoff are documented in
[office-archetype-families-materials.md](office-archetype-families-materials.md).
The new `office-archetype-families-sheet-a301.svg` committed in Phase 7 lists
this fixture's 39 types as one `schedule:types` panel.
