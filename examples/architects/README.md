# Architect studies — six nominal plans in the manner of six architects

Six original, ready-to-open `.scarpa` plan studies with their deterministic SVG plots, generated
through the built `scarpa-loop` CLI from authored paper-space geometry.

> **Honesty and legal position.** Every study is **original authored geometry** — not a copy, trace,
> scan or survey of any real building, and not any architect's drawing or dimensions. Each sheet
> carries this title on its face:
>
> `Nominal study in the manner of <Name> — original authored geometry, not a survey, not the architect's drawing`
>
> and a title-block register line matching `scarpa-loop report` exactly. The studies are composition
> and drafting examples in the paper-loop v0 format; they are not historical reconstructions and must
> not be presented as the architects' work. The names are used only to say whose *manner* the plan
> logic is nominally after.

## The six studies

| # | Slug | Architect | What the plan logic demonstrates | Files |
|---|---|---|---|---|
| 01 | `scarpa-jointed-threshold` | Carlo Scarpa | Jointed thresholds: long reflecting channel with kerb gaps and stepping-stone circles on an off-axis entry; pavilion with layered edges (outer freestanding stone screen with gateway, inner reveal screen and bench, stone reveal strip); semicircular apse on the east wall and a circular basin with radial ticks in the water. | [`scarpa-jointed-threshold.scarpa`](scarpa-jointed-threshold.scarpa) · [`scarpa-jointed-threshold.svg`](scarpa-jointed-threshold.svg) · [`sensed/`](sensed/scarpa-jointed-threshold.sensed.json) |
| 02 | `wright-hearth-court` | Frank Lloyd Wright | Cruciform prairie plan around a masonry hearth core (firebox, flue, projecting slab, inglenook benches); long east–west wings with ribbon windows, north bedroom/bath wing, south living wing; walled west entry court with a small pool; south textile-block terrace (4.5 mm module of true circles) and steps. | [`wright-hearth-court.scarpa`](wright-hearth-court.scarpa) · [`wright-hearth-court.svg`](wright-hearth-court.svg) · [`sensed/`](sensed/wright-hearth-court.sensed.json) |
| 03 | `kahn-served-servant-square` | Louis Kahn | Thick-wall square plan (10 mm paper walls = 1.0 m implied at 1:100) with four servant corner towers (stair, WC/shaft, coat, tea) pinning the corners; deep circular openings set in square reveals on all four axes; central room bay with four piers, circular floor inlay and window benches; plinth and east reflecting pool. | [`kahn-served-servant-square.scarpa`](kahn-served-servant-square.scarpa) · [`kahn-served-servant-square.svg`](kahn-served-servant-square.svg) · [`sensed/`](sensed/kahn-served-servant-square.sensed.json) |
| 04 | `lecorbusier-free-plan-ramp` | Le Corbusier | Free plan on a 30 mm pilotis grid (3.0 m bays implied): 45 square columns, one enclosed service pod (kitchen and bath), curved C-shaped screen wall, horizontal ribbon openings on south/north/east slab edges, straight ramp to an outlined roof terrace with stair bulkhead, rectangular reflecting pool. | [`lecorbusier-free-plan-ramp.scarpa`](lecorbusier-free-plan-ramp.scarpa) · [`lecorbusier-free-plan-ramp.svg`](lecorbusier-free-plan-ramp.svg) · [`sensed/`](sensed/lecorbusier-free-plan-ramp.sensed.json) |
| 05 | `aalto-fan-courtyard` | Alvar Aalto | Fan plan radiating from a circular entrance hub: 54° fan hall with two blocks of curved seating, radial label aisle, stage arc and curved window band; wedge courtyard with curved reflecting pool and paving arcs; curved reading wing with shelving arcs, round tables, glazed bay and three circular roof light wells (`LW`); radial setting-out axes. | [`aalto-fan-courtyard.scarpa`](aalto-fan-courtyard.scarpa) · [`aalto-fan-courtyard.svg`](aalto-fan-courtyard.svg) · [`sensed/`](sensed/aalto-fan-courtyard.sensed.json) |
| 06 | `utzon-additive-courtyard` | Jørn Utzon | Additive courtyard house on a 36 mm module (3.6 m implied): Phase 1 seven-module spine alternating rooms and courts; Phase 2 four upper rooms with three two-module walled courts (south gates, trees, bench, pool); Phase 3 three add-ons (study, bath/guest, store); free module corners marked with plus ticks to show the latent additive grid. | [`utzon-additive-courtyard.scarpa`](utzon-additive-courtyard.scarpa) · [`utzon-additive-courtyard.svg`](utzon-additive-courtyard.svg) · [`sensed/`](sensed/utzon-additive-courtyard.sensed.json) |

Each study also has its input interchange file `sensed/<slug>.sensed.json` (`scarpa.sensed/1`)
checked in next to the binary plan and SVG plot.

## Report counts (from `build/scarpa-loop.exe report`)

All six plans are confirmed (`proposed=0`, `confirmed=total`). `DERIVED` is the CLI's deterministic
count of computed values (one per length, one per closed-polyline/circle area, one per intersection
record); it is the same number printed on the sheet's register line.

| Slug | Entities | Lines | Polylines | Arcs | Circles | Texts | Intersections | DERIVED | `.scarpa` bytes | `.svg` bytes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `scarpa-jointed-threshold` | 271 | 137 | 30 | 4 | 25 | 75 | 148 | 399 | 16 881 | 58 826 |
| `wright-hearth-court` | 392 | 130 | 66 | 9 | 109 | 78 | 349 | 838 | 23 315 | 84 756 |
| `kahn-served-servant-square` | 224 | 78 | 48 | 4 | 19 | 75 | 193 | 409 | 14 683 | 49 260 |
| `lecorbusier-free-plan-ramp` | 377 | 206 | 62 | 5 | 23 | 81 | 430 | 811 | 22 828 | 82 444 |
| `aalto-fan-courtyard` | 203 | 67 | 6 | 44 | 15 | 71 | 111 | 264 | 13 026 | 44 244 |
| `utzon-additive-courtyard` | 376 | 145 | 105 | 21 | 21 | 84 | 463 | 881 | 23 596 | 83 443 |

Every report ends with the same honesty register:

```
register FACTS 0 / DERIVED <n> / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels, material properties, code compliance
```

Verify any plan with:

```powershell
. .\scripts\env.ps1
.\build\scarpa-loop.exe report examples\architects\scarpa-jointed-threshold.scarpa
```

## Sheet conventions

- **Paper:** A3 420 × 297 mm, paper coordinates in integer micrometres, origin bottom-left, +Y up.
  Every authored element sits inside the sheet frame (8, 24.5)–(412, 290) mm; the renderer's own
  title/register band covers the bottom 22.2 mm of the SVG, so the authored sheet furniture starts
  above it.
- **Scale:** `A3 420x297 mm · paper-space study 1:100`. This is a nominal paper-space convention:
  at 1:100, 1 mm on paper = 100 mm real (implied). True-size model space and layouts come later.
- **Header:** the honesty title in a 4.3 mm line at the top, with a one-line theme subheading.
- **Right column:** study notes, layer key, register & claim limits, status block.
- **Bottom left:** graphic scale bar (0–5 m real at 1:100, 50 mm long) and drafting conventions.
- **Bottom right (authored title block):** study name, honesty statement, slug / paper / scale note,
  `REGISTER  FACTS 0 / DERIVED n / ESTIMATES 0 / PROPOSED 0`, scale explanation and sheet number.
  The renderer adds its own machine title block below (plan name, paper size, register, not-claimed
  line, PROPOSED legend) from the plan data, not from authored text.
- **Layers (meaningful, fixed emission order):** `walls` (wall bands, piers, kerbs, parapets),
  `partitions` (screens, pods, inlays, ramp), `openings` (doors with swings, glazing, portals, light
  wells), `water` (channels, basins, pools), `furniture` (tables, chairs, benches, trees, fittings),
  `grid` (setting-out axes, bubbles, module ticks, pattern/paving), `notes` (labels, sheet furniture,
  title block, register). Import always also creates layer `0`, which stays empty.
- **Geometry:** straight walls are closed polyline bands (double-line walls), curved wall bands are
  concentric arcs with radial end caps, doors are a leaf line plus a quarter-circle swing arc,
  glazing is a pair of parallel lines with mullion ticks, columns are closed squares or circles, and
  every arc/circle is emitted as a true arc/circle (no polyline approximations of curves).

## Generator and regeneration

The generator lives in [`loop/examples/architects/`](../../loop/examples/architects/) (Rust package
`scarpa-architect-studies`; the only direct dependency is `serde_json`, pinned to `=1.0.157`).

```powershell
. .\scripts\env.ps1
Set-Location loop\examples\architects
cargo test --release          # unit checks: determinism, bounds, layers, kinds, honesty labels
cargo run --release           # regenerate sensed JSON -> .scarpa -> .svg into examples/architects
cargo run --release -- --check  # regenerate into a temp dir and compare bytes with checked-in files
```

What `cargo run --release` does for each study (the CLI is invoked from `build/scarpa-loop.exe`; pass
`--loop PATH` to point elsewhere, `--out DIR` to write elsewhere, `--only SLUG` for one study):

1. Build the sheet in Rust and write `examples/architects/sensed/<slug>.sensed.json`
   (`scarpa.sensed/1`, source kind `synthetic`, paper 420 × 297 mm, calibration `known` from the
   declared A3 sheet, per-entity `residual_um: 0.0`, `confidence: 1.0`).
2. `scarpa-loop import-sensed SENSED.json TMP.scarpa` — every entity arrives `proposed`/`sensed`.
3. `scarpa-loop accept TMP.scarpa --all examples/architects/<slug>.scarpa` — all confirmed.
4. `scarpa-loop report <plan>` — read `DERIVED n` from the register line.
5. `scarpa-loop render <plan> examples/architects/<slug>.svg`.

**Two-pass register.** The sheet's register line is not typed by hand. The generator builds the sheet
with the last known `DERIVED` count, lets `report` supply the real count, and rebuilds until the
sheet text and the report agree (text content never changes geometry, so it settles in two passes).
The checked-in SVG, `.scarpa` and `sensed/` JSON therefore all carry the same count, and
`cargo run --release -- --check` confirms byte-identical regeneration.

The generator is deterministic: fixed coordinates, no clock, no randomness, no locale; `serde_json`
without `preserve_order`; the CLI writes `.scarpa` and `.svg` deterministically.

## Tests in the generator

`cargo test --release` runs six unit tests over all studies:

- six distinct slugs/architects in fixed order;
- build determinism (two builds serialize identically) and that changing the requested `DERIVED`
  count changes only the register text, not the entity count;
- mandatory honesty texts: the exact title, the exact register line, the paper-size/scale note,
  `1 mm paper = 100 mm real`, and the "not a survey" / "not the architect's drawing" disclaimers;
- every entity well-formed (unique ids, non-degenerate lines, non-zero-area closed polylines,
  valid radii, `0 < |sweep| < 360000`, known layer) and inside the sheet frame (arcs sampled along
  their sweep so partial arcs are not confused with their full support circle);
- all five entity kinds and all seven layers used with at least three entities each;
- geometric distinctness of the six sheets, canonical layer order, and text clear of the renderer's
  bottom band.

## Known limitations (v0)

- **One visual style for every layer.** `import-sensed` creates each new layer with the default style
  (`#1B222A`, 0.25 mm, continuous), so all six layers plot in the same ink and weight. The command
  slice's `layer.create` can only *add* a layer with a chosen colour/lineweight/linetype; it cannot
  restyle an existing layer, and calling it after import for an existing name is refused
  (`duplicate layer 'walls'`, verified against the current build). Calling it before import is not
  possible either, because `import-sensed` builds a fresh plan. Layer meaning is therefore carried
  by the layer names, the sheet's layer key and the geometry itself; per-layer colour/lineweight
  differentiation is deferred until the CLI exposes restyling.
- **Paper space only.** Geometry is authored at paper size (A3) and the `1:100` scale is a labelled
  study convention; there is no model-space geometry at true size yet (decided later: true size plus
  sheets with layouts/viewports).
- **Nominal content.** Room names, implied dimensions and furniture are illustrative; nothing is
  measured, surveyed, code-checked or dimensioned from a real building. `report` computes geometry
  only and lists `not claimed: semantic labels, material properties, code compliance`.
- **Intersection counts are geometric.** They include expected drafting contacts (wall corners,
  door-swing arcs, grid axes along walls, pattern marks) and are not a clash analysis.
- **Renderer typography.** SVG text is left-baseline sans-serif at the authored height, and the
  renderer paints its own title/register block across the bottom 22.2 mm of every page. The authored
  sheets are composed around both facts; text widths were checked visually with the SVG rendered in
  Chrome, and the generator asserts column/line widths against a conservative average advance.
- **Re-run after CLI changes.** The artifacts are generated by the built CLI; if the renderer's title
  block or the plan format changes, re-run `cargo run --release` (or `--check` to see the diff).
