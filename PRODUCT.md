# Product

<!-- impeccable:product-schema 1 -->

## Platform

Native desktop on Windows 10/11 x64, macOS 15+ Apple Silicon and Linux x64/arm64 (gpui). The phone is a browser page served by the local relay over WiFi (camera/mic relay + Talk/Review/View interface) — not a native app; the desktop remains the authority.

## Stack

Blood (plan model, exact 2D geometry, command registry/envelope, register, `.scarpa` SCMB plan file, SVG/report/render, tests/eval) + Rust (gpui native application shell, 2D plan viewport and rendering, deterministic sensors, curve trace, agent SDK, speech, relay, desktop bridge, signed updater, native self-extracting installer, eval harness, xtask/CI). No web/JS stack beyond the embedded minimal phone page; no Python in the product loop.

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
- Binary `.scarpa` plan file (SCMB v1, currently schema 10: model space + sheets/viewports; schema 8/9 migrate on open; canonical, CRC-checked); JSON is debug export/interchange only.
- Open-source product; fonts must be open licence (IBM Plex Sans/Mono, Noto Sans Math/CJK — OFL 1.1); gpui is Apache-2.0.

## Brand Commitments

Open-source. Honesty register wording is binding: `FACTS / DERIVED / ESTIMATES / PROPOSED / not claimed`; `PROPOSED` never prints as issued; nothing is silently dropped or faked; beauty/proportion is never scored by the machine.

## Evidence on Hand

- Working paper-loop product `loop/` (v0.1.0): Blood plan authority (schema 10, 109 native tests) + Rust crates for UI, sensors, trace, eval, agent, speech, relay, bridge, update and install; `cargo xtask ci` gate (Blood + Rust suites + 9 eval scenarios/106 steps + version smoke) runs locally and on a four-target GitHub Actions matrix.
- Native gpui shell with start state + bundled examples gallery, native OS title bar (theme-matched on Windows), drafting tools/aids, Error Inbox, Preferences and speech model catalog/downloads; six architect nominal studies + three UI-0 examples in `examples/`; public-domain HABS corpus under `examples/paper/`.
- Signed on-demand updater (`scarpa.update/1`, Ed25519) with atomic swap/rollback + boot-ok health check; fast single-file Rust installer/uninstaller (Win32 COM shortcut/registry/`.scarpa` association; Linux desktop/MIME; macOS app copy).
- Research: AutoCAD capability checklist and research reports under `docs/research/`; contracts and reviews under `docs/paper-loop/`.
- No real office pilot yet; no real phone-on-WiFi run; no licensed DWG; real LLM/ASR/TTS provider runs are lightly tested (default tests use mocks); macOS/Linux runtime not executed on the Windows dev host.

## Product Principles

1. The architect is the controller; the agent is the translator. Propose, preview, confirm; never silent commit.
2. Nothing is hidden and nothing is faked: every number, skip or guess carries its register word and lands in a visible surface (Error Inbox, register chip).
3. The sensor measures, the kernel computes, the agent names. No LLM coordinates, lengths, intersections or diffs.
4. Every operation is a command: the UI, scripts and the agent share one registry; nothing the human can do is missing from the agent's API, and nothing the agent can do is hidden from the human.
5. Familiar AutoCAD muscle memory, upgraded where the loop demands it: drawing first, command line as spine, conventions copied, only the loop's new surfaces added.

## Accessibility & Inclusion

Keyboard-reachable controls, visible focus, not colour alone (icons + words + patterns), contrast in both themes, reduced-motion respected, scalable UI, Error Inbox readable by screen readers; no modal-first flows. Target WCAG 2.2 AA for the shell.
