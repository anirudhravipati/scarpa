# Scarpa Paper Loop — refocus (worktree `feature/paper-loop`)

Scarpa is being refocused from a building-model/BIM core to the **two-way translator between
paper and a computable 2D plan** in the AutoCAD idiom. We are **not replacing AutoCAD, we are
encompassing and bypassing it**: AutoCAD is the incumbent paper/DWG representation and the manual
drafting loop; Scarpa reads and writes that world, and the agent does the lossy transcription,
reconciliation and checking between paper and the exact plan model.

- **Withdraw from the Revit/BIM aspect.** Building types/families, assemblies, thermal,
  schedules, IFC depth and the 3D building viewer are frozen, not extended.
- **Scope of this phase:** AutoCAD-like 2D plans — linework, drawing layers, blocks, text,
  dimensions, hatches, sheets/layouts, DXF/DWG exchange.
- **The agent is the translator; the architect is the controller.** The machine proposes;
  the architect confirms. Agent output is `PROPOSED` / `ESTIMATE` until confirmed and never
  counts, hashes or prints on an issued sheet.
- **The sensor is deterministic geometry, not a vision LLM.** Coordinates, intersections,
  lengths, areas, residuals and diffs are measured/computed by Blood and Rust. An LLM may
  name, explain or propose over exact entity ids, and never supplies a number the kernel can
  compute.
- **The paper is the world frame.** Cameras (phone relay, laptop webcam, overhead webcam) are
  interchangeable relays over local WiFi in the LocalSend spirit; all sensing lands in paper
  millimetres. An LLM's native vision is not an adequate sensor.
- **Stack: Blood + Rust for everything.** Blood is the authority (plan model, exact geometry,
  commands, register, SVG/plot, tests); Rust owns pixels, sensing, relay, viewport and the
  eval harness. No Python test harness for the new loop.

## The loop

```
PAPER (sketch, PDF, scan, DXF/DWG, redline)
   │  deterministic sensor (Rust): vector parse or raster measure + exact fit + residual
   ▼
SENSED DRAWING (measured primitives + pairwise intersection report + calibration provenance)
   │  Blood plan kernel: PROPOSED imported, exact 2D operations, movement/consequence
   ▼
PLAN MODEL (confirmed exact entities, layers, blocks, text, dimensions, hatches, sheets)
   │  feedback (Blood): count/measure/intersect/diff/checks; not claimed where uncomputed
   ▼
PAPER OUT (SVG/PDF plot at scale, DXF/DWG out, viewer) ──▶ mark up ──▶ PAPER again
```

## v0 slice (this milestone)

A complete vertical slice with fast Blood + Rust loops:

1. **Rust `loop/sense` crate (`scarpa-sense`)** — deterministic sensor:
   - `scarpa-sense dxf IN.dxf OUT.sensed.json` (ASCII DXF: LINE, LWPOLYLINE, ARC, CIRCLE,
     TEXT, layer names; integer micrometre paper coordinates);
   - `scarpa-sense synthetic OUT.png OUT.truth.json` (deterministic synthetic plan sheet with
     known ground truth, optional skew/noise);
   - `scarpa-sense image IN.png --paper 420x297 --out OUT.sensed.json` (paper zombie: paper
     corner detection → homography → binarise → stroke tracing → line fit → residual; no LLM,
     no network);
   - unit/integration tests in Rust.
2. **Blood package `loop/` (`scarpa-loop`)** — the plan authority:
   - `exact2d.blood`: exact 128-bit-limb orientation predicates, segment/line-arc-circle
     intersection, containment, measurement and trim. (A full planar arrangement / incidence
     graph, snap candidates and incremental move/diff are deferred; v0 reports the pairwise
     intersections among confirmed entities.)
   - `plan.blood`: PlanDocument (layers, entities with `state: confirmed|proposed` and
     provenance/register), pure plan commands, binary `.scarpa` wrappers and JSON debug export
     (`scarpa.plan/1`);
   - `scmb_plan.blood`: SCMB v1 plan schema 8 binary codec for the authored `.scarpa` plan file
     (CRC-32C, string table, strict canonical decode, typed refusals; `plan-file-format.md`);
   - `import-sensed`: sensed primitives become `PROPOSED` entities;
   - `accept`: confirm proposed entities; `move`/`add-line` commands with exact consequence;
   - `report`: counts, register line, lengths/areas, intersection graph summary;
   - `svg.blood`: plan → deterministic SVG plot at scale (A3/A4 paper, layers, lineweights,
     PROPOSED ghost overlay; PROPOSED never prints as issued);
   - Blood tests for the kernel and the document.
3. **Rust `loop/eval` crate (`scarpa-eval`)** — the eval/E2E harness in Rust:
   - drives the full loop on scenarios (generate → sense → import → accept → move → render);
   - asserts exact predicates, geometry tolerances, register counts, determinism (byte-equal
     re-runs), timings; writes a JSON report and exits non-zero on failure.
4. **Research docs under `docs/research/`**:
   - `autocad/` — the comprehensive AutoCAD operations, UI affordances and must-support list;
   - `rendering.md` — high-performance 2D/plan rendering research (Blender/Vello/lyon and
     friends, analytic AA, retained buffers, GPU picking);
   - `exact-geometry.md` — exact predicates/arrangements, DXF/PDF/raster vectorisation methods,
     calibration/homography, evaluation.
   - `testing-harness.md` — fast Blood + Rust evaluation/E2E approach.

## Non-negotiables (honesty register)

- Every model object is `confirmed` or `proposed`; `proposed` is never counted as issued
  geometry, hashed into a design digest, or printed on an issued sheet (the plot may show it as
  a distinct ghost annotation clearly labelled `PROPOSED`).
- Sensed geometry carries its calibration and residual: `paper: calibration: known|unclaimed`;
  each entity has `residual_um`. No silent `1:100` assumption.
- Register line vocabulary: `FACTS k / DERIVED n / ESTIMATES e / PROPOSED p / not claimed`.
- No LLM/VLM in the measurement path. No cloud calls in v0.
- Same input → byte-identical output (SVG, `.scarpa` binary plan, JSON debug export, sensed drawing).

North-star: consulted — register vocabulary, `PROPOSED`/`not claimed` honesty, capability
boundaries (sensor limits, uncalibrated paper), and what an output claims.
