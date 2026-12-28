# Phase 4: GP-02 school and GP-03 office P1 archetypes — authored nominal fixtures

**Status:** the two authored-archetype P1 fixtures are authored and fully
documented from one model each — **GP-02** (authored UK primary school
archetype, BB103-informed) and **GP-03** (authored UK mid-rise office
archetype, RICS/BCO-informed) — plus the small provenance guard (a
`PublishedFact` whose source begins with `ESTIMATE:` is refused typed) and the
GP-01b source-fact corrections the Archivist required. **P1 exit is NOT yet
met:** A7 sign-offs, the Consultant's D-score, the GP-01a Farnsworth HABS
sheet read and emergent rooms remain outstanding. Nothing here is a claim of
acceptance.

## 1. What this milestone adds

| Deliverable | Where |
| --- | --- |
| GP-02 school archetype (210 pupils, single storey, 89.6 × 15.0 m) | `scarpa.examples.school_archetype()`, `scarpa example school-archetype`, [`examples/school-archetype.scarpa.json`](../examples/school-archetype.scarpa.json), digest `4f44c95cbe1a` |
| GP-03 office archetype (7 storeys, 38 × 38 m, 9.5 m grid, 20 × 12 m core) | `scarpa.examples.office_archetype()`, `scarpa example office-archetype`, [`examples/office-archetype.scarpa.json`](../examples/office-archetype.scarpa.json), digest `d9cc30dad950` |
| School fixture doc (programme brief, BB103 norms table, A1–A7) | [`docs/fixtures/school-archetype.md`](fixtures/school-archetype.md) |
| Office fixture doc (programme brief, NIA/GIA accounting, BCO/RICS norms, A1–A7) | [`docs/fixtures/office-archetype.md`](fixtures/office-archetype.md) |
| Provenance guard | `validate_source_facts` (`src/model.blood`): a `PublishedFact` whose `source` begins with `ESTIMATE:` fails typed `InvalidModel` |
| GP-01b source-fact corrections | separate commit; digest `89db5298cc1c` → `5edc9313d1a6`; see [docs/phase3-p1-exit.md](phase3-p1-exit.md) §7 and [docs/fixtures/hapco-house-26-4.md](fixtures/hapco-house-26-4.md) §6 |
| Tests | `tests/phase4_tests.blood` (7 tests) plus the re-pinned HAPCo assertions in `tests/phase3_tests.blood` |

**No schema change.** Schema stays at v5: a nominal archetype declares no
`source_facts` ledger and every geometry source is `Nominal`, so every
pre-existing digest and artifact is unchanged (wall `6b222819a37c`,
wave-field `7577213a4a30`, layered `12c091dbb8d0`, highrise `eb6bdb1c8aa1`,
ordinary-house `13be9e55ca69`; ordinary-house/wave-field/wall/insulated-wall
outputs byte-identical). The only digest that moved is GP-01b HAPCo
(`89db5298cc1c` → `5edc9313d1a6`), from the Archivist-required name and
ledger-value corrections.

## 2. Both archetypes in one table

| | GP-02 school archetype | GP-03 office archetype |
| --- | --- | --- |
| Representation | Nominal (authored archetype) | Nominal (authored archetype) |
| Register on every output | `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared nominal model — not a survey and not the real building` | same |
| Storeys | 1 (+ roof level) | 7 (+ roof level) |
| Footprint | 89.6 × 15.0 m | 38 × 38 m |
| Levels | `ground` +0.000, `roof` +4.200 | `ground` +0.000 … `l6` +21.600 (3.6 m), `roof` +25.200 |
| Grids | x A–L wall centre lines, y 1–4 wall lines | x A–E, y 1–5 at 9.5 m (4 bays each way) |
| Columns | none (load-bearing walls) | 8 per storey × 7 = 56 |
| Declared spaces | 31 (30 rooms + corridor) | 119 (17 per storey: 4 open, 3 meeting, 10 core) |
| Declared floor area | 1 232.370 m² | 9 510.323 m² |
| GIA (RICS internal face) | 1 281.600 m² | 9 791.320 m² (1 398.760 per storey) |
| Openings | 31 doors, 26 windows, 221.190 m² | 106 doors, 15 windows (ribbon bands), 1 500.600 m² |
| Walls / partitions / slabs | 4 walls, 30 partitions, 2 slabs | 4 walls + 4 core walls + 16 core partitions + 4 meeting partitions per storey, 8 slabs (7 floors + roof) |
| Committed renders | plan cut, 2 sections, 4 elevations, 3 sheets | 3 plan cuts, 2 sections, 4 elevations, 2 sheets |
| Committed schedules | spaces/opening/takeoff (txt + svg) | spaces/opening/takeoff (txt + svg, per-level totals) |
| Model JSON size | 391 KB | 1.08 MB |

## 3. P1 fixture pack status (unchanged claim: NOT yet at P1 exit)

| Fixture | Status after Phase 4 |
| --- | --- |
| **GP-01a** Farnsworth House, HABS IL-323 | **blocked** on the HABS IL-323 sheet read (the Archivist read the 54 data pages; the measured sheets are not yet readable — record 403/tile 404). Area "conflict" resolved as different bases (gross slab ≈ 206–211 m², enclosed ≈ 147–152 m²); raised height literal "over 5 ft" awaits the sheet. **Not authored.** |
| **GP-01b** HAPCo House, 644 Lanai Avenue (HABS HI-547) | **authored** (Phase 3), re-pinned digest `5edc9313d1a6` after the Archivist's source-fact corrections; **A7 sign-off pending**. |
| **GP-01c** Robie House, HABS IL-39 | optional stretch; not authored. |
| **GP-02** authored UK primary school archetype | **authored this milestone** (digest `4f44c95cbe1a`); A1–A6 self-assessed, **A7 pending**. |
| **GP-03** authored UK mid-rise office archetype | **authored this milestone** (digest `d9cc30dad950`); A1–A6 self-assessed, **A7 pending**. |
| **GP-04** apartment/duplex stretch | optional; not authored. |

P1 exit still requires: GP-01–GP-03 ACCEPTED on A1–A7, Consultant D-scores,
Staff Architect sign-off, page citations for any standard used as a hard gate
(BB103, BCO 2019, RICS now page-cited; IBC/ADA/DIN 277/IPMS/BOMA/BS 6465/BS
8300/ADB/HBN/BR209 remain cited targets), and the principal-parked emergent
rooms decision.

## 4. Standards citation status used by the two fixtures (Archivist brief `e2665d31` rev 2)

**Page-verified (usable as gates):**

- **BB103** *Area guidelines for mainstream schools*, DfE June 2014 (45 pp.):
  p.7 net area definition; p.12–13 basic teaching zone method + Fig. 6
  formulae; p.14 primary standard room sizes (reception 55 m²/26; infant
  extensive 62 m²/30; junior 55 m²/30; classbase with sink 50 m²/30; shared
  teaching 50 m²/30); p.16 EYFS 2.3 m²/pupil (3–4yo) and 2.5 m² (2–3yo);
  p.21–22 main hall ≥ 120/140 m², studio ≥ 45 m² > 300 places, small hall
  ≥ 80 m² > 600; p.25 LRC ≥ 9 + 0.05/primary pupil; p.27 small learning
  spaces; p.29–30 teaching stores (≥ 1 m² lockable/classroom, ≥ 5 m² walk-in);
  p.32 accessible WC 9 m²; p.33 circulation ≥ 22.5 % net primary (20 %
  single-storey), corridors ≥ 1.8 m clear, plant 1.5–3.5 %, kitchen 30 +
  0.08 m²/pupil; p.43 Annex A base + per-pupil (header mapping verified);
  p.44 Annex B site areas. No gross:net ratio is tabulated in BB103.
- **BCO Guide to Specification 2019** concertina summary: p.2 NIA:GIA 80–85 %
  low-rise (≤ 9 storeys), workplace density 8–10 m² NIA, core 10–12.5 m²
  NIA/person, primary circulation 15–22 % NIA, floor-to-ceiling 2.6–2.8 m
  (deep plan 2.8–3.2 m), column grid 9/10.5/12/15 m, planning grid 1.5 ×
  1.5 m, wall-to-floor < 0.4, deep plan window-to-core 6–13.5 m; p.3 NIA
  per person 10–12.5 m²; p.6 daylight factor 2–5 %, shallow plan > 80 % well
  daylit / deep plan > 45 %, 300–500 lux, UGR 19; p.7 outdoor air
  12–15 l/s/person.
- **RICS Code of Measuring Practice** 6th ed. (1 May 2015): p.15 §2.0 GIA
  definition; p.19 §3.0 NIA definition.

**Cited targets only (never a gate; marked Unchecked where the check cannot
be computed):** IBC 2021 1005.3.2/1006.2.1/1017.2, ADA 2010, ADB, DIN 277
2021, IPMS All Buildings 2023 pages, BOMA edition, BS 6465-1:2006+A1:2009,
BS 8300-1/-2:2018, BR 209, EN 17037 pages, HBN/HTM. **The Metric Handbook
7th ed. (2022) was not readable in this session — no page-level Metric
Handbook figure is verified and none is cited as a gate.**

## 5. Typed Unsupported / not modelled in this milestone

- **Declared openings only on identity-frame X-parallel hosts.** An opening on
  a transformed host frame fails typed `Unsupported` ("opening on transformed
  host frame"). Both archetypes therefore put windows only on the ±Y facades
  (the X-parallel walls) and leave the ±X end walls solid; recorded in both
  fixture docs as a capability boundary.
- **Sheet schedule panels have a fixed row height and panel capacity.** The
  office openings schedule has 121 rows and the school takeoff 36 rows; a
  sheet panel that cannot hold a schedule fails typed `Unsupported`
  ("schedule … does not fit its panel"). The office A301 openings sheet was
  therefore **not** committed (it exceeded one panel); the standalone
  schedules are committed for both fixtures.
- **FixedEnvelope non-datum faces neutral** (unchanged from Phase 3): only
  the declared local −Y datum face carries a material colour, so the +Y
  elevations show those walls neutral.
- **Not modelled:** emergent rooms/zones, stair flights, lift cars, sanitary
  fixtures, door leaves/swings, ceilings, daylight/thermal/egress/structural
  solvers, general geometry/families/curved surfaces, PDF export, sheet size
  selection, grid bubbles, dimension strings, section/elevation markers,
  hatch/lineweights, IFC/DWG, CI, Rust/wgpu viewer.
- **No schema change**; schema stays v5.

## 6. Measured timings vs main `d30c9e4`

Same host (Windows 11, Ryzen 7 8845HS, 15.31 GiB RAM), 1 warm-up + 7 timed
runs per workload, wall clock via `Stopwatch` on the built executable, peak
working set sampled at ~1 ms while each child ran (`WorkingSet64`, max also of
`PeakWorkingSet64`). The two archetypes do not exist on `d30c9e4`, so the
shared comparison uses the ordinary-house workloads both trees share.

| Workload | main `d30c9e4` p50 (min–max) | branch p50 (min–max) | peak WS main → branch |
| --- | --- | --- | --- |
| `render ordinary-house elevation` | 25.8 ms (24.4–28.1) | 24.7 ms (24.0–26.7) / 28.3 ms (23.1–33.0) | ≤ 6.9 → ≤ 6.9 MB |
| `render ordinary-house plan:ground:1200` | 62.1 ms (60.4–71.8) | 63.9 ms (55.2–73.4) / 64.0 ms (62.1–68.9) | ≤ 8.3 → ≤ 8.4 MB |
| `schedule ordinary-house takeoff.txt` | 24.6 ms (19.7–39.9) | 25.5 ms (19.6–29.5) / 24.2 ms (18.5–24.8) | ≤ 6.6 → ≤ 6.6 MB |
| `sheet ordinary-house A101` (3 panels) | 62.4 ms (57.3–64.2) | 66.6 ms (62.1–72.5) / 63.5 ms (60.7–71.3) | ≤ 8.3 → ≤ 8.3 MB |

No workload regresses beyond run-to-run noise (branch vs main p50 differs by
−1 to +4 ms). Submitted twice per side because the spread is tens of
milliseconds; numbers are one host's recording, not a benchmark claim.

GP-02/GP-03 workloads on the branch (no main counterpart):

| Workload | p50 (min–max) | peak WS |
| --- | --- | --- |
| `example school-archetype` (build + validate + save 391 KB) | 133.4 ms (126.0–154.9) | ≤ 6.8 MB |
| `example office-archetype` (build + validate + save 1.08 MB) | 272.1 ms (247.8–300.0) | ≤ 9.5 MB |
| `render school plan:ground:1200` | 61.2 ms (47.6–74.4) | ≤ 8.8 MB |
| `sheet school A101` (4 panels @500/100) | 77.0 ms (74.1–85.3) | ≤ 9.4 MB |
| `render office elevation` | 62.0 ms (61.2–71.7) | ≤ 14.0 MB |
| `render office plan:l1:1200` | 63.1 ms (56.3–79.0) | ≤ 13.1 MB |
| `render office section:y:19000:-y` | 70.7 ms (61.5–77.4) | ≤ 13.5 MB |
| `schedule office takeoff.txt` | 61.6 ms (58.9–62.9) | ≤ 8.2 MB |
| `sheet office A101` (4 panels @250) | 89.5 ms (77.6–93.6) | ≤ 14.7 MB |

The full native suite (`BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching
--engine native --timeout 120`) runs in about 12 s wall clock for 185 tests;
no test exceeded the 120 s per-test timeout.

## 7. Validation

- `blood pkg fetch` → `pkg: 2 verified dependencies`
- `blood check --all-errors` → `ok: check`
- `blood lint src tests` → `ok: 0 lint findings`
- `blood build -o build\scarpa-phase4.exe` → `ok: built scarpa.cli.main`
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 120`
  → **185 of 185 passed** (178 at main `d30c9e4`; 7 added in
  `tests/phase4_tests.blood`). No existing test was weakened; the phase 3
  HAPCo test was updated only for the corrected name/digest/titles plus three
  new ledger-correction assertions.
- All committed artifacts are byte-identical to regenerated output by tests:
  the GP-01b HAPCo model (re-pinned), its 7 renders, 6 schedules and 2 sheets;
  the GP-02 school model, 7 renders, 6 schedules and 3 sheets; the GP-03
  office model, 9 renders, 6 schedules and 2 sheets. Every ordinary-house,
  wave-field, wall, insulated-wall, layered-wall and highrise digest and
  artifact is unchanged.
- The GP-01b source-fact corrections are carried in their own commit; the
  GP-02/GP-03 archetypes, their docs and the provenance guard in separate
  commits.