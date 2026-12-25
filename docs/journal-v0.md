# Inspection journal: version 1

A journal contains `schema_version`, `start_tick`, and ordered `events`. Each event has a one-based `sequence`, integer `tick`, stable `agent_id`, and an `effect` tagged union. Effects are journaled results, not arbitrary code:

| Effect tag | Payload |
| --- | --- |
| `Sense` | a `Reading` containing the recomputed boundary ID and opaque U-value |
| `Move` | the resulting integer-micrometre `Point3` |
| `Wait` | simulated tick duration only |
| `ModifyBoundary` | boundary ID, zero-based layer index, resulting thickness in µm |
| `EmitMetric` | metric name and exact numeric result supplied by the scripted action |

Replay consumes the **original** Building primitives plus this journal. It re-executes the deterministic inspection program through the same effect layers and compares every resulting event with the corresponding recorded event. Journal events outside the active replay range, non-contiguous sequences, non-monotonic ticks, unexpected effect values, missing readings, and truncated journals are failures. Later no-op ticks are not part of the journal; replaying a six-event round therefore produces the same modified building and six events regardless of whether the original invocation requested six or twenty ticks.

The journal is not yet a content-addressed content store nor a hash chain. JSON is the versioned import/export boundary; semantic validation and effect equality provide replay validation. It records five first-class actions, not arbitrary side effects. Cost, carbon and thermal material values stay in the same primitive store.
