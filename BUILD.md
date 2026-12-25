# Building and verifying Scarpa Core v2

This is the build guide for `feature/scarpa-phase0-foundation`. It documents the current bounded implementation, not a general engineering simulator. For the authoritative capabilities and migration limits, read [Core v2 contract and boundaries](docs/core-design-v2.md); for the core Scene see [docs/scene.md](docs/scene.md), for the SVG backend [docs/render.md](docs/render.md) and for the public query/command surface [docs/sdk.md](docs/sdk.md).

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

A native build needs the LLVM and Windows SDK import-library toolchain. `blood check` alone is not proof that a native executable links or runs. No Rust toolchain, C package manager, viewer SDK, or engineering solver SDK is used.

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
blood test --all-reaching

# Explicit lint of current implementation and test files.
blood lint src tests

# Native CLI.
New-Item -ItemType Directory -Force build
blood build -o build/scarpa-phase0.exe
```

Do not substitute the VM test engine for the native suite: this branch uses host-backed shared world state and deterministic native effects. WebAssembly and other compiler/toolchain versions are not part of the validation claim.

## CLI

The commands operate on building JSON. Version-1 rectangular inputs are migrated explicitly; saved buildings are schema version 2.

```powershell
# Report the bundled v1 wall after explicit migration.
blood run -- examples/insulated-wall.scarpa.json

# Use the built executable.
.\build\scarpa-phase0.exe help
.\build\scarpa-phase0.exe load examples\insulated-wall.scarpa.json build\wall-v2.scarpa.json

# Six-event inspection: Sense, Move, Wait, metric, atomic assembly edit, Sense.
.\build\scarpa-phase0.exe run examples\insulated-wall.scarpa.json build\journal.scarpa.json build\after.scarpa.json

# Re-solve from the original building and compare the complete replay.
.\build\scarpa-phase0.exe replay build\wall-v2.scarpa.json build\journal.scarpa.json build\replayed-journal.scarpa.json build\replayed-after.scarpa.json

# Generate and then reload the synthetic wave-field roof fixture (rectangle + wave/material fields).
.\build\scarpa-phase0.exe example wave-field-roof examples\wave-field-roof.scarpa.json
.\build\scarpa-phase0.exe examples\wave-field-roof.scarpa.json

# Deterministic orthographic SVG diagnostic of the evaluated model on the core Scene.
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-axonometric.svg
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-top.svg top
.\build\scarpa-phase0.exe render examples\insulated-wall.scarpa.json build\wall-elevation.svg elevation
.\build\scarpa-phase0.exe render build\after.scarpa.json build\wall-after-axonometric.svg axonometric
.\build\scarpa-phase0.exe render examples\wave-field-roof.scarpa.json build\wave-field-axonometric.svg
```

`load BUILDING.json [SAVED.json]` validates and optionally saves. `run BUILDING.json JOURNAL.json SAVED.json` executes the inspection. `replay BUILDING.json JOURNAL.json REPLAYED.json SAVED.json` recreates geometry/material effects and checks every actor, tick, sequence, formula, reading, and fingerprint. `render BUILDING.json OUTPUT.svg [axonometric|top|elevation]` writes a fixed-size deterministic orthographic SVG of the evaluated geometry and material fields through the core Scene. `top` is the uncut straight-down TopProjection (not a plan cut); `elevation` is the direction −Y view (south side when +Y is north); `plan` and `section` are reserved cut view kinds that fail typed as not implemented (exit 1, clear stderr diagnostic, no output file); unknown view names such as the old `front` return usage error 2. See [Diagnostic renderer](docs/render.md) for scope, layout, colour key, the deliberate view-vocabulary change and committed examples under `docs/renders/`.

A valid journal is a completed deterministic inspection round, not an accepted prefix. It must contain the full event sequence generated by that round. A partial or empty journal is not a replayable checkpoint. Subsequent no-op ticks do not add events or change the exact replay result. The scripted inspector is one bounded edit round per nominal building; a second run on an already-edited stack is explicitly rejected as `Unsupported` (fresh nominal building required), and buildings without exactly one scripted inspector are unsupported. Native run/replay errors preserve the detailed model reason in stderr. Malformed journal JSON diagnostics name the actual journal path with byte/field/expected/found details; replay/model diagnostics name both building and journal paths.

Saving replaces the named output file. Use separate paths for original, modified, and replayed artifacts. Help/report return `0`; invalid command or argument counts return `2`; file I/O, malformed JSON, and model or evaluator failures use Blood's native failure status (`1` on this machine).

For a multi-scenario building, use `quantity_report_for_scenario` at the API layer. The CLI enumerates scenarios explicitly; `quantity_report` without a scenario name deliberately rejects ambiguous input.

## Units and semantics

- Integer micrometres for coordinates, profiles, extrusions, layer thicknesses, and opening positions. `1_000_000 µm = 1 m`; +Z is up. The supported bounded domain is `±10^15 µm`, heights/positive dimensions up to `10^15 µm`; source transforms, opening extents/overlap, instance grids and bounds are range-checked before addition or rotation. Local frames support `CounterclockwiseFromLocalX` only; `ClockwiseFromNorth` local frames reject explicitly, while `Site` metadata may retain clockwise orientation. Layer base/uniform thicknesses are bounded and coupled totals checked with `Unsupported` on overflow; instance grid origins/steps and extreme placements are validated at load (zero counts invalid; counts are unsigned).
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

## Checkpoint validation — 2026-12-25

The current working implementation was validated before the checkpoint commit:

- `blood check --all-errors` → `ok: check`.
- `blood test --all-reaching` (with `BLOOD_NO_VERDICT_CACHE=1`) → **65 of 65 passed** (`listed=0 picked=65 executed=65 passed=65 failed=0 skipped=0 refused=0`), including `tests/contract_fix_tests.blood`, `tests/opening_bounds_tests.blood`, `tests/hardening_contract_tests.blood`, `tests/cli_simulation_tests.blood`, and the Hemostat property tests pinned at `88920b37b4d49ffcb9f0023375c912fa30352205`.
- Full-file `blood lint`, including examples and property/contract tests → **0 findings**.
- Native `blood build -o build/scarpa-phase0.exe` → `ok: built scarpa.cli.main`.
- Native typed wave-field roof generation and reload succeeded; its 12 m × 8 m projected footprint, 96 positive height cells and integrated material-field quantities were validated.
- Native run/replay produced byte-identical journal and modified-building JSON. Empty and truncated journals were rejected.
- Native CLI smoke checks: `help=0`, unknown command with operand `=2`, malformed building JSON `=1`. Model-error diagnostics include detailed construction, validation, quantity-report or save-validation messages. Malformed JSON diagnostics preserve byte/field/expected/found payloads; oversized coordinate and instance-offset inputs are rejected before arithmetic. Native run/replay report missing/repeated inspectors and malformed journal JSON/structure with details. Repeated scripted edits on an already-edited stack return an explicit `Unsupported` one-shot-inspection error; empty/truncated journals fail replay. Instance report preflights samples before writing quantities and reports detailed `scarpa invalid model in instance sample` errors without partial stdout. `scarpa.sim.Journal.from_json` and `scarpa.sim.replay_json` form the public JSON journal route used by native replay; `scarpa.cli.load_journal_diagnostic` is a file wrapper over the same typed parser.
- Direct native probes on serialized models: v2 opening `min_u`, `min_v`, `width`, and `min_u + width` overflow values exit `1` with `unreasonable opening bounds` and no trap; oversized wave rectangles and instance bounds exit `1` with bounded-coordinate diagnostics; repeated-edit exit `1` includes the one-shot reason; missing-inspector run/replay exit `1` includes the `requires exactly one agent` reason. A 10/10 native probe pass verified v1/v2 huge layer bases, 1e300 thickness constant, cumulative layer-total overflow, clockwise-from-north local frame rejection, instance grid origin/row-step/column-step bounds, frame-shift instance sampling detail with empty stdout, and schema-invalid journal diagnostics. Additional contract probes → **10/10 passed**: extreme v1 outdoor and v2 indoor/outdoor temperatures reject before subtraction, v1 `-25°C` outdoor/`-12°C` ground remain valid, journal diagnostics attribute malformed JSON and schema errors to the journal path, the larger unattributed-void opening case exits `1` as typed unsupported, compensated grid limits remain valid, and zero scenarios with a thermal condition reference reject. Two valid opening cuts report `gross = opening + opaque` in the native suite.

For reproducibility without network access to dependencies, use the pinned Git test dependencies in `package.lock` and the toolchain versions above. These results are local native evidence, not a claim of external CI, certification, or general engineering-solver coverage.
