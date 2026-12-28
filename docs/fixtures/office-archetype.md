# GP-03 fixture: authored UK mid-rise office archetype — declared nominal model

**Status:** an **authored archetype — not a real named building and not a
survey.** The programme brief below is the design (authored ground truth);
the published norms it is measured against are cited by page where
page-verified and marked **cited target** where they are not. **Staff
Architect A7 review: ACCEPT** (stands at `main` `3243126`, digest
`d9cc30dad950`; **re-affirmed for the re-pinned digest `5fe6c2ea5e38`** at the
PR #14 review, head `b09fdf11`, N1 closed — see
[docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md)); Consultant
D-scoring is recorded: office 2.63 (pack 2.56). Parallel fixtures built on this oracle: the Phase 6
families re-expression [office-archetype-families.md](office-archetype-families.md)
(39 types / 479 instances, digest `a968fd79f198`) and its Phase 7
materials-density sibling
[office-archetype-families-materials.md](office-archetype-families-materials.md)
(declared densities, digest `68bb92cbe527`).

- Generator: `scarpa.examples.office_archetype()` (`src/examples.blood`),
  emitted by `scarpa example office-archetype examples/office-archetype.scarpa.json`.
- Committed model: [`examples/office-archetype.scarpa.json`](../../examples/office-archetype.scarpa.json),
  schema version 6, design digest **`5fe6c2ea5e38`** (re-pinned by the
  Phase 8b N1 datum correction; it was `d9cc30dad950`).
- Representation: every geometry source is **Nominal**; no `source_facts`
  ledger is permitted on a nominal model. Every register-carrying output
  prints `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared
  nominal model — not a survey and not the real building`.
- Committed outputs (byte-checked against regeneration by
  `tests/phase4_tests.blood`):
  - renders under [`docs/renders/`](../renders/):
    `office-archetype-plan-ground.svg` (`plan:ground:1200`),
    `office-archetype-plan-l1.svg` (`plan:l1:1200`, typical floor),
    `office-archetype-plan-l6.svg` (`plan:l6:1200`, top office floor),
    `office-archetype-section-y19m.svg` (`section:y:19000:-y`, longitudinal
    section through the core),
    `office-archetype-section-x13m5.svg` (`section:x:13500:-x`, transverse
    section through the core and a meeting-room row),
    `office-archetype-elevation-minus-y.svg`, `-elevation-plus-y.svg`,
    `-elevation-plus-x.svg`, `-elevation-minus-x.svg` (four principal
    elevations, world-direction names);
    `office-archetype-sheet-a101.svg` (A2: ground plan, typical L1 plan,
    section y = 19 m, elevation −Y at 1:250),
    `office-archetype-sheet-a201.svg` (A2: four principal elevations at 1:250);
  - schedules under [`docs/schedules/`](../schedules/):
    `office-archetype-spaces.{txt,svg}`, `-openings.{txt,svg}`,
    `-takeoff.{txt,svg}` (per-level totals for all 7 storeys + roof).

## 1. Programme brief (authored; the oracle)

A **seven-storey UK mid-rise office** (ground + L1–L6) on a square plate
**38 × 38 m** outer (1444 m² gross per storey), **floor-to-floor 3.6 m**
(FFL to slab soffit 3.3 m, 0.3 m slab), a **regular 9.5 m column grid**
(4 bays each way, 5 × 5 grid lines, 8 interior columns per storey), a central
**20 × 12 m core** and **open floor plates with three meeting rooms**. UK
jurisdiction default. Every storey repeats the same plan; ground adds the
entrance double door.

| Programme item | Per storey | Count over 7 storeys | Basis |
| --- | --- | --- | --- |
| Open office south (L-shaped zone) | 385.498 m² | 2 698.483 m² | south band minus the meeting-room block |
| Open office west | 104.400 m² | 730.800 m² | 8.7 × 12.0 m |
| Open office east | 104.400 m² | 730.800 m² | 8.7 × 12.0 m |
| Open office north | 474.980 m² | 3 324.860 m² | 37.4 × 12.7 m |
| Meeting rooms 1–3 | 28.200 m² each (84.600) | 592.200 m² | 6.0 × 4.7 m each |
| Core circulation (lift lobby + passage + WC corridor) | 76.260 m² | 533.820 m² | T-shaped polygon |
| Stair 1, Stair 2 (wells) | 21.120 m² each | 295.680 m² | 2.4 × 8.8 m each |
| Lift wells (3) | 24.700 m² | 172.900 m² | 6.5 × 3.8 m |
| Plant and riser | 9.880 m² | 69.160 m² | 2.6 × 3.8 m |
| IT / comms room | 9.500 m² | 66.500 m² | 2.5 × 3.8 m |
| Male WC, Female WC | 12.090 m² each | 169.260 m² | 3.9 × 3.1 m each |
| Accessible WC | 9.300 m² | 65.100 m² | 3.0 × 3.1 m |
| Cleaner store | 8.680 m² | 60.760 m² | 2.8 × 3.1 m |
| **Declared spaces per storey** | **17** (**1358.618 m²**) | **119** (**9510.323 m²**) | closed-form footprints |

Every declared space has a unique id, name, level binding and closed-form
floor area. Every core room opens off the core circulation through a door in
an X-parallel partition (the lift lobby band serves stairs 1/2, the three
lift wells, plant and IT; a 2.0 m passage leads to a 1.5 m rear corridor
serving male/female/accessible WCs and the cleaner store). No room is sealed.

## 2. Model content

| Element | Geometry |
| --- | --- |
| External walls | Four 0.30 m thick `FixedEnvelope` walls per storey: `wall-s-<level>` and `wall-n-<level>` (38 m, FFL to soffit 3.3 m) carry the **ribbon window bands** (sill 0.30 m, 2.70 m high, head 3.0 m: 34.0 × 2.7 m per band; ground south has two 12.0 m bands flanking the 3.0 × 2.4 m entrance door); `wall-w-<level>` and `wall-e-<level>` are plain precast walls with no openings. **Stack orientation (Phase 8b N1):** the authored `FixedEnvelope` datum is each box's local −Y face and layers grow inward (+Y), so `wall-s-*` (datum y = 0, the exterior south face) and `wall-w-*` (datum its south end, y = 0.3) declare `precast-concrete 200 / insulation-wool 75 / gypsum 25` — cladding first at the datum; `wall-n-*` (datum y = 37.7, the **room-side** face; exterior face y = 38.0 is the opposite face) and `wall-e-*` (datum its south end, y = 0.3) declare the reversed `gypsum 25 / insulation-wool 75 / precast-concrete 200` — lining first at the datum, cladding last on the exterior side. |
| Core | 0.30 m core walls forming the 20 × 12 m core (`core-wall-{s,n,w,e}-<level>`), 0.20 m core partitions, doors from circulation: 1 core entrance door (1.2 m) in `core-wall-s`, 7 doors in the lobby partitions (stair 1, lifts ×3, plant, IT, stair 2), 4 doors in the rear WC corridor wall (male, female, accessible, cleaner). |
| Meeting rooms | Three 6.0 × 4.7 m rooms on the south band: partitions `meet-part-1/2/3-<level>` and `meet-part-n-<level>` (the latter carries 3 doors). |
| Columns | 8 interior columns per storey at the 9.5 m grid intersections (0.5 × 0.5 m, FFL to soffit); no perimeter columns (the façade is declared as bearing). |
| Slabs | 7 floor slabs (`slab-<level>`, 38 × 38 × 0.3 m, top at the level elevation) and a flat roof slab `slab-roof` (38 × 38 × 0.3 m, top at +25.2 m, flush with the plate). |
| Levels | `ground` +0.000, `l1` +3.600, `l2` +7.200, `l3` +10.800, `l4` +14.400, `l5` +18.000, `l6` +21.600 (each storey height 3.6 m), `roof` +25.200. |
| Grids | `x` A–E and `y` 1–5, 9.5 m spacing, 4 bays each way (spacing declared on the grid families). |
| Openings | 15 windows (ribbon bands: ground 3, L1–L6 2 each) and 106 doors (15 per storey + the ground entrance) — all cut through their host wall and carrying a 24 mm `clear-glass` infill placeholder pane. |

## 3. Area accounting and norms (page-verified citations)

**Measurement basis (declared, never mixed in a ratio):** RICS *Code of
Measuring Practice*, 6th ed. (effective 1 May 2015), page-verified by the
Archivist (brief `e2665d31` rev 2): **GIA** = p.15 §2.0, area measured to
the internal face of the perimeter walls at each floor level; **NIA** = p.19
§3.0, the usable area to the internal face of the perimeter walls, including
entrance halls and notional lift lobbies/fire corridors, excluding common
entrance halls/atria/landings/balconies, toilets, lift/plant/tank rooms,
stairwells and lift wells. BCO *Guide to Specification* 2019 (concertina
summary) is the efficiency band — **information, not pass/fail** (the
Consultant's rule).

| Quantity | Closed form / basis | Value |
| --- | --- | --- |
| GIA per storey | 37.4 × 37.4 (internal face of the 0.3 m perimeter walls) | **1 398.760 m²** |
| GIA, 7 storeys | 7 × 1 398.760 | **9 791.320 m²** |
| Declared spaces per storey | sum of the 17 declared footprint areas | 1 358.6175 m² |
| Internal wall footprint per storey | GIA − declared spaces = core walls 18.84 + core partitions 16.42 + meeting partitions 4.8825 | 40.1425 m² |
| **NIA per storey** | open offices 1 069.2775 + meeting rooms 84.6 + core circulation 76.26 + cleaner store 8.68 | **1 238.8175 m²** |
| **NIA, 7 storeys** | 7 × 1 238.8175 | **8 671.7225 m²** |
| **NIA : GIA** | 8 671.7225 / 9 791.320 | **88.57 %** |
| Core footprint ratio | 20 × 12 = 240 m² / 1 398.760 | **17.16 % of GIA** |
| Core service (excl. circulation) | stairs 42.24 + lifts 24.7 + plant 9.88 + IT 9.5 + WCs 33.48 (+ cleaner store 8.68) | 119.80 m² = **8.56 % of GIA** (128.48 = 9.18 % with the cleaner store) |
| Core circulation share | 76.26 / 1 398.760 | **5.45 % of GIA** (6.16 % of NIA) |
| Column footprint | 8 × 0.5 × 0.5 = 2.0 m² / 1 398.760 | **0.143 % of GIA** |
| Stair well area | 2 × 21.12 | 42.240 m² per storey |
| FAR (declared site 44 × 44 m = 1 936 m²) | 9 791.320 / 1 936 | **5.0575** |
| Site coverage | 1 444 / 1 936 | **74.6 %** |

| Norm / target | Source (page-verified unless marked) | Model value | Result |
| --- | --- | --- | --- |
| NIA : GIA low-rise (≤ 9 storeys) 80–85 % | BCO Guide to Specification 2019, concertina summary p.2 | **88.57 %** | **above the band — information only** (small 17.2 % core on an efficient 38 m square deep plate; the band is context, not a pass/fail gate) |
| Floor-to-ceiling new-build 2.6–2.8 m (deep plan 2.8–3.2 m) | BCO 2019 p.2 | 3.3 m FFL to slab soffit (no suspended ceiling modelled) | **above the band — information only**; floor-to-floor 3.6 m is inside the GP-03 brief's 3.6–4.2 m declared range |
| Column grid 9.0 / 10.5 / 12.0 / 15.0 m | BCO 2019 p.2 | 9.5 m square grid, 4 bays each way | **regular** (bays within ±10 % of modal = 100 %); 9.5 m sits between the BCO 9.0 and 10.5 m options |
| Column area ≤ 1–2 % GIA | Staff Architect A1.1 (architectural rule of thumb) | 0.143 % | **Pass** |
| Wall-to-floor ratio target < 0.4 | BCO 2019 p.2 | not computed (external wall area per m² of floor) | **Unchecked(no wall-to-floor query in this milestone)** |
| Primary circulation 15–22 % of NIA | BCO 2019 p.2 | 6.16 % of NIA | **below the band — information only**: the plates are open-plan with no office-side corridors; only the core lobby/passage/WC corridor is declared circulation (an interior corridor network is not modelled) |
| Workplace density 8–10 m² NIA per workspace | BCO 2019 p.2 | implied 124–155 workspaces per storey (1 238.8175 / 10 = 123.9 to / 8 = 154.9) → 867–1 084 over 7 storeys | **indicative** — workspaces are not modelled |
| Population 10–12.5 m² NIA per person | BCO 2019 p.3 | 99–124 persons per storey (1 238.8175 / 12.5 … / 10) → 693–867 over 7 storeys | **indicative**; this is the declared occupant-load input for egress (below) |
| Core 10–12.5 m² NIA per person | BCO 2019 p.2 | core interior 221.16 m² / 99–124 persons = 1.8–2.2 m²/person | **different metric, for scale only**: 10–12.5 m² NIA per person is a core-allowance band per occupant, not a core-area ratio, so the model value is not compared as a pass/fail; the core is compact (17.16 % of GIA) for a 38 m plate |
| Daylight window-to-core 6–13.5 m deep plan | BCO 2019 p.2 | **13.0 m outer face to core outer face** (north/south; 12.7 m internal face to core wall), **9.0 m outer face** (east/west; 8.7 m internal face) | **within the deep-plan band** (information only; the face is stated because the band is an outer-face rule of thumb); daylight factor 2–5 % (BCO p.6) **Unchecked(no daylight solver; EN 17037 in P4)** |
| FAR on a declared site (±1 %) | GP-03 acceptance criteria (independent takeoff of the same geometry) | 5.0575 | **Pass** (closed-form, exact) |
| Egress: occupant load, travel distance, exit width, one-exit limits | ADB / IBC 2021 **cited targets (not page-verified)** | occupant load indicatively 99–124 per storey; no path solver | **Unchecked(cited target; no path solver in this milestone)** |
| Sanitary provision | BS 6465-1 **cited target (not page-verified)** | 3 WCs per storey (male, female, accessible) declared as rooms; fixtures not modelled | **Unchecked(cited target and no fixture counts modelled)** |
| Accessibility: accessible WC, route clear width, lift | ADB Vol 2 / BS 8300-2 **cited targets** | accessible WC 9.30 m² per storey; 3 lift wells; entrance door 3.0 m | **Unchecked(cited targets; no clearance/turning geometry modelled)** |
| Storey heights | GP-03 brief 3.6–4.2 m floor-to-floor | 3.6 m × 6 (ground to L6) + 3.6 m roof | **Pass** |

## 4. A1–A7 architectural review checklist (author's self-assessment — not a sign-off)

**Staff Architect A7 review: ACCEPT** (stands at `main` `3243126`; re-affirmed
for the re-pinned digest `5fe6c2ea5e38` at the PR #14 review, head
`b09fdf11`). The
Consultant D-scoring is recorded: office 2.63 (pack 2.56); the Archivist sign-off is not
recorded here.

| Gate | Status | Evidence / notes |
| --- | --- | --- |
| **A1 — Setting-out and identity** | **PASS with notes** | Name: "authored UK programme, not a real named building"; every geometry source Nominal. Eight ordered levels (ground +0.000 … roof +25.200), two grid families (A–E, 1–5) with declared 9.5 m spacing and 100 % bay regularity, 8 columns per storey at the grid nodes. Units integer micrometres, metres on output. No site north declared or invented. |
| **A2 — Plan organisation metrics** | **PASS with notes** | 119 declared spaces (17 per storey) with unique id, name, level and closed-form areas; per-storey accounting closes exactly: declared 1 358.6175 + internal walls 40.1425 = GIA 1 398.760 m². NIA : GIA 88.57 % on the declared RICS basis; core 17.16 %; core circulation 5.45 % GIA; every core room opens off circulation. Notes: declared spaces, not inferred rooms; no adjacency graph, served/servant classification or daylight solve. |
| **A3 — Typology/programme conformance** | **PASS against the brief; norms reported** | 7 storeys in 3.6–4.2 m band, regular 9.5 m grid, core with 2 stairwells + 3 lift wells + WCs + plant, open plates ≤ 1 500 m² (1 069.278 m² open per storey; 1 398.760 m² GIA), meeting rooms, entrance, declared site for FAR. BCO metrics reported as information (several outside their typical bands, stated honestly); egress, sanitary and accessibility **Unchecked** as cited targets. |
| **A4 — Documentation completeness** | **PASS for the P1 core + completion set** (Phase 5 completes the annotation layer: dimensions, grid bubbles, door swings, reveals, markers, space tags, BeyondCut and lineweights — see [docs/phase5-annotations.md](../phase5-annotations.md); the Phase 5 successor places every movable label at the first candidate that overprints no other label, so the committed plans and sheets carry zero annotation-vs-annotation text-box overlaps as well as zero label/polygon overlaps) | Three plan cuts (ground, typical L1, L6) at 1.2 m; two sections (y = 19 m through the core; x = 13.5 m transverse); four principal elevations; two A2 sheets (A101 general arrangement; A201 four elevations) with titleblock/register/exact 1:250 scales; space/opening/takeoff schedules (text + SVG) with per-level totals for all seven storeys and the roof. Rows/values computed from the model. **Sheet datum labels:** the Phase 4 successor (`panel_datum_gutter`, `src/render.blood`) reserves a left gutter for the horizontal level datum labels on the A101 section/elevation and all four A201 panels, so no label box overlaps any drawn polygon (pre-fix the labels sat at x 33.43/255.93 over 4–14 polygons; now the widest labels start at 13.11 / 235.61 with geometry at 50.57 / 273.07 and the other level labels right-align to the same right edge 40.25 / 262.75; a test asserts zero label/polygon overlaps on all seven committed sheets). A4 PASS is sustained only after this fix. Missing (Phase 3 carry-overs): dimension strings, grid bubbles, door swings, section/elevation markers, room tags, hatch/lineweights; **a paginated/multi-panel schedule sheet is a P2 continuation** — the openings schedule of 121 rows exceeds a single schedule panel (typed `Unsupported`) and is committed as a standalone schedule instead. |
| **A5 — Fabric/assembly truth** | **PASS with notes** | Declared `FixedEnvelope` projected stacks (façade precast concrete/insulation/gypsum; partitions gypsum/insulation; core concrete; columns concrete; slabs concrete/insulation/screed; roof concrete/insulation/waterproofing). Projected fields, not coupled build-ups; the 24 mm clear-glass panes are declared infill placeholders. No fake structural members; columns are declared concrete columns (not a structural design). No stair flights, lift cars or sanitary fixtures modelled (declared rooms only). |
| **A6 — Provenance, labelling and metrics honesty** | **PASS** | Every register-carrying output prints the nominal register line; the diagnostic caption states the nominal representation; the name states authored/non-real. RICS and BCO citations are page-verified; ADB/IBC/BS 6465/BS 8300 cited targets are never presented as gates. BCO bands are reported as information, not pass/fail. |
| **A7 — Review decision and record** | **Staff Architect: ACCEPT** (stands at `main` `3243126`); Consultant and Archivist sign-offs not recorded here | Originally pinned to the design digest `d9cc30dad950`; **re-pinned to `5fe6c2ea5e38` by the Phase 8b N1 datum correction and re-affirmed by the Staff Architect** at the PR #14 review (head `b09fdf11`, N1 closed) — [docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md). Not self-signed; Consultant D-scoring is recorded: office 2.63 (pack 2.56). |

## 5. Honest limits (and typed Unsupported)

- **Authored archetype, not a real building; declared nominal model.** The
  programme is the oracle; norms are cited or marked cited targets.
- **Openings only on X-parallel identity-frame hosts.** Declared openings on a
  transformed host frame fail typed `Unsupported`, so the east and west end
  walls have no windows. A real ribbon-window building would have end
  windows; this is a Scarpa capability boundary, recorded honestly.
- **No stair flights, lift cars, sanitary fixtures, doors leaves or ceilings.**
  The stairwells, lift wells and WCs are declared rooms only; ceiling void not
  modelled (floor-to-ceiling reads 3.3 m).
- **FixedEnvelope non-datum faces draw neutral** (the +Y elevation shows
  `wall-n` neutral; the −Y elevation draws each authored wall's world −Y
  datum face — the south wall's exterior face, the south end faces of the
  Y-long walls and the south faces of the partitions and core walls — in the
  projected field's thickest-layer colour; measured 617 polygons:
  `precast-concrete` 75, `gypsum` 70, `concrete` 343, plus the 121
  `clear-glass` opening infill panes and 8 neutral (`#B9C0C7`) slab edges; the
  +y, +x and −x elevations are fully neutral `#B9C0C7`, 617 faces each). The
  Phase 8b
  N1 correction declares the north and east stacks lining-first so the
  cladding is the last declared layer on the exterior side; the north
  exterior face (the opposite face of `wall-n`) and the faces at x = 0 and
  x = 38.0 (the −x and +x elevation sides) remain neutral, unchanged.
- **No egress path solver, no daylight solver, no structural or thermal
  analysis.** Travel distance, exit widths, sanitary provision and
  accessibility clearances are **Unchecked** against cited targets; daylight
  factor is **Unchecked**; the declared occupant load (99–124 per storey) is
  an indicative input, not a code determination.
- **FAR site is the declared 44 × 44 m boundary**, not a surveyed plot.
- **Unsupported in this milestone:** multi-panel schedule sheets that would
  exceed a panel (`schedule openings has 121 rows and does not fit its panel`
  fails typed `Unsupported`; the standalone schedule is committed instead),
  emergent rooms/zones.
- **Phase 5 update (annotation layer):** dimension strings (X 38.000 m, Y
  38.000 m, Z 25.200 m), grid bubbles (5 × 5 families) and projected grid lines
  on the sections/elevations, one declared swing per `Door` opening (all 106)
  and window reveal lines, 119 space tags with the id/dot fit fallback for
  small rooms, section/elevation markers, the `BeyondCut` role with the
  lineweight hierarchy, the `Roof (TOS)` level kind, exterior/interior
  assembly designation and sheet page selection (A3/A2/A1/A0) are
  **implemented**; see [docs/phase5-annotations.md](../phase5-annotations.md).
  Still not modelled: hatch patterns, PDF export, paginated schedule sheets.
  **Phase 6 update (families, schema v6):** element types and family instances
  are implemented; the same office archetype is re-expressed as 39 types and
  479 instances in the parallel fixture
  [`office-archetype-families.scarpa.json`](../../examples/office-archetype-families.scarpa.json)
  (see [docs/fixtures/office-archetype-families.md](office-archetype-families.md)
  and [docs/phase6-families.md](../phase6-families.md)). This authored fixture's
  element data is unchanged by Phase 6; its digest is `5fe6c2ea5e38`
  (re-pinned by the Phase 8b N1 correction — the authored `wall-n-*` /
  `wall-e-*` stacks are declared lining-first, see
  [docs/phase8b-n1-datum-fix.md](../phase8b-n1-datum-fix.md)).

## 6. Measured timings (this host; pack D7 table in [docs/performance.md](../performance.md))

Same host as [docs/phase4-p1-fixtures.md](../phase4-p1-fixtures.md) §6 (Windows
11, Ryzen 7 8845HS, 15.31 GiB RAM), 1 warm-up + 7 timed runs, wall clock via
`Stopwatch`, peak working set sampled at ~1 ms. This is a small measurement
table for the fixture; a full p50/p95/p99 distribution (≥ 20 runs) is **pack
D7 evidence to follow** — the 7-run numbers below are indicative only.

| Workload | p50 (min–max) | peak WS |
| --- | --- | --- |
| `example office-archetype` (build + validate + save 1.36 MB) | 272.1 ms (247.8–300.0) | ≤ 9.5 MB |
| `render office elevation` | 62.0 ms (61.2–71.7) | ≤ 14.0 MB |
| `render office plan:l1:1200` | 63.1 ms (56.3–79.0) | ≤ 13.1 MB |
| `render office section:y:19000:-y` | 70.7 ms (61.5–77.4) | ≤ 13.5 MB |
| `schedule office takeoff.txt` | 61.6 ms (58.9–62.9) | ≤ 8.2 MB |
| `sheet office A101` (4 panels @250) | 89.5 ms (77.6–93.6) | ≤ 14.7 MB |
