# ArchSim system design v0 — shared primitives

**Decision this captures:** agents and roles are wrappers. The system is built around **one primitive model of the built world**, and every layer — appearance, engineering sims, and agents — is a different *view or computation over the same primitives*. A wall is defined once, with geometry and material, and that single definition is what gets rendered, structurally/thermally evaluated, perceived, and acted on. Target user: architect + engineer.

## 1. The primitive store

Everything in the world is a typed entity in one store, addressed by stable IDs. No per-tool models, no per-layer conversions.

```
Building
 ├─ Space        (bounded volume; topology = list of boundary IDs)
 ├─ Boundary     (wall, slab, roof, partition — a surface with thickness)
 │    ├─ geometry: profile polygon + extrusion + position
 │    ├─ layers:   ordered list of MaterialLayer
 │    └─ openings: [Opening]
 ├─ Opening      (door, window — a hole in a Boundary, with its own layers)
 ├─ Material     (physical property set, see below)
 ├─ Environment  (location, orientation, weather, sun path, ground)
 └─ Agent        (wrapper: primitive + behavior, see §4)
```

**Material** carries the union of what each kernel needs — definition once, used by all:

| Field | Used by |
|---|---|
| name, density, specific heat, thermal mass class | energy / thermal kernel |
| thermal conductivity, thickness (from layer) | U-value, energy kernel |
| compressive/tensile strength, elastic modulus, density | structural kernel |
| reflectance (visible), emissivity, roughness, color, texture ref | appearance kernel |
| transmittance (visible + solar), refractive index | daylight kernel (only valid on glazing materials) |
| cost per unit area, embodied carbon | quantity takeoff / engineering reporting |

A **wall**, then, is one object — geometry (profile + extrusion) plus an ordered stack of material layers (e.g. 120 mm brick + 50 mm mineral wool + 12.5 mm plasterboard) plus openings — and nothing else is needed to produce all downstream layers.

## 2. Derived views, not derived models

Each layer of the original four is a **pure function from the store to its own working form**, recomputable on demand:

- **Appearance kernel:** geometry + optical fields → render mesh (triangulation, normals, UVs) and material shading parameters. For v0 this is a simple lit 2D plan or extruded 2.5D view, in the WASM viewer.
- **Structural kernel:** boundaries + strength/modulus/density → member model (spans, supports, self-weight, load paths) with simplified checks (slenderness, bearing, deflection) — explicitly rule-of-thumb sizing, not FEA.
- **Energy kernel:** spaces + layer stack → per-boundary U-value (Σ thickness/conductivity + surface resistances), thermal mass, infiltration from openings, then a simple steady-state or RC thermal network per space; solar gain from environment + transmittance.
- **Daylight kernel:** openings + transmittance + sun position → aperture flux, daylight factor/grid per space (Radiance-class physics later, simplified luminaire/daylight model first).
- **Quantity kernel:** geometry + layers + cost/carbon fields → areas, volumes, cost, embodied carbon for the engineer's report.

Key property: editing the wall once invalidates and recomputes all views. There is no second model to sync.

## 3. Agent layer = wrapper over the same store

An **agent** is a primitive too: an entity with a position in a space, a goal, and a behavior. Behavior is an effect-typed program, not a fixed role class.

```
Agent {
  id, space_id, position, goal state, blackboard (small key/value memory),
  perceive: senses nearest boundaries/openings/other agents via the store,
  effects: Move, Sense, Wait, ModifyBoundary, Report, EmitMetric
}
```

- **Effects go through the same engine**: `SenseBoundary(id)` returns the *same* material/geometry data the energy kernel uses; `ModifyBoundary(id, edit)` writes the store, which invalidates derived views. The architect-agent and the occupant-agent literally touch one wall object.
- Roles ("occupant", "inspector", "architect", "engineer") are just behavior presets and permission sets over effects — a wrapper, not a separate hierarchy.
- The engine ticks deterministically, logs every effect and store mutation in an **event-sourced journal**, and can replay any run.

## 4. Blood realization

- **One native engine lib** (`archsim-core`): store, kernels, agent VM, journal. Deterministic integer/fixed-point arithmetic for ticks.
- **Effects match Blood's typed effects**: agent actions declared as effects with handlers, so `sense`/`move`/`modify`/`emit` are enforced in the type of each behavior program — the agent contract is checked at compile time, not by convention.
- **Memory safety without GC** gives predictable per-tick cost with thousands of agents; **native + WASM** builds mean the same core runs headless (engineering batch) and inside the browser viewer.
- **Viewer** is a thin WASM client: reads store snapshots + journal, renders plan view and metrics, can step or scrub time.

## 5. Scope guards for v0

- 2D plan + 2.5D extrusion; no curved geometry.
- Structural = simplified member checks; daylight = simplified flux/daylight factor. Full FEM/CFD/Radiance explicitly out.
- Native rule agents first; LLM-driven agents later as an optional behavior backend.
- IFC import later; custom JSON schema for the store first.
