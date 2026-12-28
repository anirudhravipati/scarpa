# Phase 8 — read-only IFC import (IFC2X3 + IFC4 subset, STEP)

**Status:** Phase 8, one bounded milestone on `main`
`dff03c63e1215c295f77b8dca3e170ca4de5203c` (Phase 7), branch
`feature/scarpa-phase8-ifc-import`. Schema stays **v6**: the only schema
addition is the optional `Building.import_source { file, sha256, schema,
exporter }` provenance record, omitted from JSON when absent and excluded from
the design fingerprint, so all eleven existing design digests were unchanged
by Phase 8 (listed at the digests re-pinned by the later Phase 8b N1 datum
correction — see [docs/phase8b-n1-datum-fix.md](phase8b-n1-datum-fix.md):
`6b222819a37c`, `7577213a4a30`, `12c091dbb8d0`, `eb6bdb1c8aa1`,
`13be9e55ca69`, `5edc9313d1a6`, `4f44c95cbe1a`, `5fe6c2ea5e38`,
`a968fd79f198`, `68bb92cbe527`, `b2d33cbd2e55`) and no existing committed
artifact (example JSON, render, schedule, sheet) was modified by Phase 8.
Phase 8 adds files; the only later changes to those four GP-03 digests and
their artifacts are the Phase 8b N1 correction.

New module: [`src/ifc.blood`](../src/ifc.blood). CLI:

```powershell
.\build\scarpa-phase8.exe import-ifc FILE.ifc SAVED.json [REPORT.txt]
```

Read-only: there is **no IFC export**. This caps D8 at **2 (restricted
working)**: the subset imports, in-scope counts and areas match the
independent reference values, the loss map is reported, and the limits are
typed. Round-trip/export is the deferred step that would be needed for 3.

| Item | What landed | Where |
| --- | --- | --- |
| 1 | ISO 10303-21 STEP tokenizer: `HEADER` (`FILE_SCHEMA`, `FILE_NAME`), `#id=TYPE(args);`, strings and escapes (`''`, `\X2\...\X0\`, `\X4\...\X0\`, `\X\HH`, `\S\c`, `\P...\`), `.ENUM.`, lists, typed parameters, `$`/`*`, `/* ... */` comments; every `#id` is checked for dangling references; typed `StepParseError { line, entity_id, detail }` naming the entity id and line | `src/ifc.blood` |
| 2 | IFC2X3 / IFC4 subset import into an ordinary schema-v6 `scarpa.model.Building`: `IfcProject → IfcSite → IfcBuilding → IfcBuildingStorey` (levels ascending by elevation), `IfcRelAggregates` / `IfcRelContainedInSpatialStructure` / placement-chain storey binding, `IfcSpace` + `IfcElementQuantity`/`IfcQuantityArea` (`NetFloorArea`/`GrossFloorArea`), `IfcRelDefinesByProperties`, `IfcWall`/`IfcWallStandardCase`, `IfcSlab` (FLOOR/ROOF/BASESLAB), `IfcRoof`, `IfcColumn`, `IfcDoor`, `IfcWindow`, `IfcOpeningElement`, `IfcRelVoidsElement`, `IfcRelFillsElement`, `IfcLocalPlacement`, `IfcAxis2Placement2D/3D`, `IfcUnitAssignment` (SI metre / MILLI / CENTI → exact micrometres) | `src/ifc.blood` |
| 3 | Geometry subset only: `IfcExtrudedAreaSolid` with `IfcRectangleProfileDef` or `IfcArbitraryClosedProfileDef(IfcPolyline/composite polyline)` whose profile is an axis-aligned rectangle, vertical extrusion in the product frame; slope/tilt/non-rectangular/curved/boolean/mapped/B-rep/tessellated/NURBS/swept-disk solids → typed `Unsupported` per entity in the disposition report. Never approximated by a bounding box | `src/ifc.blood` |
| 4 | `IfcSpace` footprints: FootPrint `IfcGeometricCurveSet`/`IfcPolyline` or a horizontal `IfcExtrudedAreaSolid` body profile, simplified and oriented into a `scarpa.profile.Profile2D`; declared `boundary_ids` are the imported boundary elements of the same storey whose combined XY bounds contain the footprint (falling back to all imported boundary elements); if none contain it, no footprint is claimed | `src/ifc.blood` |
| 5 | Disposition report (deterministic text): header, SHA-256, schema/exporter/unit, storey table, space QA table (footprint vs `NetFloorArea`/`GrossFloorArea`), door widths, and a by-IFC-type table with `Imported` / `Unsupported(reason)` / `Skipped(reason)` counts and per-entity lines; summary and limits | `scarpa.ifc.render_report`, `scarpa import-ifc` |
| 6 | Out-of-scope product types counted as `Skipped(out of scope)` per IFC type, never silently dropped: the building-element/structural families (beams, stairs/flights, railings, ramps, furnishings, coverings, members, plates, footings/piles, curtain walls, proxies/parts, transport, chimney/shading/element-assembly, reinforcement, fasteners/accessories), the non-physical helper products (`IfcVirtualElement`, `IfcAnnotation`, `IfcGrid`, `IfcProxy`, `IfcSpatialZone`, `IfcExternalSpatialElement`, projection/surface/voiding feature elements), the IFC2X3 generic MEP supertypes (`IfcEnergyConversionDevice`, `IfcFlowSegment`, …) and the IFC2X3/IFC4 explicit MEP flow, control, port and equipment subtypes (`IfcPipeSegment`, `IfcPipeFitting`, `IfcDuctFitting`, `IfcAirTerminal`, `IfcCableCarrierSegment`, `IfcValve`, `IfcPump`, `IfcTank`, `IfcSensor`, `IfcController`, `IfcUnitaryEquipment`, `IfcDistributionPort`, `IfcPort`, …); openings hosted on an out-of-scope element are also skipped with the host named. The recognised set is exactly `scarpa.ifc.skipped_kind_label` (enumerated in §4) | `src/ifc.blood` |
| 7 | Synthetic G1 fixtures committed under `examples/ifc/`: `synthetic-ifc4.ifc` (IFC4, 2 storeys, 2 spaces, 1 wall + 1 opening + 1 door + 1 slab + 1 skipped beam), `synthetic-ifc4-mm.ifc` (millimetre), `synthetic-ifc4-cm.ifc` (centimetre), `synthetic-ifc4-mep.ifc` (10 recognised out-of-scope products: `IfcPipeSegment`, `IfcPipeFitting`, `IfcDistributionPort`, `IfcPort`, `IfcSensor`, `IfcTank`, `IfcUnitaryEquipment`, `IfcAirTerminal`, `IfcController`, `IfcVirtualElement` — all `Skipped`, none dropped) and the malformed variants `malformed-bad-ref.ifc`, `malformed-schema.ifc`, `malformed-curved-profile.ifc`, `malformed-opened-rotated.ifc` | `examples/ifc/` |
| 8 | D7 ride-along: `import-fzk` and `import-duplex` in [`scripts/performance-ifc.ps1`](../scripts/performance-ifc.ps1), rows in [docs/performance.md](performance.md) § Phase 8 | `scripts/performance-ifc.ps1` |
| 9 | D8 evidence package (this document): G1–G4 results, disposition tables, QA comparison, determinism proof, loss map, licences/NOTICE and limits | `docs/phase8-ifc-import.md` |
| 10 | Tests: 11 new Phase 8 tests (tokenizer, synthetic exact import, millimetre/centimetre units, malformed refusals, FZK gate, Duplex gate, MEP/virtual-element skip counting, determinism, digest guard, disposition format, CLI exit codes) alongside the untouched 224 existing tests | `tests/phase8_tests.blood` |

---

## 1. Reader layers

### (a) STEP tokenizer

`scarpa.ifc.parse_step(text)` reads an ISO 10303-21 exchange file into a
`StepFile { schema, file_name, entities, index, total_entities }`. Only the
bounded subset entity records are retained (parsed into a typed `StepValue`
tree); every other instance is skipped by a string/comment-aware scan that
still records its `#id` so a dangling reference anywhere in a retained
entity is a typed `StepParseError` naming the referencing entity id and line.
The tokenizer covers the header (`FILE_SCHEMA`, `FILE_NAME`), `#id=TYPE(args);`,
single-quoted strings with doubled quotes and ISO 10303-21 backslash escapes,
`.ENUM.` values, nested lists, typed parameters (`IFCLABEL('x')`), `$` (null),
`*` (derived) and `/* ... */` comments. A malformed file (dangling `#ref`,
malformed number, duplicate id, truncated list, bad header/trailer) fails
typed with a line and entity id; `import-ifc` maps it to
`InvalidModel { detail: "STEP parse error at line L, entity #N: ..." }` and
writes no output file.

### (b) Subset entities

Spatial structure: `IfcProject`, `IfcSite`, `IfcBuilding`,
`IfcBuildingStorey` (elevation from `Elevation` or the placement z, levels
sorted ascending, storey heights from the elevation difference),
`IfcRelAggregates`, `IfcRelContainedInSpatialStructure`, and the
placement-chain parent walk (a product belongs to the storey whose placement
is in its `IfcLocalPlacement` chain).

Products: `IfcWall`, `IfcWallStandardCase`, `IfcSlab`
(`FLOOR`/`ROOF`/`BASESLAB`), `IfcRoof`, `IfcColumn`, `IfcDoor`, `IfcWindow`,
`IfcOpeningElement`; relations `IfcRelVoidsElement` and
`IfcRelFillsElement`; `IfcRelDefinesByProperties` +
`IfcElementQuantity`/`IfcQuantityArea` for space `NetFloorArea` and
`GrossFloorArea` in quantity sets whose name contains `BaseQuantities`
(covers `BaseQuantities`, `Qto_SpaceBaseQuantities`); material-free.

Units: `IfcUnitAssignment` → SI `LENGTHUNIT` `METRE` with prefix `$` (metre,
1 000 000 µm), `.MILLI.` (millimetre, 1 000 µm) or `.CENTI.` (centimetre,
10 000 µm); any other prefix or unit rejects typed `Unsupported`.

### (c) Geometry subset

Only `IfcExtrudedAreaSolid` whose profile is `IfcRectangleProfileDef` or
`IfcArbitraryClosedProfileDef` over `IfcPolyline` (or a composite curve of
polylines), in a horizontal profile plane with a vertical extrusion and an
axis-aligned rectangular profile in the product frame. The rectangle is
proven by checking every vertex lies on the bounding-box boundary and the
polygon area equals the box area, so a skewed/trapezoid wall end is refused
rather than replaced by its bounding box. Everything else — `Clipping` /
`IfcBooleanClippingResult`, `MappedRepresentation`, `Brep` /
`IfcFacetedBrep`, `SurfaceModel`, `ShellBasedSurfaceModel`, curved or
non-rectangular profiles, sloped roofs, multi-solid openings whose union is
not an axis-aligned box — is a typed `Unsupported(reason)` disposition for
that entity.

Placement frames: a product with zero yaw has its translation baked into
world coordinates (identity frame) so its openings can use Scarpa's strict
aperture contract; any other yaw is kept as a `Frame { yaw_millidegrees,
origin_um }` on the geometry source (quarter turns stay exact integer
transforms; other angles round to millidegrees as declared). Openings on a
rotated host (yaw not a full turn) or on a wall that does not run along X
with thickness along Y are typed `Unsupported`, never re-expressed
approximately.

Openings: each `IfcOpeningElement` connected by `IfcRelVoidsElement` to an
imported wall is accepted when its supported body solids union to an
axis-aligned box that fits the host's X/Z outer prism, spans the host wall
thickness and overlaps no other accepted opening; the host becomes a
left-nested `Subtract` chain of prism cuts, one per opening, and the opening
entity gets its `cut_node_id`, `kind` from the `IfcRelFillsElement`
(`IfcDoor` → `Door`, `IfcWindow` → `Window`), and a placeholder material
stack (below). Otherwise the opening is `Unsupported(reason)`; an opening
hosted on an out-of-scope element (for example an `IfcFurnishingElement`) is
`Skipped(out of scope: host #N is IfcFurnishingElement)`. Every opening is
counted.

### (d) What an imported building contains

Ordinary schema-v6 tables, deterministic order (file order within each
category):

- `levels`: one per `IfcBuildingStorey`, ascending elevation, unique slug ids
  (e.g. `erdgeschoss`, `ground-floor`, `level-1`, `t-dfn`), `storey_height_um`
  from the next elevation, last level `None`.
- `entities` / `geometry`: imported boundary elements (`Wall`, `Slab`,
  `Roof`, `Column`; `.Geometry` kernel only) with a `SourceRecipe` tree
  (`Extrusion` + opening `Subtract` chain), `Surface.Vertical`/`NegativeY`
  for walls/columns and `Surface.Plan`/`PositiveZ` for slabs/roofs, and
  `Representation.Nominal` (an imported nominal model, not a survey).
- `openings` + `material_stacks`: accepted openings with kind `Door`/`Window`,
  host, cut node and the cut rectangle.
- `spaces`: every `IfcSpace` as a declared space with `boundary_ids` and an
  optional declared `footprint` profile; `level_id` from the storey chain.
- `custom` annotations (namespace `scarpa.ifc`): `step_id`, `ifc_type`,
  `ifc_name`, `long_name`, `global_id`, `net_floor_area` /
  `gross_floor_area` (units `m2`), `fill_type` — provenance only.
- one placeholder material `ifc-unassigned` (classification
  `placeholder-not-a-declared-property`, conductivity 1.0 in the schema slot
  only). **No conductivity, density, cost or carbon is claimed from IFC.**
  It exists solely because Scarpa requires a material for an opening's
  infill stack; the stack thickness is the host wall thickness.
- empty `scenarios`, `solver_runs`, `source_facts`, `dimensions`,
  `view_markers`, `door_swings`, `types`, `instances`; default budget; a
  non-georeferenced site (`location: "IFC import: site coordinates as given;
  georeferencing not applied"`, lat/lon 0, north 0).
- `import_source { file, sha256, schema, exporter }` where `exporter` is the
  `FILE_NAME` originating system (fallback preprocessor version); omitted
  from the design fingerprint.

Space names: `Space.name` is the IFC `Name` when it is non-empty and not a
purely numeric room number; when `IfcSpace.Name` is numeric (the ArchiCAD
room number, e.g. FZK `1`..`7`) and `LongName` is present, `LongName` is the
display name and the IFC `Name` is kept in the `ifc_name` annotation. The
Duplex room names `A101`..`R301` are therefore exact space names, and the
FZK space `Galerie` is named `Galerie` (with `ifc_name = "7"`).

## 2. Disposition report format

`scarpa import-ifc FILE.ifc SAVED.json [REPORT.txt]` writes the report only
when `REPORT.txt` is given; the exact same text is
`scarpa.ifc.render_report(report)`. It has no clock or host state, so the
same input and file label always produce byte-identical text:

```text
Scarpa IFC import disposition report (read-only; schema v6; no IFC export)
source: <file label>
sha256: <64 hex>
schema: IFC4 | IFC2X3
exporter: <FILE_NAME originating_system>
length unit: metre (1000000 micrometres per unit)
STEP entity records: <total>; retained subset records: <retained>
levels: L; imported boundary elements: B; imported openings: O; spaces: S (with computed footprint: F)

Basis: computed footprint is measured from imported IfcSpace geometry (FootPrint curve or horizontal SweptSolid profile) and is not a claimed IFC quantity; NetFloorArea / GrossFloorArea are declared IFC BaseQuantities values and print 'not claimed' when the file declares none, never 0 as a claim.

Storeys (ascending elevation; areas m2):
  <level_id> '<name>' elevation <um> um: <n> spaces; computed footprint <m2> (<k> declared footprints) | computed footprint 0.0000 m2 (no imported space footprints); NetFloorArea <m2> (<k> declared quantities) | NetFloorArea not claimed (0 declared quantities); GrossFloorArea <m2> (<k> declared quantities) | GrossFloorArea not claimed (0 declared quantities)

Spaces (computed footprint vs declared IFC BaseQuantities NetFloorArea / GrossFloorArea; areas m2):
  #<step> '<display>' [<level_id>] ifc_name='<Name>' long_name='<LongName>': footprint <m2|not claimed>; NetFloorArea <m2|not claimed>; GrossFloorArea <m2|not claimed>; net-vs-footprint <delta|n/a>[; note]

Totals: N spaces; computed footprint <m2> (<k> declared footprints) | computed footprint 0.0000 m2 (no imported space footprints); NetFloorArea <m2> (<k> declared quantities) | NetFloorArea not claimed (0 declared quantities); GrossFloorArea <m2> (<k> declared quantities) | GrossFloorArea not claimed (0 declared quantities)

Door widths (IfcDoor OverallWidth attribute, metres):
  #<step> '<Name>': <m> m | not declared

Disposition by IFC type (Imported / Unsupported(reason) / Skipped(reason)):
  IfcWallStandardCase: 1 total; 1 imported; 0 unsupported; 0 skipped
    #140 'Wall-1': Imported -> ifc-wallstandardcase-140
  IfcDoor: 1 total; 0 imported; 1 unsupported; 0 skipped
    #180 'Door-1': Unsupported (geometry representation Brep is not a supported SweptSolid solid)
  IfcBeam: 1 total; 0 imported; 0 unsupported; 1 skipped
    #200 'Beam-1': Skipped (out of scope: beam (IFC type not imported))

Summary: T tracked entities: I imported, U unsupported, S skipped (out of scope)
Limits: read-only import; IFC2X3/IFC4 subset only; no IFC export; ...
Design digest: <64 hex>
```

Two different owners are reported with two different words. **`computed
footprint`** is measured from imported `IfcSpace` geometry (FootPrint curve
or horizontal SweptSolid profile) and is *not* a claimed IFC quantity: it
stays a printed number even where the space carries no IFC area quantities,
and a storey (or the whole file) with zero imported space footprints prints
`computed footprint 0.0000 m2 (no imported space footprints)` rather than a
bare zero. **`NetFloorArea` and `GrossFloorArea`** are *declared IFC
BaseQuantities values*: when the file declares none for a space, a storey or
the whole file, the per-space row prints `not claimed`, and the storey line
and Totals line print `not claimed (0 declared quantities)` with the count of
declared quantities — never `0.0000` as a claim (Duplex's `GSA Space Areas`,
WBDG's, Dental's and the MEP files' quantity sets are not `NetFloorArea`).
The header `(with computed footprint: F)` counts spaces with a computed
footprint; the `net-vs-footprint` delta is `n/a` unless both a computed
footprint and a declared `NetFloorArea` exist. Door widths print `not
declared` when `IfcDoor.OverallWidth` is absent.

By-type rows are printed in a fixed canonical order (walls, slabs, roofs,
columns, openings, doors, windows, spaces, then the recognised out-of-scope
types); any disposition type not in that fixed order is appended after it in
ascending alphabetical order, so no tracked entity is ever left out of the
by-type table. Within a type the per-entity lines keep file order. Every status has
a typed reason: `Imported` names the generated entity id; `Unsupported`
carries the typed geometry/opening reason; `Skipped` names the out-of-scope
category and host when applicable.

## 3. QA gates (exact values)

### G1 — synthetic fixture (committed, always-on)

`examples/ifc/synthetic-ifc4.ifc` (5,276 bytes, SHA-256
`76d75967fb549b5d3000ec65ff7ab02b6067be533f99cc079e2b2037180bd21a`; hand-written
IFC4 fixture, ours). Import result:

| Check | Expected | Imported |
| --- | --- | --- |
| levels | 2: Ground floor 0 µm / Upper floor 3,000,000 µm | 2 (`ground-floor`, `upper-floor`), storey height 3,000,000 / None |
| spaces | 2: Living 24.0 m², Study 20.0 m² | 2 declared footprints, floor areas 24.0 / 20.0 m², boundary lists non-empty |
| NetFloorArea vs footprint | Living 22.5 vs 24.0; Study 19.25 vs 20.0 | exactly those, deltas −1.5 / −0.75; GrossFloorArea 24.0 / 20.0 |
| wall + opening + door | 1 wall (`IfcWallStandardCase`), 1 opening (`IfcOpeningElement`), 1 door (`IfcDoor`), 1 slab | wall imported with 1 cut (`min_u 3,000,000`, `min_v 0`, width 1,000,000, height 2,100,000); opening imported as `Door` (`cut_node_id = 1`); door disposition Unsupported (Brep); slab imported |
| wall evaluated volumes | gross 3.6, removed 0.42, net 3.18 m³; opening area 2.1 m² | exact (element report) |
| slab | 10 × 8 × 0.2 m = 16.0 m³, plan 80.0 m² | exact |
| skipped out-of-scope | 1 `IfcBeam` | 1 skipped, never dropped |
| dispositions | 7 tracked: 5 imported, 1 unsupported, 1 skipped | 5 / 1 / 1 |
| digest | stable | `88b0649070c69f01baef4f6d2b277a4d3e45ec43ff5724c7369d7f0c7be532de` (pinned in test) |

Re-importing the same file produces byte-identical saved JSON and report
text; the CLI double-import hashes match. `synthetic-ifc4-mm.ifc`
(`.MILLI.`) gives the 3000 mm × 200 mm wall as exactly
`3 000 000 × 200 000 µm` (base 0, height 2 500 000 µm, upper level
3 000 000 µm); `synthetic-ifc4-cm.ifc` (`.CENTI.`) gives the same geometry
from 300 cm × 20 cm × 250 cm, unit factor 10 000 µm. Malformed variants:

| Variant | Result |
| --- | --- |
| `malformed-bad-ref.ifc` (`#999999` placement ref) | hard typed refusal: `InvalidModel` "STEP parse error at line 46, entity #130: reference #999999 does not name any entity instance"; exit 1; no output file |
| `malformed-schema.ifc` (`FILE_SCHEMA IFC4X3`) | hard typed refusal: `Unsupported { feature: "IFC schema" }` naming `IFC4X3`; exit 1 |
| `malformed-curved-profile.ifc` (`IfcCircleProfileDef`) | file imports; the wall is dispositioned `Unsupported (IFC profile: profile #102 of type IFCCIRCLEPROFILEDEF is not IfcRectangleProfileDef or IfcArbitraryClosedProfileDef(IfcPolyline))`; 0 geometry entries; valid positive control still imports 1 wall |
| `malformed-opened-rotated.ifc` (wall yaw 90° + opening) | wall imports with frame yaw 90 000; opening dispositioned `Unsupported (opening on rotated host frame (host wall #140 yaw 90000 millidegrees))`; no opening entity created; wall tree root 0 (no cut) |

### G2 — FZK Haus (`fzk_house_arc.ifc`, IFC4, ArchiCAD 20, KIT)

Pinned corpus file, SHA-256 verified in the test before use
(`70cc8ff245fc0894201d96496c031005a5cbd7a96b22d8a1b87c5a883fb77994`, 2,570,803
bytes). The reader/gate reports `asset unavailable … gate skipped, not
passed` if the external cache or hash does not match — never a silent pass.

| Check | Oracle | Scarpa |
| --- | --- | --- |
| levels | 2 storeys | 2: `Erdgeschoss` 0 µm, `Dachgeschoss` 2,700,000 µm (storey height 2,700,000 / None) |
| spaces | 7 | 7, all `Imported`, names `Schlafzimmer`, `Bad`, `Buero`, `Wohnen`, `Flur`, `Küche`, `Galerie`, all 7 with declared footprints |
| ground-floor sums | gross 101.3851 / net 98.8271 m² (±0.05) | footprint 101.3856 m², `NetFloorArea` 98.8332 m², `GrossFloorArea` 101.3856 m² (deltas ≤ 0.0061, within tolerance) |
| Galerie | net 74.5092 / gross 107.16 m² | footprint 107.1600 m², NetFloorArea 74.5092 m² (delta −32.6508) |
| totals | net 173.34, gross 208.55 m² | NetFloorArea 173.3424 m², footprint/GrossFloorArea 208.5456 m² |
| 7 `NetFloorArea` comparisons | compared to computed footprints | 7 quantities present and compared; `GrossFloorArea` equals the computed footprints exactly for all 7; `space_report` agrees with each footprint area |
| counts (imported-or-disposed) | 13 walls, 5 doors, 11 windows, 4 slabs, 17 openings | `IfcWallStandardCase` 13 (3 imported, 10 Unsupported), `IfcDoor` 5 (5 Unsupported), `IfcWindow` 11 (11 Unsupported), `IfcSlab` 4 (2 imported, 2 Unsupported), `IfcOpeningElement` 17 (2 imported, 15 Unsupported) |
| door widths | report parsed widths | 0.885, 0.885, 0.885, 1.010, 2.010 m (5 `IfcDoor` OverallWidth values) |
| skipped out-of-scope | counted | `IfcBeam` 4, `IfcStair` 1, `IfcRailing` 2, `IfcMember` 42, `IfcVirtualElement` 3, `IfcAnnotation` 14 (66 skipped); summary 123 tracked: 14 imported, 43 unsupported, 66 skipped |

The two imported openings are `Innentuer-2` (#18768) and `Innentuer-3`
(#18836) on the X-running ground-floor partition #18698, both `Door` cuts
(0.885 m × 2.01 m). The three imported walls are #18465, #18698 and #20598
(axis-aligned rectangular profiles); the other six ground-floor walls have
skewed trapezoid ends and the four upper exterior walls are
`IfcBooleanClippingResult`, all typed Unsupported. The two imported slabs
are the ground `Bodenplatte` and `Slab-033`; the two `Dach` roof slabs have
sloped profile planes and are Unsupported.

Imported-model design digest: `10119e268e13…`.

### G3 — Duplex (`duplex_arc.ifc`, IFC2X3, Revit Architecture 2011, CC BY 4.0 © BSI 2020)

SHA-256 verified before use (`707a032566dee8e969a44d95509be46d646440e2443624709f8d3ae2b45f4656`,
1,656,153 bytes).

| Check | Oracle | Scarpa |
| --- | --- | --- |
| levels | 4 storeys: Level 1, Level 2, Roof, T/FDN | 4 ordered by elevation: `T/FDN` −1,250,000 µm, `Level 1` 0, `Level 2` 3,100,000, `Roof` 6,000,000 |
| spaces | 21, names A101–R301 exact | 21 `Imported`, display names exactly `A101`…`A205`, `B101`…`B205`, `R301` (17 with declared footprints; 4 without: 2 SurfaceModel hallways and 2 tilted stair/room extrusions, noted in the report) |
| walls | 57 | `IfcWall` 1 (Unsupported SurfaceModel) + `IfcWallStandardCase` 56 (48 imported, 8 Unsupported) = 57 |
| doors / windows | 14 / 24 | `IfcDoor` 14 Unsupported (MappedRepresentation), `IfcWindow` 24 Unsupported (MappedRepresentation) |
| roof / slabs | 1 / 21 | `IfcRoof` 1 Unsupported (no shape representation); `IfcSlab` 21 (9 imported, 12 Unsupported non-rectangular polygon profiles) |
| openings | 50 | `IfcOpeningElement` 50: 5 imported, 35 Unsupported, 10 Skipped (hosts are out-of-scope `IfcFurnishingElement`s) |
| out-of-scope | 8 beams, 2 stairs, 4 railings, 61 furnishing, 13 coverings | `IfcBeam` 8, `IfcStair` 2, `IfcRailing` 4, `IfcFurnishingElement` 61, `IfcCovering` 13 all `Skipped`; additionally counted `IfcStairFlight` 2, `IfcMember` 4, `IfcFooting` 7 |
| door widths | report parsed widths (1.25 m not gated pending Archivist confirmation) | 14 `IfcDoor` widths parsed, all declared: 0.762, 0.813, 0.864, 1.250 (×2: #252, #253) and others; full list printed in the disposition report |
| summary | — | 289 tracked: 83 imported (57 boundaries + 5 openings + 21 spaces), 95 unsupported, 111 skipped |

Duplex's Revit quantity sets are `GSA Space Areas` / `GSA BIM Area`, not
`NetFloorArea`; the report prints `NetFloorArea not claimed` for every space
row and `NetFloorArea not claimed (0 declared quantities); GrossFloorArea not
claimed (0 declared quantities)` on every storey line and on the Totals line
(`Totals: 21 spaces; computed footprint 354.3588 m2 (17 declared footprints);
NetFloorArea not claimed (0 declared quantities); GrossFloorArea not claimed
(0 declared quantities)`) rather than inventing a mapping or printing zero;
the geometry-derived computed footprint stays printed (`T/FDN` has none, so
its line reads `computed footprint 0.0000 m2 (no imported space footprints)`).
Imported-model design digest: `9ea97666658b…`.

### G4 — stretch corpus (indicative, reported; not blocking)

All files verified against the cache; same counters reported (no test gate):

| File | Schema | Levels | Spaces | Imported (boundaries + openings + spaces) | Skipped | Notes |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `digital_hub_arc.ifc` | IFC4 | 3 | 64 | 64 (spaces only; Revit mapped/tessellated bodies Unsupported) | 336 | **64 `NetFloorArea` quantities sum 2842.1215 m²** (oracle 2842.12); no imported space footprints, so the report prints `computed footprint 0.0000 m2 (no imported space footprints)` while the declared quantities stay real |
| `wbdg_office_arc.ifc` | IFC2X3 | 3 | 99 | 601 | 146 | 468 boundaries, 34 openings; 89 declared footprints (2018.3138 m²); GSA-style area quantities are not `NetFloorArea`, so NetFloorArea/GrossFloorArea print `not claimed` |
| `dental_clinic_arc.ifc` | IFC2X3 | 4 | 269 | 1361 | 1261 | 263 declared footprints (6106.7802 m²); no `NetFloorArea` quantities (prints `not claimed`); includes space `2A12` with LongName `X-RAY` (and `2A12-A` `X-RAY ALCOVE`) |
| `sixty5_str.ifc` | IFC2X3 | 19 | 0 | 311 | 627 | structure-only: 19 storeys, 354 beams / 106 footings / 146 piles / 19 `IfcGrid` skipped, 1284 openings counted; Totals print `0 spaces; computed footprint 0.0000 m2 (no imported space footprints); NetFloorArea not claimed (0 declared quantities); GrossFloorArea not claimed (0 declared quantities)` |
| `ac20_arc.ifc` | IFC4 | 5 | 82 | 180 | 382 | 82 `NetFloorArea` quantities 1939.3839 m²; footprint 1970.2000 m²; 382 skipped includes 113 `IfcAnnotation` |
| `smiley_west_arc.ifc` | IFC4 | 5 | 140 | 338 | 174 | 140 footprints 1873.3035 m²; NetFloorArea 1821.1689 m²; Gross 1877.4937 m²; 174 skipped includes 14 `IfcVirtualElement` |
| `duplex_mep.ifc` | IFC2X3 | 3 | 42 | 42 | 926 | MEP-only file: 926 MEP/flow elements skipped (out of scope), spaces still declared; 0 geometry; footprint and NetFloorArea print `no imported space footprints` / `not claimed` |
| `digital_hub_heating.ifc` | IFC4 | 3 | 0 | 0 | 5555 | MEP-only: `IfcPipeSegment` 914, `IfcPipeFitting` 743, `IfcDistributionPort` 3760, `IfcValve` 65, `IfcSpaceHeater` 63, `IfcPump` 5, `IfcSensor` 2, `IfcTank` 2, `IfcUnitaryEquipment` 1 — all 5555 skipped (summary 5555 tracked: 0 imported, 0 unsupported, 5555 skipped); Totals print `0 spaces; computed footprint 0.0000 m2 (no imported space footprints)` and `not claimed` quantities |

Wall-clock for each single CLI import on the recording host (cold process,
including startup): FZK 87 ms, Duplex 70 ms, DigitalHub 187 ms, WBDG 184 ms,
Dental 484 ms, Sixty5 255 ms, AC20 283 ms, Smiley West 224 ms, Duplex MEP
273 ms, DigitalHub heating 451 ms. (See §D7 for the repeated-run table.)

## 4. Loss map (what IFC carries and Scarpa does not)

| IFC content | Disposition | Why / what is lost |
| --- | --- | --- |
| Axis-aligned rectangular vertical extrusions (`IfcWall`, `IfcWallStandardCase`, `IfcSlab`, `IfcRoof`, `IfcColumn`) | Imported | Only the axis-aligned rectangular subset; the exact solid (not a bounding box) is emitted |
| Skewed/trapezoid/arbitrary polygon wall or slab profiles (e.g. FZK wall ends, Duplex exterior wall miters, Duplex L-shaped slabs) | Unsupported | The profile is not an axis-aligned rectangle; refused typed, never approximated |
| Sloped roof slabs (`Dach-1`, `Dach-2`) | Unsupported | Profile plane is not horizontal in the product frame |
| `IfcBooleanClippingResult` / `Clipping` walls (FZK upper walls, Duplex party walls) | Unsupported | Boolean results are outside the geometry subset |
| `MappedRepresentation` doors/windows/furnishings (all Duplex doors and windows, FZK 9 windows + 2 doors) | Unsupported | Mapped geometry (representation maps, transforms) is not evaluated |
| `IfcFacetedBrep` / `Brep` doors/windows/spaces/railings/stairs | Unsupported | B-rep faces are not converted; space footprints still come from FootPrint curves where present (FZK) |
| Duplex space `Body` `SurfaceModel`, tilted stair/room extrusions | no footprint claimed | A footprint is claimed only from FootPrint curves or horizontal SweptSolid profiles; the space itself still imports with its name and level |
| Space `NetFloorArea`/`GrossFloorArea` in `BaseQuantities` sets | parsed and compared | Other quantity sets (e.g. Duplex `GSA Space Areas`), lengths/volumes/counts are not imported |
| `IfcDoor`/`IfcWindow` standalone solids and types | Unsupported (solids); width parsed | Scarpa has no standalone door/window solid kind: the filling opening carries the `Door`/`Window` kind; `IfcDoor.OverallWidth` is kept in the report, type objects/properties are dropped |
| Openings on rotated hosts, on non-X-running walls, outside host X/Z, not spanning host thickness, overlapping, or with unsupported/non-box solids | Unsupported | Scarpa's aperture-host contract is a left-nested subtract chain on an identity-frame rectangular host; no approximate transformed aperture is authored |
| Openings hosted on out-of-scope elements (10 Duplex cabinet/counter openings) | Skipped (out of scope) | Host furnishing is out of scope; counted and named |
| Building-element/structural products: beams, stairs, stair flights, railings, ramps, furnishings, coverings, members, footings, piles, plates, curtain walls, proxies/parts, transport elements, chimney, shading device, element assembly, reinforcing bar/mesh, tendon, tendon anchor, discrete accessory, mechanical fastener, fastener, vibration isolator | Skipped (out of scope) | Counted by IFC type with the category label; no geometry or properties imported |
| MEP products: the IFC2X3 generic supertypes (`IfcEnergyConversionDevice`, `IfcFlowController`, `IfcFlowFitting`, `IfcFlowMovingDevice`, `IfcFlowSegment`, `IfcFlowStorageDevice`, `IfcFlowTerminal`, `IfcFlowTreatmentDevice`, `IfcDistributionControlElement`, `IfcDistributionElement`, `IfcDistributionFlowElement`) and the IFC2X3/IFC4 explicit subtypes — energy conversion (`IfcBoiler`, `IfcBurner`, `IfcChiller`, `IfcCoil`, `IfcCondenser`, `IfcCooledBeam`, `IfcCoolingTower`, `IfcElectricGenerator`, `IfcElectricMotor`, `IfcEngine`, `IfcEvaporativeCooler`, `IfcEvaporator`, `IfcHeatExchanger`, `IfcHumidifier`, `IfcMotorConnection`, `IfcSolarDevice`, `IfcTransformer`, `IfcUnitaryEquipment`, `IfcAirToAirHeatRecovery`), flow controller (`IfcAirTerminalBox`, `IfcDamper`, `IfcDistributionBoard`, `IfcElectricDistributionBoard`, `IfcElectricDistributionPoint`, `IfcElectricTimeControl`, `IfcFlowMeter`, `IfcProtectiveDevice`, `IfcSwitchingDevice`, `IfcValve`), flow fitting (`IfcCableCarrierFitting`, `IfcCableFitting`, `IfcDuctFitting`, `IfcJunctionBox`, `IfcPipeFitting`), flow moving (`IfcCompressor`, `IfcFan`, `IfcPump`), flow segment (`IfcCableCarrierSegment`, `IfcCableSegment`, `IfcDuctSegment`, `IfcPipeSegment`), flow storage (`IfcElectricFlowStorageDevice`, `IfcTank`), flow terminal (`IfcAirTerminal`, `IfcAudioVisualAppliance`, `IfcCommunicationsAppliance`, `IfcElectricAppliance`, `IfcFireSuppressionTerminal`, `IfcLamp`, `IfcLightFixture`, `IfcMedicalDevice`, `IfcOutlet`, `IfcSanitaryTerminal`, `IfcSpaceHeater`, `IfcStackTerminal`, `IfcWasteTerminal`), flow treatment (`IfcDuctSilencer`, `IfcFilter`, `IfcInterceptor`), distribution control (`IfcActuator`, `IfcAlarm`, `IfcController`, `IfcFlowInstrument`, `IfcProtectiveDeviceTrippingUnit`, `IfcSensor`, `IfcUnitaryControlElement`), distribution chamber (`IfcDistributionChamberElement`), and ports (`IfcPort`, `IfcDistributionPort`) | Skipped (out of scope) | Counted by IFC type with the category label (`MEP`, or `MEP port` for ports); no geometry, connectivity, flow or properties imported |
| Non-physical helper products (IfcProduct subtypes with no physical solid): `IfcVirtualElement` (virtual space boundary / clearance), `IfcAnnotation` (2D annotation symbol), `IfcGrid` (grid positioning), `IfcProxy`, `IfcSpatialZone`, `IfcExternalSpatialElement`, projection/surface/voiding feature elements | Skipped (out of scope) | Counted by IFC type with the category label (`virtual element (non-physical helper)`, `annotation (non-physical)`, `grid (non-physical positioning)`, `proxy`, `spatial zone`, `external spatial element`, `feature element`); no geometry or annotation text imported |
| `IfcMaterialLayerSetUsage`, materials, colours/styles, property sets, `IfcZone`/`IfcGroup`, type objects, metadata beyond `Name`/`LongName`/`GlobalId`/`OverallWidth` | not imported | No conductivity, density, cost or carbon is claimed from IFC; layers are not read. One placeholder material (`ifc-unassigned`) exists only to satisfy Scarpa's opening material-stack schema |
| Georeferencing (`TrueNorth`, site `RefLatitude`/`RefLongitude`, project north direction) | not applied | Site coordinates are used as given; the imported site declares that no georeferencing was applied (lat/lon 0 is a placeholder, not a claim) |
| IFC views, drawings, sheets, annotations, presentation styles | not imported | IFC carries no Scarpa sheets/views; D4 on imported files is Scarpa-generated only |
| Round-trip / IFC export | not implemented | Read-only import; D8 capped at 2 |

Counted as `Skipped` are exactly the product types named in
`scarpa.ifc.skipped_kind_label` (the rows above). Product types outside
that list are not tracked; the pinned corpus contains no product outside it
(every product-kind entity in the 10 files is either an in-scope retained
entity or one of the listed out-of-scope types). Non-product STEP records
outside the reader subset (for example `IfcPropertySet`,
`IfcCartesianPoint` storage, `IfcStyledItem`, `IfcRelSpaceBoundary`,
`IfcGridAxis`, type objects, presentation styles) are not counted in the
disposition table and are not part of the import contract.

## 5. Honest limits

- **Read-only; no IFC export.** Round-trip is deferred; this caps D8 at 2.
- **IFC2X3 and IFC4 only** — not IFC4x3, not IFC2X2. Any other `FILE_SCHEMA`
  is refused typed.
- **Listed entities only.** No `IfcMappedItem`, boolean results, B-rep,
  NURBS, swept-disk, tessellated geometry or `IfcBooleanClippingResult`; no
  `IfcZone`/`IfcGroup`/type objects; no MEP (flow segments, ports,
  terminals, devices); no colours/styles; no property sets beyond space
  area quantities; no georeferencing; no sheets/views.
- **No conductivity/density claim from IFC.** D5 stays thin on imported
  files: no IFC material layers are read, and the single placeholder
  opening material is clearly labelled `placeholder-not-a-declared-property`
  with a schema-slot conductivity of 1.0 that is *not* a claimed property.
- **Geometry subset** is exactly axis-aligned rectangular vertical
  extrusions (plus space footprint curves/profiles). Unsupported geometry is
  typed per entity, never approximated by a bounding box.
- **Units:** metre, millimetre and centimetre only, converted exactly to
  integer micrometres; other SI prefixes or unit types are Unsupported.
- **Frames:** arbitrary yaws about +Z are represented as geometry frames
  (quarter turns exact integers, other angles rounded to millidegrees);
  tilted or flipped placements are Unsupported. Openings on rotated hosts
  are Unsupported; an accepted opening host must be axis-aligned, run along
  X with thickness along Y, and keep a zero frame after translation baking.
- **Spaces are declared, not inferred.** Footprints are read from FootPrint
  curves or horizontal SweptSolid profiles only; the declared `boundary_ids`
  list is the imported boundary elements of the same storey whose combined
  XY bounds contain the footprint (falling back to all imported boundary
  elements) — a containment declaration for Scarpa's space report, not room
  detection. Spaces without such a footprint claim no floor area.
- **Disposition scope:** the recognised out-of-scope product types are
  exactly the categories returned by `scarpa.ifc.skipped_kind_label` (the
  building-element/structural families, the non-physical helper products
  `IfcVirtualElement`/`IfcAnnotation`/`IfcGrid`/`IfcProxy`/`IfcSpatialZone`/
  `IfcExternalSpatialElement`/feature elements, the IFC2X3 generic MEP
  supertypes and the IFC2X3/IFC4 explicit MEP flow, control, port and
  equipment subtypes listed in §4); every entity of those types is
  counted `Skipped`. Product types outside that list are not tracked (none
  occur in the pinned corpus), and non-product STEP records outside the
  reader subset (geometry primitives, materials, colours/styles, property
  sets, other relationships, type objects, presentation) are ignored and are
  not part of the import contract. An `IfcOpeningElement` hosted on an
  out-of-scope element is skipped, not unsupported. Every disposition row is
  printed in the by-type table: fixed order first, then any other type
  alphabetically.

## 6. Determinism proof

- The importer reads one text and one file label; no clock, locale,
  environment or map iteration enters the output. Entities are emitted in
  file order within fixed categories; report groups use a canonical type
  order.
- Synthetic fixture: `Building.to_json` and `render_report` are byte-identical
  across two imports (tested); the CLI double import to separate paths has
  identical SHA-256 for both the saved JSON (`7DC983F8503DF454…` at the
  recorded run) and the disposition report (`859EF7E6ADE4C483…`); the design
  digest is pinned `88b0649070c6…`.
- Corpus FZK: importing `fzk_house_arc.ifc` twice in the CLI produced
  byte-identical saved JSON (hash comparison `True`), design
  `10119e268e13…`; Duplex design `9ea97666658b…`.
- `import_source` is provenance, excluded from `Building.design_hash()`
  (clearing it leaves the digest unchanged and removes the JSON key);
  malformed metadata (`sha256` not 64 lowercase hex, schema not IFC2X3/IFC4)
  is refused typed.
- All eleven existing design digests are asserted unchanged by the Phase 8
  digest-guard test, and no existing example/render/schedule/sheet file is
  modified.

## 7. D7 — one-host import timing (Phase 8)

`scripts/performance-ifc.ps1` records `import-fzk` and `import-duplex`:
input SHA-256 verified before timing, 1 warm-up + 21 timed runs, nearest-rank
p50/p95/p99, peak working set, every exit code recorded. **One host's
recording, not a benchmark claim**; rows are in
[docs/performance.md](performance.md) § Phase 8. Measured here:
`import-fzk` p50 105.1 ms / p95 116.2 / p99 121.3 ms, peak 3.71 MB;
`import-duplex` p50 87.6 ms / p95 97.5 / p99 100.8 ms, peak 3.81 MB; all 44
runs exited 0.

## 8. Corpus licences and NOTICE

The pinned IFC corpus lives **outside** this repository at
`..\scarpa-corpus-cache\ifc\` (see its `RECEIPTS.md`, source IFC-Bench dataset
`ifc-bench/ifc-bench`, revision `2cf7ed638dda9e2e5ab8ffbf235d66c938ad6bc1`).
No corpus file is copied into the repo or into a test artifact. Attribution /
NOTICE text for the files and the gates that read them:

- **`fzk_house_arc.ifc`** — FZK Haus (Simple Phantasy Building), KIT IFC
  Examples, IFC 4, ArchiCAD 20. Made by the Institute for Automation and
  Applied Informatics (IAI), Karlsruhe Institute of Technology (KIT). Source:
  https://www.ifcwiki.org/index.php?title=KIT_IFC_Examples — the wiki states
  the examples are for **unrestricted use**; if used in publications cite
  IAI / KIT.
- **`ac20_arc.ifc`**, **`smiley_west_arc.ifc`** — KIT IFC Examples (Office
  Building phantasy; Smiley West terraced houses), IFC 4, ArchiCAD 20, IAI /
  KIT; **unrestricted use**, cite IAI / KIT.
- **`duplex_arc.ifc`**, **`duplex_mep.ifc`** — © "BSI (2020) Duplex Apartment
  Test Files", buildingSMART International; licensed under the **Creative
  Commons Attribution 4.0 International** License (CC BY 4.0).
- **`dental_clinic_arc.ifc`** — © "BSI (2020) Medical-Dental Test Files",
  buildingSMART International; **CC BY 4.0**.
- **`wbdg_office_arc.ifc`** — Office Building, Common Building Information
  Model Files, developed by the U.S. Army Corps of Engineers, Engineer
  Research and Development Center, Construction Engineering Research
  Laboratory (ERDC-CERL) (project chair Bill East), published by the
  buildingSMART alliance / NIBS / WBDG; reuse terms permit copying,
  distributing, displaying and derivative works provided proper academic
  citation of the source is given; no cost or use restriction in for-profit
  or not-for-profit use.
- **`digital_hub_arc.ifc`**, **`digital_hub_heating.ifc`** — MIT License,
  © 2020 RWTH Aachen University, E3D Institute of Energy Efficiency and
  Sustainable Building.
- **`sixty5_str.ifc`** — © unspecified, buildingSMART Community
  Sample-Test-Files, SDK - S1; **CC BY 4.0**.

Fixture files under `examples/ifc/` are written by this project (ours;
synthetic test data, no third-party content).

## 9. Validation and evidence summary

At the Phase 8 head: `blood check --all-errors` ok, `blood lint src tests`
0 findings, `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine
native --timeout 300` 235/235 passed (224 existing + 11 Phase 8), `blood
build -o build\scarpa-phase8.exe` ok. Gate results: G1 exact + digest
`88b0649070c6…` + mm/cm exact micrometres + 4 malformed typed controls; G2
FZK exact areas/counts/7 NetFloorArea comparisons; G3 Duplex 4 levels/21
names A101–R301/counts and 101 out-of-scope skips; G4 indicative corpus
counters above; D7 rows above; D8 evidence is this document.
