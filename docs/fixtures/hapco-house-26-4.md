# GP-01b fixture: HAPCo House, 644 Lanai Avenue (HABS HI-547) — documented reconstruction

**Status:** a **documented reconstruction from published dimensions — not a
survey; not the real building.** Authored from the printed dimension strings
of HABS HI-547 sheet 2 of 3 ("Floor Plan and Sections", Library of Congress
record `hi0934`, public domain, read at full resolution by the Archivist on
2026-12-25; source-fact corrections re-read at full resolution 2026-12-28).
It is the **ordinary small-house variant** of GP-01, scored
against its own published facts (~62.24 m² gross), not the 100–160 m²
archetype brief (Chief decision `a26ebee2`, 2026-12-25). Nothing here is
signed off: A7 review and Consultant D-scoring are outstanding.

**Name (corrected 2026-12-28).** The record reads "Hawaiian Pineapple Company
(HAPCo) Ltd. House, 644 Lanai Avenue" (data page 1 cover). **"No. 26-4" is
not on HI-547** — it belongs to a different HAPCo house (605 Lanai Avenue).
The building name therefore drops it; `hapco-house-26-4` is retained only as
the file, command and building-**id slug** (`scarpa example hapco-house-26-4`,
`examples/hapco-house-26-4.scarpa.json`).

- Generator: `scarpa.examples.hapco_house_26_4()` (`src/examples.blood`),
  emitted by `scarpa example hapco-house-26-4 examples/hapco-house-26-4.scarpa.json`.
- Committed model: [`examples/hapco-house-26-4.scarpa.json`](../../examples/hapco-house-26-4.scarpa.json),
  schema version 5, design digest `5edc9313d1a6` (re-pinned 2026-12-28
  after the source-fact corrections; the superseded Phase 3 digest was
  `89db5298cc1c`).
- Representation: every geometry source declares
  `DocumentedReconstruction { source: "HABS HI-547 … sheet 2 of 3 …" }`.
  Validation refuses a documented reconstruction without at least one
  published-fact ledger entry, so the model cannot load as nominal.
- Committed outputs (all byte-checked against regeneration by
  `tests/phase3_tests.blood`):
  - renders under [`docs/renders/`](../renders/):
    `hapco-house-26-4-plan-living.svg` (`plan:living:1200`),
    `hapco-house-26-4-section-cross-x4m45.svg` (`section:x:4450:-x`, the
    cross section through the gable),
    `hapco-house-26-4-section-long-y1m.svg` (`section:y:1000:-y`, a
    longitudinal section),
    `hapco-house-26-4-elevation-minus-y.svg`, `-elevation-plus-y.svg`,
    `-elevation-plus-x.svg`, `-elevation-minus-x.svg` (the four principal
    elevations, named by world direction only);
    `hapco-house-26-4-sheet-a101.svg` (A2 sheet: plan, cross section,
    elevation −Y and door/window schedule) and
    `hapco-house-26-4-sheet-a201.svg` (A2 sheet: the four principal
    elevations);
  - schedules under [`docs/schedules/`](../schedules/):
    `hapco-house-26-4-spaces.{txt,svg}`, `-openings.{txt,svg}`,
    `-takeoff.{txt,svg}`.

## 1. Provenance register (the model's `source_facts` ledger)

Every printed dimension below is a **FACT** cited to the sheet; every
unprinted modelling choice is a labelled **ESTIMATE**. The ledger holds
**15 published facts** and **7 estimates** → every register-carrying output
(the three schedules in text and SVG, both sheets and every diagnostic render
caption) prints `FACTS 15 / DERIVED n / ESTIMATES 7; reconstruction from
published dimensions — not a survey; not the real building`. (`scarpa load`
and the default element report print geometry/quantity reports with no
register line: they are not documentation outputs and assert no fact count.)

**Record identity (not a ledger entry, not a measured fact).** The record
names the Hawaiian Pineapple Company (HAPCo) Ltd. House, **644 Lanai
Avenue, Lanai City, Maui County, Hawaii** — HABS HI-547 / LOC record `hi0934`.
The address is stated directly on the 14 HABS data pages (PDF p.1 cover:
"HAWAIIAN PINEAPPLE COMPANY (HAPCO) LTD. HOUSE / 644 Lanai Avenue / Lanai
City / Maui County / Hawaii / HABS HI-547"; p.2 gives "644 Lāna‘i Avenue"
with the ʻokina and notes the street was "initially addressed as 644 Pine
Street, later renamed Lāna‘i Avenue", p.6). It is the record location, not a
dimension, and carries no `source_facts` ledger entry (the model's
`site.location` string carries it as the record location only). The data
pages also record latitude 20.826755, longitude −156.918696 (Google Earth,
24 June 2012, WGS84, "no restriction on its release"); the model declares no
site coordinates or north (`site.latitude_microdegrees`/`longitude` stay 0).

### Published facts (FACT — each an entry of `source_facts` with basis `PublishedFact`)

| Ledger id | Value as printed (HABS HI-547 sheet 2 of 3, LOC hi0934) | Metric (1 in = 25.4 mm) | Citation |
| --- | --- | --- | --- |
| `overall-length` | 36′-6½″ | 11.137900 m (438.5 in) | sheet 2, floor plan overall dimension string |
| `overall-depth` | 18′-4″ | 5.588000 m (220 in) | sheet 2, floor plan overall dimension string |
| `lanai-length` | 5′-0¾″ | 1.543050 m (60.75 in) | sheet 2, length chain (lanai + main + garage = 36′-6½″ exactly) |
| `main-block-length` | 21′-5¾″ | 6.546850 m (257.75 in) | sheet 2, length chain |
| `garage-length` | 10′-0″ | 3.048000 m (120 in) | sheet 2, length chain |
| `depth-band-lower` | 5′-3″ | 1.600200 m (63 in) | sheet 2, depth chain (5′-3″ + 4′-9½″ + 8′-3½″ = 18′-4″ exactly) |
| `depth-band-middle` | 4′-9½″ | 1.460500 m (57.5 in) | sheet 2, depth chain |
| `depth-band-upper` | 8′-3½″ | 2.527300 m (99.5 in) | sheet 2, depth chain (upper/bedroom band) |
| `wall-height` | 7′-10″ | 2.387600 m (94 in) | sheet 2, cross section B wall height |
| `ridge-height` | 16′-3½″ | 4.965700 m (195.5 in) above the lower datum | sheet 2, cross section B height to top of ridge |
| `eave-overhang` | 2′-4½″ | 0.723900 m (28.5 in) | sheet 2, cross section B eave dimension |
| `roof-pitch` | 6/12 | rise 0.5 per run 1 | sheet 2, cross section B pitch mark |
| `roof-material` | "corrugated metal roof" | finish note | sheet 2, cross section B notes |
| `wall-cladding-note` | `1" × 11 5/8" WD. BOARDS` | section A cladding note (corrected 2026-12-28; the data pages give the same boards 7/8″ thick × 11½–12″ wide, forming both wall framing and finish) | sheet 2, longitudinal section A cladding note |
| `floor-finish-note` | 100 LANAI "WOOD DECK"; 101 LIVING ROOM, 102 KITCHEN, 103 BEDROOM, 104 BEDROOM "WOOD FLOOR"; 106 GARAGE "CONCRETE" | floor plan room labels (corrected 2026-12-28; the lanai is a **wood deck**, not a wood floor; 105 BATHROOM carries no finish note) | sheet 2, floor plan room labels 100–106 |

The sheet also carries room numbers and names (full-resolution re-crops,
2026-12-28: **100 LANAI / "WOOD DECK", 101 LIVING ROOM, 102 KITCHEN,
103 BEDROOM, 104 BEDROOM, 105 BATHROOM, 106 GARAGE**, plus CLOSETs, a "HOT
WATER CLOSET", "SLOPE AT CEILING", "DOWN" at the exterior stair, "WOOD
CABINET", "EXTERIOR CABINET", site notes "GRASS AREA"/"CONCRETE WALK"/"DIRT
ROADWAY") and section notes ("board-and-batten ceiling", "floor raised over
garage/basement"). An earlier reading of the sheet as "103 BATHROOM / 105
BEDROOM" was a misread of the thumbnail and is withdrawn. Those labels are
recorded here as **FACTs with no modelled geometry**: the 14 HABS data pages
carry **no room dimensions and no stair dimensions**, so no room footprint
or area is invented and rooms remain Unchecked.

### Derived arithmetic (DERIVED — not ledger entries; computed from the facts)

| Quantity | Closed form | Value |
| --- | --- | --- |
| gross rectangle | 11.1379 × 5.588 | 62.2385852 m² → prints 62.239 m² |
| length chain check | 1.54305 + 6.54685 + 3.048 | 11.1379 m exactly |
| depth chain check | 1.6002 + 1.4605 + 2.5273 | 5.588 m exactly |
| raised living floor above the lower datum | 16′-3½″ − 7′-10″ − (18′-4″ / 2) × 6/12 = 195.5 − 94 − 55 = 46.5 in | 1.181100 m |
| wall plate above the lower datum | 46.5 + 94 = 140.5 in | 3.568700 m |
| eave tip level | plate − 2′-4½″ / 2 = 140.5 − 14.25 = 126.25 in | 3.206750 m |
| roof-band underside at the ridge | 16′-3½″ − 0.100 m (estimate thickness) | 4.865700 m |
| raised floor zone area | (1.54305 + 6.54685) × 5.588 = 8.0899 × 5.588 | 45.2063612 m² → 45.206 m² |
| garage band zone area | 3.048 × 5.588 | 17.032224 m² → 17.032 m² |
| two zones total | 45.2063612 + 17.032224 | 62.2385852 m² (closes with the gross rectangle) |
| gable roof-band profile area | width 7.0358 m × vertical band 0.100 m | 0.70358 m² (volume 7.836 m³ over 11.1379 m) |
| opening area total | door 0.900 × 2.050 = 1.845 + two windows 0.900 × 1.200 × 2 = 2.160 | 4.005 m² |

### Estimates (ESTIMATE — basis `Estimate`, each labelled; never gated)

| Ledger id | Value | Why it is an estimate |
| --- | --- | --- |
| `wall-thickness` | 0.1524 m (6 in nominal) | wall thickness is not printed on HI-547 sheet 2; 6 in nominal placeholder retained for the modelled walls. The 14 HABS data pages (read 2026-12-27) describe single-wall vertical tongue-and-groove boards 7/8″ thick × 11½–12″ wide, which contradicts this placeholder; the modelled thickness is **not** changed in this milestone (v2 follow-up) |
| `roof-mass` | roof band 0.100 m vertical thickness; gable-end walls 0.1524 m thick; single corrugated-metal surface recipe | roof structure thickness, rafters and sheet profile are not printed; the band lies below the published roof planes |
| `raised-floor-structure` | 0.150 m | raised-floor structure depth not printed |
| `garage-slab-thickness` | 0.100 m | garage slab thickness not printed |
| `opening-door-lanai` | 0.900 × 2.050 m at x 0.350–1.250 m | section A notes lanai/living/kitchen doors; no door size is printed |
| `opening-window-minus-y` | 0.900 × 1.200 m, sill 0.900 m, x 4.000–4.900 m | no window size or count was verified from sheet 2 |
| `opening-window-plus-y` | 0.900 × 1.200 m, sill 0.900 m, x 5.500–6.400 m | no window size or count was verified from sheet 2 |

The 24 mm `clear-glass` panes in the declared openings are a placeholder
infill layer (caption: "1D conduction proxy, not a glazed-unit specification;
no frame, sill, head, jamb or reveal modelled"). Material conductivity/cost/
carbon factors are placeholders, not published values; no energy, cost or
carbon claim is made.

## 2. Model content

| Element | Geometry | Status of its dimensions |
| --- | --- | --- |
| `wall-minus-y`, `wall-plus-y`, `wall-minus-x`, `wall-plus-x` | FixedEnvelope rectangular walls on the 11.1379 × 5.588 m outer rectangle, from the raised living floor (+1.1811 m) to the wall plate (+3.5687 m), 0.1524 m thick (inset inside the outer face) | plan outline + width FACT; thickness ESTIMATE |
| `floor-raised` | FixedEnvelope slab, top at the raised living floor (+1.1811 m), under the lanai + main block band x = 0..8.0899 m | top at the DERIVED raised floor; 0.150 m depth ESTIMATE |
| `floor-garage` | FixedEnvelope slab, top at the lower datum (0.000 m), under the garage band x = 8.0899..11.1379 m | top at the published lower datum; 0.100 m depth ESTIMATE |
| `roof-gable` | `HorizontalX` profile extrusion of the closed 6/12 roof band across the full 36′-6½″ length: top planes through the plate at the outer wall lines to the 16′-3½″ ridge, 2′-4½″ eave overhangs; underside one estimate thickness below | planes, ridge, overhangs and pitch FACT; 0.100 m band thickness ESTIMATE |
| `gable-minus-x`, `gable-plus-x` | `HorizontalX` profile extrusions of the triangular gable-end walls under the roof-band underside | roof planes FACT; wall thickness and gable inset (2 × band thickness) ESTIMATE |
| `door-lanai`, `window-minus-y`, `window-plus-y` | declared door/window openings cut through the rectangular walls, each with a 24 mm clear-glass infill pane | ESTIMATE placeholders (sizes and positions not printed) |
| levels | `garage` (Garage floor (lower datum)) +0.000 m, `living` (Raised living floor) +1.181 m, `plate` (Wall plate) +3.569 m, `ridge` (Roof ridge) +4.966 m | 0 and ridge FACT; living and plate DERIVED |
| grids | `x` A–D at the length chain (0, 1.54305, 8.0899, 11.1379 m), `y` 1–4 at the depth chain (0, 1.6002, 3.0607, 5.588 m) | reconstruction plan-band labels derived from the printed chains — **not** HABS grid bubbles |
| declared plan zones | `zone-raised-floor` (lanai + main block, 45.206 m²) and `zone-garage` (garage band, 17.032 m²), level-bound | declared spaces with authored footprints, **not rooms** |

Nothing is inferred: no walls are derived from footprints, no rooms are
detected, no level or grid reference is guessed. The two declared plan zones
are the floor plates printed by the length chain — their closed-form areas
close with the gross rectangle, nothing more is claimed.

## 3. Checks against the published facts

Tolerances per Consultant G0/G1: Tier-A documented dimensions ±5 mm (or
±1e-4 relative); areas ±0.5% or ±0.05 m² whichever is larger; counts exact.
Units: 1 in = 25.4 mm, 1 ft = 0.3048 m.

| Check | Oracle (closed form from the printed strings) | Model value | Result |
| --- | --- | --- | --- |
| overall length | 438.5 in × 25.4 = 11.137900 m | 11.137900 m (`wall-minus-y`/`wall-plus-y` X extent) | **PASS** (0 mm) |
| overall depth | 220 in × 25.4 = 5.588000 m | 5.588000 m (Y extent) | **PASS** (0 mm) |
| wall height | 94 in × 25.4 = 2.387600 m | 2.387600 m (wall element height) | **PASS** (0 mm) |
| ridge above lower datum | 195.5 in × 25.4 = 4.965700 m | 4.965700 m (`ridge` level; roof profile top) | **PASS** (0 mm) |
| eave overhang | 28.5 in × 25.4 = 0.723900 m | 0.723900 m (roof profile Y extent beyond the wall line) | **PASS** (0 mm) |
| length chain | 1.54305 + 6.54685 + 3.048 = 11.1379 m | grid A→D offsets | **PASS** (exact) |
| depth chain | 1.6002 + 1.4605 + 2.5273 = 5.588 m | grid 1→4 offsets | **PASS** (exact) |
| gross floor area | 11.1379 × 5.588 = 62.2385852 m² | zones 45.2063612 + 17.032224 = 62.2385852 m² (prints 62.239) | **PASS** (0.0000 m²) |
| roof pitch | rise = 0.5 × run | top plane slope 0.5 (plate +0.5 × 2.794 m = ridge; eave at −0.7239 m = plate − 0.5 × 0.7239) | **PASS** (exact) |
| raised floor + plate heights | DERIVED 1.1811 m / 3.5687 m | levels `living` / `plate` | **PASS** (DERIVED, not gated) |
| room areas, room counts, doors/windows counts | not printed on sheet 2 (nor in the 14 data pages) | zones only; opening sizes ESTIMATE | **Unchecked(no published room dimensions in either HABS source)** |
| structural stair, posts, lower garage enclosure | described in the data pages, not dimensioned | not modelled | **Unchecked(no published dimensions)** |
| NDSS space standard | US dwelling | not applicable | **Unchecked(inapplicable jurisdiction)** |

## 4. A1–A7 architectural review checklist (author's self-assessment — not a sign-off)

A7 is **PENDING**: the Staff Architect (A1–A7), Consultant (D-score) and
Archivist (sources) sign-offs are not yet recorded. Nothing below is a gate
pass; it is what the model and its outputs evidence today.

| Gate | Status | Evidence / notes |
| --- | --- | --- |
| **A1 — Setting-out and identity** | **PASS with notes** | Name states the building, the survey record and "documented reconstruction from published dimensions, not a survey". Representation `DocumentedReconstruction` on every geometry source; 15 FACT ledger entries cited to HABS HI-547 sheet 2 of 3 (LOC hi0934). Four ordered named levels (garage, living, plate, ridge). Grids are declared reconstruction plan-band labels from the printed chains — **not** HABS grid bubbles. Units: integer micrometres, metres on output. **Site north is not declared and not invented**: elevations are named +X/−X/+Y/−Y only (see §5). |
| **A2 — Plan organisation metrics** | **Unchecked (rooms pending)** | Only the two declared floor-plate zones exist (45.206 + 17.032 = 62.239 m²; closes with the gross rectangle oracle). No rooms, no adjacency graph, no served/servant classification, no circulation: the 14 HABS data pages give no room dimensions and the sheet prints only overall/chains, so no room footprint can be authored; inventing rooms would be unlabelled ESTIMATE. Area closure on the declared zones: PASS. Room counts/areas, windowless-habitable-room, circulation %: Unchecked. |
| **A3 — Typology / programme conformance** | **Unchecked (rooms pending); NDSS inapplicable** | Rooms printed on the sheet (100–106 + closets) are recorded as facts but not modelled. NDSS: `Unchecked(inapplicable jurisdiction)` (US dwelling). Scored against this fixture's own facts (~62.24 m² gross), not the 100–160 m² archetype brief. |
| **A4 — Documentation completeness** | **PASS for the P1 core + A4 completion set** | Plan cut at living + 1.2 m (`plan:living:1200`), two sections (`section:x:4450:-x` through the gable; `section:y:1000:-y` longitudinal), all **four principal elevations** (`elevation:-y`, `+y`, `+x`, `-x`), declared level datum lines, door/window schedule (3 rows: 1 door, 2 windows), space-zone schedule, element takeoff, and two A2 sheets with titleblock, register line and exact 1:100 scales (A101 general arrangement + openings schedule; A201 four elevations). Rows/values are computed from the model. **Panel placement**: a Phase 3 successor fix removed a double `min_u` subtraction in `render_view_panel` (the `Projector` already subtracts `min_u`/`max_v`) that had pushed the A201 +Y elevation 57.32 mm past its panel's right border and left the section panels of A101 off-centre (+7.24 mm here, +9.00 mm in ordinary-house A101); A201 and both A101 sheets were regenerated and a test now verifies every panel polygon lies inside its panel rectangle, centred, with positive size — the A4 PASS is sustained only after this fix. Dimension strings, grid bubbles, door swings, sill/head graphics, section/elevation markers, space tags, BeyondCut and lineweights are **now implemented** in the Phase 5 milestone (see [docs/phase5-annotations.md](../phase5-annotations.md)); its successor commit places every movable label at the first candidate that overprints no other label, so the committed plan and sheets carry zero annotation-vs-annotation text-box overlaps as well as zero label/polygon overlaps. |
| **A5 — Fabric / assembly truth** | **PASS with notes** | Finish notes are FACT (`corrugated-metal` roof, wood boards cladding, wood floor, concrete garage floor). Every element has a declared single-surface `FixedEnvelope` recipe; wall thickness, roof-band thickness, slab depths and opening sizes are labelled ESTIMATE; glazing panes are a declared infill layer with proxy flag ("not a glazed-unit specification") and no frame/sill/head/jamb is claimed. No roof build-up order is claimed (not published), no structural members are invented. |
| **A6 — Provenance, labelling and metrics honesty** | **PASS with notes** | Every authored dimension is a FACT (cited), DERIVED arithmetic, or a labelled ESTIMATE ledger entry. Every register-carrying output — the three schedules (text and SVG), both sheets and every diagnostic render caption — carries `FACTS 15 / DERIVED n / ESTIMATES 7; reconstruction from published dimensions — not a survey; not the real building`; `scarpa load` and the default element report print element/quantity reports with no register line (the register rule scopes documentation outputs, not raw reports); diagnostic captions state the representation and ledger counts; the sheet titleblock Model line says `documented reconstruction from published dimensions — not a survey; not the real building`. No "nominal" or "surveyed" claim appears anywhere. Estimate-share: 7 of 22 ledger entries; the thickness-derived volumes and all opening sizes depend on ESTIMATEs and are therefore indicative. |
| **A7 — Review decision and record** | **PENDING** | Requires Staff Architect (architecture), Consultant (engineering/D-score) and Archivist (sources) sign-off; pinned to commit and design digest `5edc9313d1a6` (re-pinned 2026-12-28 after the Archivist's source-fact corrections; earlier sign-off pin `89db5298cc1c` is superseded and the re-pinned digest awaits re-sign-off). Not self-signed. |

### Consultant checks where computable (author's note; the Consultant scores D1–D9)

| Check | Result |
| --- | --- |
| G1 room/floor area closure on the declared zones | **Pass(FACT-derived)**: 62.2385852 m² vs closed form 62.2385852 m² (0.0000 m²) |
| Tier-A linear dims on printed strings (overall, wall, ridge, eave) | **Pass** (all 0 mm error vs exact inch→metre conversion) |
| Counts (rooms, doors, windows, columns, storeys, grids) | rooms **Unchecked** (not modelled); doors/windows are ESTIMATE placeholders, not gated; storeys (levels) 4 declared; grids 2 families × 4 lines (reconstruction labels) |
| Estimate-derived metrics | wall/roof/floor volumes and opening areas are indicative only |
| D9 (no invented facts) | No uncited dimension is labelled FACT; the two areas that matter are FACT-derived and close with the oracle |

## 5. Honest limits (and typed Unsupported)

- **Not a survey and not the real building.** Geometry is reconstructed from
  the sheet-2 printed strings; dimensions printed only in fractions of an
  inch are converted exactly (× 25.4 mm). Unprinted measurements are labelled
  ESTIMATE and their derived metrics are indicative.
- **No rooms, stair, posts or lower-storey enclosure yet.** Room layout,
  the straight stair, the raised-floor posts, the lower garage/basement
  enclosure and closets are not modelled: the 14 HABS data pages carry no
  room dimensions or stair dimensions (they describe a skirted lattice crawl
  space, not a habitable basement, and an exterior wood entry stair with no
  dimensions). The model declares two floor-plate zones only; no room area
  is claimed.
- **FixedEnvelope non-datum faces draw neutral.** A `FixedEnvelope` stack
  colours only its declared datum face (the thickest-layer material); its
  opposite and side faces draw in the neutral role colour
  (`unmapped / neutral face`) until a later phase colours them from the
  declared stack. Every HAPCo wall declares its local −Y face as datum, so the
  +Y, +X and −X elevations (which see opposite faces) show neutral grey walls
  beside the teal `wood-cladding` of the profile-extruded gable triangles in
  the same elevation; `wall-minus-y`'s datum is its outer face. The neutral
  wall faces state honestly that no build-up is claimed on those surfaces.
- **Wall datum faces and pane placement.** `wall-minus-y` declares its local
  −Y datum on the outer (exterior) face, so `door-lanai` and `window-minus-y`
  panes sit flush at the outer face. `wall-plus-y` (and the two end walls)
  declare their local −Y datum on their *interior* face, so `window-plus-y`'s
  pane sits at the interior face of `wall-plus-y`. The caption "flush at
  declared host datum (-Y)" is honest for all three because the datum is the
  declared host face, never presumed exterior.
- **No compass names.** No site north is declared or interpreted
  (`Site.north_azimuth_millidegrees` is retained legacy metadata no kernel
  reads); elevations are named by world direction (`elevation:-y` / `+y` /
  `+x` / `-x`). A compass word appears only inside the conditional bracket
  `(… side when +Y is north)`.
- **Roof build-up not represented.** The roof is a closed band under the
  published 6/12 planes with eave soffits and a single corrugated-metal
  surface recipe; layers, rafters and the sheet profile are not modelled and
  not claimed.
- **Opening sizes, positions and the 24 mm clear-glass panes are labelled
  ESTIMATE placeholders**, not published facts; the opening schedule prints
  them as such and the caption calls the panes a 1D conduction proxy.
- **Phase 5 update (annotation layer):** declared dimensions (length 11.138 m
  between grids A–D, depth 5.588 m between grids 1–4, wall plate 3.5687 m above
  the garage datum), grid bubbles and projected grid lines, a declared swing
  for the lanai door, window reveal lines, view markers for the two committed
  sections and the four elevations, the two declared plan-zone tags, the
  `BeyondCut` role with a lineweight hierarchy, exterior/interior assembly
  designation and sheet page selection are **implemented**; see
  [docs/phase5-annotations.md](../phase5-annotations.md). The `Roof ridge`
  level is deliberately **not** marked `Roof (TOS)` (it is the ridge, not the
  top of structure). Still not modelled: hatch patterns, PDF export, rooms,
  stair, posts, the enclosed lower storey.
- **Remaining typed Unsupported / not modelled in this milestone:** room
  detection (none, by design — spaces are declared), compass-named views,
  non-cardinal or cut elevation definitions, dimension strings, grid bubbles,
  door swings, window sill/head graphics, section/elevation markers on plans,
  hatch/lineweights, PDF export, sheet size selection.

## 6. Source conflict register (HABS-internal)

Two HABS records describe this house: the measured drawing **sheet 2 of 3**
and the **14 data pages** (`hi0934data.pdf`, public domain, read 2026-12-27).
They disagree in places. **The fixture follows sheet 2 of 3 for all geometry**
(every ledger dimension string was read from sheet 2); the data pages are
context only and are not modelled.

| Quantity | Sheet 2 of 3 (full-resolution read) | 14 data pages | Fixture follows |
| --- | --- | --- | --- |
| Overall width | 18′-4″ | 18′-5″ | **sheet** |
| Overall depth (with garage) | 36′-6½″ | 35′-11¾″ | **sheet** |
| Garage length | 10′-0″ | 9′-7¾″ | **sheet** |
| Living portion | 26′-6½″ (5′-0¾″ lanai + 21′-5¾″ main) | 18′-5″ × 26′-4″ | **sheet** |
| Ridge height | 16′-3½″ | 16′-7″ | **sheet** |
| Roof form | gable sections drawn (cross and longitudinal sections), 6/12 | text: "6 in 12, hipped" | **drawn planes** |
| Room 103 | BEDROOM | "enclosed porch (103) … bedroom and laundry" (with an unedited reviewer query in the source itself) | rooms not modelled; use names not modelled |
| Rooms 104 / 105 | 104 BEDROOM, 105 BATHROOM | 104 bedroom, 105 bathroom | agree |
| Enclosed porch corner | sheet shows the enclosure | "north corner enclosed" (south-side porch) | unresolved; not modelled |
| Interior door height | not printed | 6′-6″ (p.10) and 6′-5¾″ (same page) | conflict noted; openings are ESTIMATE placeholders |
| Room dimensions, stair dimensions, door/window head and sill heights, ceiling heights, post positions | not printed on sheet 2 (only overall, chain and band strings) | not given | **no source — room areas remain Unchecked** |

**Sheet room numbering (FACT list, full-resolution re-crops 2026-12-28):**
100 LANAI / "WOOD DECK", 101 LIVING ROOM / "WOOD FLOOR", 102 KITCHEN /
"WOOD FLOOR", 103 BEDROOM / "WOOD FLOOR", 104 BEDROOM / "WOOD FLOOR", 105
BATHROOM, 106 GARAGE / "CONCRETE", plus CLOSETs, a HOT WATER CLOSET and the
notes SLOPE AT CEILING, DOWN (exterior stair), WOOD CABINET, EXTERIOR CABINET.
The band strings 5′-3″ / 4′-9½″ / 8′-3½″ are not labelled; mapping them to
rooms is DERIVED.

**Data-page build-up facts captured as context (not modelled in this
milestone):** single-wall plank frame; circular-sawn nominal 4″×4″ wood
posts on stones (~10″ diameter) carrying 4″×4″ sills with pairs of 2″×4″
up-braces; **skirted crawl space** enclosed by 2″×4″ battens at 2′-4″ centres
with lattice nailers (the "enclosed lower storey" is a skirted crawl space,
not a habitable basement — the garage is the only ground-level concrete
floor); walls are vertical tongue-and-groove boards **7/8″ thick, 11½–12″
wide** forming both framing and finish (rough-sawn outside, plane-sawn
inside), 1″×6″ trim and a 1¾″×3½″ drip mould at the wall base; floor joists
nominal 2″×4″ at 2′-0″ centres; roof trusses, top and bottom chords and
ceiling joists 2″×4″ at 3′-0″ centres, corrugated metal on full 2″×4″ purlins
at 3′-0″ centres, rafter tails projecting **2′-5½″** beyond the facades, wood
frieze board, no cornice; **no chimneys and no heating method**; entry door
five-panel wood + three-panel screen **2′-6″ × 6′-6″** (1⅜″ thick), interior
doors 2′-6″ × 6′-6″ (height conflict above); windows **six-over-six
single-hung wood sash 2′-10″ × 4′-6½″** (1⅜″ thick) with 2¼″ drip caps;
floors circular-sawn T&G boards ¾″ thick × 5″ wide (sheet linoleum in wet
areas); the only stair is the exterior wood entry stair to the lanai (no
dimensions published). History: erected 1924, builder Masaru Takaki,
architect unidentified (purported David E. Root, Engineer); kitchen and
bathroom modified in the 1980s; a water-heater shed and a garage post were
added (dates indeterminate).

**Why the modelled wall thickness is not changed here.** The data pages put
the single-wall board thickness at 7/8″ (22.2 mm), far from the modelled
0.1524 m ESTIMATE placeholder. The Archivist's recommendation (2026-12-28)
is to keep the geometry unchanged in this milestone and reword the estimate
rationale only; a v2 follow-up can re-model the walls from the data-page
build-up. The ledger entry and this document say so explicitly, so no output
claims 0.1524 m as fact.
