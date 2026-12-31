# Product

<!-- impeccable:product-schema 1 -->

## Platform

Windows desktop first (native), cross-platform later (macOS/Linux). Phone relay (camera/mic) over local WiFi later.

## Stack

Blood (document model, exact 2D geometry, command registry/envelope, register, `.scarpa` binary persistence, SVG/PDF/DXF output, tests/eval) + Rust (gpui native application shell, 2D plan viewport and rendering, sensor, relay, eval harness). No web/JS stack; no Python in the new loop.

## Users

Small architecture practices (1–5 people) making AutoCAD-style 2D building plans: plans, sections, elevations, schedules and sheets for houses and small commercial fit-outs. They work at a desk with paper, sketches, PDFs and existing DXF drawings, and with clients who expect a proper drawing set.

## Product Purpose

Scarpa is the two-way translator between paper and a computable 2D plan. The architect stays the controller; the agent is the translator. It turns paper (sketch, PDF, scan, DXF) into a plan model without re-drawing it by hand, makes the drawing's consequences computable and checkable, and prints back a drawing the architect can hold, mark up and feed back in.

## Positioning

Cybernetics of the plan loop: the agent proposes, the architect confirms; every claim carries a register (FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed); the sensor is deterministic geometry, never a vision LLM; every operation the human can do is a command the agent can call too. Scarpa encompasses the AutoCAD world by reading/writing its plan idioms (DXF, layers, blocks, dimensions, layouts, plotting) and bypasses the manual transcription and checking loop.

## Operating Context

Desk work on A4–A0 sheets at real building scale in model space, with sheets/layouts at scale for plotting. AutoCAD conventions are the baseline: command line at the bottom, ribbon at the top, drawing area in the middle, properties/layers palettes on the right, status bar toggles, model/paper tabs. Paper references, sketches and PDFs sit beside the drawing. The agent works through the same command line/palette/registry.

## Capabilities and Constraints

- Small core first (decided): draw lines, polylines, arcs, circles, text; select, move, copy, rotate, erase; undo/redo; layers; open/save; command line; plot. Then dimensions, hatches, blocks, xrefs/underlays, multi-sheet layouts.
- True building size in model space plus scaled sheets/viewports in the first version (decided).
- All four drafting aids in the first version: dynamic input, polar tracking, object-snap tracking, selection cycling, plus ortho and running snaps.
- AutoCAD short command names copied with the same meanings; `PL` = polyline; `P` = pan; plot is `PLOT`/Ctrl+P.
- DXF is the open exchange format; no paid DWG sidecar now (open-source stance); unsupported file content opens and logs honestly in an Error Inbox.
- Binary `.scarpa` plan file (SCMB v1 schema 8+, canonical, CRC-checked); JSON is debug export/interchange only.
- Open-source product; fonts must be open licence (IBM Plex Sans/Mono, Noto Sans Math/CJK — OFL 1.1); gpui is Apache-2.0.

## Brand Commitments

Open-source. Honesty register wording is binding: `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`; `PROPOSED` never prints as issued; nothing is silently dropped or faked; beauty/proportion is never scored by the machine.

## Evidence on Hand

- Working vertical slice `loop/` (Blood exact2d/plan/SCMB/SVG/CLI + Rust sense/eval), 6 E2E eval scenarios green, 34 Blood tests, 64 sensor tests, 50 eval self-tests.
- Research pod: `docs/research/autocad/00-master-checklist.md` (187-row capability matrix + UI must-copy digest), rendering, exact geometry, literature, testing harness, fonts.
- `.scarpa` binary plan schema 8; exact2d; Rust DXF/synthetic/raster sensor; render experiments (tiled analytic-coverage CPU rasteriser); AutoCAD Draw-window prototype for reference.
- No real office pilot yet; no licensed DWG; no saved plan examples from real projects yet.

## Product Principles

1. The architect is the controller; the agent is the translator. Propose, preview, confirm; never silent commit.
2. Nothing is hidden and nothing is faked: every number, skip or guess carries its register word and lands in a visible surface (Error Inbox, register chip).
3. The sensor measures, the kernel computes, the agent names. No LLM coordinates, lengths, intersections or diffs.
4. Every operation is a command: the UI, scripts and the agent share one registry; nothing the human can do is missing from the agent's API, and nothing the agent can do is hidden from the human.
5. Familiar AutoCAD muscle memory, upgraded where the loop demands it: drawing first, command line as spine, conventions copied, only the loop's new surfaces added.

## Accessibility & Inclusion

Keyboard-reachable controls, visible focus, not colour alone (icons + words + patterns), contrast in both themes, reduced-motion respected, scalable UI, Error Inbox readable by screen readers; no modal-first flows. Target WCAG 2.2 AA for the shell.
