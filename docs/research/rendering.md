# Rendering research — 2D plan viewport and paper plot (Blender / Vello class)

**Scope.** What Scarpa's plan loop ([README](../paper-loop/README.md),
[v0 contract](../paper-loop/v0-contract.md)) can borrow from Blender, Vello, Skia and the
vector-graphics literature for a **Rust + Blood CAD plan viewport** drawing 10⁵–10⁶ entities at
60 fps and plotting the *same* geometry at true scale, deterministically.

**Ground truth.** Blood owns plan and plot: deterministic SVG + vector PDF
([docs/render.md](../render.md)), ISO 128 pen weights, standard-14 Helvetica/WinAnsi text; v0
is 1:1 paper-space. Rust owns pixels: the wgpu 31 + winit viewer (SCN1 pack, instanced fills,
async ID picking — one-frame latency, zero blocking readbacks) and the **linework card**
([phase10-viewer.md](../phase10-viewer.md) §9, `viewer/src/linework.rs`): one pass, exact
pixel ∩ stroke area for 0.49–1.32 px ISO pens against an f64 N = 128 CPU reference — coverage
error ≤ 0.0075 px, channel ≤ 1/255; 4× MSAA and 1-bit controls fail (0.32 px / 80 per 255;
0.66 px / 110). **The quality bar for every plan line.** `confirmed` / `proposed` styling
stays in Blood: the renderer draws only what the display list declares.

---

## 1. Blender architecture: what transfers to a CAD viewport

| Mechanism | Transfer | Verdict |
|---|---|---|
| [**Depsgraph**](https://developer.blender.org/docs/features/core/depsgraph/) — dirty-tagged copy-on-write graph; [draw manager](https://developer.blender.org/docs/features/gpu/draw_manager/) extracts evaluated data into flat render lists ([2016 proposal](https://code.blender.org/2016/12/dependency-graph-proposal/)) | **Plan revision graph** (layers → entities → blocks → style → annotations): tag dirty closure, bump revision; emit a **plan display list** with revision + content hash (SCN1's role) | Port the idea, not the machinery |
| **Batch cache + immutable buffers** — `GPUBatch` per mesh, rebuilt on change, cached across frames | Buffers per **chunk** keyed by revision, patched via `queue.write_buffer` / `StagingBelt` (viewer rebuilds per frame today, [§10](../phase10-viewer.md)) | Port |
| **Passes** (`PassSimple` / `PassMain`) — ordered, batched, optional GPU culling + indirect | background → fills → hatches → strokes → hover/selection → overlay, instanced per (layer, style) | Port |
| **Instancing** | Blocks = instances: geometry once per definition; instance = affine + layer override + id | Port |
| **ID buffers** — offscreen ID render, read pixel under cursor ([selection buffer](https://github.com/blender/blender/blob/main/source/blender/draw/intern/draw_select_buffer.cc)) | Async 5×5 tile pick, one-frame latency, zero blocking readbacks ([window contract](../phase10-window-contract.md) §5); `u32` ids | Port (done) |
| [**Overlay engine**](https://github.com/blender/blender/tree/main/source/blender/draw/engines/overlay) — separate 2D pass, screen-constant widths | Annotation pass: dimensions/leaders, grid bubbles, tags, view markers, hover, crosshair | Port |
| **GPU subdivision** — OpenSubdiv refined for the view | No 3D in a plan; keep "evaluate what the view resolves" (LOD) | Do not port |
| **Data-oriented design** ([Acton](https://www.youtube.com/watch?v=rX0ItVEVjHc)) | Flat scan into packed SoA instance arrays | Port |

**Not ported:** datablock copy-on-write, modifiers/geometry nodes, per-view depsgraphs, the 3D
pipeline, shader nodes, shadows, OIT, OpenSubdiv — a plan is a flat list; simpler is faster.

---

## 2. Modern Rust GPU 2D / vector rendering

| Engine | Approach and AA | Fit for the plan viewport |
|---|---|---|
| **[Vello](https://github.com/linebender/vello)** ([ARCHITECTURE](https://github.com/linebender/vello/blob/main/ARCHITECTURE.md)) | Compute: flatten → tile binning → **coarse** (per-tile lists, clip stack) → **fine** (per-pixel coverage + blend); analytic AA, no MSAA | Quality and clip-stack reference; compute stroke expansion incl. dashes/joins ([Levien & Uguray 2024](https://arxiv.org/abs/2405.00127)); heavy for 10⁶ paper-width lines |
| **[vello_cpu](https://docs.rs/vello_cpu)** | CPU port, same coverage model | Deterministic goldens with no GPU adapter |
| **[lyon](https://github.com/nical/lyon)** | CPU fill/stroke → meshes; caps, joins, dashes; no AA built in | Concave fills; not strokes |
| **[kurbo](https://github.com/linebender/kurbo)** | Curves, flattening, stroke offset, dash iterators | **Use**: shared CPU geometry for flatten, dash, stroke |
| **[Pathfinder](https://github.com/servo/pathfinder)** ([blog](https://pcwalton.github.io/_posts/2017-02-14-pathfinder.html)) | GPU vector + font rasteriser, tiled masks, analytic AA | Ideas only (tile-local masks); dormant |
| **Skia** Ganesh / Graphite ([docs](https://skia.org/docs/user), [Graphite](https://github.com/google/skia/tree/main/src/gpu/graphite)) | Stencil-then-cover, analytic AA (AAA), MSAA; Graphite adds draw lists + atlas | Too heavy; lesson is its AA policy |
| **[Impeller](https://github.com/flutter/flutter/wiki/Impeller)** | Precompiled shaders, explicit passes, glyph atlas, stencil-then-cover + MSAA | Lesson: frame predictability |
| **[femtovg](https://github.com/femtovg/femtovg)** | NanoVG-style tessellation + AA fringe triangles | UI panels only; fails the linework bar |

**Verdict.** Tessellation + MSAA alone is rejected: 4× MSAA
misplaces a 0.49 px line by 0.32 px (80/255). **Analytic coverage** (linework card, Skia AAA,
Vello fine stage, [Manson & Schaefer 2013](https://onlinelibrary.wiley.com/doi/abs/10.1111/cgf.12070))
gives 0.0075 px / 1/255 and is the default for strokes. **Stencil-then-cover**
([Kilgard & Bolz 2012](https://dl.acm.org/doi/10.1145/2366145.2366191),
[Loop & Blinn 2007](https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-25-rendering-vector-art-gpu))
handles concave fills (fan or lyon for convex) with analytic edge AA. **SDF / MSDF**
([Green 2007](https://cdn.akamai.steamstatic.com/apps/valve/2007/SIGGRAPH2007_AlphaTestedMagnification.pdf),
[msdfgen](https://github.com/chlumsky/msdfgen)) suits glyphs over wide zoom ranges, not 0.13 mm
lines; **compute rasterisation** (Vello) pays only for thousands of complex fills.

---

## 3. CAD-specific line rendering

- **Precision and AA quad.** Coordinates reach ±10¹⁵ µm, where an `f32` ulp is ≈ 67 m: subtract
  a **view origin** in `f64`, convert the residual to device px in `f64`, cast to `f32`,
  re-derive on pan. One instance per segment/arc: vertex shader expands to `half_width + 1` px,
  fragment shader computes exact `{pixel ∩ capsule}` area (`linework.rs` covers capsules, arcs,
  hatch strips).
- **Width is a paper property.** `width_px = lineweight_mm × px_per_paper_mm × dpr` (96 dpi,
  DPR 1 → 3.779528 px per mm), zoom-independent (1:100: 0.25 mm pen = 25 mm on the model).
  "Display lineweight" (clamp ≥ 1 px or zoom-scaled) is a labelled viewing aid only.
- **Hi-DPI.** DPR scales device pixels, not paper semantics: instances carry colour and
  paper-mm width, the vertex shader multiplies by `dpr`, coverage is in device px — one path
  for DPR 1, 1.5, 2, 3.
- **Crisp hairlines.** Never widen a 0.13 mm pen to 1 px for *plot*; true sub-pixel coverage is
  accurate and legible. A screen-only hairline mode (≥ 1 px, coverage-scaled alpha) is fine if
  recorded in state.
- **Depth and joins.** **Painter order, no depth buffer**: fills → hatches → strokes → overlay,
  by layer draw order then entity id. If a depth buffer is ever introduced (mixed 3D), bias
  lines toward the viewer with `DepthBiasState`
  ([Vulkan](https://docs.vulkan.org/guide/latest/depth.html)). Butt caps on lines, round or
  miter joins on polylines (limit ~2–10), round caps on arcs; butt/miter ends are
  fragment-shader half-plane clips or a CPU bevel.
- **Linetypes / dashes.** Patterns live in **paper mm** (ISO pattern × entity linetype scale,
  never zoom); expand to dashes on the CPU with kurbo, cached per revision, so viewport, SVG
  and PDF share dash geometry.
- **Styling, hatches, fills.** Blood resolves style once per entity (colour, lineweight
  1/100 mm, linetype, plot override); the GPU instance carries resolved colour + width; ISO 128
  is one shared table. Polygon-clipped hatch lines are Blood's semantic source and draw as
  ordinary line instances (the card's analytic hatch shader is a convex-only fast path). Fills:
  fan for convex, lyon or stencil-then-cover for concave, analytic edge AA.
- **Text.** `fontdue` (pinned): no shaping, bidi or fallback. Use
  **[parley](https://github.com/linebender/parley)** (shaping, fontique fallback, swash
  rasterisation) or **[cosmic-text](https://github.com/pop-os/cosmic-text)**, over
  **[swash](https://github.com/dfrg/swash)** / **[rustybuzz](https://github.com/harfbuzz/rustybuzz)**.
  Needs Arabic/Hebrew/Devanagari shaping; a **lazy CJK fallback chain** (eager fallback faces
  cost ~0.9 s of the ~1.7 s first frame, [performance.md](../performance.md)); a glyph atlas
  keyed by (font, size_px, subpixel x-bin), rotated for aligned dimension text. MSDF/SDF
  ([Green 2007](https://cdn.akamai.steamstatic.com/apps/valve/2007/SIGGRAPH2007_AlphaTestedMagnification.pdf),
  [msdfgen](https://github.com/chlumsky/msdfgen)) only for extreme zoom ranges; paper-defined
  heights suit a size-indexed atlas.
  **One metric source:** return font-table advances to Blood; `text_width_em` is approximate.
  Dimensions/leaders: Blood overlay geometry (extension lines, ticks, arrowheads, text anchor)
  on screen and paper.

---

## 4. Viewport performance: 60 fps at 10⁶ entities

**Retained scene per revision.** Pack the display list once per Blood revision — SCN1 is the
prototype: 2323 items → 916 659 B in 4.6 ms min / 5.5 ms mean
([performance.md](../performance.md)). For 10⁶ entities, chunk it (~4 096 entities/chunk, header
= bbox + revision): an edit repacks only dirty chunks, uploaded via `queue.write_buffer`
or a [wgpu `StagingBelt`](https://docs.rs/wgpu/latest/wgpu/util/struct.StagingBelt.html) into
existing buffers — no per-frame rebuild; persistent-mapped memory is measured, not assumed.

**Index, tiling, culling.** Packed static R-tree/BVH over entity AABBs per revision
([rstar](https://github.com/georust/rstar) to prototype; [flatbush](https://github.com/mourner/flatbush)-style
for release; [Guttman 1984](https://dl.acm.org/doi/10.1145/602259.602266)).

- *Frustum culling* is an exact 2D rectangle query — the main cull. *Tiling* (per-tile
  instance ranges) limits pan/zoom work to intersecting tiles. *LOD*: at zoom-out, entities
  below ~0.5 px collapse to per-tile counters ("plan overview"), a labelled approximation
  (not golden-covered). *Occlusion culling* is nearly moot in 2D painter order; the analogue
  is **overdraw culling** — skip fills covered by an opaque fill above — plus viewport clip.
- *GPU-driven culling* (compute cull + compaction + `multi_draw_indirect`,
  [Dawn](https://dawn.googlesource.com/dawn/+/HEAD/docs/dawn/features/multi_draw_indirect.md),
  [Haar & Aaltonen 2015](https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf))
  pays only at 10⁵–10⁶ instances; 100 000 instances already take 3 draw calls. Start CPU-side.

**Frame budget** (60 fps = 16.7 ms; 1M entities loaded, ~300k visible, 1600×1000):

- input → Blood handler → state: **0.5 ms** (keep camera math out of Blood);
- R-tree range query + LOD + sort + instance build (SoA, ~32 B/stroke): **2.0 ms**;
- delta upload, chunked `write_buffer` (300k × 32 B = 9.6 MB — never per pan): **0.5 ms**;
- GPU fills, strokes + overlay: **2–8 ms** (few ms on a discrete GPU; WARP ~100× slower);
- UI, present + slack: **5 ms** (text atlas cached) → **p95 ≤ 16.7 ms, aim p95 ≤ 8 ms** on
  RTX-4050 class.

**Profiling.** Split CPU time (Blood layout vs Rust prepare vs submit) and GPU passes via
`TIMESTAMP_QUERY` + [wgpu-profiler](https://github.com/Wumpf/wgpu-profiler); captures in
RenderDoc/PIX/Tracy; 10 warm-up + 120 frames, p50/p95/p99 on a named host. **Never quote
WARP as performance**: it is the golden adapter (170–250 ms per 640×400 frame, 2.4–3.1 s
capture wall per state). Real-GPU baselines: 0.23–0.46 ms p50, 0.52–0.86 ms p95 steady
frames; WARP↔GPU parity within 0.038 % of pixels at diff > 8 (budget 0.5 %); WARP repeats
byte-identical.

---

## 5. Getting plans to paper

**One geometry, two transforms.** A Blood **plan display list** (entities in µm, resolved
style, clips, glyph runs, sheet layout) feeds SVG, PDF and the viewport. The viewport adds only
a view transform (pan/zoom, DPR-aware); the paper transform is exact — paper mm = model µm ×
0.001 / scale denominator at an integer-snapped sheet origin (v0: 1:1). Pen widths, dash
scale, hatch spacing, text height and clips are evaluated in paper mm first, so viewport and
plot cannot disagree.

- **SVG:** deterministic and byte-identical today; standalone print needs real mm units and
  embedded or outlined fonts (text-as-text stays for eval DOM checks).
- **Vector PDF:** deterministic, standard-14 Helvetica + WinAnsi, no timestamps/images,
  **not embedded, no PDF/A claim** ([docs/render.md](../render.md)). Gaps: embedded/subset
  fonts (`ToUnicode`) for glyphs outside WinAnsi — mandatory for CJK and **PDF/A-2b**
  (ISO 19005-2; validate with [veraPDF](https://verapdf.org/)). Page boxes in points at exact
  size ([ISO 32000-1](https://www.iso.org/standard/51502.html)), widths unrounded (0.25 mm =
  0.7087 pt), no "fit to page", fixed order, `undated` unless declared.
- **Eval screenshots:** headless WARP (`--adapter cpu`, offscreen) is the
  golden path (repeat runs byte-identical, WARP↔GPU parity ≤ 0.038 %); add **vello_cpu** for
  pure-CPU goldens without DX12/WARP on CI, **resvg** for 300 dpi SVG rasterisation.
- **Golden and semantic tests:** *semantic* first, AA-independent — entity extents, coverage
  probes, zero label overlaps, PDF text extraction, byte-equal plot files; then *pixel
  goldens* on a declared adapter with SSIM tolerance
  ([Wang et al. 2004](https://ieeexplore.ieee.org/document/1284395)) or pixelmatch, plus
  positive controls (MSAA-only, 1-bit) that must fail.

---

## 6. Recommendation for Scarpa's plan loop

```
Blood (document revision r)            Rust viewport (per frame unless noted)
─────────────────────────────          ──────────────────────────────────────────
plan model ─► resolve style/clips      chunk cache (revision-keyed; delta upload on edit)
           ─► plan display list ────► R-tree query + tile/LOD ─► instance SoA
              (scarpa.plan.draw/1)                                  │
           ├─► SVG · PDF plot (1:1)  passes: fills → hatches → strokes → overlay
           └─► display list JSON     ID pass ─► async pick (1 frame, no stall)
```

**Blood vs Rust.** *Blood:* plan model, exact geometry, linetype/lineweight rules, layer/style,
clips, hatch clipping, annotations, display-list order/ids, SVG/PDF bytes, PROPOSED honesty.
*Rust:* view-relative f64→f32 projection, AA shaders, instancing, shaping/atlas, R-tree, chunk
upload, ID pick, PNG rasterisation, perf/eval harness. Rust never re-derives hatch or dash
semantics; Blood caches host-supplied font metrics.

**Contract.** `scarpa.plan.draw/1`: chunks of primitives (segments, arcs, fills, clip refs,
glyph runs) with resolved colour, paper-mm width, linetype, state tag, revision and hash;
SCN1 stays for the frozen 3D viewer.

| Concern | Crate / method |
|---|---|
| GPU, curves, dash | `wgpu` 31 + `winit` (pinned); `kurbo` for flatten, dash, offset, caps/joins with SVG/PDF semantics |
| Text | `parley` + `swash`/`fontique` (or `cosmic-text`); `fontdue` fallback — shaping, bidi, lazy CJK fallback, subpixel atlas |
| Fills, index, pick, eval, profiling | `lyon` or stencil-then-cover; packed R-tree/BVH (`rstar` prototype); async ID picker; WARP + `vello_cpu` + `resvg`; `wgpu-profiler` |

**Prototype order.**

1. **Stroke renderer:** linework card as instanced segments/arcs (colour, paper-mm width,
   view-relative f64→f32); 1k–1M synthetic lines; N = 128 CPU reference test.
2. **Retained list:** chunked, revision-keyed, R-tree indexed; one edit → one chunk upload;
   1M-entity pan/zoom with no rebuild.
3. **Text and parity:** shaping, lazy CJK fallback, subpixel atlas, rotated dimension text;
   glyph positions vs the SVG run; one display list → WGSL, SVG, PDF with a 300 dpi
   plot↔viewport diff.
4. **Plot hardening and eval:** embedded/subset fonts, PDF/A-2b via veraPDF, 1:1 check (100 mm
   line = 100 mm); WARP + vello_cpu goldens, SSIM/coverage checks, failing positive controls.

**Phased targets** (targets, not yet measurements; WARP only for correctness):

| Phase | Measure | Target |
|---|---|---|
| P0 baseline | Linework card parity with plan instances | coverage ≤ 0.01 px, channel ≤ 2/255; MSAA, 1-bit controls fail |
| P1 retained + cull | 1M entities, pan/zoom, 1600×1000, RTX-4050 class | p95 ≤ 16.7 ms, ≤ 8 draw calls; 10k-entity first frame ≤ 1 s; query + build ≤ 3 ms CPU; LOD below 0.5 px |
| P2 text | 10k glyphs, CJK + Arabic | atlas hit ≥ 99 % on pan; shaping within 1 device px of SVG |
| P3 plot | A3 1:100, 1M entities, CJK | SVG/PDF byte-identical on rerun; PDF/A-2b passes veraPDF; 300 dpi SSIM ≥ 0.98 |
| P4 scale | 10M entities, first view | load ≤ 2 s; pan p95 ≤ 33 ms with LOD |

---

## 7. Annotated bibliography

- **Blender — [Depsgraph](https://developer.blender.org/docs/features/core/depsgraph/),
  [Draw Manager](https://developer.blender.org/docs/features/gpu/draw_manager/),
  [overlay engine](https://github.com/blender/blender/tree/main/source/blender/draw/engines/overlay),
  [selection buffer](https://github.com/blender/blender/blob/main/source/blender/draw/intern/draw_select_buffer.cc).**
  Tag-dirty → evaluate → extract → batch → draw; 2D overlay pass; ID picking.
- **Levien & Uguray, [GPU-friendly Stroke Expansion](https://arxiv.org/abs/2405.00127) (2024).**
  Parallel stroke offsetting, joins, caps and dashed-path expansion on the GPU.
- **Vello — [repo](https://github.com/linebender/vello), [ARCHITECTURE](https://github.com/linebender/vello/blob/main/ARCHITECTURE.md),
  [vello_cpu](https://docs.rs/vello_cpu).** Coarse/fine sparse-strip compute rasterisation;
  CPU port for deterministic CI goldens.
- **Kilgard & Bolz, [GPU-accelerated path rendering](https://dl.acm.org/doi/10.1145/2366145.2366191)
  (TOG 2012); Loop & Blinn, [Rendering Vector Art on the GPU](https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-25-rendering-vector-art-gpu)
  (GPU Gems 3, 2007); Manson & Schaefer, [Analytic Rasterization of Curves](https://onlinelibrary.wiley.com/doi/abs/10.1111/cgf.12070)
  (CGF 2013); Green, [Improved Alpha-Tested Magnification](https://cdn.akamai.steamstatic.com/apps/valve/2007/SIGGRAPH2007_AlphaTestedMagnification.pdf)
  (SIGGRAPH 2007); [msdfgen](https://github.com/chlumsky/msdfgen).** Stencil-then-cover,
  implicit fills, exact area coverage, SDF/MSDF glyphs — foundations under the linework card.
- **Haar & Aaltonen, [GPU-Driven Rendering Pipelines](https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf)
  (SIGGRAPH 2015); Guttman, [R-Trees](https://dl.acm.org/doi/10.1145/602259.602266), [rstar](https://github.com/georust/rstar),
  [flatbush](https://github.com/mourner/flatbush).** Compute culling, indirect draws (note the
  scale threshold); packed spatial indexes.
- **Skia ([docs](https://skia.org/docs/user), [Graphite](https://github.com/google/skia/tree/main/src/gpu/graphite)),
  Impeller ([wiki](https://github.com/flutter/flutter/wiki/Impeller)), Rust text
  ([parley](https://github.com/linebender/parley), [cosmic-text](https://github.com/pop-os/cosmic-text),
  [swash](https://github.com/dfrg/swash), [rustybuzz](https://github.com/harfbuzz/rustybuzz)).**
  Production GPU 2D and text: AA policy, glyph atlases, shaping, fallback.
- **Microsoft [WARP](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/directx-warp),
  [wgpu-profiler](https://github.com/Wumpf/wgpu-profiler), [SSIM](https://ieeexplore.ieee.org/document/1284395),
  [ISO 32000-1](https://www.iso.org/standard/51502.html), ISO 19005-2,
  [veraPDF](https://verapdf.org/).** WARP vs perf target, GPU timers, perceptual tolerance, PDF
  units, PDF/A-2b conformance.
