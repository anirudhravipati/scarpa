# Phase 10 — the embedded viewer (`scarpa view`): capture contract as implemented (pre-Rust)

**Status:** the pure-Blood, pre-Rust half of the Design Consultant's Phase 10
viewer contract (brief `ac847b40` rev 1, "Phase 10 viewer — capture contract,
eval suite and v1 chrome bar") is implemented and measured. **Rust is not
installed on this workstation** (`cargo`/`rustc` absent), so the embedded
Rust/wgpu/winit backend — the offscreen rasteriser, the PNG, the id-buffer
readback and the interactive window — is **not built** and no Rust crate or
`ffi` block is added to the repository yet. The shipped capture path
validates everything the contract says it must and then refuses typed:

```
scarpa view for examples/office-archetype.scarpa.json: viewer backend not available (Rust/wgpu backend not built)
```

exit 1, **no output files** (no PNG, no partial sidecars). Schema stays **v6**;
every design digest is unchanged; the viewer contract lives in
`examples/design-eval/viewer/` and in new source modules, not in the model.

## 1. What works pre-Rust

| Area | Code | Evidence |
| --- | --- | --- |
| `scarpa view` CLI dispatch, flags, exit codes, default sidecars, "nothing written" | `src/main.blood` (`view_command`), `src/viewer.blood` | `tests/viewer_contract_tests.blood` CLI tests; harness `P10-CLI` (15 CLI cases through the built binary) |
| State schema + fail-closed validator + canonical echo | `src/viewer_state.blood` | `tests/phase10_tests.blood` state tests (unknown key, wrong type, invalid value, both/neither projection fields, pitch clamp, ranges) |
| Camera math module (orbit, pan, cursor-anchored zoom, fit-all, reset, ortho↔perspective, pitch clamp ±89°, projection world↔px, motion lerp, ray unprojection) | `src/viewer_camera.blood` | `tests/phase10_tests.blood` camera tests with positive controls; harness `P10-02` independent Python projection cross-check |
| v1 interactive session model (input map: orbit / pan / zoom / fit / reset / ortho↔persp / transition / interrupt; home camera + fit-all; 180 ms cap, reduced motion 0 ms) | `src/viewer_session.blood`, `scarpa.viewer.open_interactive` | `tests/phase10_tests.blood` session tests; interactive `scarpa view` resolves the view, opens the session and then refuses typed |
| CPU picking truth (ray cast against the drawn Scene quads and convex polygons) | `src/viewer_pick.blood`, `src/viewer.blood` | 32×20 CPU pick grid per state; harness `P10-05`, `P10-11` |
| Chrome layout as data (regions, measured-box text runs, swatches, hit targets, focus ring, state) | `src/viewer_layout.blood` | harness `P10-01`, `P10-06`, `P10-07`, `P10-08`, `P10-10`, `P10-11`, `P10-12` |
| Manifest / layout / picks JSON writers | `src/viewer.blood`, `src/viewer_state.blood`, `src/viewer_layout.blood`, `src/viewer_json.blood` | `tests/viewer_contract_tests.blood`; harness `metrics/viewer.json` |
| Fixture states S1–S13 (+ L1 loading, B1 fit, B2 ×10 zoom preflight extras) | `examples/design-eval/viewer/<id>.json`, `examples/design-eval/viewer/manifest.json` | `tests/viewer_contract_tests.blood` fixture tests; harness `P10-07` |

The pre-Rust artefacts (layout JSON, CPU picks JSON, preflight manifest) are
written by the development entry `scarpa.viewer_emit` (`src/viewer_emit.blood`,
built as `build/scarpa-phase10-emit.exe` by `scripts/design-eval.ps1`):
`viewer_emit OUTDIR BINARY_SHA256 BLOOD_VERSION` reads
`examples/design-eval/viewer/manifest.json` and runs the **same**
`scarpa.viewer.prepare` code the capture command runs. `scarpa.viewer_emit`
is not part of the product CLI.

## 2. What waits for the Rust backend (NOT IMPLEMENTED, pre-Rust)

- the wgpu offscreen rasteriser and PNG readback (`--capture-png`), and with
  it every frame/PNG check of the harness: `P10-01` pixel overrun and glyph
  boxes, `P10-02` scripted-input window transitions, `P10-03` performance
  (`--frames 120`, p95 ≤ 16.7 ms), `P10-04` depth/edges/palette/adapter
  parity, `P10-05` GPU-vs-CPU id-buffer agreement and highlight masks,
  `P10-07` PNG state captures, `P10-09` PNG determinism and the PNG goldens
  (budget ≤ 0.10 % differing pixels at DPR 1, per-channel tolerance 2),
  `P10-10` greyscale PNG conversions, `P10-11` cut-cap pixels and BeyondCut
  colour, `P10-12` GPU sample agreement and frame timings;
- the adapter selection (`auto`/`cpu`/`gpu`), the `adapter`/`reproducibility`/
  `draw_calls` manifest fields and the `measured` timings (all `null` in the
  preflight manifest — nothing is invented);
- the shared paint function for window and capture, winit window, orbit/pan/
  zoom input, legend toggle, selection clicks, keyboard (`F`, `R`, `P`, `L`,
  `Esc`), focus ring interaction, loading/error rendering. The camera math and
  the input map (`scarpa.viewer_session.apply_input`) they will call are
  already declared and unit-tested; the event loop and paint are not;
- the winit window itself (interactive `scarpa view BUILDING.json [VIEW]`).

The planned Rust boundary (see the 3D/GPU Engineer's kickoff plan, brief
`6db12046` rev 2): a `viewer/` Rust crate exporting `scarpa_viewer_run`
called in-process through a Blood `extern service` + `[u8]` Scene buffer
(`SCN1`), `viewer/lib/scarpa_viewer.lib`, `ffi` added to `package.blood`
only when that `.lib` exists. Nothing of that is in this PR: adding `ffi`
without the `.lib` breaks `blood test` linking.

## 3. CLI surface (as implemented)

```
scarpa view BUILDING.json [VIEW]                     interactive window (later, with Rust; default VIEW axonometric)
scarpa view BUILDING.json --capture-png OUT.png --state STATE.json
              [--capture-manifest PATH] [--capture-layout PATH] [--capture-picks PATH]
              [--size WxH] [--dpr N] [--adapter auto|cpu|gpu] [--frames N]
```

- **VIEW tokens** are the render vocabulary unchanged (`axonometric`, `top`,
  `elevation[:<+x|-x|+y|-y>]`, `plan:<level_id>[:<cut_height_mm>]`,
  `section:<x|y>:<offset_mm>:<+x|-x|+y|-y>`); the state's `view` is resolved
  through `scarpa.render.parse_view_spec` + `View.resolve` and labels the top
  strip with the same token.
- **Capture is always headless** and `--capture-png` never opens a window.
- **One camera source:** the `--state` JSON. A positional `VIEW` with
  `--capture-png` → exit 2. `--capture-png` without `--state`, or `--state`
  without `--capture-png` → exit 2. `--capture-*`, `--size`, `--dpr`,
  `--adapter`, `--frames` are rejected (exit 2) outside capture mode.
- `--size WxH` default `1600x1000`, allowed 320×200 … 4096×2560, else exit 2.
  `--dpr N` ∈ {1, 2}, default 1; the PNG pixel size is
  `round(W·N) × round(H·N)` (recorded as `viewport.pixels`). `--frames N`
  default 1, `1..1000000` (identical frames before readback; never
  time-based). `--adapter auto|cpu|gpu`, default `auto`.
- **Default sidecars** when a `--capture-*` path is omitted: `<png>.manifest.json`,
  `<png>.layout.json`, `<png>.picks.json` (`scarpa.viewer.default_*_path`).
- **Exit codes:** 0 success, all requested files written (only with the Rust
  backend); 1 typed failure on stderr `scarpa view for <path>: <reason>` with
  no output files (model rejection, adapter unavailable, capture failure, and
  pre-Rust the typed backend refusal); 2 usage/state error, nothing written.
- **Pre-Rust order of checks** in capture mode: flag syntax → state file
  readable → state JSON valid (exit 2, `scarpa view: state <file>: <field>
  <problem>`) → building JSON/model (exit 1, `scarpa view for <path>: …`) →
  view token resolution (unknown level → exit 1) → clip view (z-positive clip
  → typed `unsupported clip`, exit 1) → layout → hover inside the viewport
  (exit 2, `hover …`) → selected ids in the Scene's visible item set for the
  view (exit 2, `selected[i] …`) → CPU picks → then the typed exit 1
  `viewer backend not available (Rust/wgpu backend not built)`.

## 4. State JSON (`--state`) — the only parameterisation of a capture

Required: `id` (non-empty string), `view` (a render token), `camera`.
Optional with defaults: `projection` (`ortho` default | `perspective`),
`clip` (`null`), `hover` (`null`), `selected` (`[]`, at most 64 ids),
`legend` (`open` default | `collapsed`), `phase` (`ready` | `loading` |
`error`, default `ready`), `loading_progress` (0..1, default 0),
`error_message` (default `""`; required non-empty with `phase: "error"`,
must be empty otherwise), `motion` (`null`), `ui_scale` (0.75..2.0, default
1.0).

| Field | Rule (validated fail-closed) |
| --- | --- |
| `view` | one of the render tokens above |
| `projection` | `ortho` or `perspective` |
| `camera.target_m` | array of exactly 3 finite numbers (metres) |
| `camera.yaw_deg` | finite number, any value |
| `camera.pitch_deg` | finite number; **clamped** to ±89 (stored clamped) |
| `camera.distance_m` | finite number > 0 |
| `camera.ortho_height_m` | **ortho only**: required, > 0; forbidden with perspective |
| `camera.fov_deg` | **perspective only**: required, within 10..90; forbidden with ortho |
| `clip` | `null` or exactly `{axis: x|y|z, position_m, keep: positive|negative}` |
| `hover` | `null` or exactly `{x_px, y_px}` logical px, 0-based top-left origin, **viewport-relative** (from the viewport content region's top-left corner, not the window's; DC brief `ac847b40` rev 2), inside the viewport |
| `selected` | array of Scene `item_id` strings, 0..64; each must exist in the Scene's visible item set for this view |
| `legend` | `open` or `collapsed` |
| `phase` | `ready`, `loading` or `error` (+`loading_progress` 0..1, +`error_message`) |
| `motion` | `null` or `{from: <camera>, progress: 0..1}` with the state's projection rules |
| `ui_scale` | 0.75..2.0 |

Unknown key, wrong type or invalid value → exit 2 with
`scarpa view: state <file>: <field> <problem>` (`camera.yaw_deg must be a
number`, `clip.axis must be x, y or z`, `mystery unknown key`, …) and nothing
written. Numbers may be JSON integers or reals. Duplicate keys are refused.
A leading UTF-8 byte-order mark (U+FEFF) on the state file is stripped before
parsing, so a BOM-prefixed state file is read as the same document instead of
failing `document must be an object`.

**Hover is viewport-relative** (Design Consultant brief `ac847b40` rev 2):
`hover.x_px` / `hover.y_px` are measured from the top-left corner of the
viewport content region (`regions[id=viewport].rect_px`), y down, 0-based;
the tooltip is anchored at `viewport.origin + hover` and the CPU pick ray is
cast at the same viewport-relative pixel. The picks grid samples are
viewport-relative too, so a hover coordinate and a grid sample at the same
`(x_px, y_px)` see the same Scene point.

The **canonical echo** (`scarpa.viewer_state.canonical_echo_json`) fixes key
order, materialises defaults and rounds camera numbers to 1e-6. The echo is
the camera as given; with `motion` present the captured pose is
`apply_motion(from, camera, progress)` and the manifest also carries
`effective_camera`.

## 5. Manifest JSON (`--capture-manifest`)

Schema `scarpa.view.manifest/1`, two parts:

- **stable** (byte-compared across runs): `schema`, `binary_sha256`,
  `blood_version`, `scene {design_hash, design_prefix (12 hex), register,
  register_clause, bounds_m}`, `viewport {logical, dpr, pixels}`, `state`
  (canonical echo, camera rounded 1e-6), `effective_camera`, `adapter {kind,
  name, backend}`, `reproducibility` (`byte-identical` |
  `pixel-identical<=2`), `pick` (the hover pick, same hit object as picks
  JSON), `counts {visible_items, triangles, draw_calls}`;
- **measured** (never byte-compared): `measured {frame_times_ms[N],
  frame_time_p95_ms, frame_time_p50_ms, capture_ms, load_to_first_frame_ms}`.

`scene.register` is the Scene provenance register keyword (`nominal`,
`as_built`, `documented_reconstruction`); `scene.register_clause` is the
core-owned caption wording verbatim (`scarpa.scene.register_clause` — the
same function the diagnostic caption uses; never re-worded by the viewer).

**Pre-Rust preflight manifest** (`scarpa.viewer.preflight_manifest_json`):
`preflight` says `not claimed — pre-Rust …`; the computable fields are real
(`binary_sha256` of the emitter binary, `blood_version`, Scene design
hash/prefix/register/clause/bounds, viewport pixels, canonical state echo,
effective camera, hover pick, `visible_items`, `triangles`); everything the
renderer owns is `null`: `adapter`, `reproducibility`,
`counts.draw_calls`, `measured`. The full manifest writer exists in the same
module for the Rust path (`--capture-manifest`). `[P10-N5]` the preflight
`binary_sha256` is the hash of the `scarpa-phase10-emit.exe` emitter binary
that wrote the artefact; the Rust manifest must carry the hash of the
`scarpa` binary that produced the capture (passing the CLI's own binary
hash through the capture path).

`counts.visible_items` = drawn Scene items (`ViewDraw.quads + polygons`,
after the view and cut selection); `counts.triangles` = 2 per quad + n−2 per
convex n-gon.

## 6. Layout JSON (`--capture-layout`) — the DOM equivalent for the chrome

Schema `scarpa.view.layout/1`: `viewport {logical, dpr}`, `text_metrics`,
`regions` (`id`, `rect_px`, `role`), `texts` (`id`, `text`, `rect_px`,
`font_px`, `weight`, `colour`, `role`), `swatches` (`material_id`, `fill`,
`hatch`, `rect_px [x,y,14,14]`, `keyline {colour, width_px}`), `focus`
(`null` or `{id, rect_px, ring_px: 2, colour}`), `hit_targets` (`id`,
`rect_px`, ≥ 24×24), `state {hover_id, selected_count, legend,
clip_active, phase}`.

Layout rules (all in `src/viewer_layout.blood`, deterministic, logical px,
0-based top-left, chrome scaled by `ui_scale` — geometry is never scaled):

- **top strip** (56 px at `ui_scale` 1; grows in 16 px steps when the model
  name or the register clause needs a second line): `top.view` (the CLI
  token, 13 px 700 ink), `top.projection` (`ortho`/`persp`, 12 px 600 muted),
  `top.model-id` (12 px 600 ink), `top.design-prefix` (`design <12hex>`,
  12 px 600 ink); second row: `top.model-name` (12 px 400 ink, wrapped) and
  `top.register` (the Scene register clause verbatim, 11 px 400 muted,
  right-aligned, wrapped).
- **status bar** (32 px, grows in 16 px steps when the selection summary
  wraps): `status.units` (`units: m`), `status.cursor` (`cursor: x, y, z m`
  at 3 dp from the CPU pick, `cursor: not claimed` without a hit), and
  `status.selection` (`selection: none`, `selection: 1 — <id>`,
  `selection: N — <id>, <id>, …`). With `clip` present a `clip-control`
  region sits at the right of the bar with `clip.plane` (`clip: x = 6.000 m,
  keep negative`).
- **legend** (open: right panel, 264 px wide, 8 px from the top strip and the
  right edge; collapsed: a count chip): header `legend.title` (`Materials`)
  and a `legend-toggle` button (`Hide (L)`, ≥ 24×24 hit target); one row per
  Scene material in canonical `Scene.palette` order (14×14 swatch with fill,
  hatch signature and ink keyline 1 px; `legend.name.<material_id>` verbatim,
  wrapped to ≤ 2 lines or more). Collapsed: `legend.chip` `Materials (18)`
  and the chip is the hit target. If a window is too small for every row the
  panel stops at the status bar and an explicit `legend.more` run counts the
  omitted rows (never triggered at 1600×1000; the 18-material fixture shows
  all 18).
- **tooltip** (only when the hover hit exists): `tooltip.entity` (`hover:
  <entity_id>`), `tooltip.face` (`face: Datum|Opposite|Cut|Top|Bottom|End`),
  `tooltip.material` (`material: <id>` or `material: not claimed`),
  `tooltip.level` (`level: <declared level>` from the model's declared
  level references or `level: not claimed`). Anchored 16 px right/below the
  cursor, flipped left/above when it would leave the window and snapped to
  the 8 px grid — never off-screen.
- **viewport** (content region between the strips): `viewport.error` lines
  (`phase: error`, the state's `error_message`), `viewport.loading`
  (`Loading model… 40 %`), or the empty state: `viewport.empty-title` (model
  identity) + `viewport.empty-reason` (`Empty scene: the model declares no
  geometry, spaces or materials — nothing to draw.`; for an active cut that
  leaves nothing visible the typed wording `cut plane leaves no visible
  geometry for this view`).
- **text boxes**: width from the pinned advance table (`text_width_em`) ×
  `font_px`, height `ceil(4/3·font_px)` (11 → 15, 12 → 16, 13 → 18 px). The
  layout records `text_metrics`: `pinned-advance-table (pre-Rust; the Rust
  backend reports renderer font metrics through this layout)`. The DC
  contract's "measured rendered box at the capture DPR" is therefore **not**
  claimed pre-Rust: the Rust backend must fill `rect_px` from real font
  metrics (harness `P10-01` reports the pixel/glyph-box part NOT IMPLEMENTED).
- **tokens**: ink `#1B222A`, muted `#4B5560`, field `#F1EEE7`, panel
  `#FFFFFF`, keyline `#857F72`; indicator outlines hover `#2F7FD1`, selected
  `#8E2A1E`, clip `#7C3AED`, focus ring `#1B222A` (all ≥ 3:1 on field and
  panel; hover, selected and clip differ in relative luminance 0.204 / 0.075 /
  0.134, not only hue, and each state is labelled in text: `hover:`,
  `selection:`, `clip:`); 8 px grid; weights 400/600/700; 12–13 px primary
  type, 11 px secondary; no gradients, shadows, glass or ambient motion.
- text ids are namespaced by region: `top.*`, `status.*`, `clip.*`,
  `legend.*`, `tooltip.*`, `viewport.*`.
- `[P10-N2]` **no capture state sets `focus`**: a state JSON has no focus
  field, so `focus` is `null` in every fixture state. The focus-ring code
  path (`LayoutInput.focus_id` → `focus {id, rect_px, ring_px: 2, colour}`)
  is exercised by a synthetic focused layout in
  `tests/viewer_contract_tests.blood` only; keyboard focus is a window
  concept and a focus-state capture arrives with the Rust chrome.

## 7. Picks JSON (`--capture-picks`)

Schema `scarpa.view.picks/1`: `grid [32, 20]`, `viewport {logical, dpr}`,
`gpu` status, `agree`, `total` (640) and `samples` — the sample centres
`x_px = (i + 0.5)·vw/32`, `y_px = (j + 0.5)·vh/20` over the viewport region,
row-major, each `{x_px, y_px, edge, gpu, cpu}`. The `viewport.logical` here
is the **content region** the grid covers — `[1600, 912]` for the canonical
1600×1000 window at `ui_scale` 1 (the window minus the 56 px top strip and
the 32 px status bar; `[1600, 896]` when the top strip wraps to two lines, as
in S12), never the whole 1600×1000 window. Sample coordinates are
viewport-relative, the same convention as `hover`.

- `cpu` is the independent analytic ray cast (`scarpa.viewer_pick.ray_pick`)
  against the drawn Scene geometry: axis quads from `ViewDraw.quads` and
  convex polygons from `ViewDraw.polygons` (the evaluated model's faces after
  the view's visible-face selection and the section cut/clip), back faces
  culled, nearest front-facing surface wins. **Face-set rule:** the drawn set
  is the Scene's own `view_draw` selection for the view token's
  `ViewDefinition` — the parallel view direction per frame, the same selection
  the SVG diagnostic draws (axonometric for the canonical states) — and the
  state's camera pose (yaw/pitch, ortho or perspective) only projects that
  set; a perspective state or a motion-offset camera therefore draws the
  token's face set, and the pick culls a face facing away from the per-pixel
  ray (perspective) or from the camera's view direction (ortho). A hit is
  `{item_id, entity_id, face_group, material_id, world_m}` — the Scene's
  semantic identity, never a display or triangle index — with `world_m`
  rounded to 3 decimals. `material_id` is `not claimed` when the face carries
  no evaluated material mapping.
- `edge: true` when the sample pixel is within 1 logical px of the hit face's
  projected boundary (excluded from GPU-vs-CPU agreement).
- **Pre-Rust `gpu` is `null` on every sample** and the top-level `gpu` field
  says `not claimed (pre-Rust: viewer backend not built)`; `agree` is 0 —
  the GPU id-buffer pick is never invented.

## 8. Camera math (`src/viewer_camera.blood`)

- Eye at `target + distance · (cos p sin y, −cos p cos y, sin p)`; yaw 0 looks
  from −Y toward +Y (`elevation`), yaw 45 / pitch 30 looks from (+X, −Y, +Z)
  (the `axonometric` octant); pitch clamped to ±89°.
- `forward` = eye→target; `right` = forward × +Z; `up` = right × forward.
- Ortho: pixels per metre = viewport height / `ortho_height_m` on both axes.
  Perspective: focal px = (height/2)/tan(fov/2); a point at depth `t` along
  forward projects to `(w/2 + x_r·focal/t, h/2 − y_u·focal/t)`; points at or
  behind the eye do not project.
- Orbit 0.25°/px on yaw and pitch; pan 1:1 with the pointer at the target
  depth; zoom ×0.9 per notch anchored at the cursor (the world point on the
  target plane under the cursor stays pixel-exact); fit-all leaves a 10 %
  margin on every bounding-box corner (ortho height or perspective distance);
  reset returns the declared home pose; ortho↔perspective keeps yaw, pitch,
  target and the target-depth pixel scale (view direction and pivot screen
  position preserved, fov 45° by default).
- `view_home_camera` derives yaw and pitch from the Scene view direction; for
  `top` (straight down) the pitch clamps to the documented ±89° limit rather
  than an exact 90° — the one deliberate approximation in the home-pose
  derivation (a straight-down `top` camera never looks exactly vertical).
- `motion`: declared transition curve smoothstep `t' = t²(3 − 2t)` on the
  clamped progress, then field-by-field lerp; the declared transition cap is
  180 ms, reduced motion collapses transitions to 0 ms (no wall clock is read
  by any function here); interrupting at progress `p` restarts from
  `apply_motion(from, to, p)` with no jump. `apply_motion` lerps `yaw_deg`
  numerically as a real number (no shortest-arc wrap): a transition from 350°
  to 10° swings through 180° (340° of travel) rather than the 20° short way;
  the canonical states stay within one revolution — a shortest-arc wrap is a
  later change.
- The same unprojection (`screen_ray`) is the CPU picking ray.

## 9. Section clip (`clip`)

`{axis: x|y|z, position_m, keep: positive|negative}` with the same semantics
as `section:` views: the kept side retained, cut cap drawn, geometry wholly
beyond the plane ghosted with the Scene's `BeyondCut` role. Implemented
through the Scene's cut views: `x`/`y` → `view_section_cut_x/y` (keep
negative = look toward the negative axis, viewer on the positive side, keep
`x <= plane`; keep positive = the mirror); `z` keep negative → a plan cut
(`z <= plane`). **A `z` clip keeping the positive side has no Scene cut view
(plan cuts look down) and fails typed `unsupported clip` (exit 1).** The
state validator still accepts it as a valid state value; `[P10-N4]` the
window UI should not offer that combination (a z clip keeping the positive
side) — it is a valid state that fails typed at view resolution.

## 10. Honest limits (from the contract, §4)

- **Geometry:** only the evaluated Scene (prisms, flat height cells, profile
  polygons, cut bands); no curved tessellation beyond the existing arc-chord
  polygons; stepped height cells stay stepped; `Unsupported` geometry still
  fails typed and is never boxed.
- **Shading:** flat material colours + feature edges only — no lighting,
  shadows, AO, transparency, textures; no anti-aliasing quality claim (AA
  edge pixels are excluded ±1 px from colour and pick samples).
- **Picking:** an id buffer at the sampled pixel; no sub-pixel accuracy claim;
  items projecting < 1 px² may be culled and unpickable (declared threshold;
  the CPU truth culls nothing).
- **Performance:** measured on this host only; 16.7 ms p95 at 1600×1000 DPR 1
  is a target for the canonical fixtures, to be reported with the adapter;
  CPU/WARP is a determinism path, not a performance claim. **No performance
  number is claimed pre-Rust.**
- **Determinism:** same binary + adapter + state + size/dpr → byte-identical
  where the driver allows, else declared ≤ 2 pixel tolerance; cross-adapter
  ≤ 0.5 % area; pixels are never part of the design hash. Pre-Rust the
  layout/picks/preflight manifest artefacts are byte-identical across runs.
- **Headless captures only** — the window is never opened by the harness; DPI
  scaling and compositor compositing are outside the contract (size is
  explicit).
- **Rust is not installed on this workstation:** everything in §1 ships
  before Rust; the wgpu renderer and window follow (see §2).
- **Not a drawing:** the viewer never claims scale or dimensions; SVG/PDF
  remain the documentation. Register wording comes from the Scene caption
  facts, never re-worded.
- v1 chrome has no scale readout; the projection world→px at target depth is
  verified through the hover cross-check (`world → px` of the CPU pick equals
  the hover pixel and the 3-dp cursor readout equals `world_m`).

## 11. Fixtures and harness

`examples/design-eval/viewer/`:

| id | role | building | notes |
| --- | --- | --- | --- |
| `S1-idle-ortho-office` | S1 | office-archetype | axonometric, ortho 40 m, target (19, 19, 12), 1600×1000 DPR 1 |
| `S2-idle-persp-house` | S2 | ordinary-house | perspective, fov 45 |
| `S3-zoom-top-house` | S3 | ordinary-house | `top`, pitch 89, ortho 8 m (zoomed) |
| `S4-section-clip-house` | S4 | ordinary-house | clip x = 6.0 m, keep negative |
| `S5-hover-office` | S5 | office-archetype | hover at a truth-table point |
| `S6-selected-single-office` | S6 | office-archetype | one visible item id |
| `S7-multiselect-office` | S7 | office-archetype | three visible item ids |
| `S8-legend-open-many-materials` | S8 | many-materials | legend open, 18 swatches |
| `S9-legend-collapsed-many-materials` | S9 | many-materials | legend collapsed, chip `Materials (18)` |
| `S10-empty-building` | S10 | empty-building | empty scene: identity + why-empty |
| `S11-error-state-house` | S11 | ordinary-house | `phase: error` |
| `S12-motion-mid-long-names` | S12 | long-names | `motion` progress 0.5; long name wraps in the top strip |
| `S13-dpr2-s1-idle-ortho-office`, `S13-dpr2-s6-selected-single-office` | S13 | office-archetype | DPR 2 of S1 and S6 |
| `L1-loading-office` | preflight extra | office-archetype | `phase: loading`, 40 % |
| `B1-fit-families`, `B2-zoom10-families` | preflight extra | office-archetype-families | fit-all 10 % margins; ×10 zoom |

`examples/design-eval/viewer/manifest.json` maps each state to its building,
size, dpr, frames and role (the single table read by the emitter and the
harness). The harness (`scripts/design-eval.py` viewer section,
`scripts/design-eval.ps1`) emits the artefacts twice (byte-identity check) and
runs `P10-CLI` and `P10-01`..`P10-12`:

- **pass pre-Rust**: `P10-CLI` (15 CLI cases through the built binary),
  `P10-01-artefacts`, `P10-02-artefacts`, `P10-05-artefacts`,
  `P10-06` (legend, complete), `P10-07-artefacts`, `P10-08` (provenance and
  status, complete), `P10-09-artefacts`, `P10-10-artefacts`,
  `P10-11-artefacts`, `P10-12-artefacts` — each with a positive control;
- **NOT IMPLEMENTED (pre-Rust)**: `P10-01`..`P10-05`, `P10-07`,
  `P10-09`..`P10-12` frame/PNG checks; the overall harness result is
  therefore `INCOMPLETE (NOT IMPLEMENTED checks)`, reported honestly. The 43
  Phase 9 / 9b checks are unchanged and stay green.

The committed harness report is `docs/design-eval/phase10/report.md` +
`report.json` (commit SHA, built binary hash, emitter hash, checks, states,
waivers: none). Golden layout: `docs/design-eval/goldens/viewer/` (README;
PNG goldens land with the Rust backend).

## 12. D7 timings (skeleton — measured values land with the renderer)

| Measure | Status pre-Rust |
| --- | --- |
| Scene build ms (baseline exists in `docs/performance.md`) | not re-measured here |
| `pack_scene` (`SCN1`) ms / bytes | not implemented in this PR (left for the Rust milestone) |
| viewer load (adapter request + upload) ms | NOT IMPLEMENTED — needs wgpu |
| capture wall ms per canonical state | NOT IMPLEMENTED — needs wgpu |
| frame p50/p95/p99 over 120 frames (S1, S4, S6, big fixture) | NOT IMPLEMENTED — needs wgpu; manifest `measured` is `null` |
| adapter name / backend / driver, peak working set, DLL sha256 | NOT IMPLEMENTED — needs wgpu |
| emitter wall ms for all 17 preflight states | recorded per harness run in `report.json` (`viewer.emit_ms`) |
