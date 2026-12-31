# Building and verifying Scarpa Core v2

This is the build guide for `feature/scarpa-phase8-ifc-import` (the Phase 1–7 checkpoint sections below are historical records of those milestones). It documents the current bounded implementation, not a general engineering simulator. For the authoritative capabilities and migration limits, read [Core v2 contract and boundaries](docs/core-design-v2.md); for the core Scene see [docs/scene.md](docs/scene.md), for the SVG backend [docs/render.md](docs/render.md), for the public query/command surface [docs/sdk.md](docs/sdk.md), for declared spaces, schedules and sheets [docs/phase2-documentation.md](docs/phase2-documentation.md) for types, instances and parametric families (schema v6) [docs/phase6-families.md](docs/phase6-families.md), for assemblies and materials depth (declared density and mass, the materials schedule, coupled layer edits) [docs/phase7-assemblies.md](docs/phase7-assemblies.md), and for read-only IFC2X3/IFC4 subset import (STEP reader, disposition report, corpus QA gates, loss map and limits) [docs/phase8-ifc-import.md](docs/phase8-ifc-import.md).

## Toolchain

Validated on Windows with:

- **Blood v0.0.23**, installed through the official checksum-verifying user-level installer.
- **LLVM 23.1.7** (`clang`/`lld-link`).
- **Windows SDK 10.0.26100** and native MSVC import libraries.

An existing PowerShell can use the installations already present on this machine:

```powershell
$env:Path = "C:\Program Files\LLVM\bin;$env:LOCALAPPDATA\Programs\Blood\bin;$env:Path"
blood --version
# blood 0.0.23 (0dc457755795b591095068f248a33000b53bf955 2026-06-30)
```

A native build needs the LLVM and Windows SDK import-library toolchain. `blood check` alone is not proof that a native executable links or runs. No C package manager or engineering solver SDK is used. **Rust (Phase 10 viewer backend):** `scarpa view` links the `scarpa_viewer` Rust cdylib (`viewer/`, wgpu + fontdue + png + serde) — `rustc`/`cargo` 1.101.0 stable-x86_64-pc-windows-msvc in `%USERPROFILE%\.cargo\bin`, crate versions pinned in `viewer/Cargo.lock`, toolchain in `viewer/rust-toolchain.toml`. Build it first with `scripts/build-viewer.ps1` (copies `build/scarpa_viewer.dll` and the package-internal import library `viewer/lib/scarpa_viewer.lib`). `scarpa.exe` imports `scarpa_viewer.dll` statically (packaging A): keep the DLL beside the exe for every command.

The test dependency is pinned in `package.lock`:

- `hemostat 0.1.0` at `88920b37b4d49ffcb9f0023375c912fa30352205` (merged reviewed candidate; see the property-test note below).
- `verify 0.1.0` at `f3fc22cb0beab5bef698feaf274a7d472deb61af` (Blood's v0.0.23 tag).

Both are test-only. Hemostat's source and tests require no capabilities. Fetch private Git dependencies through your existing Git/GitHub credentials; do not paste credentials into repository files.

From a clean checkout, resolve the pinned packages once:

```powershell
blood pkg lock
blood pkg fetch
```

## Validation commands

Run from this branch's worktree root:

```powershell
# Full package type and ownership checks.
blood check --all-errors

# Discover all tests without treating discovery as execution.
blood test --list

# Run the complete native unit, integration, and property suite.
# Phase 10: the package declares the viewer ffi link, so a cohort mixing a
# DLL-importing test with a pure test fails the pure lane (exit 53) — run with
# cohorting off and build/ (scarpa_viewer.dll) on PATH:
$env:BLOOD_TEST_COHORT = '0'
$env:Path = "$(Join-Path (Get-Location) 'build');$env:Path"
blood test --all-reaching --engine native --timeout 600

# Explicit lint of current implementation and test files.
blood lint src tests

# Native CLI.
New-Item -ItemType Directory -Force build
blood build -o build/scarpa-phase8.exe

# SCMB v1 D7 measurement entry (encode/decode p50 per fixture, 21 runs each).
blood build scarpa.scmb_bench.main -o build/scmb_bench.exe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\performance-scmb.ps1 -Exe build\scmb_bench.exe -Label scmb -OutCsv build\perf-scmb.csv
```

Do not substitute the VM test engine for the native suite: this branch uses host-backed shared world state and deterministic native effects. WebAssembly and other compiler/toolchain versions are not part of the validation claim.

## CLI

The authored model file is **SCMB v1 binary** (`*.scarpa`; the byte-level spec is [docs/scmb-format.md](docs/scmb-format.md)): every command that saves a model writes the canonical binary through the self-checked encoder and an atomic temp+rename write, and every command that reads a model sniffs the leading bytes (`SCMB` → binary decoder, optional BOM/whitespace then `{` → the legacy JSON reader). **JSON stays as legacy import and debug export only**: `*.scarpa.json` fixtures still load and migrate explicitly (v1 → v2 → v3 → v4 → v5 → v6 through the same typed migration functions, and a binary file declaring an older `schema_version` runs the same chain), `scarpa export-json FILE OUT.json` writes a pretty JSON debug export that re-reads to the same design digest, and the `run`/`replay` journals plus the viewer manifest/layout/picks stay JSON audit artefacts. Version-1 rectangular inputs and version-2/3/4/5 buildings are migrated explicitly (v1 → v2 → v3 → v4 → v5 → v6, with the explicit `migrate_v2_to_v3`, `migrate_v3_to_v4`, `migrate_v4_to_v5` and `migrate_v5_to_v6` steps); saved buildings are schema version 6, which adds the optional declared element `types` and family `instances` (omitted from JSON when absent, so pre-v6 designs persist without them and keep their design hashes). A `Building` value in memory is resolved: instance-derived entries are rebuilt from the declarations on load and stripped again when saved; the schema-v5 `source_facts` provenance ledger and `DocumentedReconstruction` representation persist unchanged.

```powershell
# Report the bundled wall (read from the committed SCMB binary; the legacy
# v1 JSON examples/insulated-wall.scarpa.json remains loadable as import).
blood run -- examples/insulated-wall.scarpa

# Use the built executable.
.\build\scarpa-phase2.exe help
.\build\scarpa-phase2.exe load examples\insulated-wall.scarpa.json build\wall.scarpa
# Inspect the SCMB binary as the legacy JSON debug form (re-reads to the same digest).
.\build\scarpa-phase2.exe export-json build\wall.scarpa build\wall.json

# Six-event inspection: Sense, Move, Wait, metric, atomic assembly edit, Sense.
# The journal is JSON (an audit artefact); the saved models are SCMB binaries.
.\build\scarpa-phase2.exe run examples\insulated-wall.scarpa build\journal.json build\after.scarpa

# Re-solve from the original building and compare the complete replay.
.\build\scarpa-phase2.exe replay build\wall.scarpa build\journal.json build\replayed-journal.json build\replayed-after.scarpa

# Generate and then reload the synthetic wave-field roof fixture (rectangle + wave/material fields).
.\build\scarpa-phase2.exe example wave-field-roof examples\wave-field-roof.scarpa
.\build\scarpa-phase2.exe examples\wave-field-roof.scarpa

# Generate and reload the authored ordinary-house example (profiles, arcs, holes, arbitrary yaw, levels, grids, declared spaces).
.\build\scarpa-phase2.exe example ordinary-house examples\ordinary-house.scarpa
.\build\scarpa-phase2.exe render examples\ordinary-house.scarpa build\house-plan.svg plan:ground:1200
.\build\scarpa-phase2.exe render examples\ordinary-house.scarpa build\house-section.svg section:x:6000:-x

# Phase 2 schedules (text or SVG by output extension) and an A2 documentation sheet.
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa build\house-spaces.txt spaces
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa build\house-openings.svg openings
.\build\scarpa-phase2.exe schedule examples\ordinary-house.scarpa build\house-takeoff.txt takeoff
.\build\scarpa-phase2.exe sheet examples\ordinary-house.scarpa build\house-sheet-a101.svg A101 "General arrangement: plan, section, door/window schedule" plan:ground:1200@100 section:x:6000:-x@100 schedule:openings

# Phase 6 families: generate the re-expressed office fixture, query its type
# schedule and instance list, and edit one type parameter (re-resolving every
# instance through the SDK edit-type v1 command).
.\build\scarpa-phase6.exe example office-archetype-families examples\office-archetype-families.scarpa
.\build\scarpa-phase6.exe schedule examples\office-archetype-families.scarpa build\families-types.txt types
.\build\scarpa-phase6.exe schedule examples\office-archetype-families.scarpa build\families-instances.txt instances
.\build\scarpa-phase6.exe edit-type examples\office-archetype-families.scarpa meeting-room width 6500000 build\families-edited.scarpa

# Phase 7 assemblies and materials depth: generate the materials fixture (the
# families fixture with worked example densities), take off its materials, and
# edit one coupled layer (insulation wool 75 -> 100 mm on the external-wall type).
.\build\scarpa-phase7.exe example office-archetype-families-materials examples\office-archetype-families-materials.scarpa
.\build\scarpa-phase7.exe schedule examples\office-archetype-families-materials.scarpa build\materials.txt materials
.\build\scarpa-phase7.exe edit-layer examples\office-archetype-families-materials.scarpa external-wall 1 thickness 100000 build\materials-edited.scarpa
.\build\scarpa-phase7.exe edit-layer examples\insulated-wall.scarpa wall-south 1 thickness 200000 build\wall-edited.scarpa
.\build\scarpa-phase7.exe edit-layer examples\insulated-wall.scarpa wall-south 1 material brick build\wall-brick.scarpa

# Phase 8 read-only IFC import: synthetic IFC4 fixture to a schema-v6 building
# plus a deterministic disposition report (no IFC export).
.\build\scarpa-phase8.exe import-ifc examples\ifc\synthetic-ifc4.ifc build\g1.scarpa build\g1-report.txt
.\build\scarpa-phase8.exe import-ifc examples\ifc\synthetic-ifc4-mm.ifc build\g1-mm.scarpa build\g1-mm-report.txt

# Deterministic orthographic SVG diagnostic of the evaluated model on the core Scene.
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa build\wall-axonometric.svg
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa build\wall-top.svg top
.\build\scarpa-phase2.exe render examples\insulated-wall.scarpa build\wall-elevation.svg elevation
.\build\scarpa-phase2.exe render build\after.scarpa build\wall-after-axonometric.svg axonometric
.\build\scarpa-phase2.exe render examples\wave-field-roof.scarpa build\wave-field-axonometric.svg
```

`import-ifc FILE.ifc SAVED.json [REPORT.txt]` is a read-only IFC2X3/IFC4 subset import: an ISO 10303-21 STEP tokenizer plus the bounded entity/geometry subset emits an ordinary validated schema-v6 building saved to `SAVED.json` and a deterministic text disposition report saved to `REPORT.txt` when given. It imports `IfcProject`/`IfcSite`/`IfcBuilding`/`IfcBuildingStorey` levels, `IfcSpace` declarations with optional footprints from FootPrint curves or horizontal SweptSolid profiles, space `NetFloorArea`/`GrossFloorArea` quantities from `BaseQuantities`-named quantity sets, axis-aligned rectangular vertical `IfcExtrudedAreaSolid` walls/slabs/roofs/columns, and `IfcDoor`/`IfcWindow`-filled `IfcOpeningElement` cuts on unrotated X-running wall hosts; every other in-scope entity is a typed `Unsupported(reason)` disposition, recognised out-of-scope product types (beams, stairs, railings, furnishings, coverings, members, footings, MEP, …) are counted `Skipped(out of scope)`, and units are metre / millimetre / centimetre to exact micrometres. There is no IFC export; arbitrary yaws are frames and openings on rotated hosts are Unsupported; no conductivity or density is claimed from IFC (one labelled placeholder opening material only). Non-IFC2X3/IFC4 schemas and malformed STEP fail typed (`scarpa import-ifc for <path>: …`, exit 1, no output file); usage errors exit 2. See [docs/phase8-ifc-import.md](docs/phase8-ifc-import.md) for the readonly/import-export boundary, loss map, QA gates and corpus NOTICE.

`load BUILDING.json [SAVED.json]` validates and optionally saves. `run BUILDING.json JOURNAL.json SAVED.json` executes the inspection. `replay BUILDING.json JOURNAL.json REPLAYED.json SAVED.json` recreates geometry/material effects and checks every actor, tick, sequence, formula, reading, and fingerprint. `render BUILDING.json OUTPUT.svg [VIEW]` writes a deterministic orthographic SVG of the evaluated geometry and material fields through the core Scene with the view `axonometric` (default), `top`, `elevation`, `elevation:<+x|-x|+y|-y>`, `plan:<level_id>[:<cut_height_mm>]` or `section:<x|y>:<offset_mm>:<+x|-x|+y|-y>`; a complete view exits 0. `top` is the uncut straight-down TopProjection (not a plan cut); `elevation` is the direction −Y view (south side when +Y is north); `elevation:+y`, `elevation:+x` and `elevation:-x` are the other three principal elevations, named by the side seen (its outward normal is the direction; `elevation:-y` resolves to the same core view as bare `elevation`), with no interpreted site north so no compass names; unknown or malformed elevation directions (`elevation:+z`, `elevation:up`, `elevation:`) return usage error 2. `plan:<level>` is a horizontal cut at the declared level plus cut height (default 1200 mm); `section:<axis>:<offset>:<look>` is an axis-aligned vertical section cut looking toward `<look>`. Bare `plan` or `section` are incomplete cut requests and fail typed (`a plan cut needs a level and cut height` / `a section cut needs an axis-aligned vertical cut plane`; exit 1, clear stderr diagnostic, no output file); an unknown level id fails typed as `unknown level: <id>`; unknown view names such as the old `front` return usage error 2. The canvas is 1120 px wide and 760 px tall for the committed examples and grows deterministically in height when caption or legend-note lines need more room (it is not a fixed size). `schedule BUILDING.json OUTPUT.(txt|svg) spaces|openings|takeoff|types|instances|materials` writes a deterministic text or SVG schedule table computed from the evaluated model (spaces: declared footprints' closed-form floor areas; openings: declared door/window rectangles with host, area and sill/head from the host's evaluated base z; takeoff: per-element gross/net elevation area with openings deducted, profile-cut area, exact volumes/plan area and per-level totals; types: every declared element type in declaration order with its instance count and closed-form total area/volume on a stated per-kind basis — no cross-kind sum; instances: the declared family instances grouped by declared type order with origin, yaw, host, populated override fields and the per-instance area/volume that sum into the type rows; materials: every declared material in declaration order with declared conductivity and density, closed-form total volume of the uniform constant layer stacks (opening infill panes included, rooms excluded), mass from declared density, cost and embodied carbon — a missing declared density or non-uniform stack prints `not claimed` and is never silently summed). `sheet BUILDING.json OUTPUT.svg SHEET_ID TITLE PANEL...` composes a deterministic A2 landscape (594 × 420 mm) sheet with 1–6 panels (`VIEW[@<scale_denominator>]`, default 100 = 1:100, drawn at exact scale; or `schedule:spaces|openings|takeoff|types|instances|materials`), a titleblock (building, sheet id/title, model digest and units, exact scales, declared level datums, panel list, register line, notes, material colour key) and a per-output register line; a view or schedule that does not fit its panel fails typed `Unsupported` and writes no output file. `schedule`/`sheet` usage errors exit 2; typed model/IO failures exit 1 with a `scarpa schedule for <path>: …` / `scarpa sheet for <path>: …` stderr diagnostic. `edit-type BUILDING.json TYPE_ID PARAMETER VALUE_UM SAVED.json` edits one numeric family type parameter (`length|width|depth|height|sill`, integer micrometres) through the SDK `edit-type` v1 command: it validates the type, re-resolves every instance of that type, validates the candidate, writes the declared projection to `SAVED.json` and prints one line naming the type, the parameter change, the affected instance count and the before/after design digest; a typed failure prints `scarpa edit-type for <path>: …` and writes no file, and an unknown parameter or non-integer value is usage error 2. `edit-layer BUILDING.json TARGET_ID LAYER_INDEX thickness VALUE_UM SAVED.json` or `edit-layer BUILDING.json TARGET_ID LAYER_INDEX material MATERIAL_ID SAVED.json` edits one layer of a coupled build-up through the SDK `edit-layer` v1 command: a wall/column/slab type id (the type thickness becomes the layer sum; every instance re-resolves) or an authored EnvelopeCoupled element id (outer prism and declared opening cuts move by the stack delta on the inward side, datum face fixed); it prints the target kind, layer, before/after value, affected instance count and before/after design digest, a typed failure prints `scarpa edit-layer for <path>: …` and writes no file, and bad arity, field, layer index or value are usage error 2. See [Diagnostic renderer](docs/render.md) for scope, layout, colour key, the deliberate view-vocabulary change and committed examples under `docs/renders/`, and [Phase 2 documentation](docs/phase2-documentation.md) for declared spaces, takeoff, schedules, sheets and their register rules, and [Phase 3 P1-exit gaps](docs/phase3-p1-exit.md) for the four principal elevations, the schema-v5 documented-reconstruction provenance channel and the GP-01b HAPCo House, 644 Lanai Avenue fixture (with its register at [docs/fixtures/hapco-house-26-4.md](docs/fixtures/hapco-house-26-4.md)). Also the GP-01b source-fact corrections of 2026-12-28 re-pinned that fixture's digest to `5edc9313d1a6` (see the fixture doc's HABS-internal source conflict register).

A valid journal is a completed deterministic inspection round, not an accepted prefix. It must contain the full event sequence generated by that round. A partial or empty journal is not a replayable checkpoint. Subsequent no-op ticks do not add events or change the exact replay result. The scripted inspector is one bounded edit round per nominal building; a second run on an already-edited stack is explicitly rejected as `Unsupported` (fresh nominal building required), and buildings without exactly one scripted inspector are unsupported. Native run/replay errors preserve the detailed model reason in stderr. Malformed journal JSON diagnostics name the actual journal path with byte/field/expected/found details; replay/model diagnostics name both building and journal paths.

Saving replaces the named output file. Use separate paths for original, modified, and replayed artifacts. Help/report return `0`; invalid command or argument counts return `2`; file I/O, malformed JSON, and model or evaluator failures use Blood's native failure status (`1` on this machine).

For a multi-scenario building, use `quantity_report_for_scenario` at the API layer. The CLI enumerates scenarios explicitly; `quantity_report` without a scenario name deliberately rejects ambiguous input.

## Units and semantics

- Integer micrometres for coordinates, profiles, extrusions, layer thicknesses, and opening positions. `1_000_000 µm = 1 m`; +Z is up. The supported bounded domain is `±10^15 µm`, heights/positive dimensions up to `10^15 µm`; source transforms, opening extents/overlap, instance grids and bounds are range-checked before addition or rotation. Local frames support `CounterclockwiseFromLocalX` only; `ClockwiseFromNorth` local frames reject explicitly, while `Site` metadata may retain clockwise orientation. Arbitrary yaw about +Z is supported: quarter turns keep the exact integer transform (zero numeric tolerance), other angles rotate in f64 and round to micrometres (declared 1e-6 m tolerance); sloped/tilted 3D frames stay unsupported. Layer base/uniform thicknesses are bounded and coupled totals checked with `Unsupported` on overflow; instance grid origins/steps and extreme placements are validated at load (zero counts invalid; counts are unsigned).
- Phase 1 profiles (`scarpa.profile`) are closed integer-micrometre rings of line and circular-arc segments (endpoint + signed millidegree sweep, |sweep| < 360°) with clockwise holes. Profile areas, perimeters and extruded volumes are closed-form in the arc geometry; drawing, triangulation and cut clipping tessellate arcs into chords with sagitta at most 500 µm + 1 µm rounding and at most 1024 chords per ring (larger arcs reject typed `Unsupported`). Profile subtract-chain cuts must be full-height and stay strictly inside the outer profile as disjoint holes; partial-height, boundary-crossing, overlapping, nested or oblique-plane cases reject typed `Unsupported` rather than approximating.
- The committed `examples/wave-field-roof.scarpa.json` is persisted at schema version 5 (regenerated from the Phase 1 schema-3 file through schema 4; the only changed line per phase was the `schema_version` leaf; geometry, design digest `7577213a4a30`, renders and run/replay outputs are unchanged). The committed `examples/ordinary-house.scarpa.json` and `examples/hapco-house-26-4.scarpa.json` are schema version 5; the HAPCo fixture carries a 22-entry `source_facts` ledger (15 published facts, 7 labelled estimates).
- Levels (`scarpa.datums.Level`) are ordered with strictly increasing elevations and storey heights equal to the next elevation difference; grids are labelled axis families with normalized direction and optional exact spacing. Plan cuts resolve a declared level plus cut height (default 1200 mm); section cuts are axis-aligned vertical planes looking toward a named direction (`section:<x|y>:<offset_mm>:<look>`). Derived `ElementReport`s give exact volumes (gross outer leaf minus holes/cuts), exact exposed boundary surface (shared faces of touching prism/height-cell fragments dissolved; a single profile extrusion as 2*area + perimeter*length) and exact projected footprint (union of overlapping footprints; profile area for vertical extrusions; length * horizontal profile extent for horizontal extrusions), plus openings and holes, independently of the projected 1D thermal kernel (which rejects profile hosts typed). An opening that reaches an element edge removes the adjacent edge strip and has no reveal there.
- Declared spaces (`Space`, schema v4) stay declared boundary lists: no automatic room detection, flood fill or inferred areas. A space may carry an authored closed 2D footprint profile (`footprint`, world XY integer micrometres: counterclockwise outer ring, clockwise holes) and a declared `level_id`. `scarpa.spaces.space_report` claims a floor area and perimeter only from that authored footprint (closed-form, arc-exact) and checks the footprint lies inside the evaluated XY bounds of the declared boundaries; a boundary list alone reports no area. Open/self-intersecting rings, stray/nested holes, unknown boundary or level references and footprints outside their boundary bounds fail typed, never silently. Schedules (`scarpa.schedules`) print `FACTS 0 / DERIVED n / ESTIMATES 0` for nominal and as-built models and `FACTS k / DERIVED n / ESTIMATES e; reconstruction from published dimensions — not a survey; not the real building` for a documented reconstruction (k/e from the declared `source_facts` ledger; DERIVED from the printed numeric model-derived values); sheets (`scarpa.sheet`) compose exact-scale view panels, schedules and a titleblock into deterministic A2 SVG — model-derived documentation, not a survey. See [docs/phase2-documentation.md](docs/phase2-documentation.md) and [docs/phase3-p1-exit.md](docs/phase3-p1-exit.md).
- **Parametric families (schema v6, `scarpa.families`).** A `type` is a named bounded parameter record (`ElementType`: wall, column, slab, opening, room) of finite integer micrometres — **no formulas, no expressions, no constraints, no nested families**. Each kind resolves to exactly one element whose entity id is the instance id: a wall/column/slab becomes a rectangular `Boundary` extrusion with a constant material stack (the declared stack must sum to the type thickness, checked `InvalidModel`), an opening appends cut nodes to its earlier-declared wall-family host instance plus a 24 mm-style infill pane from its declared infill stack, and a room becomes a declared `Space` (authored rectangular width × depth footprint or an authored local polygon matching its bounds, declared level, declared boundary list — never an inferred room). An instance places one type on a declared level at an origin + yaw frame (`z` relative to the level datum) with a fixed per-kind nullable override set (`length|width|depth|height|sill|name|boundary_ids`); an unsupported override, nonzero opening yaw, opening on an authored host or rotated host frame and rotated room footprints fail typed `Unsupported`; unknown type/level/host references fail `UnknownId`; invalid values fail `InvalidModel`. Resolution (`scarpa.families.resolve`) materialises every instance into ordinary store entries marked `Entity.family_instance_id`, so all existing evaluation paths (element reports, quantities, spaces, schedules, sheets, Scene, render) read instance-derived elements exactly like authored ones; `Building.validate` fails typed when the derived tables are stale. `scarpa.families.set_type_parameter` (SDK `edit-type` v1, CLI `scarpa edit-type`) edits one parameter and re-resolves every instance deterministically; an instance-derived element is never directly editable through `edit-assembly`.
- Right-handed local frames and explicitly named reference faces. Current coupled-wall support uses negative-Y exterior and positive-Y inward growth. Other reference frames and full 3D orientations are not silently approximated.
- Versioned formulas with normalized surface coordinates `u,v ∈ [0,1]`. Wave and parametric evaluations are midpoint-height cells, not exact NURBS or curved solids. A wave's local midpoint error bound is `amplitude_um * 2π * cell_width_um / (2 * period_um) + 0.5 µm`; the wave-field roof fixture reports about `235619.949 µm`, not an incorrectly unit-scaled value.
- Thermal resistance is `Rsi + Σ(thickness_m / conductivity) + Rse`. Areas/integrals and heat flow use an explicit steady/static 1D model. The material-property schema and report provenance carry units and revision information.
- Cost/embodied-carbon fields are area-normalized example inputs, not currency-safe arithmetic, waste allowances, or a verified EPD library.
- Positive heat flow means heat flowing from outdoor to indoor; a colder outside reference gives a negative value. Boundary indoor/outdoor/ground temperatures use signed millicelsius in the supported building/weather range **-100..+100°C** (`-100000..100000` m°C); values outside reject as `Unsupported` rather than clamping. Ordinary negative values such as `-25°C` outdoor and `-12°C` ground remain valid v1/v2 inputs. The steady delta is computed after validation via `air_temperature_delta_c` (floating-point conversion, no raw untrusted `i64` subtraction).
- Integer coordinate/thickness bounds reject unreasonable inputs before they can overflow the supported backend. Resource budgets constrain entities, records, recipe nodes and evaluation work; source trees must be reachable from their root. A host carrying openings is restricted to one outer prism minus a left-nested subtract chain whose active right-hand cuts are exactly declared, distinct, non-overlapping openings; an unattributed larger void/cavity is explicitly `Unsupported` rather than silently re-counted as gross area, and malformed reused cut chains are `InvalidModel`. With this contract `gross_area = opaque_area + opening_area`.

## Reference quantities

For the migrated 5 m × 3 m wall with a 1.5 m × 1.4 m aperture:

- Gross host area `15 m²`; opaque area `12.9 m²`; aperture area `2.1 m²`.
- Opaque resistance approximately `4.635584415584416 m².K/W`.
- Initial opaque U-value approximately `0.21572253039726566 W/(m².K)`.
- Total material cost `520.35` example-cost units; embodied carbon `133.95 kg CO2e`.

After the atomic edit:

- Insulation is `200 mm`; coupled total layer and physical wall depth is `312.5 mm`.
- The outer prism and cutter both change by `50 mm`; glazing depth is unchanged.
- Opaque U-value is approximately `0.16490341371482417 W/(m².K)`.
- Area/cost/carbon stay derived from these updated primitive values; area-normalized cost and carbon factors do not invent extra waste or replacement expenses.

These hand/reference checks are deliberately narrow. They don't certify a wall system, a closed space, a curtain-wall assembly, or an annual/sub-hourly building-simulation result.

## Validation scope and current limits

`docs/core-design-v2.md` lists exact authoring contracts and migration assumptions. It also enumerates unsupported curved-solid CSG, general mesh evaluation, general room/manifold inference, full coupled construction behavior, structural/daylight systems, and transient physics. Those gaps are not hidden behind "unsupported" placeholders or sample schema values.

The test suite exercises the ordinary behavior plus Hemostat-generated CSG identities, field invariants, source/building JSON round trips, invalid-model rejection, and deterministic replay. It includes a deliberate falsification whose typed replay recipe is reproduced through the library API. Hemostat is test-only here: these are seeded bounded property families over the listed invariants, not a general building generator or a claim of Hypothesis-level breadth. Exact native replay is evidence of deterministic reconstruction, not independent physical validation, a benchmark certification, or parity with a different compiler or rendering backend.

The authoritative numerical and command results for the current committed gate are recorded in the accompanying PR/checkpoint report. They are not inferred from the presence of a test file or an older native binary.

## Checkpoint validation — 2026-12-27 (Phase 1 geometry, review-fix successor)

Measured on this Windows host with Blood 0.0.23 and LLVM 23.1.7 after the PR #6
review-fix successor commit:

- `blood pkg fetch` → `pkg: 2 verified dependencies`.
- `blood check --all-errors` → `ok: check`.
- `blood test --all-reaching --engine native --timeout 120` (with `BLOOD_NO_VERDICT_CACHE=1`) → **147 of 147 passed** (`listed=0 picked=147 executed=147 passed=147 failed=0 skipped=0 refused=0`), including the 22 Phase 1 tests (profiles/arcs/holes, arbitrary yaw, huge-yaw reduction, levels/grids, profile extrusion, subtract-chain holes and authored-hole gross/removed consistency, exact exposed boundary surface and projected footprint closed-form oracles, plan-cut overflow checking, section keep-side convention, plan/section cuts, v2→v3 migration, committed ordinary-house example and renders, preserved-mesh CLI load, wall run/replay determinism) and the updated Phase 0 suites.
- `blood lint src tests` → **0 findings**.
- `blood build -o build/scarpa-phase1.exe` → `ok: built scarpa.cli.main`.
- Committed SVGs regenerated and byte-checked by tests: the five
  `docs/renders/ordinary-house-*.svg` were regenerated (corrected section
  keep side, scale-cue axis, glazing/door wording, general-path captions,
  moved garden room, renamed grids); `wall-axonometric.svg`, `wall-top.svg`,
  `wall-elevation.svg` and `wall-after-axonometric.svg` were regenerated once
  for the wording change `flush at declared host datum` (interior datum faces
  are no longer called exterior). The three `wave-field-*.svg` renders are
  byte-identical to Phase 0. `examples/wave-field-roof.scarpa.json` is
  regenerated at schema version 3 (single changed line `schema_version` 2→3;
  geometry, design digest and renders unchanged).
- Wall/wave design digests unchanged (`6b222819a37c` / `7577213a4a30`), as are
  the layered-wall (`12c091dbb8d0`) and high-rise (`eb6bdb1c8aa1`) fixture
  digests checked by the native suites.
- Native `run` / `replay` on `examples/insulated-wall.scarpa.json` produce
  byte-identical journal and saved-building JSON.
- Phase 1 CLI smoke: `scarpa example ordinary-house examples\ordinary-house.scarpa.json`
  exits 0; `render ... plan:ground:1200` and `render ... section:x:6000:-x`
  write deterministic SVGs identical to the committed renders; `section:x:6000:-x`
  keeps x <= 6 m (garden room at x >= 12.7 m excluded), `section:x:6000:+x`
  keeps x >= 6 m (garden room present), and the section scale cue reads
  `scale: <n> m along +Y (<px> px)` with a positive bar length; unknown level
  `plan:attic` fails typed with `unknown level: attic` and writes no file;
  unknown view `front` returns usage exit 2. A building carrying a preserved
  `Mesh` source still loads (`load` exit 0) and prints
  `Element synthetic-mesh: not evaluated — unsupported exact triangle-mesh evaluation`.
- Measured CLI latency and peak working set (11 runs each after one warm-up,
  same host, p50/p95/peak; baseline = native executable built from `main`
  c82ef52 in a separate worktree; the baseline reads the schema-2 wave copy
  because Phase 0 cannot decode schema 3):

| Workload | baseline p50 ms | Phase 1 p50 ms | Phase 1 p95 ms | Phase 1 peak MB |
| --- | --- | --- | --- | --- |
| wall report | 63.38 | 60.43 | 93.18 | 4.96 |
| wall render axonometric | 61.27 | 64.80 | 84.67 | 2.45 |
| wave report | 123.42 | 128.09 | 156.00 | 2.45 |
| wave render axonometric | 155.81 | 146.93 | 180.15 | 2.45 |
| ordinary-house report (new) | n/a | 63.09 | 95.90 | 2.45 |
| ordinary-house render axonometric (new) | n/a | 92.77 | 111.94 | 2.45 |
| ordinary-house render plan:ground (new) | n/a | 165.24 | 220.17 | 2.45 |
| ordinary-house render section (new) | n/a | 73.90 | 98.60 | 2.45 |

Wall/wave renders are byte-identical between baseline and Phase 1, with one
deliberate exception: the four wall SVGs (`wall-axonometric.svg`, `wall-top.svg`,
`wall-elevation.svg`, `wall-after-axonometric.svg`) changed exactly one glazing
caption line each (`flush at exterior datum (-Y)` → `flush at declared host
datum (-Y)`); their geometry lines and hashes are unchanged. The three
wave-field SVGs are byte-identical. This second measurement session ran on a
busier host than the first PR #6 session
(p95 spreads are wide and absolute latencies are higher for baseline and new
alike); paired baseline/new medians differ by within-run noise and show no
systematic Phase 1 regression.

For reproducibility without network access to dependencies, use the pinned Git test dependencies in `package.lock` and the toolchain versions above. These results are local native evidence, not a claim of external CI, certification, or general engineering-solver coverage.

## Checkpoint validation — 2026-12-28 (Phase 2 documentation, schedules and takeoff)

Measured on this Windows host with Blood 0.0.23 and LLVM 23.1.7 on the
`feature/scarpa-phase2-documentation` head (built from merged main `d06223b`):

- `blood pkg fetch` → `pkg: 2 verified dependencies`.
- `blood check --all-errors` → `ok: check`.
- `blood lint src tests` → `ok: 0 lint findings`.
- `blood build -o build/scarpa-phase2.exe` → `ok: built scarpa.cli.main`.
- `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout 120`
  → **159 of 159 passed** (`listed=0 picked=159 executed=159 passed=159 failed=0 skipped=0 refused=0`):
  the 147 Phase 1/Phase 0 tests plus the 12 new tests of
  `tests/phase2_tests.blood` (declared-space closed-form areas and
  non-inference; typed space failures for unknown references, open/bow-tie
  rings, stray holes, out-of-bounds footprints and unevaluable boundaries;
  schedules computed from the evaluated model with hand-checked oracles;
  opening/takeoff schedules following the insulated-wall inspection edit;
  deterministic schedule text/SVG with register, digest and escaping; sheet
  view panels at exact scale with typed fit failure; sheet composition with
  titleblock, register and byte determinism; typed sheet failures (unknown
  level, zero/bad scale, panel count, schedule fit, blank id/title);
  schema v3 → v4 migration preserving hashes, spaces and digests; SDK
  space/schedule/sheet queries and typed errors; CLI `schedule`/`sheet`
  commands with exit codes, diagnostics and no output file on failure;
  committed artifacts byte-identical to regeneration). Existing tests were
  updated in place for schema version 4 (core, SDK, legacy migration, Phase 1
  and the scene/renderer helper fixtures; the Phase 1 migration test now also
  exercises the explicit `migrate_v2_to_v3` → `migrate_v3_to_v4` steps).
- Committed artifacts regenerated and byte-checked by
  `tests/phase2_tests.blood`:
  - `examples/ordinary-house.scarpa.json` — schema v4 with five declared
    spaces carrying authored footprint profiles (ground/upper split into
    south/north rooms, annular curved-screen hole, circular atrium hole,
    30°-rotated garden room); design digest `d0e3ad6c57bc` (previously
    `5a7fb77380a2`, because the design identity now includes the declared
    spaces); geometry, levels, grids and annotations unchanged.
  - the five `docs/renders/ordinary-house-*.svg` — exactly one changed line
    each: the design digest in the facts line (`5a7fb77380a2` →
    `d0e3ad6c57bc`). `wall-*.svg` and `wave-field-*.svg` are byte-identical
    to Phase 1.
  - `examples/wave-field-roof.scarpa.json` — one changed line
    (`schema_version` 3 → 4); design digest `7577213a4a30` unchanged.
  - new: `docs/schedules/ordinary-house-{spaces,openings,takeoff}.{txt,svg}`
    (`FACTS 0 / DERIVED 19 | 33 | 149 / ESTIMATES 0`) and
    `docs/renders/ordinary-house-sheet-a101.svg` (`FACTS 0 / DERIVED 30 /
    ESTIMATES 0`; plan `plan:ground:1200` and section `section:x:6000:-x` at
    exact 1:100 plus the door/window schedule).
- Wall/wave design digests unchanged (`6b222819a37c` / `7577213a4a30`), as are
  the layered-wall (`12c091dbb8d0`) and high-rise (`eb6bdb1c8aa1`) fixture
  digests checked by the native suites. Native `run` / `replay` on
  `examples/insulated-wall.scarpa.json` stay byte-identical (same tests).
- CLI smoke: `scarpa schedule … spaces|openings|takeoff` writes `.txt` or
  `.svg` by extension, exits 0 and prints the register line; `scarpa sheet …
  A101 "General arrangement: plan, section, door/window schedule"
  plan:ground:1200@100 section:x:6000:-x@100 schedule:openings` writes the
  committed A101 SVG; usage errors (wrong kind, wrong extension, bad panel,
  `@0` denominator, `front`, missing arguments) exit 2; typed failures
  (`plan:attic`, 1:10 panel too large, missing input) exit 1 with a
  `scarpa sheet for <path>: …` / `scarpa schedule for <path>: …` stderr
  diagnostic and no output file.
- Measured latency and peak memory on this host (Python `subprocess` +
  `GetProcessMemoryInfo`, one warm-up discarded, 11 measured runs each;
  baseline = `build\scarpa-baseline.exe` built from merged main `d06223b`,
  both executables reading the same inputs — schema-3 copies of the
  wave-field and ordinary-house fixtures for the baseline and the candidate
  alike, the candidate migrating them explicitly to v4):

| Workload | baseline p50 ms | phase2 p50 ms | phase2 p95 ms | baseline peak WS MB | phase2 peak WS MB | phase2 peak private MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| wall report | 18.12 | 20.62 | 31.77 | 5.84 | 5.86 | 3.40 |
| wall render axonometric | 33.75 | 28.67 | 35.80 | 6.15 | 6.16 | 3.54 |
| wave report | 67.87 | 71.36 | 80.84 | 11.76 | 11.88 | 11.38 |
| wave render axonometric | 94.92 | 89.95 | 107.24 | 10.96 | 11.02 | 10.75 |
| ordinary-house report | 25.93 | 29.71 | 38.55 | 6.29 | 6.35 | 3.70 |
| ordinary-house render axonometric | 42.60 | 56.16 | 66.11 | 7.26 | 7.29 | 4.93 |
| ordinary-house render plan:ground | 105.66 | 132.04 | 158.76 | 8.36 | 8.40 | 6.30 |
| ordinary-house render section | 43.81 | 46.26 | 52.56 | 6.85 | 6.93 | 4.39 |
| ordinary-house schedule takeoff (txt, new) | n/a | 34.09 | 51.48 | n/a | 6.57 | 3.68 |
| ordinary-house schedule spaces (txt, new) | n/a | 36.62 | 48.44 | n/a | 6.50 | 3.69 |
| ordinary-house schedule openings (svg, new) | n/a | 37.76 | 47.24 | n/a | 6.53 | 3.68 |
| ordinary-house sheet A101 (svg, new) | n/a | 135.86 | 185.18 | n/a | 8.32 | 6.24 |

A second, paired interleaved run (17 alternating pairs per workload,
baseline/candidate order swapped every pair) separated host drift from any
change in the shared workloads: ordinary-house report +2.9 ms, render
axonometric +2.6 ms, render plan:ground −16.9 ms, render section +6.6 ms,
wall render axonometric −2.0 ms, wave render axonometric +8.7 ms. The
deltas alternate in sign and sit inside the run-to-run spread (p95 46–210
ms on a busy host); there is no systematic regression, and peak memory is
unchanged (within 0.1 MB on every shared workload). The candidate performs
the explicit schema-3 → v4 migration (an extra validation pass) when reading
legacy input, which is bounded by the same JSON/validation cost class.

### Phase 2 review-fix successor — 2026-12-28

One clean successor commit on `feature/scarpa-phase2-documentation` (not an
amend of `0379ce7`) folds in the independent review's HOLD findings and the
Staff Architect's two legibility defects. No new features and no schema
change; wall/wave digests unchanged (`6b222819a37c` / `7577213a4a30`), as are
layered `12c091dbb8d0` and high-rise `eb6bdb1c8aa1`; wall run/replay stays
byte-identical.

- **F1 sheet DERIVED undercount.** The embedded spaces schedule panel prints
  four numeric totals (declared-space count, with-area, without-area, total
  area); the panel now adds `derived += 4` instead of 3. A spaces-only sheet
  for the ordinary house reports `FACTS 0 / DERIVED 14 / ESTIMATES 0` (was 13
  for 14 printed values); an openings-only sheet is 28, a takeoff-only sheet
  77, the A102 sheet (spaces + takeoff + axonometric) 92, A101 stays 30.
- **F2 as-built honesty in the titleblock.** The Model value branches on
  `model_is_nominal` exactly like the register line: a nominal model says
  `nominal source, not a surveyed building`; an as-built representation says
  `includes as-built survey representation; surveyed facts not counted`
  (never "nominal source").
- **F3 titleblock horizontal fit.** New deterministic text-width estimate
  `scarpa.scene.text_width_em` (conservative per-code-point em table;
  non-ASCII counts as 1.0 em) and `scarpa.scene.wrap_em` (space wrap plus
  hard break of over-long tokens by code point). The sheet id at font 9.0,
  title lines at 3.0, every label value at 2.4 and material ids at 2.25 are
  wrapped inside the 120 mm titleblock column where the layout allows, and
  every line is width-checked fail-closed: a 120-character sheet id or a
  40-character CJK id fails typed `Unsupported` (`sheet titleblock fit`); a
  104-character unbroken title token or 122-character building id wraps
  inside the column. Panel captions, schedule table cells and wrapped table
  notes are width-checked the same way (`sheet panel caption fit`,
  `sheet table cell fit`).
- **A1 schedule SVG header collisions.** Standalone schedule SVG tables now
  measure column widths from the actual header and cell text (11.5 px bold
  header, 10.5 px cells, 12 px pad), span the 1064 px table width with slack
  in the last column, wrap header/footer text to the width, and widen the
  canvas deterministically when measured columns need more room (takeoff
  canvas 1165 px). Content beyond a 2600 px table budget fails typed
  (`schedule table width`) instead of overlapping. The three committed
  schedule SVGs were regenerated; takeoff row values are unchanged and only
  the opening-hosted walls' note wording changed.
- **A2 datum label legibility.** `place_annotation_label` in `render.blood`
  right-aligns a horizontal datum label just before the line's left end when
  it fits inside the clip rectangle (sheet panels: labels sit in the left
  panel margin, outside the section geometry); otherwise the label stays at
  the line start and, when its measured box overlaps the drawn geometry box,
  a panel-coloured knockout rectangle is emitted before the text (diagnostic
  `#FBFAF7`, sheet white). Labels that do not touch geometry (roof datum,
  plan grid labels) get no knockout. `ordinary-house-section-x6m.svg` and
  `ordinary-house-elevation.svg` were regenerated with two knockout rects
  each; the A101 sheet's section labels moved into the left margin (its
  plan "1/2/3" grid labels shifted 3.9 mm left of the line end); the plan
  render and wall/wave renders are unaffected by label placement. **The
  knockout placement recorded in this bullet was superseded by successor 2
  below: the knockout rects were removed and the standalone diagnostic now
  reserves a left datum gutter so labels never cover geometry.**
- **Cheap polish.** The ordinary-house building name is now phase-neutral
  ("Two-storey house with garden room (authored synthetic example, not a
  surveyed building)"), changing the design digest to **`13be9e55ca69`**
  (the five renders, schedule outputs and sheet carry the new name/digest).
  Takeoff gross elevation uses the face the declared openings are cut in
  when an element hosts openings (host-frame X extent × height), fixing the
  mixed-face pier case (0.8 × 3.0 m pier with a 0.4 × 1.3 m opening: gross
  2.4 m², opening 0.52 m², net 1.88 m² — not a 3.0 × 3.0 end face). A
  schedule-only sheet builds no Scene and works without evaluable geometry.
  `scarpa sheet` rejects a non-`.svg` output path (exit 2). The sheet CLI
  example title is "General arrangement: plan, section and door/window
  schedule"; docs note that schedule totals are computed from unrounded
  values, that a building with preserved Mesh geometry fails the takeoff
  typed (exit 1, no file), and that `host_level` is the host element's
  declared level.
- **Gate (successor head).** `blood pkg fetch` → `pkg: 2 verified dependencies`;
  `blood check --all-errors` → `ok: check`; `blood lint src tests` →
  `ok: 0 lint findings`; `blood build -o build/scarpa-phase2.exe` →
  `ok: built scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test
  --all-reaching --engine native --timeout 120` → **164 of 164 passed**
  (`listed=0 picked=164 executed=164 passed=164 failed=0 skipped=0 refused=0`):
  the 159 previous tests plus 5 new tests in `tests/phase2_tests.blood` (17
  in the Phase 2 suite) — sheet derived-count/representation honesty
  (F1/F2), titleblock wrapping and typed fit (F3), measured schedule SVG
  columns and table-width failure (A1), datum-label knockout and margin
  placement (A2), and the pier opening-face takeoff.
- **Committed artifacts changed in the successor.** `examples/ordinary-house.scarpa.json`
  (name only; digest `13be9e55ca69`); `docs/schedules/ordinary-house-*.{txt,svg}`
  (name, digest, takeoff note wording, measured SVG columns / wider takeoff
  canvas); `docs/renders/ordinary-house-{axonometric,top,plan-ground}.svg`
  (name and digest lines only); `docs/renders/ordinary-house-section-x6m.svg`
  and `...-elevation.svg` (name, digest, two knockout rects each);
  `docs/renders/ordinary-house-sheet-a101.svg` (title wording, name, digest,
  measured titleblock wrapping, section labels in the left margin, plan
  grid labels shifted left). Regeneration after the final rebuild reproduced
  every file byte-identically.
- **Refreshed measurements (successor head; same host; 11 runs after one
  warm-up; Python `subprocess` + `GetProcessMemoryInfo`; baseline =
  `build\scarpa-baseline.exe` from main `d06223b`; both executables read the
  same schema-3 fixture copies for shared workloads):**

| Workload | baseline p50 ms | phase2 p50 ms | phase2 p95 ms | baseline peak WS MB | phase2 peak WS MB | phase2 peak private MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| wall report | 18.23 | 18.11 | 20.95 | 5.84 | 5.88 | 3.40 |
| wall render axonometric | 29.04 | 25.14 | 32.21 | 6.16 | 6.21 | 3.54 |
| wave report | 59.32 | 59.07 | 66.69 | 11.80 | 11.85 | 11.39 |
| wave render axonometric | 77.25 | 77.33 | 91.76 | 10.96 | 11.03 | 10.74 |
| ordinary-house report | 26.06 | 25.53 | 33.34 | 6.29 | 6.36 | 3.70 |
| ordinary-house render axonometric | 42.43 | 45.78 | 52.15 | 7.26 | 7.32 | 4.92 |
| ordinary-house render plan:ground | 91.57 | 102.83 | 127.04 | 8.34 | 8.37 | 6.24 |
| ordinary-house render section | 26.54 | 27.22 | 30.32 | 6.85 | 6.93 | 4.39 |
| ordinary-house schedule takeoff (txt, new) | n/a | 20.96 | 22.41 | n/a | 6.54 | 3.68 |
| ordinary-house schedule spaces (txt, new) | n/a | 29.41 | 33.47 | n/a | 6.51 | 3.68 |
| ordinary-house schedule openings (svg, new) | n/a | 31.49 | 37.73 | n/a | 6.57 | 3.69 |
| ordinary-house sheet A101 (svg, new) | n/a | 95.80 | 100.53 | n/a | 8.33 | 6.25 |

Paired interleaved re-run (17 alternating pairs per shared workload):
ordinary-house report +0.6 ms, render axonometric −3.0 ms, render
plan:ground −0.9 ms, render section +1.3 ms, wall render axonometric −2.5 ms,
wave render axonometric −1.3 ms — all inside run-to-run noise; no systematic
regression. Peak working set is unchanged on shared workloads (within 0.08
MB); the schedule-only sheet skips Scene construction (95.8 ms p50 vs the
earlier 135.9 ms session, 8.33 MB peak working set).


### Phase 2 review-fix successor 2 — 2026-12-28 (datum labels clear of geometry, no masks)

One narrow successor commit on top of `c6464a5` (not an amend). The Staff
Architect's re-check HOLD found that the standalone diagnostic renders
`docs/renders/ordinary-house-section-x6m.svg` and
`docs/renders/ordinary-house-elevation.svg` still carried the
`#FBFAF7` knockout rectangles from the previous A2 fix, and those rectangles
masked evaluated geometry (the porch column bottom and the wall base). This
supersedes the knockout approach recorded above; the sheet A101, schedules,
plan/axonometric/top renders and wall/wave renders are unchanged.

- **Standalone diagnostic: left datum gutter, no masks.** `render_scene` now
  reserves a left gutter when the view carries horizontal level-datum
  annotations (`datum_label_gutter`): the fit rectangle starts at
  `FIT_X + gutter`, where `gutter` is the widest `LevelDatum` label measured
  with `scarpa.scene.text_width_em` at the 9.5 px annotation font plus a 4 px
  label gap and a 12 px plot-edge margin (ordinary house: 103.17 + 16 =
  119.17 px). The drawing therefore starts at x = 189.17 px and every datum
  label is right-aligned in the gutter, ending 4 px before its dashed line
  start (lines from x = 153.12 px). No knockout/mask rectangle is drawn:
  evaluated geometry is never erased, severed or covered. Views without level
  annotations (plans with grid labels, uncut axonometric/top views) keep
  gutter 0 and their exact previous fit.
- **Knockout removed everywhere.** `place_annotation_label` /
  `knockout_rect` are replaced by `annotation_label_position`; neither the
  diagnostic document nor the sheet panel path emits a mask rectangle. Sheet
  panels keep the same right-aligned margin placement and their output is
  byte-identical (A101 section labels still at x = 276.98 / 278.43 / 286.38 mm
  at this commit — the Phase 3 successor re-centres the sheet panels and moves
  those labels 9.00 mm left to 267.98 / 269.43 / 277.38 mm; see the Phase 3
  successor section below; no knockout rects).
- **Committed SVGs changed by this commit:** only
  `docs/renders/ordinary-house-section-x6m.svg` and
  `docs/renders/ordinary-house-elevation.svg` — regenerated with the gutter
  fit, labels at x = 45.95 / 51.46 / 81.67 px (y = 559.33 / 339.51 / 141.68 and
  448.81 / 348.47 / 258.17 px), datum lines from x = 153.12 px, the two former
  knockout rectangles removed, geometry drawn at the gutter-reduced scale
  (73.27 px/m section, 33.44 px/m elevation; the same polygons at the
  gutter-reduced width-limited fit). `ordinary-house-{axonometric,top,plan-ground}.svg`,
  `ordinary-house-sheet-a101.svg`, all `docs/schedules/*`, both examples'
  JSON, and the wall/wave-field SVGs are byte-identical to `c6464a5`.
- **Tests.** The Phase 2 datum-label test now asserts: standalone section and
  elevation datum labels end left of the minimum polygon x (clear of drawn
  geometry), no solid `#FBFAF7` rect precedes a label, plan grid labels keep
  gutter 0 (polygon min x 70.0), and the A101 sheet keeps its margin label
  positions with no `#FFFFFF` knockout rect. 164 tests total (unchanged
  count; the existing test was rewritten, no test removed).
- **Gate (successor 2 head).** `blood pkg fetch` → `pkg: 2 verified
  dependencies`; `blood check --all-errors` → `ok: check`; `blood lint src
  tests` → `ok: 0 lint findings`; `blood build -o build/scarpa-phase2.exe` →
  `ok: built scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test
  --all-reaching --engine native --timeout 120` → **164 of 164 passed**;
  committed artifacts regenerated byte-identically; wall/wave digests
  unchanged (`6b222819a37c` / `7577213a4a30`), layered `12c091dbb8d0` and
  highrise `eb6bdb1c8aa1` unchanged; wall run→replay byte-identical.


### Phase 2 review-fix successor 3 — 2026-12-28 (bounded datum-label gutter, guarded fit scale)

One narrow successor commit on top of `790c09c` (not an amend), fixing the
reviewer's Medium finding that the unbounded datum-label gutter made the fit
width negative for valid buildings with a long declared level name (76 `M`
characters gave an exit-0 SVG with mirrored geometry, an off-canvas 5e12 m
scale bar and reversed datum lines; 74–75 `M` squeezed the drawing to an
11 px / 2.5 px sliver).

- **Bounded gutter with typed failure.** `datum_label_gutter` now refuses a
  label whose gutter would leave less than `MIN_DATUM_FIT_WIDTH = 360` px of
  the 720 px fit width: it fails typed `Unsupported` (feature `datum label
  gutter width`) with the measured label width, the needed gutter and the
  360 px minimum in the detail. `scarpa render` exits 1, prints
  `scarpa render for <path>: unsupported datum label gutter width: …` and
  writes no output file. `Level` names stay free text with no length bound;
  only the diagnostic fit is bounded. Inside the budget the gutter grows with
  the label and the drawing keeps the full remaining fit width (30 uppercase
  `M` + ` +0.000 m` = 308.18 px label -> 324.18 px gutter -> 395.82 px fit
  width; geometry starts at x = 394.18 px;
  a 34-character name still fits at a 360.86 px drawing width).
- **Positive-scale guard.** After the fit scale is computed, `render_scene`
  fails typed `Unsupported` (feature `non-positive view fit scale`) if the
  scale is not positive and finite, so a negative or degenerate fit can never
  emit mirrored geometry or a negative-pixel scale bar even if the gutter
  bound ever changed. Deterministic; no file is written.
- **Committed artifacts unchanged.** The ordinary-house gutter (119.17 px) is
  inside the 360 px cap, so regeneration reproduces every committed artifact
  byte-for-byte: the two regenerated standalone SVGs at `790c09c`
  (`ordinary-house-section-x6m.svg`: geometry 189.17..790.00 px, labels
  45.95 / 51.46 / 81.67 px, scale 2 m = 146.5 px; `ordinary-house-elevation.svg`:
  scale 5 m = 167.2 px) stay exactly as the Staff Architect accepted them;
  sheet A101, plan/top/axonometric renders, schedules, examples JSON and
  wall/wave-field SVGs are byte-identical. No committed SVG changed in this
  commit.
- **Tests.** One new test in `tests/phase2_tests.blood` ("datum label gutter
  is bounded: over-wide level labels fail typed and the fit scale stays
  positive"): 35, 74, 75, 76, 120 and 150 `M` level names fail typed for
  section and elevation through the library; the CLI render of the 76 `M`
  fixture exits with failure, prints the diagnostic and writes no file; the
  30 `M` case renders inside the cap with geometry 394.18..790.00 px (a
  395.82 px drawing, not a sliver), every datum label ending left of the
  geometry, a positive on-canvas scale cue (`2 m along +Y (96.5 px)`) and no
  knockout; positive controls confirm the committed section/elevation scale
  cues (146.5 px / 167.2 px) and geometry start (189.17 px); the existing
  datum-label test gained positive controls proving `svg_has_label_knockout`
  detects a real `#FBFAF7` / `#FFFFFF` knockout pattern (and ignores a
  stroked panel-cell rect). **165 of 165 native tests pass.**
- **Gate (successor 3 head).** `blood pkg fetch` -> `pkg: 2 verified
  dependencies`; `blood check --all-errors` -> `ok: check`; `blood lint src
  tests` -> `ok: 0 lint findings`; `blood build -o build/scarpa-phase2.exe`
  -> `ok: built scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test
  --all-reaching --engine native --timeout 120` -> **165/165 passed**;
  committed artifacts regenerate byte-identically; wall/wave design digests
  unchanged (`6b222819a37c` / `7577213a4a30`), layered `12c091dbb8d0` and
  highrise `eb6bdb1c8aa1` unchanged; wall run/replay byte-identical.

## Phase 3 — four principal elevations, documented-reconstruction provenance (schema v5), GP-01b HAPCo fixture

- **Four principal elevations.** `elevation` (bare, direction −Y, byte-frozen)
  and `elevation:+y`, `elevation:+x`, `elevation:-x` (the side seen = the view
  direction; right = up × direction; `elevation:-y` is the same core view as
  bare `elevation`). Captions name the look direction and the side; no
  interpreted site north exists so compass words appear only inside `(… side
  when +Y is north)`. Non-cardinal/mirrored/cut-plane definitions fail typed
  `Unsupported` (feature `elevation view`); malformed CLI directions exit 2.
  Three new ordinary-house renders (`-elevation-plus-y.svg`, `-plus-x.svg`,
  `-minus-x.svg`); the −Y render and every other pre-existing artifact are
  byte-unchanged.
- **Published-fact provenance (schema v5).**
  `Representation.DocumentedReconstruction { source }` and the optional
  `Building.source_facts` ledger (`PublishedFact | Estimate`, each cited);
  explicit `migrate_v4_to_v5` (v1/v2/v3/v4 chain through v5); validation
  refuses a reconstruction without a published fact and a nominal model that
  declares facts. Registers: nominal/as-built wording unchanged; a documented
  reconstruction prints `FACTS k / DERIVED m / ESTIMATES e; reconstruction
  from published dimensions — not a survey; not the real building`
  (`k`/`e` = declared ledger counts, `m` = printed numeric model-derived
  values). Digests unchanged: wall `6b222819a37c`, wave `7577213a4a30`,
  layered `12c091dbb8d0`, highrise `eb6bdb1c8aa1`, ordinary house
  `13be9e55ca69`. `examples/ordinary-house.scarpa.json`,
  `examples/wave-field-roof.scarpa.json`, the ordinary-house schedules and
  the A101 sheet changed only their `schema_version` / `schema v4 → v5` line.
- **GP-01b HAPCo House, 644 Lanai Avenue (HABS HI-547)** — documented reconstruction
  from HABS HI-547 sheet 2 of 3 (15 published facts, 7 labelled estimates;
  design `5edc9313d1a6` after the 2026-12-28 source-fact corrections; the
  superseded Phase 3 digest was `89db5298cc1c`): generated by
  `scarpa example hapco-house-26-4`, committed at
  `examples/hapco-house-26-4.scarpa.json` with renders (plan,
  two sections, four elevations), schedules (text + SVG) and sheets A101 /
  A201 under `docs/renders/` and `docs/schedules/`. Register, checks,
  the HABS-internal source conflict register and the
  A1–A7 checklist: [docs/fixtures/hapco-house-26-4.md](docs/fixtures/hapco-house-26-4.md).
  A7 sign-off is pending and the re-pinned digest awaits re-sign-off; rooms
  remain Unchecked (neither source publishes room dimensions).
- **Gate (Phase 3 head).** `blood pkg fetch` → `pkg: 2 verified dependencies`;
  `blood check --all-errors` → `ok: check`; `blood lint src tests` → `ok: 0
  lint findings`; `blood build -o build\scarpa-phase3.exe` → `ok: built
  scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching
  --engine native --timeout 120` → **177 of 177 passed** (165 at main
  `903558e`; 12 added). Timings vs main (p50): render elevation 61.0 →
  46.9 ms, render plan 93.1 → 94.0 ms, takeoff schedule 62.0 → 61.9 ms, A101
  sheet 92.6 → 93.2 ms; sampled peak working set ≤ 6.6–8.5 MB on both. Full
  table: [docs/phase3-p1-exit.md](docs/phase3-p1-exit.md).

## Phase 4: GP-02 school and GP-03 office P1 archetypes (authored nominal fixtures)

- **GP-02 authored UK primary school archetype** — `scarpa example school-archetype`,
  committed at `examples/school-archetype.scarpa.json` (391 KB, schema v5,
  design `4f44c95cbe1a`): 210 pupil places (Reception + Years 1–6, 30 each),
  single storey, 89.6 x 15.0 m outer, 31 declared spaces (30 rooms + a 2.2 m
  clear corridor), 1 232.370 m2 declared floor area, GIA 1 281.600 m2 (closes
  exactly with the declared spaces plus the 49.23 m2 of internal partitions),
  31 doors and 26 windows (221.190 m2), 4 external walls, 30 partitions, floor
  and roof slabs, levels ground/roof, setting-out grid x A–L, y 1–4. Every
  geometry source is Nominal (no provenance ledger), so every output prints
  `FACTS 0 / DERIVED n / ESTIMATES 0; derived from the declared nominal model
  — not a survey and not the real building`. Page-verified BB103 checks are
  asserted in `tests/phase4_tests.blood`: net area 923.080 m2 inside Annex A
  All-primary min 849 / max 926 m2, GIA inside min gross 1211 / max gross
  1345 m2, kitchen 46.800 = 30 + 0.08 x 210, EYFS 2.3 m2/place (69.000 for
  30), infant 62 / junior 55 m2, hall 164 >= 140, LRC 29.640 >= 19.5, small
  groups 9.165 >= 9, accessible WC 11.427 >= 9, stores 51.519 >= 51.5,
  circulation 21.21 % >= 20 % (single-storey primary), plant 1.55 % in
  1.5–3.5 %. Committed outputs: 7 renders, 6 schedules (text + SVG) and 3 A2
  sheets (A101 plan/section/elevation/space schedule; A201 four elevations;
  A301 openings + takeoff). Programme brief, norms table and A1–A7:
  [docs/fixtures/school-archetype.md](docs/fixtures/school-archetype.md).
- **GP-03 authored UK mid-rise office archetype** — `scarpa example office-archetype`,
  committed at `examples/office-archetype.scarpa.json` (1.36 MB, schema v6,
  design `5fe6c2ea5e38` — the Phase 8b N1 re-pin; it was `d9cc30dad950`): 7
  storeys (ground + L1–L6) on a 38 x 38 m plate,
  floor-to-floor 3.6 m, levels to roof +25.200 m, regular 9.5 m column grid
  (A–E x 1–5, 4 bays each way, 8 interior columns per storey = 56), a
  20 x 12 m core (2 stairwells, 3 lift wells, plant/riser, IT/comms, three
  WCs, cleaner store, T-shaped core circulation), three meeting rooms per
  storey, 17 declared spaces per storey (119 total, 9 510.323 m2). RICS
  GIA 9 791.320 m2 (1 398.760 per storey = declared 1 358.6175 + internal
  walls 40.1425), declared NIA 8 671.7225 m2, NIA : GIA 88.57 % (above the
  BCO 2019 low-rise band 80–85 %, reported as information), core 17.16 % of
  GIA, core circulation 5.45 % GIA, column footprint 0.143 %, FAR 5.0575 on
  the declared 44 x 44 m site. 106 doors and 15 windows (1500.600 m2; the
  ribbon bands sit on the X-parallel facades because an opening on a
  transformed host frame is typed Unsupported). Committed outputs: 9 renders
  (ground/L1/L6 plans, two sections, four elevations), 6 schedules with
  per-level totals, 2 A2 sheets (A101 general arrangement at 1:250; A201 four
  elevations). Programme brief, area table, BCO/RICS norms and A1–A7:
  [docs/fixtures/office-archetype.md](docs/fixtures/office-archetype.md).
- **Provenance guard** — `validate_source_facts` in `src/model.blood` refuses a
  `PublishedFact` whose `source` begins with `ESTIMATE:` (typed `InvalidModel`
  naming the entry: "is declared PublishedFact but its source begins with
  ESTIMATE:; a published fact needs a citation, not an estimate rule"). The
  guard is exact: an `Estimate` entry with an `ESTIMATE:` source still
  validates, and a citation that only mentions "estimate" later in the string
  is accepted. Tested with positive and negative controls; no committed digest
  changes.
- **GP-01b source-fact corrections** — separate commit; digest
  `89db5298cc1c` -> `5edc9313d1a6`; all 16 HAPCo artifact files (example JSON, 7 renders, 6 schedules, sheets A101/A201) regenerated plus the fixture doc; see
  [docs/phase3-p1-exit.md](docs/phase3-p1-exit.md) §7.
- **No schema change** (still v5). Legacy digests unchanged (wall
  `6b222819a37c`, wave-field `7577213a4a30`, layered `12c091dbb8d0`, highrise
  `eb6bdb1c8aa1`, ordinary-house `13be9e55ca69`); ordinary-house, wave-field,
  wall and insulated-wall committed outputs byte-identical.
- **Gate (Phase 4 head).** `blood pkg fetch` -> `pkg: 2 verified dependencies`;
  `blood check --all-errors` -> `ok: check`; `blood lint src tests` -> `ok: 0
  lint findings`; `blood build -o build\scarpa-phase4.exe` -> `ok: built
  scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching
  --engine native --timeout 120` -> **186 of 186 passed** at the successor
  head (185 in commit `fd28f3b`, 178 at main `d30c9e4`; the successor commit
  adds 1 test in `tests/phase4_tests.blood`). Timings on the same host
  (Windows 11, Ryzen 7 8845HS, 15.31 GiB RAM; 1 warm-up + 7 runs, wall clock
  via `Stopwatch`, peak working set sampled at ~1 ms): ordinary-house
  workloads branch vs main `d30c9e4` — render elevation p50 24.7–28.3 vs
  25.8 ms, render plan:ground:1200 63.9–64.0 vs 62.1 ms, takeoff schedule
  25.5/24.2 vs 24.6 ms, A101 sheet 66.6/63.5 vs 62.4 ms, sampled peak WS
  <= 6.6–8.4 MB both (all differences within run-to-run noise of tens of ms).
  GP-03 office (no main counterpart): render elevation p50 62.0 ms, plan:l1
  63.1 ms, section:y:19000:-y 70.7 ms, takeoff schedule 61.6 ms, A101 sheet
  89.5 ms, `example office-archetype` 272.1 ms; peak WS <= 8.2–14.7 MB. GP-02
  school: render plan:ground:1200 61.2 ms, A101 sheet 77.0 ms,
  `example school-archetype` 133.4 ms; peak WS <= 6.8–9.4 MB. Full table:
  [docs/phase4-p1-fixtures.md](docs/phase4-p1-fixtures.md).
- **Successor commit (Staff Architect HOLD): sheet-panel datum labels.** On the
  wide archetypes the centred panel left no left margin, so the horizontal
  level datum labels fell back to the datum line start and covered drawn
  geometry (school A101 section label x 253.69..280.84 over 17 polygons,
  elevation x 19.93..47.08 over 18; school A201 panels 0/3; office A101
  section/elevation and all four A201 panels). `panel_datum_gutter`
  (`src/render.blood`) now measures the label boxes a panel would draw against
  the bounding boxes of the polygons it draws and, only when a horizontal
  level label box intersects a polygon box, reserves a left gutter: the
  geometry shifts right by the least amount that keeps every horizontal level
  label clear (right-aligned before the datum line start when it fits, else
  flush at the left clip edge, 0.01 mm rounding slack; typed `Unsupported`
  `sheet view scale` when no gutter fits). Zero shift when the centred
  placement is already clear, so HAPCo A101/A201, ordinary-house A101, the
  school A301 sheet and every diagnostic and schedule are byte-identical. Only
  the four affected sheets were regenerated (school A101/A201, office
  A101/A201); captions and scales unchanged. New test: "sheet panel datum
  labels never overlap drawn geometry (successor fix for the Phase 4 HOLD)"
  with old-box and intruding-polygon positive controls. Docs corrected in the
  same commit (reviewer D1–D7 + notes): kitchen window, openings inventory,
  WFR claims removed, office workspace count, BCO core wording, daylight face,
  core-partition count, office JSON size 1.36 MB, HAPCo artifact count,
  uniform Annex A asterisk rule, per-fixture timing tables (D7 p95/p99 to
  follow). See [docs/phase4-p1-fixtures.md](docs/phase4-p1-fixtures.md) §8.

For reproducibility without network access to dependencies, use the pinned Git test dependencies in `package.lock` and the toolchain versions above. These results are local native evidence, not a claim of external CI, certification, or general engineering-solver coverage.

## Phase 5 — documentation completion: annotation and drawing-convention layer

Branch `feature/scarpa-phase5-annotations`, from merged `main`
`1f5ba4eb3737ce21ab0c24dfbeb7ee3ebeb57d32`. Schema stays **v5**; every digest
is unchanged. Full detail: [docs/phase5-annotations.md](docs/phase5-annotations.md);
D7 pack timings: [docs/performance.md](docs/performance.md).

- **Declared annotation layer** (`src/annotations.blood`): `Building.dimensions`
  (`DimensionSpec` anchored to `EntityFace`, `Grid`, `LevelDatum` or `Port`),
  `Building.view_markers` (`MarkerView.Elevation | Section | PlanCut` naming
  real core view ids) and `Building.door_swings` (`DoorSwingSpec` per `Door`
  opening), plus `Level.kind` (`RoofTopOfStructure` → `Roof (TOS)`) and
  `Assembly.environment` (`Exterior` / `Interior`). All optional, omitted from
  JSON when absent, and excluded from the design fingerprint
  (`fingerprint_levels` / `fingerprint_store`; the new `Building` lists are not
  fingerprint fields), so declarations never change a design hash. Validation
  fails closed: `UnknownId` for absent IDs and typed `Unsupported` for oblique
  or mismatched dimension anchors, oblique section markers and swing graphics
  on rotated/profile hosts.
- **Scene** (`src/scene.blood`): `AnnotationKind` gains `GridBubble`,
  `DoorSwing`, `WindowReveal`, `SpaceTag`, `ViewMarker`, `Dimension`;
  `SceneAnnotation` gains secondary points, radius, detail, `value_um`,
  interior spans and `arc_turn`; `Scene` gains `entity_bounds`, `swings`,
  `reveals`, `space_tags`, `dimensions` (values computed from evaluated
  geometry), `markers` and `entity_stacks`. `view_annotations` emits the kinds
  per view; `BeyondCut` is a real role for section geometry wholly on the kept
  side (colour faded 55 % toward white, `fade_colour`); layered profile
  extrusions whose constant stack tiles the extrusion length show evaluated
  layer bands (`CutPoche`) on cut faces; caption/legend clauses are conditional.
- **Renderer** (`src/render.blood`): one shared `annotation_emit` for the
  diagnostic and sheet panels draws grid bubbles, dimensions with ticks and
  value text, section/elevation markers with arrows and two-line labels, door
  swings (leaf + quarter-arc path) and window reveal lines, and space tags with
  a three-level fit (full label / space id / anchor dot, never dropped). Labels
  never overprint each other: fixed labels (level datums, grid bubbles, tag
  texts, plus the diagnostic's static `axes` label) are placed first and
  recorded as boxed obstacles, then every movable label (dimension value,
  view-marker label) takes the first candidate of a deterministic list that is
  inside the clip, off the projected geometry rectangle and clear of every
  placed label; when no candidate is clear the label has no clear position and
  the render fails typed `Unsupported` `annotation label fit`, naming the
  label(s) and their declaration ids (no drawing is written, nothing is ever
  drawn over geometry or over another label). `annotation_overhang` measures the
  margin from the layout the emitter actually produces (chosen label positions
  included) and reserves it in the diagnostic fit; panels fail typed when
  annotations or panels do not fit; `edge_stroke_for` applies the lineweight
  hierarchy (cut faces 1.2/0.34, surface outlines 0.9/0.24, BeyondCut hairlines
  0.5/0.14) in cut views only.
- **Sheets** (`src/sheet.blood`): `SheetSpec.page: SheetPage = .A2` (A3 420×297,
  A2 594×420, A1 841×594, A0 1189×841 landscape); the layout is derived from
  the selected page; the `<title>` metadata names the page, so an explicitly
  selected A2 sheet still differs from its Phase 4 bytes in that title line (and
  the Phase 5 annotations, and `Roof (TOS)` labels, in its panels). PDF export
  and hatch patterns are not implemented in Phase 4; Phase 9 adds both (vector
  PDF export P9-05 in `src/pdf.blood`, hatch P9-04 — see the Phase 9 section
  below).
- **Fixtures**: `examples/{ordinary-house,hapco-house-26-4,school-archetype,office-archetype}.scarpa.json`
  carry the new declarations; `docs/renders/*` were regenerated. Changed:
  ordinary-house plan/section/four elevations/A101 sheet; HAPCo plan/two
  sections/four elevations/A101+A201; school plan/two sections/four
  elevations/A101+A201 (A301 changed only in the `<title>` page tag and the
  titleblock datum list `Roof (TOS)`); office 3 plans/two sections/four
  elevations/A101+A201. Label positions moved in the successor commit so that
  no annotation label overprints another (Z dimension values below the lower
  tick, plan dimension values beside the line's left end, elevation marker
  labels beside the arrow or inside the bubble column).
  **Unchanged**: `ordinary-house-axonometric.svg`, `ordinary-house-top.svg`,
  every `wall-*.svg`, every `wave-field-*.svg`, all 18 schedule files. The
  changes are declared annotations (markers, bubbles, tags, dimensions, door
  swings, window reveals, BeyondCut fade/lineweights, `Roof (TOS)` labels)
  plus annotation-margin rejoins in the plan/section fits.
- **Gates (this branch, final head):** `blood pkg fetch` → `pkg: 2 verified
  dependencies`; `blood check --all-errors` → `ok: check`; `blood lint src tests`
  → `ok: 0 lint findings`; `blood build -o build\scarpa-phase5.exe` → `ok:
  built scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching
  --engine native --timeout 120` → **197 of 197 passed** (186 pre-existing + 11
  Phase 5 tests in `tests/phase5_tests.blood`; the Phase 2/4 label-position
  assertions were re-pinned to the new annotation geometry and the sheet
  `<title>` assertion to the `, A2` page tag, properties intact). The scanner
  in `tests/phase5_tests.blood` asserts zero label/polygon **and zero
  label/label** overlaps across the 37 annotation-bearing committed SVGs, with
  positive controls for both.
- **D7 performance** (`docs/performance.md`): p50/p95/p99 + peak working set
  for wall, ordinary house, HAPCo, school and office (load/report, render
  elevation, render plan, takeoff schedule, sheet) on this host, 21 timed runs
  after one warm-up, branch vs `main` `1f5ba4e` with the same harness
  (`scripts/performance.ps1`); all runs exited 0. Takeoff/report unchanged;
  school/office plan, elevation and sheet rise by ~12–20 ms p50 (annotation
  drawing); peak WS 2.5–4.4 MB on both sides. Single-host recording, not a
  benchmark claim.

## Phase 6 — types, instances and parametric families (schema v6)

Full detail: [docs/phase6-families.md](docs/phase6-families.md) (contract,
override policy, honest limits, typed refusals), the re-expression fixture
record [docs/fixtures/office-archetype-families.md](docs/fixtures/office-archetype-families.md),
and the D7 timing section in [docs/performance.md](docs/performance.md)
§ "Phase 6 — families edit → recompute → render timing and scale sweep".
Schema is **v6**; every pre-v6 design digest is unchanged.

- **Types** (`src/families.blood`): `ElementType` is one of five typed named
  parameter records — `Wall { value: WallType }`, `Column { value: ColumnType }`,
  `Slab { value: SlabType }`, `Opening { value: OpeningType }`,
  `Room { value: RoomType }`. Wall: boundary kind (`Wall`/`Partition`), run
  length, thickness, height, ordered constant material stack (must sum to the
  thickness), datum (`LevelBase`/`LevelTop`), optional environment. Column:
  square section, height, stack, datum, environment. Slab: `Slab`/`Roof` kind,
  thickness, plan width × depth, stack, datum, environment. Opening: `Door`/
  `Window` kind, width, height, sill, infill stack. Room: footprint width ×
  depth, declared room envelope height (type-schedule volume only),
  default name, optional authored local polygon. **No formulas, no
  expressions, no constraints, no nested families.** Values are finite integer
  micrometres range-checked (`InvalidModel` non-positive/invalid;
  `Unsupported` "type dimensions outside bounded micrometres" past 1e15;
  `UnknownId { kind: "material" }` for an unknown material; `InvalidModel`
  when a stack does not sum to the thickness or a room polygon's bounds do not
  match its width × depth).
- **Instances**: `FamilyInstance { id, type_id, level_id, frame { origin_um,
  yaw_millidegrees }, host_id, overrides }`. The instance id is the resolved
  element's entity id. The override set is fixed per kind (`InstanceOverrides`,
  every field nullable, absent = inherit the type value): wall
  `length_um|height_um`; column `height_um`; slab `width_um|depth_um`;
  opening `width_um|height_um|sill_um`; room `width_um|depth_um|height_um|
  name|boundary_ids` (room requires `boundary_ids`; boundaries are never
  inferred). A populated override the kind does not accept fails typed
  `Unsupported { feature: "instance override" }`; an unsupported combination
  is never ignored.
- **Resolution** (`scarpa.families.resolve`): strips every entity carrying
  `Entity.family_instance_id` and rebuilds all derived entries from the
  declarations in instance order — geometry `Component`, constant
  `MaterialStack`, `FixedEnvelope` `Assembly` (with the type's environment),
  `Opening` records with cut nodes appended to the earlier-declared host wall
  instance and infill pane geometry, `level_refs`, and a declared `Space` for
  rooms. Quarter-turn yaws are baked into exact integer world rectangles with
  the identity local frame; other yaws keep the local template under a
  placement frame. `Building.validate` runs `scarpa.families.validate_families`,
  which recomputes the derived tables and fails typed `InvalidModel` when they
  are stale (a type or instance edited without re-resolving). `Building.from_json`
  resolves after decoding and refuses declared JSON carrying a
  `family_instance_id` marker; `Building.to_json` writes the declared
  projection (authored entities + `types` + `instances`, no derived entries).
  Instance-derived elements are evaluated by every existing path exactly like
  authored ones (element reports, quantities, spaces, openings/takeoff/spaces
  schedules, Scene annotations, renderer, sheets).
- **Edits, queries and CLI**: `scarpa.families.set_type_parameter(building,
  type_id, parameter, value_um)` edits one numeric type parameter
  (`length|width|depth|height|sill`, fixed per kind; thickness is not editable
  because the stack sums to it) and re-resolves every instance — the SDK
  command `edit-type` v1 (`preview`/`commit`, `ChangeDetail.EditType {
  type_id, parameter, before_value_um, after_value_um, affected_instances }`)
  and the CLI `scarpa edit-type BUILDING.json TYPE_ID PARAMETER VALUE_UM
  SAVED.json`. `edit-assembly` refuses an instance-derived target typed
  `Unsupported { feature: "edit on an instance-derived element" }`. New read
  queries: SDK `TypeSchedule` / `InstancesByType { type_id }` (unknown type id
  → `UnknownId { kind: "type" }`); core `scarpa.families.type_schedule`
  (type → instances → closed-form total area/volume with a stated per-kind
  basis) and `instances_by_type` / `instance_list`; CLI schedule kinds `types`
  and `instances` (text and SVG) and sheet panels `schedule:types` /
  `schedule:instances`.
- **Schema v6 migration**: `CURRENT_SCHEMA_VERSION = 6`; `Building` gains
  optional `types` and `instances` (omitted from JSON when empty).
  `migrate_v5_to_v6` is explicit and adds nothing; `migrate_v4_to_v5` returns
  schema 5; the chain is v1 → current and v2/v3/v4/v5 → … → v6. Every pre-v6
  digest is unchanged: `insulated-wall 6b222819a37c`,
  `wave-field 7577213a4a30`, `layered-wall 12c091dbb8d0`,
  `highrise eb6bdb1c8aa1`, `ordinary-house 13be9e55ca69`,
  `HAPCo 5edc9313d1a6`, `school 4f44c95cbe1a`, `office 5fe6c2ea5e38` (the
  office value is the Phase 8b N1 re-pin; it was `d9cc30dad950` — Phase 6
  itself changed no digest).
- **GP-03 families re-expression**: `scarpa example office-archetype-families`
  emits `examples/office-archetype-families.scarpa.json` — 39 types, 479
  instances (56 `interior-column` = 8 × 7, 21 `meeting-room` = 3 × 7, 15
  `ribbon-window` with 2 ground `width_um` overrides to 12 m, 106 doors across
  5 door types, 14 wall/partition types, 3 slab types, 14 room types), digest
  `a968fd79f198`, as a new **parallel fixture**: at Phase 6 the authored office
  fixture, its digest and its committed artifacts were untouched (both
  fixtures were re-pinned together by the Phase 8b N1 datum correction). Its
  spaces/openings/takeoff schedules are **struct-equal** to the authored
  office schedules (row for row, field for field): 119 declared spaces,
  121 openings, 9 510.3225 m² declared floor area, GIA 9 791.320 m²,
  NIA 8 671.7225 m², NIA:GIA 88.57 %; every one of the 360 element reports is
  equal to the authored element's report. Its committed artifacts:
  `docs/renders/office-archetype-families-{plan-ground,plan-l1,plan-l6,
  section-y19m,section-x13m5,elevation-minus-y,elevation-plus-y,
  elevation-plus-x,elevation-minus-x,sheet-a101,sheet-a201}.svg` and
  `docs/schedules/office-archetype-families-{spaces,openings,takeoff,types,instances}.{txt,svg}`
  (the text schedules from the `Columns:` line onward are byte-identical to
  the committed authored office rows; only the building header and design
  digest differ).
- **What changed in existing committed artifacts**: exactly the schema leaf —
  the five regenerated examples (`"schema_version": 5` → `6`), the 24
  committed schedules and 8 sheets (`Model: schema v5` → `v6` in their model
  line; digests unchanged), and the CLI example usage string in
  `tests/core-v2-fixtures/cli_fixture_tests.blood`. Every committed diagnostic
  render (wall, wave-field, ordinary house plans/sections/elevations, school,
  office, HAPCo) is **byte-identical**.
- **Gates (this branch, final head):** `blood pkg fetch` → `pkg: 2 verified
  dependencies`; `blood check --all-errors` → `ok: check`; `blood lint src
  tests` → `ok: 0 lint findings`; `blood build -o build\scarpa-phase6.exe` →
  `ok: built scarpa.cli.main`; `BLOOD_NO_VERDICT_CACHE=1 blood test
  --all-reaching --engine native --timeout 300` → **208 of 208 passed** (197
  pre-existing + 11 Phase 6 tests in `tests/phase6_tests.blood`; existing tests
  were not weakened — only schema-version assertions moved 5 → 6, the
  migration-chain tests gained the v5→v6 step, the schedule model-line
  assertion reads schema v6 and the CLI example usage message gained the new
  example name). Wall run → replay byte-identical. `scripts/performance.ps1`
  and `scripts/performance-families.ps1` record the D7 evidence in
  `docs/performance.md` (one host, not a benchmark claim).
- **Review-fix successor (two defects fixed):**
  - *F1 — opening instances on rotated hosts:* an opening instance's cut is
    derived across the host thickness with `u` along the host length in world
    X, exact only for identity (yaw 0) or half-turn (yaw 180°) wall
    placements. Quarter-turn (90°/270°) and oblique host placements are now
    refused typed `Unsupported { feature: "opening on rotated host" }`
    naming the opening, the host and the normalized yaw (previously a
    quarter-turn host was baked to identity and the cut silently sliced
    across the wall's length with a wrong takeoff gross). A rotated wall
    without an opening is unchanged and reports its own gross face; half-turn
    hosts stay exact (gross = length × height, removed volume = width ×
    thickness × height).
  - *F2 — sheet `schedule:instances` panel register count:* the panel prints
    two numeric cells per row (area, volume) plus one total, so its DERIVED
    count is 2N+1; it previously added 3N+1. Fixed; the `schedule:types`
    panel control stays 3N+2 and the standalone instances schedule keeps
    6N+1.
  - New tests: opening-instance frame honesty (identity/half-turn exact,
    quarter-turn/oblique refused, quarter-turn wall without opening correct,
    same refusal via the JSON load path), and the sheet family-panel register
    counts. No digest or committed artifact changed.
- **Honest limits added in Phase 6:** no formulas/expressions, no constraints,
  no nested families, no expression-driven parameters; thickness not editable
  (stack sums to it); opening instances host only on earlier wall-family
  instances placed at yaw 0 or 180° (quarter-turn and oblique hosts refused
  typed); room footprints are identity/quarter-turn only;
  instance-derived elements are edited through their type, never directly.

## Phase 7 — assemblies and materials depth (schema v6, additive)

Full detail: [docs/phase7-assemblies.md](docs/phase7-assemblies.md) (schema
additions, mass rules, the materials schedule, the coupled build-up contract
and edit surface, typed refusals, honest limits), the fixture record
[docs/fixtures/office-archetype-families-materials.md](docs/fixtures/office-archetype-families-materials.md)
and the D7 timing section in [docs/performance.md](docs/performance.md)
§ "Phase 7 — layer edits and material takeoff". Schema stays **v6**: every
addition is an optional omitted-when-absent field; every pre-Phase-7 digest
and committed artifact is byte-identical.

- **Declared material density and classification** (`src/fields.blood`,
  `src/model.blood`): `Material.density_kg_m3: Option<f64>` (finite and
  1..30000 kg/m³, else typed `InvalidModel`; absent = not declared, never
  guessed) and free-text `Material.classification: Option<str>` (never
  validated, never a compliance claim). `MaterialProperty.Density` gives a
  `PropertyMetadata` row with units `kg/m3` (mirrors Conductivity). A
  distributed density field is refused typed `Unsupported { feature:
  "distributed material property" }`.
- **Mass** (`src/quantities.blood`): `ElementReport.mass_kg: Option<f64>` =
  `net_volume × Σ(layer thickness / stack thickness × declared density)` over
  a uniform constant stack whose every layer's material declares a density;
  otherwise `None`. The default `report` prints a mass line only when `Some`;
  the `takeoff` schedule is byte-identical (no new column).
- **Materials schedule** (`src/schedules.blood`, `src/sheet.blood`): new
  kind `materials` (text + SVG, sheet panel `schedule:materials`) — per
  declared material in declaration order `material_id | conductivity_w_mk |
  density_kg_m3 | total_volume_m3 | mass_kg | cost | embodied_carbon_kg_co2e`,
  totals line, `not claimed` for missing declared values (never 0, never
  silently summed). Total volume = Σ element net volumes of uniform constant
  stacks + opening infill pane volumes (rooms excluded) and equals Σ rows.
- **Coupled layer edits** (`src/assemblies.blood`):
  `scarpa.assemblies.set_layer_thickness` / `set_layer_material` (pure,
  returns a validated `Building`). Type target (wall/column/slab type):
  layer thickness → type thickness := Σ layers → every instance re-resolves
  (depth, hosted opening cuts, takeoff, type rows, materials schedule,
  renders, sheets); material swap changes U-value, mass, cost/carbon and
  poche. Element target (authored `EnvelopeCoupled` Boundary, datum NegativeY,
  growth Inward, identity local frame, uniform stack, declared through-depth
  prism opening cuts): outer prism and every declared opening cut move by the
  stack delta on the inward side (datum face fixed), stack layer updated, Σ
  stack == depth. Typed refusals: `Unsupported { feature: "layer edit" }` for
  FixedEnvelope/projected stacks, profile/curved elements, rotated frames,
  non-tiling stacks, instance-derived elements, opening/room types and
  beyond 1e15 µm; `InvalidModel` for index out of range, thickness ≤ 0, an
  ambiguous target id and a tampered stack ≠ depth; `UnknownId { kind:
  "material" }` / `UnknownId { kind: "target" }`.
- **SDK and CLI**: `Command.EditLayer` v1 (`edit-layer`, preview/commit;
  `ChangeDetail.EditLayer { target_id, target_kind, layer_index, before,
  after, affected_instances }` plus the before/after design digests on the
  summary) and `scarpa edit-layer BUILDING.json TARGET_ID LAYER_INDEX
  thickness VALUE_UM SAVED.json` / `... material MATERIAL_ID SAVED.json`.
- **Fixtures**: `examples/office-archetype-families-materials.scarpa.json`
  (the families fixture with worked example densities on its 7 materials,
  digest `68bb92cbe527`), its committed edited state
  `examples/office-archetype-families-materials-edited.scarpa.json` (the
  `external-wall` wool 75 → 100 mm edit, digest `b2d33cbd2e55`), their
  renders/sheets/schedules, and the new
  `docs/renders/office-archetype-families-sheet-a301.svg` (39-type
  `schedule:types` panel). All existing fixtures, digests (`6b222819a37c`,
  `7577213a4a30`, `12c091dbb8d0`, `eb6bdb1c8aa1`, `13be9e55ca69`,
  `5edc9313d1a6`, `4f44c95cbe1a`, `5fe6c2ea5e38`, `a968fd79f198`) and
  artifacts were unchanged by Phase 7 (the GP-03 values quoted are the Phase
  8b N1 re-pins).
- **Honest limits added in Phase 7:** no formulas linking thickness to layers
  (thickness is Σ layers; use `edit-layer`, not `edit-type`); only coupled
  build-ups are editable; declared room footprints do not auto-resize when a
  wall thickens; mass uses declared density only (no moisture, coatings,
  hardware or product data); no curtain-wall units, composite mechanics or
  variable-thickness layers; U-value stays the existing projected 1D kernel;
  cost/carbon stay declared example factors, printed not gated; no
  `set_material_property`; timings are one host's recording, not a benchmark
  claim.

Validation: `blood pkg fetch` (2 verified dependencies), `blood check
--all-errors` ok, `blood lint src tests` 0 findings, `blood build -o
build\scarpa-phase7.exe` ok, `BLOOD_NO_VERDICT_CACHE=1 blood test
--all-reaching --engine native --timeout 300` → **224 of 224 passed** (208
pre-existing + 16 Phase 7 tests; one existing CLI example usage-message
assertion gained the new example name, nothing else in the existing tests
changed).
## Phase 8 — read-only IFC import (IFC2X3 + IFC4 subset, STEP)

Full detail: [docs/phase8-ifc-import.md](docs/phase8-ifc-import.md) (reader
layers, subset table, disposition format, G1–G4 QA gates, loss map, corpus
NOTICE and honest limits). Schema stays **v6**: the only addition is the
optional `Building.import_source { file, sha256, schema, exporter }`
provenance record, omitted from JSON when absent and excluded from the design
fingerprint, so all eleven existing design digests are unchanged and no
existing committed artifact is modified.

- **Module and CLI**: new `src/ifc.blood` (`scarpa.ifc.parse_step`,
  `sha256_hex`, `import_ifc`, `render_report`) and `scarpa import-ifc
  FILE.ifc SAVED.json [REPORT.txt]`. Read-only: **no IFC export**, so D8 is
  capped at 2 (restricted working).
- **Reader**: ISO 10303-21 tokenizer with header (`FILE_SCHEMA`,
  `FILE_NAME`), `#id=TYPE(args);`, strings/escapes, `.ENUM.`, lists,
  `$`/`*`, comments; every `#id` is checked so a dangling `#ref` is a typed
  parse error naming the entity id and line. IFC2X3 and IFC4 only; any other
  schema is refused typed.
- **Subset**: spatial structure (`IfcProject → IfcSite → IfcBuilding →
  IfcBuildingStorey`, aggregates/containment/placement chains), `IfcSpace`
  (names, optional footprints, `NetFloorArea`/`GrossFloorArea` from
  `BaseQuantities`-named sets), `IfcWall`/`IfcWallStandardCase`, `IfcSlab`
  FLOOR/ROOF/BASESLAB, `IfcRoof`, `IfcColumn`, `IfcDoor`, `IfcWindow`,
  `IfcOpeningElement` + voids/fills relations, `IfcLocalPlacement`,
  `IfcAxis2Placement2D/3D`, SI length units metre / MILLI / CENTI → exact
  micrometres.
- **Geometry subset only**: `IfcExtrudedAreaSolid` with
  `IfcRectangleProfileDef` or `IfcArbitraryClosedProfileDef(IfcPolyline)`
  axis-aligned rectangular profile and vertical extrusion. Skewed profiles,
  sloped slabs, Clipping/boolean results, mapped, B-rep, surface, curved,
  tessellated or NURBS geometry are typed `Unsupported(reason)` per entity in
  the disposition report, never approximated. Arbitrary yaws are `Frame`s;
  openings on rotated hosts (or non-X-running hosts / non-spanning volumes)
  are `Unsupported`. Out-of-scope product types are counted
  `Skipped(out of scope)`, never silently dropped: beams, stairs, railings,
  furnishings, coverings, members, footings/piles, plates, curtain walls,
  proxies/parts, ramps, transport and other building-element/structural
  families, the non-physical helper products (`IfcVirtualElement`,
  `IfcAnnotation`, `IfcGrid`, `IfcProxy`, `IfcSpatialZone`, feature
  elements), the IFC2X3 generic MEP supertypes and the
  IFC2X3/IFC4 explicit MEP flow, control, port and equipment subtypes
  (`IfcPipeFitting`, `IfcDuctFitting`, `IfcAirTerminal`,
  `IfcCableCarrierSegment`, `IfcDistributionPort`, `IfcSensor`,
  `IfcController`, `IfcTank`, `IfcUnitaryEquipment`, …). The recognised set
  is exactly `scarpa.ifc.skipped_kind_label`; every disposition row is
  printed in the by-type table (fixed order, then any other type
  alphabetically).
- **Fixtures**: committed synthetic `examples/ifc/synthetic-ifc4.ifc`
  (2 levels, 2 spaces, wall + opening/door + slab + 1 skipped beam, digest
  `88b0649070c6 …`), `synthetic-ifc4-mm.ifc` (3000 mm × 200 mm wall →
  3 000 000 × 200 000 µm), `synthetic-ifc4-cm.ifc`, `synthetic-ifc4-mep.ifc`
  (IFC4 explicit MEP subtypes, ports and `IfcVirtualElement` — 10 skipped
  products), and the malformed
  variants `malformed-bad-ref.ifc`, `malformed-schema.ifc`,
  `malformed-curved-profile.ifc`, `malformed-opened-rotated.ifc`. Corpus
  files stay outside the repo in `..\scarpa-corpus-cache\ifc` (or
  `SCARPA_IFC_CORPUS_DIR`); the real-file tests verify SHA-256 and print an
  explicit `asset unavailable` skip when absent/mismatched.
- **QA gates**: G1 synthetic exact import + digest + mm/cm + typed malformed
  refusals; G2 FZK Haus (2 levels, 7 spaces with names, ground-floor
  101.3856 / 98.8332 m² against oracle 101.3851 / 98.8271 ±0.05, Galerie
  107.16 / 74.5092, totals 208.5456 / 173.3424, 7 NetFloorArea comparisons,
  counts 13 walls / 5 doors / 11 windows / 4 slabs / 17 openings
  imported-or-disposed); G3 Duplex (4 levels, 21 spaces A101–R301 exact,
  57 walls / 14 doors / 24 windows / 1 roof / 21 slabs / 50 openings, 8
  beams + 2 stairs + 4 railings + 61 furnishing + 13 coverings skipped);
  G4 stretch counters in the Phase 8 doc.
- **D7**: `scripts/performance-ifc.ps1` (`import-fzk`, `import-duplex`, 1
  warm-up + 21 runs, nearest-rank p50/p95/p99, peak WS, hash-checked inputs,
  "one host's recording, not a benchmark claim") and rows in
  [docs/performance.md](docs/performance.md) § Phase 8.
- **Honest limits added in Phase 8**: read-only with no IFC export
  (round-trip deferred; D8 capped at 2); IFC2X3/IFC4 only (not IFC4x3 or
  IFC2X2); listed entities and the axis-aligned rectangle geometry subset
  only; no `IfcMappedItem`, boolean results, B-rep, NURBS, swept-disk,
  tessellated, `IfcBooleanClippingResult`, zones/groups/type objects, MEP,
  colours, property sets beyond space area quantities, or georeferencing
  (site coordinates used as given); no conductivity/density claim from IFC
  (layers are not read; a single labelled placeholder opening material fills
  the schema slot) so D5 stays thin on imported files; IFC carries no sheets
  or views (D4 on imported files is Scarpa-generated only); units metre/mm/cm
  only.

Validation: `blood pkg fetch` (2 verified dependencies; unchanged),
`blood check --all-errors` ok, `blood lint src tests` 0 findings, `blood
build -o build\scarpa-phase8.exe` ok, `BLOOD_NO_VERDICT_CACHE=1 blood test
--all-reaching --engine native --timeout 300` → **235 of 235 passed** (224
pre-existing + 11 Phase 8 tests). All eleven existing digests unchanged and
no existing committed artifact modified; D7 rows and D8 evidence are in
[docs/phase8-ifc-import.md](docs/phase8-ifc-import.md) and
[docs/performance.md](docs/performance.md).

## Phase 9 — the issuable drawing set (schema v6, digests unchanged)

**Scope delivered:** typography floors and header wrapping (P9-01, P9-02,
TY-1, TY-3), ISO 128 lineweights (LW-1 … LW-5), structural contrast and
legend keylines (CO-2, CO-4), the material hatch convention (P9-04, CO-6),
dimension witness lines (P9-06), the opening `storey` column (P9-08), the
titleblock vertical composition (P9-09), layer-band cuts for every layered
`FixedEnvelope` stack — authored and family-resolved — anchored on the
placement frame datum (P9-03), **deterministic vector PDF export** of sheets
and schedules (`src/pdf.blood`, P9-05), **paginated schedule sheets**
(P9-07), the **stress state-matrix fixtures** under `examples/design-eval/`
(P9-10), the **cross-output consistency sweep** (P9-13), the **renderer
fragment-fidelity fixes** — no stroked facet or clip seams, fill seams at face
weight (P9-15 A/B/C) — the greyscale proof (P9-11), committed sheet goldens
(P9-12) and the deterministic design-eval harness (`scripts/design-eval.ps1` +
`scripts/design-eval.py`, report under `docs/design-eval/phase9/`; 23 of 23
checks PASS with `-SensitivityProbe`, 0 NOT IMPLEMENTED). Full write-up:
[docs/phase9-issuable-set.md](docs/phase9-issuable-set.md).

**Successor (arc-sweep fix + coverage):** `src/pdf.blood` `arc_ops` now does
the SVG-spec endpoint-to-centre conversion (the centre sign comes from the
large-arc and sweep flags, the signed sweep follows the sweep flag) — the
earlier code produced 270° loops for 48 quarter arcs on 6 sheet PDFs; the 6
sheet PDFs were re-issued and the harness now asserts **PDF vector-content
equality with the SVG** (P9-05-vector: 128 arcs matched, constant radius,
exact sweep ≤ 7.5°, element counts equal) plus an **A3 capture** check
(P9-02-a3, `scarpa sheet … page:A3`). The three committed schedule PDFs with
no SVG twin are in the regeneration manifest (P9-14 covers 141 artifacts).

**Digests:** unchanged. Hatch is a Scene-owned render convention keyed by
palette slot, outside the design fingerprint; no model field changed and no
committed example JSON changed. Every committed render, sheet, schedule and
the `wall-after` render regenerates byte-identically from the unchanged
models, and the 35 committed PDFs (13 sheets + 22 schedule PDFs) regenerate
byte-identically from the same sheet/schedule documents (`blood check
--all-errors` ok; `blood lint src tests` 0 findings; `blood test
--all-reaching --engine native --timeout 300`: 249 / 249 passed; `blood build
-o build\scarpa-phase9.exe` ok). The exact head SHA, gate table and
design-eval summary are in the PR body.

**Honest limits:** the PDF text is standard-14 Helvetica / Helvetica-Bold with
WinAnsi encoding — not embedded, no PDF/A claim, and a code point outside
WinAnsi fails typed `pdf text encoding`; PDF circles are Bézier approximations
and `path` arcs are flattened to at most 7.5° chords; the PDF raster parity is
measured through WinRT whose axis-aligned edge snapping is removed by a
supersampled box filter (`native_1x_outside_text_pct` records the unfiltered
1:1 figure); hatch is a declared rendering convention (16 fill+hatch
signatures over the palette), not a material library and never derived from
`classification`; the diagnostic and sheet type are set in the pinned system
font stack with em-estimated widths (the harness measures real `getBBox()`
widths and reports the worst overrun); the FixedEnvelope section cut cap is
neutral where the declared stack does not reach the cut plane (for example
authored office return walls whose stack runs along the wall length from the
south end); wall junctions and corners have no mitre or join hatch; the
titleblock composition refuses typed when the column cannot fit inside its
gap cap.

## Phase 8b (N1) — envelope wall datum orientation correction (fixture-only, schema v6)

Full detail: [docs/phase8b-n1-datum-fix.md](docs/phase8b-n1-datum-fix.md). The
Staff Architect's N1 finding (brief §8.2(d)): `wall-n-*` and `wall-e-*`
placed the wall-type datum (local −Y, layer 0 `precast-concrete` cladding) on
the room side, so the north/east stacks read inside-out and the Phase 7 wool
edits grew `wall-n-*` outward past the 38 m plate. **No engine change**: the
only source change is example data in `src/examples.blood`; schema stays v6;
`scarpa.families`, `scarpa.scene`, `scarpa.render`, `scarpa.sheet`,
`scarpa.quantities`, `scarpa.assemblies`, `scarpa.schedules`, `scarpa.sdk`,
`scarpa.main` and `scarpa.ifc` are untouched.

- **Authored office**: `wall-n-*` and `wall-e-*` declare the stack reversed
  (`gypsum 25 / insulation-wool 75 / precast-concrete 200`) so the gypsum
  lining is first at the −Y datum face and the cladding is the last declared
  layer on the exterior side; `wall-s-*` and `wall-w-*` keep the cladding
  first at the −Y datum face (the exterior south face for `wall-s-*`).
- **Families / materials placements**: `wall-n-*` origin (38.0, 38.0) yaw
  180 (was (0, 37.7) yaw 0) and `wall-e-*` origin (38.0, 0.3) yaw 90 (was
  (37.7, 37.7) yaw 270) — the type datum lands on the exterior north/east
  face and thickness grows inward; `wall-s-*` (0, 0) yaw 0 and `wall-w-*`
  (0, 37.7) yaw 270 unchanged. The world boxes are identical (`rotate_xy_um`
  yaw 180 maps (u, v) → (−u, −v), yaw 90 maps (u, v) → (−v, u)), so every
  resolved prism, opening, pane and quantity row is unchanged.
- **Digests re-pinned**: office `d9cc30dad950` → `5fe6c2ea5e38`; families
  `af1bf84b6a8b` → `a968fd79f198`; materials `8e51b9dae22a` → `68bb92cbe527`;
  materials-edited `76b900dadaa8` → `b2d33cbd2e55`; families after the
  external-wall wool edit `6597577c9b3f` → `5cbad119c428`. Every other digest
  unchanged (`insulated-wall 6b222819a37c`, `wave-field 7577213a4a30`,
  `layered-wall 12c091dbb8d0`, `highrise eb6bdb1c8aa1`, `ordinary-house
  13be9e55ca69`, `HAPCo 5edc9313d1a6`, `school 4f44c95cbe1a`).
- **Quantities proven unchanged**: all spaces/openings/takeoff/types/materials
  rows of the four fixtures are identical to `main` `9dc3606` except the model
  digest line; the instance list differs only in the origin/yaw columns of the
  14 `wall-n-*` and 14 `wall-e-*` rows; the element reports match except the
  declared `material_ids` order of those 14 authored walls. Edited-state rows
  unchanged (external-wall 14 | 1755.600 | 159.315, ribbon-window 408.915,
  door-entrance 2.340, wool 955.069 / 28652.070, totals 5061.451 /
  9533753.245).
- **Edited-state geometry**: the Phase 7 wool 75 → 100 mm edit now grows
  inward on all four sides — `wall-s-*` y 0..0.325, `wall-n-*` y
  37.675..38.0, return walls untouched — bbox stays **38 × 38 × 25.5 m**
  (both dimensions read 38.000 m; the pre-N1 edited state read 38 × 38.025 m
  with the north wall protruding 25 mm). Corner overlaps: four 0.30 × 0.025 ×
  3.3 m prisms per storey (0.02475 m³ each, 0.099 m³ per storey, 0.693 m³
  over seven storeys) — the walls are not mitred, so each corner prism is
  counted twice in the level totals.
- **Artifacts regenerated (57 files)**: 4 example JSONs; 30 renders and sheets
  (23 diagnostic renders + 7 sheets); 23 schedules (text + SVG) — 4 + 30 + 23
  = 57.
- **Residual (out of N1 scope)**: the opening infill panes sit flush at the
  host prism's world −Y face in both fixtures, so the north glass is at
  `wall-n`'s room-side face (y 37.700..37.724) while the south glass is at the
  exterior face (y 0..0.024) — moving it is an engine pane-rule change. The
  committed elevations draw the same polygons and colours as before (a
  `FixedEnvelope` datum face takes the thickest-layer colour, legend
  `FixedEnvelope datum = thickest layer`; `elevation:-y` 617 polygons:
  `precast-concrete` 75, `gypsum` 70, `clear-glass` 121 panes, `concrete`
  343, 8 neutral; `+y`/`+x`/`-x` fully neutral `#B9C0C7`, 617 faces each); the
  inside-out declaration would have surfaced in the Phase 9 layer-band cuts.

Validation at the PR #14 head `b09fdf11`: `blood check --all-errors` ok,
`BLOOD_NO_VERDICT_CACHE=1 blood test --all-reaching --engine native --timeout
300` → **238 of 238 passed** (235 + 3 new `tests/phase8b_tests.blood`), `blood
lint src tests` 0 findings, `blood build -o build\scarpa-n1.exe` ok. **Staff
Architect A7 review: re-affirmed** for the re-pinned digests at the PR #14
review (head `b09fdf11`; N1 closed); Consultant D-scoring is recorded: materials 3.00,
office 2.63, families 2.89, pack 2.56.

**Docs-only successor (after the PR #14 review at head `b09fdf11`).** Four
numeric corrections measured from the committed artifacts: regenerated
artifact count **57 files** (4 examples + 30 renders and sheets + 23
schedules; it read 48 / 21 renders); the `elevation:-y` fill counts
`precast-concrete` 75, `gypsum` 70, `clear-glass` 121 (the opening panes),
`concrete` 343, 8 neutral — no `insulation-wool` colour is emitted; the plan
wall-band pixel width **3.61 → 3.91 px** at 12.04 px/m (10 m = 120.4 px; it
read 0.37 → 0.40 px); and one diff-line convention throughout — a changed
line is one removed + one added entry, so the edited plan differs from the
unedited plan on **50 of 575 lines** (100 diff entries; before: 517 of 575,
1034 entries), the edited sheet on **56 of 5941 lines** (112; before: 510,
1020), the edited section on 1 of 2236 (2). Wording: the faces at x = 0 /
x = 38.0 are the −x / +x elevation sides (outward-normal convention) and the
return-wall stacks run along the wall length (their south-end datum) — no
through-thickness return-wall stack in v6. Docs only: no code, fixture,
artifact or test change.

## Phase 9b — the ArchDetail minimum-viability benchmark (schema v6, digests unchanged)

The bounded follow-up that closes the Phase 9 ArchDetail checklist gaps with an
**authored, nominal** detail fixture (not a survey; FreeCAD's ArchDetail is an
oracle only, never copied): `examples/archdetail-detail.scarpa.json` (six-layer
external wall 250 mm, three-layer flat roof, three-layer ground slab, one
600 x 700 mm window opening with a 24 mm glazing pane, 12 named materials
including three insulation layers) and its **1:10 A3 sheet**
`docs/renders/archdetail-detail-sheet-a501.svg` (+ `.pdf`); the declared
one-layer edit `examples/archdetail-detail-edited.scarpa.json` (insulation-batt
100 -> 120 mm) and its sheet. New drawing capabilities: leader notes
(`AnnotationKind.Leader`, `Building.leaders`, `LeaderAnchor.LayerBand` /
`EntityFace`), layer-boundary dimension anchors (`DimensionAnchor.LayerBoundary`)
and view-scoped dimensions (`DimensionSpec.view`), the titleblock `Paper` /
`Revision` / `Date` fields (`SheetSpec.revision` / `SheetSpec.date`; undeclared
prints `not claimed` / `undated`), and the material-key thickness label
(`id — N mm` when the material is a layer at one uniform thickness). All of it
is drawing metadata: schema v6 additive, omitted when empty, excluded from the
design fingerprint, so every pre-existing design digest is unchanged. Deliberate
regeneration: every committed sheet (titleblock fields, key thickness) and 5
ordinary-house diagnostics (section + four elevations) whose vertical witness
lines now start on the measured face. Commands:

```powershell
.\build\scarpa-phase9b.exe example archdetail-detail examples\archdetail-detail.scarpa.json
.\build\scarpa-phase9b.exe sheet examples\archdetail-detail.scarpa.json docs\renders\archdetail-detail-sheet-a501.svg A501 "External wall, flat roof and ground slab junction with a window: detail section at 1:10 (authored nominal detail, not a survey)" "section:x:1200:-x@10" page:A3 rev:A
.\build\scarpa-phase9b.exe edit-layer examples\archdetail-detail.scarpa.json wall-external 1 thickness 120000 examples\archdetail-detail-edited.scarpa.json
pwsh -NoProfile scripts\design-eval.ps1 -Out design-eval-out -Commit <sha> -SensitivityProbe
```

The measured AD-M1..M5, AD-S1..S11, AD-S6a/AD-S6b (label-on-own-span association
and zero label/ink crossings), AD-E1..E2 verdict table (AD-E3 is a human look
test, not claimed), the 20 `AD-*` harness checks (43 checks in total,
`metrics/ad-benchmark.json`), the Phase 9b D7 row in `docs/performance.md` and
the honest limits are in
[docs/phase9b-archdetail-benchmark.md](docs/phase9b-archdetail-benchmark.md).
Tests: `tests/phase9b_tests.blood`.


## Phase 10 — the embedded viewer (`scarpa view`), Rust/wgpu backend, minimal V0

The capture path renders real frames through the Rust `cdylib` `scarpa_viewer`
(`viewer/` crate, wgpu 31.0.1 + fontdue + png + serde; `rustc`/`cargo` 1.101.0,
`viewer/Cargo.lock` committed, `viewer/rust-toolchain.toml` pins 1.101.0),
called in-process from the Blood CLI through the `ViewerHost` extern service
(`src/viewer_host.blood`) with the SCN1 scene-pack (`src/scene_pack.blood`,
packed from the per-view `ViewDraw`). `package.blood` declares
`ffi: Ffi { symbols: ["scarpa_viewer_*"], windows: Link { lib_dirs: ["viewer/lib"], libs: ["scarpa_viewer"] } }`
and the import library `viewer/lib/scarpa_viewer.lib` (v1b: 2 348 B, sha256
`fb80db9a…b6d6`; viewer-window pass: 4 464 B, sha256
`f30986a273a294a48bdeaf2e95cf626c5c9fe812cc69807b9bd20648755909d7`) is committed;
`scripts/build-viewer.ps1` builds the DLL, runs the crate's 6 unit tests
(`cargo test --lib`), and copies it to
`build/scarpa_viewer.dll` beside the CLI. **Packaging A**: `scarpa.exe` imports
`scarpa_viewer.dll` statically, so the DLL must sit beside the exe for every
command (a missing DLL is an OS loader error). Schema stays v6 and every
design digest is unchanged.

The interface is the **minimal V0 viewer** (principal direction 2026-12-29):
the picture (flat material colours + analytic-coverage-AA feature edges,
depth-tested), the eye (camera math + v1 input map, unit-tested), the finger
(the 4-line label `hover:`/`selected:` · face · material · level, `not claimed`
never dropped; pins at a selected item), the knife (one clip plane with cut
cap and beyond-cut fade) and the register line
`<core register clause verbatim> · a view, not the issued drawing` — one
56 px top strip, one 32 px status bar. The palette, property strip, tabs and
presets are cut for V0; the legend panel returns in V1 (P10-06 PASS: open
overlay at the right edge, content height, 20 px row pitch, collapsed chip in
the top strip). **The interactive winit window is not
built (v1b record — the viewer-window pass adds it: see "Viewer window pass" below)** (`scarpa view BUILDING.json [VIEW]` exits 1 typed
`interactive viewer window not implemented yet …`) and `winit` is not a
dependency of the viewer crate (in v1b). Viewer v1b adds the instanced/merged renderer
(RQ-171: instanced draws per type, CPU AABB cull, 1–2 LOD shells per Scene
type — 1 for a box item, 2 for a larger item (exact + bounding box); the
bench's synthetic cylinder type has 3 — compute compaction + indirect draws above the
measured 3 000 000-instance threshold; 17 goldens unchanged (0 px), 7 of
them draw instanced types; LOD shells are an approximation, not
golden-covered) and the linework card v1 (RQ-172, P10-14, WARP golden
`linework-card-v1.png`); RQ-171 targets are recorded as measured, not a check:
1M triangles p95 5.86 ms (≤ 16.7 met), 5M triangles p95 21.03 ms (≤ 33 met),
100k instances 3 draw calls (≤ 50 met), 10k model→first frame 1.05 s (≤ 1 s,
**not met**); streamed SCN1 chunks are not built.

CLI and exit codes: `scarpa view BUILDING.json --capture-png OUT.png --state
STATE.json [--capture-manifest PATH] [--capture-layout PATH] [--capture-picks
PATH] [--size WxH] [--dpr N] [--adapter auto|cpu|gpu] [--frames N]` exits 0
with the PNG + three sidecars (`<png>.manifest.json`, `.layout.json`,
`.picks.json` defaults), 1 typed `scarpa view for <path>: <reason>` with no
files left (partials removed), 2 on usage/state errors with nothing written;
`scarpa view --adapter-probe` lists the DX12 adapters.

Fixtures: `examples/design-eval/viewer/` S1–S14 plus `E1-elevation-minus-x-office`
(the reversed-quad SCN1 path), `E2-empty-long-names`, `L1-loading-office`,
`B1-fit-families`, `B2-zoom10-families` and `manifest.json`. PNG + manifest +
layout goldens are committed under `docs/design-eval/goldens/viewer/` (captured
on WARP with `--adapter cpu`; performance and WARP↔GPU parity use
`--adapter gpu`), plus 16 legend-region crops under `goldens/viewer/legend/`.
Harness (`scripts\design-eval.ps1` + `scripts\design-eval.py`):
window display-handle fix (RQ-037, branch `feature/window-display-handle`): adds
`P10-16` (real window opens and presents through `scarpa view BUILDING [VIEW]
--window-smoke [N] [--capture-png OUT.png]` on this desktop; blank, chrome-only
and truncated PNG positive controls) — **59 checks: 59 PASS, 0 FAIL, 0 NOT
IMPLEMENTED, overall PASS** (60 with `-SensitivityProbe`; `build\evalkit.exe`
beside the exe). The 58-check viewer-window pass (final code commit `1147d48`):
`P10-CLI` (21 cases) + `P10-01`..`P10-15`,
each with a positive control — **58 checks: 58 PASS, 0 FAIL, 0 NOT IMPLEMENTED,
overall PASS** (59 with `-SensitivityProbe`); the 42 Phase 9 / 9b checks (22 + 20 AD)
are unchanged and PASS, and so are the 15 sheet goldens, the 17 viewer goldens, the
legend crops and P9-14 145/145. `P10-15` is the **scripted viewer mode (RQ-181)**:
two byte-identical scripted smoke runs (36 frames, `sync_waits` 0, `fence_waits`
counted, picks resolved within the budget), observers complete (canonical state,
measured layout, pick, event log, offscreen shot + `scarpa.view.shot/1` sidecar
saying `presented: false`), ten focused scenarios pass (orbit-drag, zoom-at-cursor,
fit-reset, toggle-projection, hover-pick, click-select, legend-toggle, focus, resize,
close — including the legend shielding hover and wheel, the tooltip never overlapping
the open legend, the viewport rect constant across hover/pointer moves), and a
tampered expect fails closed with exit 1 naming the step and writing nothing.
`P10-13` stays PASS (its wording names the window loop as the product hover path).
For reference, the v1b recording was: `P10-CLI` (17 cases) and `P10-01`..`P10-14` —
**57 checks: 57 PASS, 0 FAIL, 0 NOT IMPLEMENTED, overall PASS**; `P10-13` (hover pick
latency, RQ-142) was then the DLL development entry `scarpa_viewer_bench` only (in v1b
the product capture path read picks synchronously and no window existed). The RQ-171
targets are recorded as measured (`viewer.artefacts.RQ-171` in the report,
not a check): 1M triangles p95 5.86 ms (≤ 16.7 met), 5M triangles p95
21.03 ms (≤ 33 met), 100k instances 3 draw calls (≤ 50 met), 10k model→first
frame 1.05 s (≤ 1 s: **not met**; 1.080 s in the harness re-run — same
verdict). Evidence: `docs/design-eval/phase10/v1b/`.

Viewer window pass (PR #26: RQ-037 read-only interactive window, RQ-142 product
hover path, RQ-181 scripted mode; interface contract
`docs/phase10-window-contract.md`, as-built `docs/phase10-viewer.md` §10):
`scarpa view BUILDING [VIEW]` (or `--window`) opens a real window —
`winit 0.31.0-beta.5` (a pre-release, pinned in `viewer/Cargo.lock`) event loop +
wgpu surface, created on the first pumped callback — driven by Blood
(`src/viewer_window.blood` → `viewer_session.apply_input`; Rust
`viewer/src/window.rs` pumps, paces and paints through one
`encode_frame(target_view)`). `scarpa view BUILDING [VIEW] --script
FILE.scenario.json --out DIR [--size WxH] [--dpr 1|2] [--adapter auto|cpu|gpu]`
drives the same handler headless (no window, real renderer on `--adapter cpu`
WARP, virtual clock, frame budget) and writes per-step observers (state, layout,
pick, event log, offscreen shot PNG + `scarpa.view.shot/1` sidecar);
`scarpa.view.scenario/1` scenarios live in `examples/design-eval/viewer/scripts/`.
`render.rs` splits `GpuDevice`/`GpuContext` from the per-frame `PreparedRender`.
Tests: **349 native Blood tests** (`tests/phase10_tests.blood`,
`tests/viewer_contract_tests.blood` — 19 tests, `tests/scene_pack_tests.blood`
and the rest) and the viewer crate's **6 Rust unit tests** — camera 2 +
instancing 4, all passing (`cargo test --manifest-path viewer/Cargo.toml
--lib`, also run by `scripts/build-viewer.ps1`). With the package `ffi` link
a `blood test` cohort that mixes a DLL-importing test with a pure test fails
the pure lane (exit 53) — run the native gate with `BLOOD_TEST_COHORT=0` and
`build/` on `PATH`.

Zoom range (RQ-037, RQ-181; branch `fix/viewer-zoom-limit`, base main
`a4b36fcc`): with perspective projection (key P) the cursor-anchored wheel zoom
used to walk the target down and the eye through the walls/floor — on
`examples/ordinary-house.scarpa` axonometric 640×400 the eye entered the house's
Scene bounds at notch 10 and the frame went empty. The wheel now zooms through
`viewer_camera.zoom_at_bounded`: the effective eye distance D is the perspective
`distance_m` or, in ortho, `ortho_height_m / (2 tan 22.5°)` (the distance the P
toggle assigns, so both projections stop at the same D), and on a wheel step the
eye stops on the face of the bounding box of the Scene's evaluated solid geometry (the Scene
bounds, the same box fit-all frames) grown by 1 % of its diagonal (at least
1 mm). On ordinary-house at the cursor (400, 244) the stop is D = **8.690777 m**
(perspective) = `ortho_height_m` 7.199675 m, target (12.603946, 3.911668,
−0.435227), eye (17.621568, −1.105954, 4.582395) on the −y grown face and
outside the bare bounds. Steps below both limits are the unchanged `0.9^notches`
anchored step (17.00338 / 12.395464 / 9.036293 at 3 / 6 / 9 notches); a further
notch is absorbed (camera unchanged, event log `zoom_at_bound`). The zoom-out
limit stops the wheel at 10 times the fit-all distance of the current view (on
ordinary-house 640×296, yaw 45°, pitch 35.26439°: D_fit 23.324253 m, outer
**233.242528 m** = `ortho_height_m` 193.224437 m = 10 × 19.322444, state echo
193.224436; a wheel-out that would pass it stops at it, detail `(stopped at the zoom-out limit)`, and a further notch
outward is absorbed, event log `zoom_at_outer_limit`; a pose beyond the outer
limit is pulled back to it by the next zoom-out notch). Fit, reset and P are
unchanged; no bounds keeps the old floors (0.001 m perspective, 0.0001 m ortho)
and ceiling. The outer limit and the ortho effective distance use the 45°
toggle convention, so a perspective state loaded with a different `fov_deg` is
compared against the 45°-equivalent scale; the inner bound is exact at any fov.
It is a bound on the eye and only on the wheel, not a collision
check (an injected `--state` pose, a pan or an orbit can still put the eye
inside the box or beyond the outer limit; the orthographic range shrinks — see
`docs/phase10-viewer.md` §10.3). Verified at the final head of the branch:
**native Blood tests 371 listed, 371 executed, 371 passed** (4 new: the
perspective bound, the ortho same-D bound, the session bound, the zoom-out at
10 × fit in both projections), `blood check --all-errors` ok,
`blood lint src tests` 0 findings, `blood build -o build\scarpa-phase10.exe` ok;
the real-window smoke's step 7 (16 posted wheel messages in perspective to the
limit, each preceded by a posted pointer move at the same point, + one absorbed)
passes (bound at the smoke pose 5.422972 m reached by the 11th notch from
17.00338 m before the wheel-in, extra notch no-op); **harness 60 checks — 60 PASS, 0 FAIL, 0 NOT IMPLEMENTED, overall PASS**
(`-SkipBuild -SkipViewerBuild`, gpu_use exit 0 before and after), P9-14 145/145,
regen [], P10-02 13/13 camera/session unit tests, **P10-17 PASS** (zoom range: bound
recomputed in Python 8.690777 m, eye face distance 1.9e-7 m, outside the bare
bounds, `s-bound.png` 1910 distinct colours / 44.82 % majority / 25.57 %
saturated pixels, blank / chrome-only / truncated controls flagged), P10-16
PASS with the `persp_zoom_*` interaction keys. Evidence:
`docs/design-eval/phase10/zoom/` (`zoom-bound.png` +
`zoom-bound.png.shot.json` + `zoom-outer.png` + `zoom-outer.png.shot.json` +
`zoom-bound-evidence.json`); the committed scenario
is `examples/design-eval/viewer/scripts/zoom-in-bound.scenario.json`; the wire
rule is `docs/phase10-window-contract.md` §3 Zoom.

Cut view token clip line (RQ-037, RQ-142, RQ-181; branch `fix/viewer-clip-line`, base main
`60782a6`): opening a cut view token in the window (`scarpa view
examples\ordinary-house.scarpa section:x:6000:-x` or `plan:ground:1200`) drew the
cut correctly but the status bar showed no `clip:` line, the layout said
`clip_active: false` with no `clip.plane` / `clip-control`, and the canonical
window state's `clip` was `null` (viewer-tester pin, brief `e5a9af23`; the clip text
came only from `state.clip`, which `viewer_window.blood::state_of` always set to
`.None`). Fix (route A — the canonical state carries the cut view token's plane; the
layout code is unchanged): `WindowSession.clip` is set at session open from
`view_clip(scene.definition)` — a `section:` cut keeps the side it looks toward,
a `plan:` cut is axis z keeping the negative side (geometry below the plane),
an uncut view has no clip (the same mapping `viewer.blood::effective_view`
applies to a state clip) — and `state_of` returns it. The window state JSON's
`clip` changes from `null` to the cut plane: `section:x:6000:-x` dumps
`{ "axis": "x", "position_m": 6, "keep": "negative" }`, `plan:ground:1200`
`{ "axis": "z", "position_m": 1.2, "keep": "negative" }`; the layout's existing
`state.clip` path then emits `clip.plane` `clip: x = 6.000 m, keep negative`
(`clip-control` [440, 352, 192, 48], `clip_active: true` at 640×400) — the same
words the S4 capture golden uses for a state clip. A state inject must match
the view token's clip (`null` for an uncut view; the clip is fixed by the
token) or exits 2 (`scarpa view: state <path>: clip a window session's clip is
fixed by the view token (clip must be ...)`); a dumped state always re-injects.
Scenario `expect` gains `clip` (`null` or `{axis, position_m, keep}`),
`clip_active` and `clip_plane` (from the last painted frame's measured layout).
New: `examples/design-eval/viewer/scripts/cut-section-clip.scenario.json`,
`cut-plan-clip.scenario.json`; one new native test (both scenarios, the uncut
control, three tampered expects, inject both ways); evidence
`docs/design-eval/phase10/clip-line/` (before/after state, layout, shot:
before PNGs equal the tester pin's bytes; after PNGs differ only inside the
status bar — section 801 px, plan 768 px, 0 px above). Verified at the final
code head `7a0a519` (main `a020b98` — zoom #33 + chrome #34 — merged in; the
code blobs are the reviewed ones: `viewer_window.blood` e18a2ba0…, cut
scenarios unchanged, `viewer_layout.blood` is main's, tests = main's + this
PR's one test):
**native Blood tests 374 listed, 374 executed, 374 passed** (wall 1027 s, quiet host),
`blood check --all-errors` ok, `blood lint src tests` 0 findings, `blood build -o build\scarpa-phase10.exe` ok (sha256
`61b5b16bf8cb24980ecf6ee40e818ebb339ba7ea64981089797be85d293ec41f`); **harness 60 checks — 60 PASS, 0 FAIL, 0 NOT IMPLEMENTED, overall PASS**
(`-Out build\clip-line\eval-7a0a519 -SkipBuild -SkipViewerBuild`, wall 246 s, gpu_use exit 0 before and after), P9-14 145/145,
regen [], 17 viewer golden triples 0 problems (15 sheet goldens 0.0 % differing), P10-02 13/13,
P10-15/P10-16/P10-17 PASS. (The first gate, at `a39a5a3` on zoom-only main
`60782a6` before the chrome #34 merge, gave 372/372 native and 60/60 harness.) Known limit (pre-existing in `viewer_layout.blood`,
follow-up): below about 640 px wide a cut view's clip cell overprints the cursor
readout (row 1) and a selection summary (row 2) — recorded in
`docs/phase10-viewer.md` §10.3. Contract: `docs/phase10-window-contract.md`
§3 Status bar / §7 / §8.
Commands:

```powershell
# Build the viewer DLL (+ import library; runs the crate's 6 unit tests) and the CLI.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\build-viewer.ps1
blood build -o build\scarpa-phase10.exe

# List the DX12 adapters the viewer can pick.
.\build\scarpa-phase10.exe view --adapter-probe

# Capture S1 (WARP golden) and S1 with the GPU adapter for timings.
.\build\scarpa-phase10.exe view examples\office-archetype.scarpa.json --capture-png out.png --state examples\design-eval\viewer\S1-idle-ortho-office.json --adapter cpu
.\build\scarpa-phase10.exe view examples\office-archetype.scarpa.json --capture-png out-gpu.png --state examples\design-eval\viewer\S1-idle-ortho-office.json --adapter gpu --frames 120

# Full design-eval harness (Phase 9 + 9b + the Phase 10 viewer section).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\design-eval.ps1 -Out design-eval-out -Commit <sha> -SensitivityProbe
```

See [docs/phase10-viewer.md](docs/phase10-viewer.md) for the as-built
architecture, spike 0 results, the render-quality pass, the harness checks,
the honest limits and what remains NOT IMPLEMENTED; the D7 numbers are in
[docs/performance.md](docs/performance.md).


## SCMB v1 — the binary model file (schema v6, digests unchanged)

**Commits on `feature/scarpa-scmb-v1`** (base merged main `574b9d9`):
`19183bfd09339fe0f28c2ddeb2d959211c8c484b` — SCMB v1 code, tests and the 20
committed `.scarpa` binaries; `b5548ec3a7562f974d23afd01ea0814523a539e2` —
docs (this section, `docs/scmb-format.md`, `docs/performance.md`); and the
successor commit — the generated §4a payload-schema appendix, the schema-6
wording and the aligned `section_count` refusal message (no codec layout
change; the same 321 tests re-run green at the successor head). The
validation numbers below were recorded at `19183bfd` and re-confirmed at the
successor head. Branch state:

- **What the file is.** The authored model file is **SCMB v1** — a flat, typed,
  Scarpa-owned binary (`.scarpa`, magic `SCMB`): 32-byte header (`format_version
  1`, `schema_version 6`, `flags 0`, `header_size 32`, `payload_length`, CRC-32C
  over the payload, `section_count 20`, `file_length`), 20 × 12-byte section
  table (ids 1..20 ascending, contiguous absolute offsets), section 1 the
  deduplicated UTF-8 string table (count u32, n+1 u32 offsets, blob; index 0 =
  `""`; first-use order), sections 2..20 the declared `Building` fields in
  declared order with no keys: minimal LEB128 varints (zigzag for signed µm),
  finite IEEE-754 f64 little-endian only (−0.0 written as +0.0, refused on
  read), one typed tag for enums, one presence tag for every `Option`
  (unknown tags refused), `Store.index` derived and rebuilt on decode. One
  canonical form: `encode(decode(x)) == x` is enforced on read (minimal
  varints, first-use string order, +0.0-only zeros, canonical section table,
  no trailing bytes, CRC-32C). Bad magic is the typed `not a Scarpa model
  file`; `format_version > 1`, `schema_version > 6`, nonzero flags and unknown
  section ids are typed `Unsupported`; **SCMB v1 begins at schema 6** (older
  models arrive as legacy JSON and migrate through the JSON reader; the
  decoder's binary `schema_version` 2..5 branch is only the relabel test of
  the same v6 payload); every payload error names the section and the
  absolute byte offset. `docs/scmb-format.md` §4a is the generated payload
  record schema (ordered fields and enum variants, from the same declared
  records as the codec). Byte-level spec:
  [docs/scmb-format.md](docs/scmb-format.md).
- **Code.** `src/scmb.blood` (envelope, varints, string table, header/table
  assembly, `encode_building` / `encode_checked` / `decode_building`,
  leading-byte sniffing) and `src/scmb_types.blood` (the typed payload codec,
  generated from the declared model records by `scripts/scmb_codegen.py` —
  `python scripts/scmb_codegen.py src/scmb_types.blood`; never edit by hand).
  `Building.to_scmb` / `from_scmb` / `from_bytes` live in `src/model.blood`.
  `src/scmb_bench.blood` is the D7 timing entry (`blood build
  scarpa.scmb_bench.main -o build/scmb_bench.exe`).
- **CLI and storage.** `scarpa example`, `load … SAVED.scarpa`, `run`/`replay`
  saved models, `import-ifc`, `edit-layer`, `edit-type` write **binary only**
  through `encode_checked` (validate → encode → decode again → compare the
  design digest and the model) and an atomic sibling-temp + rename write; a
  typed failure writes nothing and leaves an existing file untouched. Readers
  sniff the leading bytes (`SCMB` vs optional BOM/whitespace `{`); legacy
  `*.scarpa.json` files still load and migrate (v1…v6) through the JSON
  reader. `scarpa export-json FILE OUT.json` is the only JSON writer (it
  re-reads the exported text and requires the same digest); `run`/`replay`
  journals and viewer manifest/layout/picks files stay JSON. The default
  `scarpa` report reads `examples/insulated-wall.scarpa`.
- **Committed binaries.** 20 `.scarpa` files under `examples/` — the 8
  `src/examples.blood` generators (`scarpa example`), the 2 `edit-layer`
  states, the migrated `insulated-wall`, `layered-wall.v2` and
  `highrise-topology.v2`, and the 7 design-eval stress fixtures — each pinned
  by SHA-256 and design digest in `tests/scmb_tests.blood`; the tests
  re-generate every binary from the code and compare byte for byte.
  Regeneration commands: [docs/scmb-format.md](docs/scmb-format.md) §11.
  (`examples/core-v2-fixtures/nordic-envelope.v2.json` has no `.scarpa`:
  `scarpa load` refuses its unsupported discrete scenario at the report before
  saving.)
- **Invariance.** The design hash is blake3 over the typed model, never the
  file bytes. All 13 digests unchanged from binary-loaded models and equal to
  the JSON-loaded models (wall `6b222819a37c`, wave `7577213a4a30`, layered
  `12c091dbb8d0`, highrise `eb6bdb1c8aa1`, ordinary-house `13be9e55ca69`,
  HAPCo `5edc9313d1a6`, school `4f44c95cbe1a`, office `5fe6c2ea5e38`, families
  `a968fd79f198`, families-materials `68bb92cbe527`, materials-edited
  `b2d33cbd2e55`, archdetail `ff82289109f3`, archdetail-edited
  `c70e51e7cc26`); rendered bytes, schedules, sheets, element reports and
  run/replay journals are identical from binary and JSON (tested directly, and
  `from_json == from_scmb` and `to_scmb` byte-identical for every fixture).
- **Sizes.** [docs/scmb-format.md](docs/scmb-format.md) §10 and the D7 table in
  [docs/performance.md](docs/performance.md) § SCMB v1 D7: office-archetype
  1 383 325 → 57 972 B (23.86×), dense-openings 23.85×, school 24.19×,
  ordinary-house 19.89×, archdetail-detail 11.48×, families 7.79×, materials
  7.84×, hapco 7.54×, wave 12.58×, layered 11.90×, highrise 10.60×; the
  design-eval stress fixtures 18.5–20.0× except the two near-empty ones
  (`empty-building` 3.90×, `long-names-empty` 2.24×). **The size floors are a
  large-file claim** (≥ 3× for models whose JSON ≥ ~4 KB), measured
  like-for-like against the same schema's JSON: `insulated-wall` is
  **10.81×** (v6 JSON 17 314 B → 1 602 B) and **1.63×** only against the
  committed *legacy v1* JSON (2 606 B — a different, smaller shape), a
  small-file exception: 585 B of authored text + 605 B of the 19 field
  sections = 1 190 B of text + body; with the 140 B count/offsets and the
  272 B header + section table the file is 1 602 B (272 + 725 + 605);
  `long-names-empty` 1 527 → 682 B (2.24×) and `empty-building` 3 870 → 993 B
  (3.90×) are near-empty stress fixtures. Absolute savings are reported in
  `docs/scmb-format.md` §10.
- **Corrupt-input census** (`tests/scmb_tests.blood`; every negative has its
  positive control and asserts the typed kind and message): 26 header/section
  table mutations (bad magic, BOM, versions, flags, header_size, file_length,
  payload_length, CRC, section_count, unknown section id, section flags,
  offsets, unsorted ids, section past EOF), 65 truncations (47 section-boundary
  cuts + 17 sampled interior offsets + the last byte), 12 string-table
  (offset order, index 0, duplicates, last offset, UTF-8, count 0, absurd
  count, unused, out-of-order, out-of-range), 11 payload (overlong / >10-byte
  / overflowing varint, absurd count, truncated varint, section tail, unknown
  Option tag, unknown enum tag, bad bool, schema mismatch, truncated f64),
  4 float reads (NaN, +inf, −inf, −0.0) + 1 writer refusal, 2 older-schema
  refusals, 2 CLI corrupt files, 3 encoder refusals — about 126 negative cases.
- **Validation at `19183bfd09339fe0f28c2ddeb2d959211c8c484b`.**
  `blood check --all-errors` ok; `blood lint src tests` → **0 findings**;
  `BLOOD_TEST_COHORT=0` + `build/` on PATH, `blood test --all-reaching
  --engine native --timeout 600` → **321 of 321 passed** (exit 0, 743 s; the
  304 existing tests, with the JSON-loading CLI tests updated to compare the
  binary saves, + 17 new `tests/scmb_tests.blood` tests);
  `blood build -o build\scarpa-phase10.exe` ok (sha256 `b523f3f7…aa65d`);
  `design-eval.ps1 -Out … -SkipBuild -SkipViewerBuild -Commit 19183bf` →
  **55 checks, 54 PASS, 0 FAIL, 1 NOT IMPLEMENTED (`P10-06` legend), overall
  INCOMPLETE (NOT IMPLEMENTED checks)** — the same 55 check ids with the same
  results as the committed baseline `docs/design-eval/phase10/report.json`
  (the 43 Phase 9/9b checks unchanged and green; the brief's 56/55 count does
  not match the baseline report, which records 55 = 54 PASS + 1 NOT
  IMPLEMENTED). That is the harness as it stood at that commit; it now
  records 57/57 PASS (see the Phase 10 section).
- **Measurement.** [docs/performance.md](docs/performance.md) § SCMB v1 D7
  (`scripts/performance-scmb.ps1`, `build/scmb_bench.exe`, 21 runs per
  fixture, one host, not a benchmark): office-archetype decode 9.1 ms p50 /
  encode 10.3 ms p50 / 2.6 MB peak WS; families 11.8 / 11.0 ms; school
  15.3 / 15.8 ms; ordinary-house 0.91 / 0.93 ms; archdetail 0.082 / 0.087 ms;
  insulated-wall 0.070 / 0.077 ms; process wall p50 includes start-up
  (29–763 ms).
- **Honest limits.** No compression in v1 (flags bit 0 is reserved and
  refused when set); no unknown forward-compatible sections (an unknown id is
  refused); no binary schema 1 (the legacy v1 shape is JSON-only); no random
  access (the whole file is decoded and validated); `Store.index` is derived
  and rebuilt on decode.


## M-spine — 10k spine rebuild: schema 7, incremental family edits, undo, the change record

**Branch** `feature/scarpa-spine` (PR #25; base main `51a44c6`). Docs:
[docs/sdk.md](docs/sdk.md) (the SDK change summary, incremental edits, undo by
named edit, change record), [docs/scmb-format.md](docs/scmb-format.md) §7a
(schema 7), [docs/element-record.md](docs/element-record.md) (the element-record
prototype and the cutover it still needs),
[docs/kernel-boundary.md](docs/kernel-boundary.md) (the declared kernel
boundary), [docs/performance.md](docs/performance.md) (its SCMB D7 section is
the schema-6 recording; the schema-7 byte sizes are noted there and tabulated
in docs/scmb-format.md §10–§11).

- **Schema 7.** `scarpa.model.CURRENT_SCHEMA_VERSION = 7`; the SCMB header
  `format_version` stays 1, `section_count` 22. Sections 1..20 keep their ids
  and meanings; 14..17 (`dimensions`, `view_markers`, `door_swings`, `leaders`)
  are retired — the writer emits an empty vector and the reader refuses a
  non-empty one; section 21 `annotations` is one keyed record per
  author-declared annotation (dimension, view marker, door swing, leader in
  that canonical order) and section 22 `identity` is an element-id/flags ledger
  the writer computes (`AUTHORED` / `ANNOTATION` / `IMPORTED`; `INSTANCE_DERIVED`
  is never written) and the reader recomputes and requires to match exactly
  (a consistency check, not a signature or authority channel).
  `scarpa.model.migrate_v6_to_v7` is explicit; the frozen schema-6 reader
  `src/scmb_v6.blood` stays beside the v7 codec. `scripts/scmb_v7_regenerate.py`
  re-encodes the 21 authored binaries under `examples/` (the pinned
  `tests/fixtures/insulated-wall.v6.scarpa` is deliberately not re-encoded — it
  must stay schema 6 so the frozen reader and the migration stay tested);
  `--check` requires each of the 21 to equal its fresh re-encoding and exits 0.
  Old → new SHA-256 and sizes are in docs/scmb-format.md §11; the 13 design
  digests did not change, and the rendered/scheduled artifacts were regenerated
  byte-identically except the titleblock schema label (`schema v7`) and the
  refreshed greyscale proof.
- **Committed 10k fixture and bench verbs.** `examples/spine/spine-10k.scarpa`
  (+ `.json`, `scripts/spine_fixture.py`): a deterministic 10,000-instance
  building (9,542 `meet-partition` walls — the dominant type — plus office
  archetype families), pinned in `tests/spine_tests.blood`. New CLI verbs:
  `scarpa open`, `scarpa move-instance`, `scarpa bench BUILDING WORKLOAD`
  (`open | edit-type | move-instance | breakdown | undo | edits`; in-process
  `std.sys.Clock.now`). `scripts/performance-spine.ps1` records process wall
  and in-process rows separately; baseline `examples/spine/perf-spine-before.csv`.
- **Incremental family edits, undo by named edit, the change record.**
  `scarpa.families.apply_type_parameter_incremental` /
  `apply_move_instance_incremental` re-derive the affected host groups and
  splice them into the existing store; the candidate is bit-for-bit equal to
  the full `set_type_parameter` / `move_instance` rebuild. The affected set is
  found by reading every declared instance — **a subset re-derive by scan;
  there is no dependency graph**. `scarpa.spine.Session` (`apply` / `undo` /
  `redo`, in-memory history) refuses typed `UndoConflict` and changes nothing
  on refusal. `ChangeSummary.affected_ids` carries the exact changed instance
  ids from the edit itself (the incremental pass's list for `edit-type` and
  `move-instance`, the differing derived rows for a type-target `edit-layer`,
  the named element for an authored-element edit, none for a rename) — the
  change record `ChangeRecord {command, args, base_hash, result_hash,
  affected_ids}` is built from the summary, never from a whole-model diff of
  the two buildings.
- **Element record: a closed prototype, not wired in.** `src/record.blood`
  (`scarpa.record`) holds 15 public types (aspect-composed `ElementRecord`,
  kinds as data, a declarative exact i64 formula AST) and zero public
  functions; no source module imports it, `Building.types` is still the closed
  `scarpa.families.ElementType` enum and evaluation still matches on its
  variants; only `tests/record_tests.blood` reaches it. The cutover is
  remaining work with its own step — see
  [docs/element-record.md](docs/element-record.md).
- **Kernel boundary: declared only.** `docs/kernel-boundary.md` (FACT vs
  DECLARATION) and `src/kernel_boundary.blood` (pure Blood: generational
  `ShapeHandle`, ABI handshake, result-hash recipe, `KRN1` magic) with
  `tests/kernel_boundary_tests.blood`; nothing is linked or built and the
  kernel-host stays a separate program.
- **RQ-083 measurement and honest reading** (`examples/spine/rq083-edits-20.txt`,
  host shared with other workers, instrument named in the file): 20 consecutive
  edits (10 `edit-type`, each changing 9,542 instances; 10 `move-instance`,
  each changing one instance) → session p95 **206.6 / 217.4 / 220.2 ms** vs the
  ≤ 100 ms target: **NOT met** (about 2.1× over). Session p50 183.2 / 200.1 /
  184.8 ms vs full-rebuild control p50 209.7 / 238.1 / 227.4 ms — about
  **9–19 %** lower (12.6 / 16.0 / 18.7 % in these runs; 19.4 / 13.0 / 8.8 % in
  the Consultant's independent runs). Breakdown of one `edit-type`:
  design-hash-before 39.0 ms, incremental-apply 61.3 ms, validate-after-edit
  26.9 ms, design-hash-after 50.5 ms, full-rebuild 53.4 ms — on this edit the
  scoped derive is **slower** than a full derive, so the saving comes from
  skipping whole-model family validation; next levers: the two whole-model
  design hashes, validation, the whole-store clone / splice / reindex. A
  later per-kind print (`bench … edits`, run 4 in the evidence file, host
  busier) reports the mixed, edit-type and move-instance samples separately:
  mixed p50 218.1 / p95 244.7 ms; edit-type p50 239.3 / p95 262.3 ms (n = 10,
  each changing 9,542 instances); move-instance p50 195.3 / p95 226.0 ms
  (n = 10, each changing one instance). `bench … undo`:
  apply p50 187.6 ms, undo 183.6 ms, redo 180.6 ms.
- **Design evaluation.** The committed `docs/design-eval/phase10/report.json`
  is the **merged-tree recording** at merge commit `38c7543` (main `a824eda` +
  this branch): **57 checks — 57 PASS, 0 FAIL, 0 NOT IMPLEMENTED** (58 with
  `-SensitivityProbe`). Its 15 Phase 9 sheet goldens were re-pinned for the
  schema 7 titleblock: the titleblock now prints `schema v7` where the old
  goldens printed `schema v6`, so each golden differs from its predecessor in
  that one line of text only — 35 px each (0.001–0.002 % against the 0.10 %
  budget), checked box by box. AD-S9 accepts the printed schema version
  (`schema v\d+`, commit 52dd65e) and the refreshed greyscale proof is
  committed. The earlier schema-6 base report (`e114dc3e…`, 55 checks: 54
  PASS, 0 FAIL, 1 NOT IMPLEMENTED `P10-06`) was the branch's state before the
  merge with main; main added P10-13/P10-14 and made P10-06 PASS.
- **Validation.** `blood check --all-errors` ok; `blood lint src tests` 0
  findings; `BLOOD_TEST_COHORT=0` + `build/` on PATH, `blood test
  --all-reaching --engine native --timeout 600` → **348 of 348 passed** (exit 0). 13/13
  design digests unchanged (`tests/scmb_tests.blood`);
  `python scripts/scmb_v7_regenerate.py --check --exe build\scarpa-spine.exe`
  → 21 committed binaries checked, exit 0.
- **Honest limits.** No dependency graph (scan); incremental edits cover
  `edit-type` and `move-instance` only (a layer edit re-resolves the whole
  model); history is in memory only; RQ-083's ≤ 100 ms p95 target is not met;
  `scarpa.record` is a prototype with no cutover yet; the kernel boundary is
  a declaration with nothing linked; the committed design-eval report is the
  merged-tree recording (see above).
