# Scarpa

An agent-native simulator of the built environment, written in [Blood](https://blood-lang.org/).

(Formerly ArchSim.)

**Premise:** geometry, appearance, and engineering simulations share **one primitive model**.
A wall is defined once — geometry plus an ordered stack of material layers plus openings —
and every layer of the system is a *derived view* over that same definition.

## Prototype: `scarpa-core`

This branch implements the small, reviewable v0 core:

- A typed, validated store for `Building`, `Space`, `Boundary`, `Opening`, `Material`,
  `Environment`, and `Agent`.
- Derived wall areas, layer volumes, material cost, embodied carbon, and steady-state U-values.
- Stable JSON load/save for the complete building and its event journal.
- Deterministic, six-tick inspection agents using the effect services `Sense`, `Move`, `Wait`,
  `ModifyBoundary`, and `EmitMetric`.
- An ordered, event-sourced journal with exact replay and divergence rejection.
- Seven native Blood unit/integration tests.

The bundled [insulated-wall example](examples/insulated-wall.scarpa.json) has a 5 m × 3 m wall,
three material layers, and a 1.5 m × 1.4 m glazed window. Its initial opaque U-value is
approximately `0.21572253 W/(m²·K)`. Quantities derive from the same primitive state that the
inspection agent senses and modifies.

Coordinates and thicknesses use integer micrometres (`1,000,000 = 1 m`), with Z up. These are
v0 quantities, not a general meshing, finite-element, daylight, or whole-building heat engine.
See [BUILD.md](BUILD.md) for setup, commands, numerical results, validation, and limits.

## Module map

- [`src/model.blood`](src/model.blood) — primitives, validation, IDs, and building JSON.
- [`src/quantities.blood`](src/quantities.blood) — wall thermal and quantity reports.
- [`src/agent.blood`](src/agent.blood) — five effect services and journal-aware layers.
- [`src/controller.blood`](src/controller.blood) — sequential ticks and strict journal replay.
- [`src/main.blood`](src/main.blood) — CLI host I/O, report, load/save, run, and replay commands.
- [`examples/insulated-wall.scarpa.json`](examples/insulated-wall.scarpa.json) — one complete building.
- [`tests/core_tests.blood`](tests/core_tests.blood) — executable behavior and numerical checks.
- [`docs/journal-v0.md`](docs/journal-v0.md) — journal representation and replay guarantees.
- [`docs/system-design-v0.md`](docs/system-design-v0.md) and [`docs/state-of-affairs.md`](docs/state-of-affairs.md)
  — the project’s agreed context and design.

The effects share one owner of the building, agent state, and journal; there is no second wall
model to synchronize. Agent actions execute sequentially in stable array order. Wait is simulated
time, not sleep. Replay recomputes each effect from the original primitives and compares its
sequence, tick, agent, and payload rather than accepting a saved state snapshot as evidence.

## v0 boundaries

One scripted inspection behavior is implemented. Geometry validation supports the documented
axis-aligned extrusion case. Openings are width/height apertures for quantities, not geometric
cuts. No viewer, structural/daylight kernel, network service, or IFC support is introduced.
