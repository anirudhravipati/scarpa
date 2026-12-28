# GP-02 fixture: authored UK primary school archetype — declared nominal model

**Status:** an **authored archetype — not a real named school, not a survey,
and not a reconstruction of any existing building.** The programme brief
below is the design (authored ground truth); the published norms it is
measured against are cited by page where page-verified and marked
**cited target** where they are not. Nothing here is signed off: A7 review and
Consultant D-scoring are outstanding.

- Generator: `scarpa.examples.school_archetype()` (`src/examples.blood`),
  emitted by `scarpa example school-archetype examples/school-archetype.scarpa.json`.
- Committed model: [`examples/school-archetype.scarpa.json`](../../examples/school-archetype.scarpa.json),
  schema version 5, design digest **`4f44c95cbe1a`**.
- Representation: every geometry source is **Nominal**. A nominal model may
  not declare a `source_facts` ledger (validation refuses it), so every
  output prints `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared
  nominal model — not a survey and not the real building`.
- Committed outputs (all byte-checked against regeneration by
  `tests/phase4_tests.blood`):
  - renders under [`docs/renders/`](../renders/):
    `school-archetype-plan.svg` (`plan:ground:1200`),
    `school-archetype-section-cross.svg` (`section:x:44500:-x`, through the
    classroom zone),
    `school-archetype-section-long.svg` (`section:y:5000:-y`, longitudinal
    through the south band),
    `school-archetype-elevation-minus-y.svg`, `-elevation-plus-y.svg`,
    `-elevation-plus-x.svg`, `-elevation-minus-x.svg` (the four principal
    elevations, named by world direction only);
    `school-archetype-sheet-a101.svg` (A2: plan, cross section, elevation −Y
    and the space schedule — 4 panels),
    `school-archetype-sheet-a201.svg` (A2: four principal elevations),
    `school-archetype-sheet-a301.svg` (A2: door/window openings and element
    takeoff schedules);
  - schedules under [`docs/schedules/`](../schedules/):
    `school-archetype-spaces.{txt,svg}`, `-openings.{txt,svg}`,
    `-takeoff.{txt,svg}`.

## 1. Programme brief (authored; the oracle)

A **210-pupil one-form-entry UK primary school**: Reception plus Years 1–6,
30 pupil places per year group, **single storey**, on a linear rectangular
plan **89.6 × 15.0 m** (outer). UK jurisdiction default. The purpose of the
archetype is to give the P1 planning checks a realistic, exactly measurable
primary school: programme compliance, BB103 area/per-pupil norms, circulation
share, corridor clear width, openings, schedules and documentation.

| Programme item | Count | Authored area (m²) | Basis |
| --- | --- | --- | --- |
| Entrance foyer | 1 | 36.000 | 4.5 × 8.0 m, entrance double door 1.8 m |
| Hall (dining and PE) | 1 | 164.000 | 20.5 × 8.0 m |
| Class Y1, Y2 (infants) | 2 | 62.000 each | 7.75 × 8.0 m, 30 places |
| Class Y3–Y6 (juniors) | 4 | 55.000 each | 6.875 × 8.0 m, 30 places |
| Class R (reception, EYFS) | 1 | 69.000 | 8.625 × 8.0 m, 30 places (2.3 m²/place) |
| Shared practical area | 1 | 40.200 | 5.025 × 8.0 m |
| School kitchen | 1 | 46.800 | 5.85 × 8.0 m |
| Library / LRC | 1 | 29.640 | 7.6 × 3.9 m |
| Staff room | 1 | 30.615 | 7.85 × 3.9 m |
| Admin office | 1 | 28.743 | 7.37 × 3.9 m |
| Head teacher office | 1 | 11.505 | 2.95 × 3.9 m |
| Small group rooms | 2 | 9.165 each | 2.35 × 3.9 m |
| SEN / quiet room | 1 | 12.168 | 3.12 × 3.9 m |
| Medical room | 1 | 11.427 | 2.93 × 3.9 m |
| Family room | 1 | 11.427 | 2.93 × 3.9 m |
| Shared study and breakout | 1 | 64.506 | 16.54 × 3.9 m |
| Pupil WCs (girls, boys) | 2 | 17.160 each | 4.4 × 3.9 m |
| Accessible WC | 1 | 11.427 | 2.93 × 3.9 m |
| Staff WC | 1 | 6.669 | 1.71 × 3.9 m |
| Plant room | 1 | 14.274 | 3.66 × 3.9 m |
| Teaching stores | 4 | 12.870 ×3, 12.909 | 3.30 × 3.9 m; the last takes the remainder |
| Corridor | 1 | 195.800 | 89.0 × 2.2 m clear |
| **Declared spaces total** | **31** | **1232.370** | sum of the closed-form footprint areas |

The plan is a linear **double-loaded** layout: a south band (foyer, hall,
7 classrooms, shared practical area, kitchen; 8.0 m deep), a **2.2 m clear
central corridor**, and a north band (15 rooms plus four stores; 3.9 m deep).
Every room opens off the corridor through a declared door. Every working room
has an external facade window (the school kitchen included: a 2.4 m × 1.65 m
window at sill 0.9 m on the south facade). The windowless rooms are the
entrance foyer (which has the 1.8 × 2.4 m entrance double door instead), the
plant room and the four stores — six service rooms, none of them a habitable
teaching space; the kitchen is not among them.
No columns: load-bearing wall construction, so the declared grid is the
**wall-centreline setting-out grid** rather than a column grid.

## 2. Model content

| Element | Geometry |
| --- | --- |
| External walls | Four rectangular `FixedEnvelope` walls 0.30 m thick, 3.9 m high: `wall-south` and `wall-north` (89.6 m) carry all facade openings (windows and the entrance door); `wall-west` and `wall-east` (0.3 × 14.4 m) are solid. |
| Partitions | Two corridor walls (89.0 × 0.15 m, 3.0 m high) carrying the classroom and north-room door openings; 28 room-bay partitions 0.15 m thick × 3.0 m high (10 in the south band, 18 in the north band). |
| Slabs | `slab-ground` 89.6 × 15.0 × 0.3 m (top at 0.000); `slab-roof` flat 90.2 × 15.6 m with a 0.3 m overhang (top at +4.200 m, 0.3 m thick). |
| Openings | **31 doors**: entrance 1.800 × 2.400 m (1); 1.800 × 2.100 m (3: foyer, hall, shared study); 1.200 × 2.100 m (1: kitchen); 1.000 × 2.100 m (12: the 7 classrooms, shared practical area, library, staff room, admin office, accessible WC); 0.900 × 2.100 m (13: head office, small group rooms ×2, SEN/quiet, medical, family, pupil WCs ×2, plant room, stores ×4); 0.800 × 2.100 m (1: staff WC). **26 windows** (sill 0.9 m, 1.65 m high, except the hall): hall 2 × 6.000 × 2.400 m; reception 6.000; Y1 and Y2 5.500 each; Y3–Y6 5.400 each; shared practical 4.400; shared study 2 × 3.600; library 3.000; staff 2.800; admin 2.600; kitchen 2.400; SEN/quiet 1.600; head, small groups ×2, medical, family and pupil WCs ×2 at 1.400 each (7); accessible WC 1.200; staff WC 0.800. Every opening is a declared rectangle cut through its host wall's thickness and carries a 24 mm `clear-glass` infill placeholder pane, flush at the host's declared local −Y datum. |
| Levels | `ground` (Ground floor, +0.000, storey height 4.2 m), `roof` (Roof, +4.200). |
| Grids | `x` A–L (12 wall centre lines, parallel to Y) and `y` 1–4 (south facade, corridor south, corridor north, north facade). |
| Declared spaces | 31 declared footprint profiles (30 room rectangles + the corridor rectangle) with closed-form areas and perimeters. |

**Declared-space + internal-wall accounting closes exactly with GIA.** The
RICS internal-face GIA is 89.0 × 14.4 = **1281.600 m²**; the declared spaces
sum **1232.370 m²** and the internal partitions occupy **49.230 m²**
(10 × 8.0 × 0.15 + 18 × 3.9 × 0.15 + 2 × 89.0 × 0.15); 1232.370 + 49.230 =
1281.600. A test asserts this closure.

## 3. BB103 norms against the model (page-verified citations)

BB103 = DfE *Area guidelines for mainstream schools*, Building Bulletin 103,
June 2014 (45 pp.), read page-by-page by the Archivist (brief `e2665d31`
rev 2, 2026-12-28). All figures below are computed by the model and asserted
in `tests/phase4_tests.blood`; the page citations are page-verified, no
gross:net ratio is tabulated in BB103 (the ratio emerges from Annex A).

| Check | BB103 rule (page) | Model value | Result |
| --- | --- | --- | --- |
| Net area definition | p.7: usable spaces excluding corridors, toilets/showers, boiler/plant, school kitchens, internal walls | net = 1232.370 − 195.800 corridor − 52.416 WCs − 14.274 plant − 46.800 kitchen = **923.080 m²** | definition applied |
| Annex A minimum net (All primary, 210 places) | p.43: 240 + 2.9 × 210 = **849.0 m²** | 923.080 m² | **Pass** |
| Annex A maximum net (All primary) | p.43: 275 + 3.1 × 210 = **926.0 m²** | 923.080 m² | **Pass** (inside band, 2.9 m² under max) |
| Annex A minimum gross (All primary) | p.43: 350 + 4.1 × 210 = **1211.0 m²** | GIA 1281.600 m² | **Pass** |
| Annex A maximum gross (All primary) | p.43: 400 + 4.5 × 210 = **1345.0 m²** | GIA 1281.600 m² | **Pass** |
| Reception / EYFS basic teaching | p.16: 2.3 m² per pupil place (3–4-year-olds): 30 × 2.3 = 69.0 m² | class-r 69.000 m² | **Pass** (exact) |
| Infant classroom standard room | p.14: infant classroom (extensive) 62 m² for 30 | class-y1, class-y2 62.000 m² | **Pass** |
| Junior classroom standard room | p.14: junior classroom 55 m² for 30 | class-y3..y6 55.000 m² | **Pass** |
| Main hall | p.21: ≥ 140 m² (juniors) / ≥ 120 m² (infants). Annex A halls row 100 + 0.3 × 210 = 163 m² is the Annex A guideline (its per-pupil figure is asterisked, like the basic-teaching row — see the note below) | hall 164.000 m² | **Pass** at p.21 (164 ≥ 140); 1.0 m² above the Annex A guideline |
| Library / LRC | p.25: ≥ 9 + 0.05 × 210 = 19.5 m² | library-lrc 29.640 m² | **Pass** |
| Small group room | p.25: 9 m² per 150 pupil places | 2 rooms at 9.165 m² | **Pass** |
| Accessible WC | p.32: 9 m² | wc-accessible 11.427 m² | **Pass** |
| Teaching stores | p.29–30: ≥ 1 m² lockable per classroom and ≥ one 5 m² walk-in store | 4 stores: 12.870 ×3 + 12.909 = 51.519 m² | **Pass** |
| Kitchen | p.33: 30 + 0.08 × 210 = 46.800 m² | kitchen 46.800 m² | **Pass** (exact) |
| Circulation share | p.33: ≥ 22.5 % of total net area (primary), **≥ 20 % single-storey primary** | 195.800 / 923.080 = **21.21 %** | **Pass** at the 20 % single-storey minimum; below the 22.5 % two-storey figure (this is single storey) |
| Corridor clear width | p.33: ≥ 1.8 m clear wall-to-wall (2.55 m with lockers) to >1–2 teaching rooms | 2.2 m clear | **Pass** |
| Plant share | p.33: 1.5–3.5 % of total net area | 14.274 / 923.080 = **1.55 %** | **Pass** (inside band) |
| Annex A staff & admin row | p.43: 30 + 0.2 × 210 = 72.0 m² | staff-room + admin + head + medical + family = 93.717 m² | **Pass** (grouped; see note) |
| Annex A storage row | p.43: 20 + 0.15 × 210 = 51.5 m² | 4 stores = 51.519 m² | **Pass** (by 0.019 m²) |
| Annex A learning resources row | p.43: 10 + 0.1 × 210 = 31.0 m² | library 29.640 + 2 × 9.165 small groups + 12.168 SEN/quiet = 60.138 m² | **Pass** (grouped) |
| Annex A basic teaching row | p.43: basic teaching 2\*/2.9/3.2 (per pupil; the All-primary `2*` figure is asterisked) | 7 classrooms + practical = 453.20 m² | **Unchecked(mapping of the asterisked All-primary figure to the column set is unresolved in the source extraction)** — no gate is claimed on this row |
| Annex A float row | p.43: 80 + 0.15 × 210 = 111.5 m² | no separate float space declared | **Unchecked(no float declared; total net inside the Annex A band so no additional float is required)** |
| Annex A non-net row | p.43: 110 + 1.2 × 210 = 362.0 m² | declared non-net spaces 309.29 m² (corridor, WCs, plant, kitchen); internal walls not declared as spaces | **Unchecked(internal walls are not declared spaces; indicative only)** |
| BB93 acoustics | — | not modelled | **Unchecked(no acoustic solver; BB93 performance standards are a declared P4 requirement, not a number this model computes)** |

**Category-row grouping is authored judgement.** BB103 Annex A tabulates
categories, not rooms; the grouping of the model's declared rooms into the
halls / learning resources / staff & admin / storage categories above is the
author's mapping and is stated so the reader can re-group.

**How the asterisked Annex A figures are treated (uniform rule).** Several
Annex A All-primary per-pupil figures carry an asterisk (the EYFS 2.3 m²/pupil
note: the halls `0.3*`, basic teaching `2*`, float rows). This fixture uses an
asterisked Annex A figure **only as an indicative guideline where a clean
non-asterisked rule also passes the same room** (the hall passes p.21
≥ 140 m² independently of the asterisked 100 + 0.3 × 210 = 163 m² row) and
**never as a gate**. Where no such clean rule exists, the row is left
`Unchecked` with the reason stated (basic teaching `2*`), not silently passed.
The non-asterisked Annex A totals (minimum/maximum net and gross) are used as
gates because their page mapping is verified and the Consultant confirmed them.

## 4. A1–A7 architectural review checklist (author's self-assessment — not a sign-off)

A7 is **PENDING**: the Staff Architect (A1–A7), Consultant (D-score) and
Archivist (norms) sign-offs are not recorded. Nothing below is a gate pass.

| Gate | Status | Evidence / notes |
| --- | --- | --- |
| **A1 — Setting-out and identity** | **PASS with notes** | Name states "authored UK programme, not a real named building"; every geometry source is Nominal (no reconstruction or survey claim). Two ordered levels (`ground` +0.000, `roof` +4.200). Grids: 12 setting-out x wall centre lines (A–L) and 4 y wall lines (1–4) — declared, regular only in the sense that they follow the authored bay widths. Units integer micrometres, metres on output. Site north is not declared or invented (elevations are +X/−X/+Y/−Y only). |
| **A2 — Plan organisation metrics** | **PASS with notes** | 31 declared spaces, each with unique id, name, level and closed-form area/perimeter; declared-space + internal-wall accounting closes exactly with GIA 1281.600 m². Every room has a door off the corridor; every working room has a facade window (the kitchen included) and the windowless rooms are the foyer (which has the entrance door), the plant room and the four stores. Circulation 21.21 % of net; no room is sealed. Notes: **declared spaces are not inferred rooms** (rooms are never detected); there is no adjacency graph or served/servant classification; no window-to-floor (WFR) ratio table is computed or claimed in this milestone (window areas and room areas are both in the schedules, but no daylight metric is reported and there is no daylight solver). |
| **A3 — Typology/programme conformance** | **PASS against authored programme; BB103 Pass on computed checks** | All programme items present at the authored areas; the table in §3 reports each BB103 rule with its page, computed value and Pass/Unchecked result. Unchecked items are named with reasons (basic-teaching row mapping, float, non-net internal walls, BB93). |
| **A4 — Documentation completeness** | **PASS for the P1 core + completion set** (Phase 5 completes the annotation layer: dimensions, grid bubbles, door swings, reveals, markers, space tags, BeyondCut and lineweights — see [docs/phase5-annotations.md](../phase5-annotations.md); the Phase 4 text below is the record at merge `1f5ba4e`). **Label clearance:** the Phase 5 successor places every movable label (dimension values, marker labels) at the first candidate that overprints no other label, so the committed plan and sheet panels carry **zero annotation-vs-annotation text-box overlaps** as well as zero label/polygon overlaps (measured by the scanner in `tests/phase5_tests.blood`, positive controls included) | Plan cut at ground + 1.2 m, two sections (cross x = 44.5 m; longitudinal y = 5.0 m), all four principal elevations, 3 A2 sheets with titleblock/register/exact scales (A101 plan + section + elevation + space schedule; A201 four elevations; A301 openings + takeoff schedules), space/opening/takeoff schedules as text and SVG. Rows/values are computed from the model. **Sheet datum labels:** the Phase 4 successor (`panel_datum_gutter`, `src/render.blood`) reserves a left gutter for the horizontal level datum labels on the A101 section/elevation and A201 panels so no label box overlaps any drawn polygon (the pre-fix section label sat at x 253.69 over 17 polygons; it now right-aligns at 235.61, geometry 273.32, and the 1:500 elevation labels sit at the left clip edge 13.10 with geometry 41.46..221.86; a test asserts zero label/polygon overlaps on all seven committed sheets). A4 PASS is sustained only after this fix. Optional Phase 3 documentation improvement: at 1:500 the long elevations read small but legible; a split at 1:200 across panels is a later documentation option. Missing (Phase 3 carry-overs): dimension strings, grid bubbles, door swings, section/elevation markers on plans, room tags, hatch/lineweights. |
| **A5 — Fabric/assembly truth** | **PASS with notes** | Declared `FixedEnvelope` projected material stacks (external wall brick/insulation/gypsum, partitions gypsum/insulation, slabs concrete/insulation/screed, roof concrete/insulation/waterproofing). These are projected surface fields, not coupled build-ups; cut faces stay neutral by design. The 24 mm clear-glass panes are declared infill placeholders ("1D conduction proxy, not a glazed-unit specification"); no frame/sill/head/jamb is modelled. No fake structural members; no columns claimed (the construction is declared load-bearing wall). |
| **A6 — Provenance, labelling and metrics honesty** | **PASS** | Every register-carrying output prints `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared nominal model — not a survey and not the real building`; the diagnostic caption states "Model representation: nominal — not a surveyed building"; the name carries the authored/non-real label. BB103 rules are page-verified; the office fixture uses RICS 6th ed. (p.15, p.19) and the BCO 2019 concertina summary (p.2, p.3, p.6), both page-verified; the Metric Handbook is not verified and is not cited. No standard is claimed as a gate unless its page is cited. |
| **A7 — Review decision and record** | **PENDING** | Requires Staff Architect (architecture), Consultant (engineering/D-score) and Archivist (norms) sign-off; pinned to the design digest `4f44c95cbe1a`. Not self-signed. |

## 5. Honest limits (and typed Unsupported)

- **Authored archetype, not a real school.** The programme is the oracle; the
  norms are cited. Nothing here is a survey or a reconstruction.
- **No rooms in the emergent sense.** Declared spaces with authored
  footprints only; no flood-fill, no loop tracing, no area inference.
- **Openings only on X-parallel identity-frame hosts.** Declared door/window
  openings on a transformed host frame fail typed `Unsupported`
  ("opening on transformed host frame"). The end (west/east) facades are
  therefore solid masonry walls with no windows — a real design would have
  end windows; the limitation is a Scarpa capability boundary, not a design
  choice.
- **FixedEnvelope non-datum faces draw neutral.** Only the declared local −Y
  datum face of a `FixedEnvelope` stack carries a material colour; opposite
  and side faces draw in the neutral role colour. `wall-north`'s local −Y
  datum is its interior face, so the +Y elevation shows that wall neutral.
- **No acoustic, daylight, egress, thermal or structural solver.** BB93
  acoustics, EN 17037 daylight (P4), travel distance / exit widths (ADB/IBC
  cited targets) and thermal performance are **Unchecked**; only
  plan-computable numbers (areas, circulation %, corridor clear width, counts)
  are reported — no window-to-floor ratio or other daylight metric is claimed.
- **Phase 5 update (annotation layer):** door swings (one declared swing per
  `Door` opening, 31 of them), window reveal lines, dimension strings (X 89.600
  m, Y 15.000 m, Z 4.200 m), grid bubbles on plans and projected grid lines on
  the sections/elevations, section/elevation markers referencing the committed
  view ids, 31 space tags, the `BeyondCut` role with a lineweight hierarchy,
  the `Roof (TOS)` level kind, exterior/interior assembly designation and sheet
  page selection (A3/A2/A1/A0) are **implemented**; see
  [docs/phase5-annotations.md](../phase5-annotations.md). Still typed
  Unsupported / not modelled: egress path computation, hatch patterns, PDF
  export, multi-panel paginated schedules, families/types/instances.
- **Single storey.** The two-storey primary circulation figure (22.5 %) is
  reported for context; this model is single storey and is measured against
  the 20 % single-storey minimum.

## 6. Measured timings (this host; D7 evidence in progress)

Same host as [docs/phase4-p1-fixtures.md](../phase4-p1-fixtures.md) §6 (Windows
11, Ryzen 7 8845HS, 15.31 GiB RAM), 1 warm-up + 7 timed runs, wall clock via
`Stopwatch`, peak working set sampled at ~1 ms. This is a small measurement
table for the fixture; a full p50/p95/p99 distribution (≥ 20 runs) is **pack
D7 evidence to follow** — the 7-run numbers below are indicative only.

| Workload | p50 (min–max) | peak WS |
| --- | --- | --- |
| `example school-archetype` (build + validate + save 391 KB) | 133.4 ms (126.0–154.9) | ≤ 6.8 MB |
| `render school plan:ground:1200` | 61.2 ms (47.6–74.4) | ≤ 8.8 MB |
| `sheet school A101` (4 panels) | 77.0 ms (74.1–85.3) | ≤ 9.4 MB |
