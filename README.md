# Scarpa

An agent-native simulator of the built environment, written in [Blood](https://blood-lang.org/).

(Formerly ArchSim.)

**Premise:** geometry, appearance, and engineering simulations share **one primitive model**.
A wall is defined once — geometry plus an ordered stack of material layers plus openings —
and every layer of the system is a *derived view* over that same definition:

- **Appearance kernel** — geometry + optical fields → render mesh and shading parameters.
- **Structural kernel** — strength/modulus/density → simplified member, span, and deflection checks.
- **Energy kernel** — layer stack → U-values, thermal mass, RC thermal network per space.
- **Daylight kernel** — openings + transmittance + sun position → aperture flux / daylight factor.
- **Quantity kernel** — geometry + layers + cost/carbon fields → areas, volumes, cost, embodied carbon.
- **Agent layer** — agents are wrappers over the same store, with effect-typed actions
  (`Sense`, `Move`, `Wait`, `ModifyBoundary`, `Report`) executed deterministically and logged
  in an event-sourced journal with full replay.

Editing a primitive once invalidates and recomputes all views. There is no second model to sync.

Target user: **architect + engineer**.

## Layout

- `docs/state-of-affairs.md` — how architecture is simulated before construction today.
- `docs/system-design-v0.md` — the primitive store, kernels, agent model, and Blood mapping.
- `src/` — the core engine (`archsim-core`), in Blood. Coming next.

## Scope guards for v0

- 2D plan + 2.5D extrusion; no curved geometry.
- Structural and daylight checks are simplified (rule-of-thumb), not FEA or Radiance.
- Native rule agents first; LLM-driven agents later as an optional behavior backend.
- Custom JSON schema first; IFC import later.

## Status

Project initialized. Next: `archsim-core` — primitive store, effect-typed agent engine,
deterministic journal, and a minimal WASM plan viewer.
