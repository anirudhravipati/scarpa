# Scarpa

An agent-native architecture core written in [Blood](https://blood-lang.org/), formerly ArchSim.

**Core v2 establishes a contract before adding more kernels.** It separates source geometry, evaluated artifacts, materials, assemblies/interfaces, analysis inputs, and solver-run state. It is **not** a general building-physics, structural, daylight, or geometry-kernel package.

## What works in this branch

- Typed ECS-style components, IDs, per-kernel prerequisites, and validated lookup indexes.
- Versioned geometry/material programs, rectangular CSG with Z clipping, midpoint wave cells, face/edge topology, frames and outward normals.
- Preserved mesh and analytic spherical sources with explicit unsupported-evaluator diagnostics; no bounding-box masquerade.
- Ordered layer/reference assemblies, ports and declared interfaces. Atomic geometry/material transactions update coupled wall depth and aperture cutters together.
- Pure material distributions for thickness, material identity, and numeric properties, integrated at evaluated patches.
- Named scenarios, validated integer-step time-series compatibility, provenance, static 1D thermal/quantity reports, and separate typed solver-run state. Unsupported dynamic checkpoint claims are rejected explicitly.
- Version-2 deterministic journals with exact [replay](docs/journal-v2.md), prefix rejection, formula/hash divergence checks, and rollback of invalid edits.
- Native unit/integration tests and seeded property tests using pinned [Hemostat](https://github.com/anirudhravipati/hemostat).
- Core-owned in-memory Scene (`scarpa.scene`) over the shared evaluated data: view ontology (`Axonometric`, `TopProjection`, direction-named `DirectionalElevation`, reserved `Plan`/`Section` cut kinds), semantic face groups and material/layer roles, stable semantic item identity, palette, accuracy/caption facts and core-owned caption vocabulary. See [docs/scene.md](docs/scene.md).
- Typed public action SDK (`scarpa.sdk`): read queries over the model, evaluated geometry/patches, quantity reports, Scene and render; preview/commit candidate-building transactions (`edit-assembly` v1 and `rename-building` v1) with coarse read/commit capabilities, budgets and typed errors. The scripted inspector's atomic assembly edit and the CLI render diagnostic route through it. See [docs/sdk.md](docs/sdk.md).
- Deterministic orthographic SVG diagnostic renderer as a backend on the core Scene: `scarpa render BUILDING.json OUTPUT.svg [axonometric|top|elevation]`. See [docs/render.md](docs/render.md) and the committed examples under [`docs/renders/`](docs/renders/).

Read **[Core v2 contract and boundaries](docs/core-design-v2.md)** for what those statements actually mean and do not mean, and **[BUILD.md](BUILD.md)** for reproducible native commands and validation results.

## Examples

[`examples/insulated-wall.scarpa.json`](examples/insulated-wall.scarpa.json) is a benchmark fixture: one version-1 insulated wall with a window (5 m × 3 m; not an enclosed room, and its declared space is a boundary-list placeholder, not a room). Import converts it to typed v2 primitives:

- A 5 m × 3 m outer rectangular wall with negative-Y host datum and inward-growing layers.
- A physical 1.5 m × 1.4 m through-cut opening and a separate 24 mm `clear-glass` glazing infill layer: one homogeneous conductive layer used as a 1D conduction proxy, flush at the exterior datum, not a glazed-unit specification; no frame, sill, head, jamb or reveal is modelled.
- Ordered brick, 150 mm insulation, and lining, with the old area/cost/carbon hand checks preserved.
- A scripted inspector which atomically changes insulation to 200 mm and total wall depth from 262.5 mm to 312.5 mm, updating the outer prism and cutter in the same journal event.

[`examples/wave-field-roof.scarpa.json`](examples/wave-field-roof.scarpa.json) contains a synthetic 12 m × 8 m rectangular wave/material-field demo (`600 mm` amplitude, `4 m` period, `24 × 4` height cells). Its fields include a sinusoidal thickness distribution, striped neutral field materials (`field-material-a` ... `field-material-e`, "Field material A" ... "Field material E"), and a varying conductivity property. It explicitly uses projected `FixedEnvelope` semantics, not a claimed coupled construction build-up or a surveyed real building.

## Module map

| File | Responsibility |
| --- | --- |
| [`src/model.blood`](src/model.blood) | Building/site data, schema validation, design fingerprints, v1→v2 migration |
| [`src/ecs.blood`](src/ecs.blood) | Typed entities, component tables, and validated derived indexes |
| [`src/contracts.blood`](src/contracts.blood) | Frames, datums, assemblies, ports, relations, and instance fields |
| [`src/geometry.blood`](src/geometry.blood) | Source recipes, bounded backends, analytic points, topology, tolerances, and hashes |
| [`src/fields.blood`](src/fields.blood) | Pure scalar/material expressions and property provenance |
| [`src/relations.blood`](src/relations.blood) | Layer/reference, aperture, and physical interface validation |
| [`src/analysis.blood`](src/analysis.blood) | Scenarios, time-series inputs, budgets, solver state, and provenance |
| [`src/quantities.blood`](src/quantities.blood) | Field-integrated areas, volumes, cost/carbon, and static 1D transmission |
| [`src/examples.blood`](src/examples.blood) | Typed bounded example generation and analytic source sampling |
| [`src/agent.blood`](src/agent.blood) | Typed sense/move/wait/metric/program-edit services and journal payloads |
| [`src/controller.blood`](src/controller.blood) | Deterministic inspection ticks and strict replay |
| [`src/render.blood`](src/render.blood) | Deterministic orthographic SVG backend on the core Scene |
| [`src/scene.blood`](src/scene.blood) | Core-owned view-neutral Scene: faces, roles, identity, palette, caption facts and vocabulary |
| [`src/sdk.blood`](src/sdk.blood) | Typed public query/command SDK with preview/commit transactions and capabilities |
| [`src/main.blood`](src/main.blood) | Native load/save/report/run/replay/render CLI |

See also [`tests/core_tests.blood`](tests/core_tests.blood), [`tests/m2_tests.blood`](tests/m2_tests.blood), [`tests/v2_contract_tests.blood`](tests/v2_contract_tests.blood), [`tests/scene_tests.blood`](tests/scene_tests.blood), [`tests/sdk_tests.blood`](tests/sdk_tests.blood), [`tests/renderer_tests.blood`](tests/renderer_tests.blood), and [`tests/property_tests.blood`](tests/property_tests.blood).

## Explicit boundaries

The fast geometry path supports rectangular prisms, clipped Z intervals, and sampled height fields. Triangle meshes and analytic curved sources remain source geometry; unsupported evaluation is an error. Arbitrary curved solids, NURBS, manifold inference, watertight rooms, unsampled freeform CSG, general coupled spatial layer generation, and mixed-physics solvers are outside this branch.

Nominal scalar structural/material fields and declared interfaces are not approvals of design capacity. Static U/R and heat-flow outputs are not a claim about annual energy, thermal bridges, airflow, moisture, storage, stability, operating-code compliance, or certification. No viewer, structural/daylight kernel, IFC importer, or general simulation engine is introduced here. The diagnostic renderer is a static orthographic SVG snapshot of evaluated geometry and materials; it is not a photoreal renderer, interactive viewer, or solver result.

The earlier [`docs/system-design-v0.md`](docs/system-design-v0.md) and [`docs/state-of-affairs.md`](docs/state-of-affairs.md) record project background, not the claims of the present implementation.
