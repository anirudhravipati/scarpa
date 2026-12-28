# Phase 3: four principal elevations, published-fact provenance (schema v5) and the GP-01b HAPCo fixture

**Status:** the two gaps the Consultant named before authoring real-building
P1 fixtures are closed in software — (a) all four principal elevations and
(b) the published-fact provenance channel — and the first real-building
fixture, GP-01b HAPCo House, 644 Lanai Avenue (HABS HI-547), is authored as a
**documented reconstruction from published dimensions — not a survey; not the
real building**. Nothing here is signed off: A7 review and Consultant
D-scoring are outstanding. This is not a claim that P1 exit is accepted.

## 1. Four principal elevations

Only the direction −Y `DirectionalElevation` existed after Phase 2. Phase 3
adds the other three cardinal sides and keeps the existing view unchanged.

| CLI view | Core `ViewDefinition` | Direction (seen side) | Screen right | Caption direction clause |
| --- | --- | --- | --- | --- |
| `elevation` (bare) / `elevation:-y` | `view_id: "elevation"` (unchanged) | −Y → looking toward +Y from −Y | +X | `looking toward +Y from -Y; +X right, +Z up; direction -Y (south side when +Y is north)` |
| `elevation:+y` | `view_id: "elevation:+y"` | +Y → looking toward −Y from +Y | −X | `looking toward -Y from +Y; -X right, +Z up; direction +Y (north side when +Y is north)` |
| `elevation:+x` | `view_id: "elevation:+x"` | +X → looking toward −X from +X | +Y | `looking toward -X from +X; +Y right, +Z up; direction +X (east side when +Y is north)` |
| `elevation:-x` | `view_id: "elevation:-x"` | −X → looking toward +X from −X | −Y | `looking toward +X from -X; -Y right, +Z up; direction -X (west side when +Y is north)` |

- **Naming convention** follows the section cut: the token names the **side
  seen** (its outward normal is the view direction). `elevation:+x` looks
  toward −X from the +X side. The explicit `elevation:-y` resolves to the
  same core view as bare `elevation` (same `view_id`, byte-identical output);
  a test asserts this.
- **Basis and visibility.** `direction` is the side's outward normal, `up` is
  +Z and `right = up × direction` keeps a right-handed orthographic basis.
  Visible-face selection is the existing exact path: `face_toward_viewer`
  keeps only outward faces of the side (`face_axis` = X for ±X sides, Y for
  ±Y sides, `face_sign` = the side sign), and the general polygon path keeps
  polygons whose normal faces the viewer (`facing_viewer`). The axis scenes
  paint far-to-near through the exact BSP; the scale bar axis is chosen by
  the existing `scale: … along <axis>` rule (+X for −Y, −X for +Y, +Y for +X,
  −Y for −X). Level datum annotations are the same dashed declared-level
  lines (the gutter fit is unchanged).
- **Compass naming is not invented.** No interpreted site north exists in the
  core: `Site.north_azimuth_millidegrees` is retained legacy metadata that no
  kernel reads, and `Site.azimuth_convention` is fixed `ClockwiseFromNorth`
  for compatibility. Compass names are therefore never derived. A compass word
  appears only inside the conditional bracket `(… side when +Y is north)` —
  the same convention Phase 1 used for −Y. Compass naming after a declared
  site north remains a typed unsupported feature.
- **Typed failures.** `parse_view_spec` returns `None` for unknown or
  malformed directions (`elevation:+z`, `elevation:up`, `elevation:`,
  `elevation:+y:+x`, …) → CLI usage error exit `2`, no output file. A
  hand-built `DirectionalElevation` whose direction is not an exact horizontal
  cardinal axis, whose right vector is not `up × direction` (mirrored), or
  which carries a cut plane fails typed `Unsupported` (feature
  `elevation view`) through `ensure_view_supported` — never drawn.
- **Sheets.** `SheetPanel.View` accepts the new views; panel captions name the
  look direction and the side seen, and the −Y caption is unchanged. A sheet
  with all four elevations is covered by tests and by the committed HAPCo
  A201 sheet. **Successor fix (Staff Architect HOLD):** `render_view_panel`
  subtracted `min_u` a second time in its `ox` origin (`… - min_u * mm_per_m`;
  the `Projector` already subtracts `min_u`/`max_v` inside every projection
  path), so any panel whose projected u had a negative minimum shifted right
  by `|min_u| × mm_per_m` — the HAPCo A201 +Y elevation spilled 57.32 mm past
  its panel's right border, and the section panels of HAPCo A101 (+7.24 mm)
  and the ordinary-house A101 (+9.00 mm, pre-existing from Phase 2) sat
  off-centre. `ox = rect_x + (rect_w - need_w) * 0.5` now centres every
  panel; the three sheets were regenerated and a test asserts every panel
  polygon lies inside its panel rectangle, centred, with positive size. Old →
  new panel polygon x ranges (mm): A201 +Y 175.44..286.82 → 64.06..175.44,
  +X 314.31..384.67 → 307.07..377.43, −X 147.69..218.05 → 84.57..154.93, −Y
  unchanged 286.56..397.94; HAPCo A101 section 314.31..384.67 →
  307.07..377.43; ordinary-house A101 section 310.25..392.25 → 301.25..383.25
  (its datum labels x 276.98 / 278.43 / 286.38 → 267.98 / 269.43 / 277.38).
  No model, digest, diagnostic render or schedule changed.
- **Committed ordinary-house renders.** The −Y render
  (`docs/renders/ordinary-house-elevation.svg`) is byte-unchanged; three new
  renders were generated from the same model:
  `ordinary-house-elevation-plus-y.svg`, `-plus-x.svg`, `-minus-x.svg`.
  All other ordinary-house renders (axonometric, top, plan, section, A101
  sheet at the schema-line-only update, the three new files aside) and the
  wall/wave-field SVGs are unchanged.

## 2. Published-fact provenance channel (schema v5)

### 2.1 Model changes

- **`Representation.DocumentedReconstruction { source: str }`**
  (`src/geometry.blood`): geometry authored from published dimensions.
  `SourceRecipe.validate_metadata` rejects a blank citation
  (`InvalidModel`). It is never reported nominal and never a survey claim.
- **`Building.source_facts: Vec<SourceFact> = []`** (`src/model.blood`,
  schema v5, `@std.Json(omit_empty)`): the declared provenance ledger. Each
  `SourceFact` has `id`, `description`, `value`, `basis: PublishedFact |
  Estimate`, and `source` (the published citation for a fact; the estimate
  rule for an estimate). The ledger is **omitted from JSON when empty**, so
  every pre-v5 design serializes and hashes exactly as before.
- **`CURRENT_SCHEMA_VERSION = 5`**; explicit **`migrate_v4_to_v5`** (requires
  schema 4 input; adds nothing; validates). `Building.from_json` migrates
  v1 → current, v2 → v3 → v4 → v5, v3 → v4 → v5, v4 → v5. `migrate_v3_to_v4`
  now returns a schema-4 building (the v3→v4→v5 chain applies v5 next).
- **Validation fails closed** (`validate_source_facts`):
  - a documented-reconstruction geometry source requires **at least one**
    `PublishedFact` ledger entry (an estimates-only ledger is rejected);
  - a nominal/as-built model may **not** declare any ledger entry;
  - ledger ids are nonempty and unique; every entry needs a nonempty
    description, value and source.
- **Design identity**: the fingerprint now includes the ledger; a model with
  an empty ledger hashes exactly as before. Unchanged digests: wall
  `6b222819a37c`, wave-field `7577213a4a30`, layered-wall
  `12c091dbb8d0`, highrise `eb6bdb1c8aa1`, ordinary-house `13be9e55ca69`.

### 2.2 Source character and register rule

`scarpa.model.model_source(building)` folds the geometry sources:
`AsBuilt` dominates (the strongest claim), otherwise any
`DocumentedReconstruction` gives `DocumentedReconstruction`, and only an
all-`Nominal` model is `Nominal`. A reconstruction is never reported nominal.
`source_fact_counts(building)` returns `(published facts, estimates)` from
the ledger. `scarpa.scene.GeometryRegister` has the matching third variant
`DocumentedReconstruction` (the Scene caption branches on it).

Counting rule (deterministic, printed on every output):

| Count | Meaning |
| --- | --- |
| `FACTS k` | the number of `PublishedFact` entries in the model's declared `source_facts` ledger (each cited to its published source); `0` for nominal and as-built models |
| `DERIVED m` | the number of numeric model-derived values printed **on that output** — the Phase 2 rule, unchanged (schedules: per-row cells + totals; sheets: one per view panel plus the embedded schedule numeric cells + totals) |
| `ESTIMATES e` | the number of `Estimate` entries in the ledger; `0` for nominal and as-built models |

Register lines by branch (schedules, sheets, captions):

| Model source | Schedule register | Sheet register | Sheet titleblock Model line | Diagnostic caption sentence |
| --- | --- | --- | --- | --- |
| nominal (unchanged) | `FACTS 0 / DERIVED m / ESTIMATES 0; derived from the declared nominal model — not a survey and not the real building` | `FACTS 0 / DERIVED m / ESTIMATES 0; model-derived drawing from the declared nominal model — not a surveyed drawing` | `schema v5 \| design <digest> \| units: m, m2, m3 \| nominal source, not a surveyed building` | `Model representation: nominal — not a surveyed building.` |
| as-built (unchanged) | `FACTS 0 / DERIVED m / ESTIMATES 0; model includes as-built survey representation; surveyed facts are not counted by this output, so FACTS stays 0` | `FACTS 0 / DERIVED m / ESTIMATES 0; model includes as-built survey representation; model-derived drawing, surveyed facts not counted` | `… \| includes as-built survey representation; surveyed facts not counted` | `Model representation: as-built survey geometry.` |
| documented reconstruction (new) | `FACTS k / DERIVED m / ESTIMATES e; reconstruction from published dimensions — not a survey; not the real building` | `FACTS k / DERIVED m / ESTIMATES e; reconstruction from published dimensions — not a survey; not the real building` | `… \| documented reconstruction from published dimensions — not a survey; not the real building` | `Model representation: documented reconstruction from published dimensions — not a survey; not the real building (declared provenance ledger: k published facts, e estimates).` |

Reconstruction schedules also print a register note explaining what FACTS and
ESTIMATES count; nominal/as-built notes are unchanged. `model_is_nominal`
means `model_source == Nominal` (true only for an all-nominal model).

### 2.3 Regenerated artifacts and why

Schema v5 changes only the `schema_version` line of persisted models:

- `examples/ordinary-house.scarpa.json` — 4 → 5 (one line); geometry, levels,
  grids, spaces, digest `13be9e55ca69` unchanged.
- `examples/wave-field-roof.scarpa.json` — 4 → 5 (one line);
  digest `7577213a4a30` unchanged.
- `docs/schedules/ordinary-house-{spaces,openings,takeoff}.{txt,svg}` — the
  `Model: schema v4` line → `v5` (one line each); values, digests and
  registers unchanged.
- `docs/renders/ordinary-house-sheet-a101.svg` — the titleblock `schema v4`
  → `v5` (one line); `FACTS 0 / DERIVED 30 / ESTIMATES 0` unchanged.
- The five earlier ordinary-house diagnostic renders, the wall and wave-field
  SVGs, and the schedule outputs are byte-identical. (After the successor
  panel-centring fix the three committed sheets — ordinary-house A101, HAPCo
  A101 and HAPCo A201 — were regenerated; see §1 and §6.)

## 3. GP-01b — HAPCo House, 644 Lanai Avenue (HABS HI-547)

The first real-building fixture. Full provenance register, checks and the
A1–A7 checklist: [docs/fixtures/hapco-house-26-4.md](fixtures/hapco-house-26-4.md).

- Generator `scarpa.examples.hapco_house_26_4()`; CLI
  `scarpa example hapco-house-26-4 examples/hapco-house-26-4.scarpa.json`.
  Schema v5, digest `89db5298cc1c` at this Phase 3 head — **superseded**: the
  Archivist's source-fact sign-off (2026-12-28) corrected two ledger values
  and the building name, re-pinning the digest to `5edc9313d1a6` in the
  Phase 4 branch (see §7). Representation `DocumentedReconstruction`
  on every geometry source, ledger **15 published facts + 7 estimates**.
- Source: HABS HI-547 / LOC `hi0934`, sheet 2 of 3 ("Floor Plan and
  Sections"), public domain, read at full resolution by the Archivist on
  2026-12-25. Printed facts: overall 36′-6½″ × 18′-4″ (11.1379 × 5.588 m),
  length chain 5′-0¾″ + 21′-5¾″ + 10′-0″, depth chain 5′-3″ + 4′-9½″ +
  8′-3½″, wall height 7′-10″ (2.3876 m), ridge 16′-3½″ (4.9657 m above the
  lower datum), eave overhang 2′-4½″ (0.7239 m), roof pitch 6/12, finish
  notes (corrugated metal roof, `1" × 11 5/8" WD. BOARDS` cladding, wood
  floor, lanai WOOD DECK, concrete garage floor). Derived: gross rectangle 62.2385852 m², raised living floor
  +1.1811 m, wall plate +3.5687 m. Estimates (labelled): wall thickness
  0.1524 m, slab depths, roof-band thickness 0.100 m, and three opening
  placeholders (one door, two windows) with 24 mm clear-glass infill panes.
- Model: four perimeter walls between the raised floor and the plate, the
  raised wood floor slab over the lanai + main-block band and the lower
  concrete garage slab under the 10′-0″ garage band, the closed 6/12 gable
  roof band across the full length with 2′-4½″ eave overhangs plus two
  triangular gable-end walls, three declared openings, four levels, two
  plan-band grid families, and two declared plan zones (raised floor
  45.206 m² + garage band 17.032 m² = 62.239 m², closing with the gross
  rectangle).
- Outputs (committed and byte-checked): plan cut at living + 1.2 m, two
  sections (cross at x = 4.45 m; longitudinal at y = 1 m), four principal
  elevations, space/opening/takeoff schedules (text + SVG), and sheets A101
  (plan, cross section, elevation −Y, door/window schedule; `FACTS 15 /
  DERIVED 21 / ESTIMATES 7`) and A201 (four principal elevations; `FACTS 15 /
  DERIVED 4 / ESTIMATES 7`).
- Honest gaps: rooms, stair, posts, closets and the enclosed lower garage
  storey are not modelled; the 14 HABS data pages carry no room or stair
  dimensions, so they are **Unchecked**, not invented. NDSS
  `Unchecked(inapplicable jurisdiction)`. A1–A7 status
  and the Consultant checks that are computable are recorded in the fixture
  doc; **A7 is pending** sign-off.

## 4. Typed Unsupported / not modelled in this milestone

- Compass-named views (no interpreted site north exists; elevations are
  +X/−X/+Y/−Y only). Non-cardinal, oblique, mirrored or cut-plane elevation
  definitions fail typed `Unsupported` (feature `elevation view`); unknown
  CLI directions are usage errors (exit 2).
- Unpublished HAPCo geometry: room layout, stair, posts, lower-storey
  enclosure, roof build-up layers, true opening sizes/positions, site north.
- Grid bubbles at line ends, grid lines on elevations (level lines only),
  section/elevation markers on plans, door leaf/swing and window sill/head
  graphics, dimension strings, hatch/lineweights, a `BeyondCut` role,
  exterior/interior assembly designation, multi-layer poche for profile
  extrusions, PDF export, sheet size selection, emergent rooms (parked by the
  principal).
- General Phase 3 geometry/families, curved surfaces, B-rep/NURBS, solvers,
  MEP, IFC/DWG, interactive viewer and CI stay out of scope.

## 5. Measured timings vs main 903558e

Same host (Windows 11, Ryzen 7 8845HS, 15.31 GiB RAM), same input — the main
tree's schema-v4 `examples/ordinary-house.scarpa.json` loaded by both
executables (main at `903558e`, branch at this PR's head) — 1 warm-up + 7
runs per workload, wall clock via `System.Diagnostics.Stopwatch`, peak
working set from `Process.PeakWorkingSet64`.

| Workload | main 903558e p50 (min–max) | branch p50 (min–max) | sampled peak WS main → branch |
| --- | --- | --- | --- |
| `render … elevation` | 61.0 ms (46.7–80.0) | 46.9 ms (45.6–64.3) | ≤ 7.0 → ≤ 7.0 MB |
| `render … plan:ground:1200` | 93.1 ms (78.5–116.6) | 94.0 ms (92.5–109.6) | ≤ 8.4 → ≤ 8.5 MB |
| `schedule … takeoff.txt` | 62.0 ms (41.3–62.6) | 61.9 ms (61.0–63.0) | ≤ 6.6 → ≤ 6.6 MB |
| `sheet … A101 (2 views + openings)` | 92.6 ms (84.2–116.0) | 93.2 ms (91.7–106.8) | ≤ 8.4 → ≤ 8.5 MB |

No workload regresses beyond run-to-run noise (the whole spread is tens of
milliseconds; branch vs main p50 differs by −14 to +0.9 ms). Peak working set
is sampled at about 1 ms while the process runs (`Process.PeakWorkingSet64`),
so the MB figures are approximate upper samples of a tiny process, not a
precise allocation count.

HAPCo fixture on the branch (first real-building reconstruction, no main
counterpart; 7 timed runs after 1 warm-up, sampled peak working set):
`render … elevation:+x` p50 52.1 ms (37.2–63.0 ms, ≤ 6.8 MB); `render …
plan:living:1200` p50 46.2 ms (45.7–46.9 ms, ≤ 6.8 MB); `schedule …
takeoff.txt` p50 60.8 ms (45.8–78.8 ms, ≤ 6.0 MB); `sheet … A201 (four
elevations)` p50 61.8 ms (46.4–79.0 ms, ≤ 6.8 MB).

The full native suite (`BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching
--engine native --timeout 120`) runs in about 11 s wall clock for 178 tests
(measured at the successor head; 165 tests on main took 11.4 s including
compilation of the test binaries); no test exceeded the 120 s per-test
timeout. Numbers are one host's recording, not a benchmark claim.

## 6. Validation

- `blood pkg fetch` → `pkg: 2 verified dependencies`
- `blood check --all-errors` → `ok: check`
- `blood lint src tests` → `ok: 0 lint findings`
- `blood build -o build\scarpa-phase3.exe` → `ok: built scarpa.cli.main`
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 120`
  → **178 of 178 passed** (165 at main 903558e; 12 added in the three feature
  commits — 6 for the four elevations, 3 for the provenance channel and 3 for
  the GP-01b fixture — and 1 added in the successor commit for sheet panel
  containment/centring).
- All committed artifacts (ordinary-house and wave-field models, schedules,
  sheets, renders; HAPCo model, renders, schedules, sheets) are byte-identical
  to regenerated output by tests; the successor fix re-centred the three
  committed sheets and left every other committed artifact byte-identical.
- **Successor commit (sheet panel centring).** Fixed the Staff Architect HOLD:
  removed the duplicate `min_u` subtraction from `render_view_panel`'s `ox`
  (`src/render.blood`), regenerated HAPCo A201, HAPCo A101 and ordinary-house
  A101 (old → new panel polygon positions in §1), added the panel-containment
  test (every polygon inside `rect_x..rect_x+rect_w` × `rect_y..rect_y+rect_h`,
  centred, positive size, with synthetic positive controls), updated the
  ordinary-house A101 datum-label positions in `tests/phase2_tests.blood`, and
  applied the cheap doc nits: README FACT/ESTIMATE and opening-placeholder
  wording, the fixture A6 register scope (register-carrying outputs only),
  the address citation to the Archivist brief in the fixture register, the
  `FixedEnvelope` non-datum neutral-face note in `docs/render.md`, the +Y wall
  interior-datum note, and the as-built wording of the fact-ledger rejection
  detail (`a nominal or as-built model asserts no published facts`). The
  fixture A4 row is now sustained by a passing panel-containment test.

## 7. Source-fact corrections (2026-12-28, Phase 4 branch)

The Archivist's formal GP-01b source-fact sign-off against HABS HI-547 /
LOC `hi0934` (brief `e2665d31` rev 2; 14 data pages read 2026-12-27,
sheet 2 re-cropped 2026-12-28) was **conditional on corrections**, applied as
a separate commit on `feature/scarpa-phase4-p1-fixtures` that does not touch
the Phase 4 fixtures:

1. **Ledger `floor-finish-note` value corrected** — sheet 2 labels the lanai
   **WOOD DECK** (not wood floor); 101 LIVING ROOM, 102 KITCHEN and 103/104
   BEDROOM are WOOD FLOOR; 106 GARAGE is CONCRETE; 105 BATHROOM carries no
   finish note.
2. **Ledger `wall-cladding-note` sharpened** to the exact section A note
   `1" × 11 5/8" WD. BOARDS`.
3. **`wall-thickness` estimate rationale reworded** — the data pages
   supersede the placeholder (single-wall boards 7/8″ thick); the modelled
   0.1524 m thickness is **unchanged** (v2 follow-up), still a labelled
   ESTIMATE.
4. **Document room labels corrected** — full-resolution re-crops show
   103 BEDROOM, 104 BEDROOM, 105 BATHROOM (the earlier "103 BATHROOM / 105
   BEDROOM" was a thumbnail misread, withdrawn); the address is read directly
   from data pages p.1–2; the stale "room layout waits on the 14 data pages"
   wording is replaced because the data pages contain **no room dimensions**
   (rooms remain Unchecked).
5. **Building name corrected** — "No. 26-4" is not on HI-547; the record is
   "HAPCo House, 644 Lanai Avenue". `hapco-house-26-4` is retained only as
   the command/file/id slug.
6. **New §6 "Source conflict register (HABS-internal)"** in the fixture doc:
   the fixture follows sheet 2 for all geometry and quotes both sources
   (width 18′-4″ vs 18′-5″; depth 36′-6½″ vs 35′-11¾″; garage 10′-0″ vs
   9′-7¾″; ridge 16′-3½″ vs 16′-7″; gable planes drawn vs text "hipped";
   room 103 BEDROOM vs enclosed porch/laundry) plus the data-page build-up
   facts as context only.
7. **Re-pin** — the ledger value and name changes move the design digest from
   `89db5298cc1c` to **`5edc9313d1a6`**. All 16 HAPCo committed artifact files
   (example JSON, 7 renders, 6 schedules, sheets A101/A201), the tests and
   the digest references in this doc, the fixture doc, README and BUILD were
   regenerated/updated. Every non-HAPCo digest and artifact is unchanged
   (wall `6b222819a37c`, wave-field `7577213a4a30`, layered `12c091dbb8d0`,
   highrise `eb6bdb1c8aa1`, ordinary-house `13be9e55ca69`; ordinary-house,
   wave-field, wall and insulated-wall outputs byte-identical). The earlier
   sign-off pin (`d30c9e4` / `89db5298cc1c`) is superseded; the re-pinned
   digest awaits re-sign-off.

## 8. What this does and does not claim

- **Does:** closes the two software gaps (four principal elevations; a
  published-fact provenance channel that reads honestly on every output) and
  provides the GP-01b reconstruction with its cited ledger, committed outputs
  and honest gaps.
- **Does not:** claim P1 exit, A7 sign-off, Tier-A fidelity for GP-01b (it is
  a Tier-B documented reconstruction: published overall/height facts are
  exact; room-level facts and unprinted geometry are ESTIMATE/Unchecked), or
  any code-, energy-, cost- or carbon-compliance result.
