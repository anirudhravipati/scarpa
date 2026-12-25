# Inspection journal: version 2

The journal records the deterministic inspection round, not arbitrary scripts or live state exported as if it were a replay. Schema `2` is separate from the version-1 building-migration convention.

Every entry has `schema_version`, `start_tick` and ordered events. Events have a one-based sequence, integer tick, stable agent ID, and effect payload.

| Effect | Meaning |
| --- | --- |
| `Sense` | A recomputed boundary ID and opaque U-value from shared typed components |
| `Move` | An integer-micrometre position, checked against the supported primitive envelope |
| `Wait` | A simulated integer duration; no operating-system sleep |
| `EmitMetric` | The deterministic metric supplied by the scripted program |
| `EditAssembly` | Outer/cutter geometry-node formulas, target material-field formula, layer policy, and evaluated mesh/volume hashes |
| `EditGeometry` / `EditMaterialFormula` | Standalone versioned formula/form fingerprint effects, also validated before committing |
| Final `Sense` | The recomputed value after the atomic assembly edit |

The fixed inspection round is six events: sense → move → wait → metric → assembly edit → sense. Geometry meshes or triangles are not embedded in the journal. The stable formula node IDs and program versions are journaled instead, together with the atomic material and layer-reference edit. The inspector updates both the wall substrate and opening cutters so coupled thickness and aperture depth stay consistent.

Replay requires the **original component-backed building**, a completed six-event journal, and a final inspection `Sense` through `start_tick + 5`. The tick interval must not overflow. One fixed scripted inspector is supported; multi-agent scheduling is not inferred. An empty, incomplete (1-, 3-, or 5-event), or otherwise partial journal is not a completed inspection and must not be replayed as one.

Each effect recomputes its result and compares tick, order, actor, formula, reading and hashes before committing. A mismatch stops the operation without committing that effect. The consumed event vector and the replayed building/journal are compared exactly. No-op ticks after the round add no events; six and twenty initial tick requests produce the same complete journal.

`ProgramEdit` validates a candidate world before it commits and logs the event. An inconsistent standalone geometry/material edit, duplicate node, bad layer reference or mismatched depth fails without changing the world. Hash comparisons are deterministic replay fingerprints, not a cryptographic trust/authorization system. The scripted inspector supports one bounded edit round per nominal building: a repeated `scarpa.sim.run` on an already-edited stack returns a named `Unsupported` error (`repeated inspection edit`) instead of silently resetting to nominal values. A building without exactly one scripted inspector is also an explicit unsupported capability. The public JSON route is `scarpa.sim.Journal.from_json` (single `validate_journal` implementation) and `scarpa.sim.replay_json`, which decodes through that route and runs replay. `scarpa.cli.load_journal_diagnostic` reads a file and delegates to `Journal.from_json` for fixture/programmatic diagnostics. Native CLI run/replay diagnostics include detailed feature/detail messages for missing inspectors and repeated edits, plus malformed journal JSON byte/field/expected/found context attributed to the actual journal path; model/divergence replay diagnostics name both the building and journal paths.

Exact replay demonstrates that the named native program reconstructs the same typed model and events. It is not a proof of physical convergence, architectural validity, transient-simulation correctness, or cross-compiler/engine parity.

See [Core v2 contract and boundaries](core-design-v2.md), the implementation in `src/agent.blood` and `src/controller.blood`, and `tests/replay_completion_tests.blood` for the prefix gate.
