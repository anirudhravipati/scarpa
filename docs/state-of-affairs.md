# State of affairs: simulating architecture before construction

**Short version:** Pre-construction "simulation" of architecture is not one practice but four mostly separate layers, each with its own toolchain: **geometry** (CAD → BIM), **appearance** (renders → game engines/VR), **physical performance** (energy, daylight, structure, airflow), and **human behavior** (agent-based pedestrian sims, later digital twins). Models are hand-built by humans in GUI tools, run in batch, and read as reports. The emerging AI layer (generative floor plans, LLM design assistants) bolts assistants onto those same human-centric tools. Nothing today is *agent-native*: agents (occupants, reviewers, planners) are not first-class, persistent, effect-typed entities in the model. That is the opening.

## 1. Geometry and documentation: CAD → BIM

- Drafting tools (AutoCAD) digitized the drawing board; BIM (Revit, Archicad, Vectorworks) turned drawings into a **parametric object model** — walls, doors, slabs with properties and relationships, from which plans, sections, schedules and quantities are derived.
- Interchange is file-based and lossy: **IFC** is the open schema, but in practice each tool round-trips through its own dialect. BIM models are authored once, by specialists, and are expensive to keep live.
- Parametric/procedural design (Grasshopper, Dynamo, CityEngine) adds rule-generated geometry — the closest existing precedent to "the model writes itself", but the rules are still authored by humans as static graphs.

## 2. Appearance: renders → real-time engines → VR/AR

- Offline renderers (V-Ray, Corona) and real-time visualization (Lumion, Enscape, Twinmotion) produce stills and fly-throughs for client presentation.
- Game engines (Unreal, Unity) added interactive walkthroughs; VR headsets added presence and scale-perception reviews. See reviews of BIM↔VR integration ([Shehadeh 2025](https://pmc.ncbi.nlm.nih.gov/articles/PMC11870248/), [Safikhani 2022](https://www.tandfonline.com/doi/full/10.1080/17538947.2022.2038291)).
- Limit: these simulate *looking at* the building, not *using* it. Human-driven camera only.

## 3. Physical performance: engineering sims

- Energy/thermal (EnergyPlus, IESVE), daylight (Radiance), structure (SAP2000, ETABS), airflow (CFD). High fidelity, narrow domains, each with its own model preparation craft.
- Digital twins extend this from design-time into operation: a virtual replica kept in sync with the built asset via sensors ([Autodesk](https://www.autodesk.com/design-make/articles/what-is-a-digital-twin), [BIM data flow with AR/VR](https://www.sciencedirect.com/science/article/abs/pii/S0926580521005057)). Mostly used post-construction.

## 4. Human behavior: agent-based simulation

- **This is the layer closest to the agent-native idea.** Pedestrian/crowd sims (AnyLogic Pedestrian Library, MassMotion, Legion) place goal-driven agents inside a building model to measure flow, congestion, queues, evacuation and capacity ([AnyLogic](https://www.anylogic.com/features/libraries/pedestrian-library/), [MassMotion](https://www.oasys-software.com/products/pedestrian-simulation-software/massmotion/), [Legion review](https://www.aecbytes.com/feature/2018/Legion-PedestrianSimulation.html)).
- Agents follow rules/social-force models or choose routes toward goals; outputs are heatmaps, densities, times. Research versions test layouts against visitor behavior ([gallery example](https://www.anylogic.com/resources/case-studies/the-ametria-project-using-pedestrian-library-to-create-a-new-look-for-an-art-gallery/), [Pluchino 2014](https://www.jasss.org/17/1/16.html)).
- Limits: agents are **behavioral automatons**, not reasoning agents. They don't communicate in language, hold goals beyond waypoint selection, remember, use tools, or coordinate. Authoring is again GUI-and-batch.

## 5. The new AI layer: generative design and assistants

- Generative tools (Autodesk Forma, Maket, Finch, TestFit, Snaptrude, qbiq) produce floor-plan variants from a brief, sometimes called "agents" in marketing ([Chaos 2026](https://blog.chaos.com/ai-tools-for-architects), [Snaptrude note](https://fast.io/resources/best-ai-floor-plan-generators-2026/)).
- LLM assistants critique layouts, draft documents, or drive tools through plugins. Useful, but the agent is a *copilot outside the model* — it doesn't live in the simulation or persist inside it.

## What "agent-native" would mean (and where the gap is)

An agent-native simulator of architecture would invert the current model:

1. **Agents are the primitives** — occupants, guides, inspectors, planners, each a persistent entity with a goal, memory, perception of the space, and typed effects (move, sense, speak, wait, collaborate), not a waypoint automaton or a one-shot LLM call.
2. **The simulation is headless and scriptable** — deterministic tick loop, event-sourced log, full replay, machine-readable state. Agents can be stepped by code, not by a human clicking a GUI.
3. **The building is data, not a drawing** — a spatial model (rooms, portals, surfaces, capacities, waypoints) that agents perceive and act on directly.
4. **Performance is native** — thousands of agents ticked in real time, with the option to embed viewers rather than being one.

Layers 1–3 today each do a slice of this; none unifies it. The clearest unoccupied position is **layer 4 rebuilt as an agent runtime**, borrowing BIM/IFC only for geometry import.

## Why Blood is a plausible host

From [blood-lang.org](https://blood-lang.org/) and [anomalyco/blood](https://github.com/anomalyco/blood):

- **Memory-safe at compile time, no GC, no lifetime annotations** — safe, predictable per-tick cost with no GC pauses in a real-time loop.
- **Native + WebAssembly output** — the same engine can run headless on a server and inside a browser viewer.
- **Typed effects** (I/O, blocking, suspension in the type) — an unusually good fit for agent semantics: "move", "sense", "wait", "speak" can be declared effects an agent handler interprets, which is basically an agent runtime's contract.
- Incremental checks and a native UI library for the viewer. ([Deep dive](https://flaviocopes.com/blood/))
- **Caveats:** Blood is a brand-new public project, ecosystem is thin, and there is no existing 3D/physics/IFC library. Starting in 2D with a custom spatial model is the realistic scope.
