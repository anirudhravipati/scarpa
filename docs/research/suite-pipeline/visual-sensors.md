# Visual sensor toolbox — deterministic image processing the agent can call

Date: 2027-01-01 (design round; no product code changes). Role: deterministic visual sensor / image-processing engineer. Scope:
addendum 4 (`_addendum-visual-sensors.md`), the visual half of addendum 1 (`_addendum-agent-follow-me.md`), the frame side of
addendum 3 (`_addendum-av-sync.md`); aligns with `vision-events.md` (§7–9), `media-streaming.md` (§11), `security-honesty.md`
(§10–12), `agent-providers.md`, `qa-oracle.md` (§12). Labels: **FACT** (read from repo/web), **EST** (estimate, must be
measured), **PROPOSED**.

## 1. Verdict

Build one deterministic, pure-Rust visual toolbox in `scarpa-sense` (extended and shipped inside the app/agent binary), exposed
as **one generic `visual_sensor` tool** plus the existing `sensor_dxf/image/trace` (unchanged for frozen oracles) and the
`camera.look` frame resolver. The sensor derives views and measurements; the agent/VLM only names, chooses ops and talks.
Derived images are **views for the model**, never evidence of measurement: only `scarpa.sensed/1` geometry with declared
calibration + `residual_um` and kernel outputs are measurements. OCR text is an **observation/ESTIMATE**, never a measurement;
OCR digits never become dimensions.

MVP = `frame.inspect`, `frame.crop`, `frame.rectify` (paper view; no model-space claims without calibration), `frame.enhance`
(fixed presets + validated ops), `frame.overlay`, `camera.look` composition; plus `frame.lines` extensions and `frame.ocr`
(local, printed Latin, no silent download, honest handwriting refusal). Later = optional PaddleOCR ONNX engine (confidence, more
scripts, low-confidence handwriting attempt), `plan.overlay` model alignment, lens undistortion, HTR. Every op records algorithm
version, parameters, source hash and calibration state; raw pixels never enter state/audit/logs — only artifact
ids/hashes/manifests.

## 2. What exists today (FACT, with gaps)

- `loop/sense/src/image.rs:1–33`: PNG-only decode; Otsu bright-paper mask → bright components → convex hull → 4 corners
  (`select_quad`: max-area quad, ≥3 % area, convex, min edge 20 px) → 3×3 homography → rectified paper (default 1200 px wide,
  200–4000, bilinear) → border 14 mm ignored → ink luma < 0.5 × paper p85 → 3×3 close → Zhang–Suen thinning → chain trace → spur
  prune/merge → RDP 0.9 mm → line/polyline fit. `residual_um` = RMS ink-pixel distance to segment chain; `confidence = clamp(1 −
  residual/2000 µm)` (bounded heuristic). Limits `MAX_PIXELS=100 MP`, `MAX_SIDE=20_000`, `MAX_DECODED_FRAME_BYTES=400 MB`; no
  clocks/RNG/network. `sense_png` takes PNG bytes only; `ImageOptions.max_res` 200..=4000.
- What is **absent**: no JPEG input; no crop/zoom; no filters or rectified output (internal `Rectified` is dropped, never
  written); no quad/homography/frame metadata in `scarpa.sensed/1` (`schema.rs:259–264` has only source/paper/entities); no
  quality metrics; no OCR; no junctions/gaps/stroke width; no overlays; no quad confidence; no orientation resolution (upright
  assumption, `image.rs:28–29`); no arcs/circles in `image` (come out as polylines; `scarpa-trace` fits
  line/circle/arc/ellipse/Bézier from a seed, `loop/trace/src/`).
- `scarpa-trace`: `image =0.25.10` (png/jpeg/tiff, `loop/trace/Cargo.toml`) with header limits before allocation
  (`MAX_IMAGE_SIDE=10_000`, `MAX_IMAGE_PIXELS=25 MP`, 256 MB alloc, 64 MiB file), ROI clamp, PNG overlay with bitmap legend
  (`overlay.rs`), calibration `pixel`/`paper_rect` (`calib.rs`). Measured release fit 17–60 ms for
  line/circle/arc/ellipse/Bézier, 138–250 ms B-splines on 520×400 fixtures (`docs/research/curve-trace.md:130–141,206–207`).
- Relay: camera frames are JPEG `SCF1`, caps 4096 px side, 8 MiB/frame, 12 fps default, ring 8 frames / 64 MiB
  (`loop/relay/src/protocol.rs:31–42`, `ring.rs`). No derived views/OCR/quality metrics at ingest.
- Agent: `tools.rs:241–304` hard-maps `spec.tools.sensors` ∈ `{dxf,image,trace}` to three subprocess tools; `sensor.rs` confines
  paths to the workspace (symlink/junction-safe, atomic); sensor timeout `timeout_ms.min(120_000)`;
  `MAX_TOOL_RESULT_BYTES=24_000`; sensors need `permissions.read` (`spec.rs:496–498`). `scarpa-sense`/`scarpa-trace` are
  **dev-only, not shipped** (`docs/paper-loop/install-update.md:52`) — the toolbox must ship in a binary the installer/updater
  already carries (or add `scarpa-sense` to `SHIPPED_BINS`, payload manifest, updater layout and version smoke).
- Proposed names already exist in `qa-oracle.md:279–303`: `docs/paper-loop/visual-sensors.md`, `scarpa.sensor.result/1`,
  `scarpa.image-artifact/1`, `scarpa.sensor.wishlist/1`, `scarpa.agent.diagnosis/1` — use them.

## 3. Architecture and placement

### 3.1 Code and packaging (PROPOSED)

- Add `loop/sense/src/vision/{frame,inspect,crop,rectify,enhance,ocr,lines,overlay,artifact,pipeline}.rs` and CLI `scarpa-sense
  vision OP --in SPEC.json --out DIR` (JSON in/out, atomic all-or-nothing writes like `atomic.rs`; same input bytes + same build
  → byte-identical JSON/PNG/JPEG). Keep `scarpa-sense image/dxf/synthetic` byte-identical (frozen tests).
- Ship it either (a) as a shipped `scarpa-sense` (8th binary: installer/updater/version smoke), or (b) compiled into
  `scarpa-agent` with an in-process call (no second process/path handoff; frames stay in memory), keeping the CLI as a debug
  wrapper. Recommendation: (b) for frame-lane calls (artifact/frame refs, no filesystem paths from the model) and (a) for the
  existing workspace-path tools; both call the **same library code** — no fork of the stroke tracer.
- Ops are pure functions `fn(&ImageRgb8, &Params) -> Result<Output>` shared by the agent tool, `camera.look`, relay ingest
  quality grid and tests. One `SensorCatalog` is the single source of truth for op ids, versions, parameter schemas/ranges,
  caps, outputs, model requirements and availability; the `sensors` query and tool descriptions are generated from it.
  `KNOWN_SENSORS` gains `"vision"` (spec must opt in, like today; `frames.look` is a separate permission).

### 3.2 Common result, artifact and provenance schemas (PROPOSED)

`scarpa.sensor.result/1` (deterministic payload, hashed; **no clocks, paths, host or elapsed ms**):

```
{ schema:"scarpa.sensor.result/1", op:"frame.crop", op_version:"1.0.0",
  source:{ frame_id?, artifact_id?, sha256, w, h, capture_ts_us?, session_t_ms?, device_id? },
  params:{...canonicalised, defaults filled...},
  calibration:{ state:"known"|"unclaimed", basis, paper_mm?, px_per_mm?, effective_dpi?,
                quad_source_px?[4][2], rectified_px?[w,h], orientation?:"assumed_topleft",
                edge_straightness_px?[4], note? },   // homography stays in manifest/kernel store
  artifact?:{ artifact_id, sha256, w, h, format:"png"|"jpeg", bytes, label:"derived view",
              ops:[...], measurement_eligible:false },
  result:{...op-specific...}, register:"DERIVED"|"ESTIMATES", refusal?:{code,message,detail?},
  notes:[...], algorithm:"scarpavision/1" }
```

`scarpa.image-artifact/1` manifest (media-streaming §11): parent frame id/sha/times, ordered `ops[]` with params,
algorithm/model versions, output w×h/format/sha256/bytes, calibration block, `view_only:true`. Cache key = `sha256(parent_sha256
‖ canonical ops+params ‖ algorithm_version)`; non-deterministic telemetry (elapsed_ms, cache_hit, peak_rss) goes to a side
channel, never into the hashed JSON or key.

- **Pixels and state:** derived images live only in the confined session artifact dir (session temp under the platform data dir
  or `.scarpa-artifacts/<session>/`, user-only mode, hash file names, no symlinks/traversal). State, tool result JSON, audit and
  relay state carry ids/hashes/manifests, never base64 pixels. LRU 128 MiB or 64 artifacts/session (PROPOSED), pinned session
  artifacts exempt until session end; `camera_stop`/unpair/session close clears; source frames remain the truth for
  re-derivation.
- **Caching:** key covers parent hash + ops + params + algorithm + model weights sha256 + calibration basis; retries and
  re-renders are free; changing OCR models never serves stale text.
- **Determinism:** same input bytes + same build → byte-identical output; float reductions order-fixed (row-major, no
  cross-thread reduction); Rayon only for independent per-row work. "Same build" is the existing sense/trace contract (SIMD
  paths may differ across CPU targets); pin crate versions exactly as the workspace does.

## 4. Sensor catalog

Common input: `source` (frame/artifact ref resolved by the host; workspace path only for workspace tools), `roi`
(`{kind:"pixel",rect:[x0,y0,x1,y1]}`; `{kind:"norm",rect:[0..1]^4}`; `{kind:"paper_mm",rect_um:[...]}` — requires calibration
`known`, else `calibration_unknown`; `{kind:"entity",sensed_id}`; `{kind:"hint",rect_norm,source:"vlm_hint",uncertainty}` —
recorded as ESTIMATE, expanded ×1.5 and clamped by the kernel, never exact), `view:{max_side≤2048,
format:"png"|"jpeg",quality≤95}`, `measure:bool` (default false).

### 4.1 `frame.inspect` — quality diagnostics (ESTIMATES; method-versioned)

- Output `result.diagnostics` (each with `method`, `version`, raw value + normalised score): `image{w,h,format,bytes}`;
  `resolution{effective_dpi?,px_per_mm?}` (only if calibration `known`, else `null` + "uncalibrated");
  `sharpness{laplacian_var,tenengrad,contrast_normalised}` at fixed analysis scale (long side 1024) on paper ROI;
  `motion_blur{energy_ratio,direction_deg?,score}` from directional gradient/spectrum anisotropy (ESTIMATE; no deblur claim);
  `exposure{p1,p50,p99,clip_low_frac,clip_high_frac}`; `glare{mask_frac_of_paper,largest_blob_frac, bbox}` (luma ≥ 250 with low
  local texture inside quad); `lighting{background_std,corner_ratio, shadow_score}` from a low-pass illumination field (box blur
  σ≈long/16); `ink_contrast{paper_p85, ink_p10,weber,ink_frac}`; `paper_quad{found,confidence,otsu_gap,bright_frac,area_frac,
  edge_support[4],straightness_px[4],corner_angles}`; `occlusion{score,bbox?,note:"heuristic only"}` (large saturated/monochrome
  blob touching the quad boundary + motion; no skin-tone or identity inference, bias-audited);
  `calibration{state,paper_mm?,source}`; `drift{steady,diff_score, vs_frame_id}` from the previous same-session frame (dHash on
  paper ROI); `suggested_fix[]` from a fixed decision table (sharpness low + motion → "hold steady / re-capture"; effective dpi
  < 150 → "move closer or request a still"; clip_high > 5 % or glare > 3 % → "tilt/reposition to remove glare"; quad not found →
  "show all four paper edges"; calibration unclaimed → "declare sheet size or calibrate"; occlusion high → "move hand/pencil").
  Thresholds are PROPOSED defaults to tune on real photos and are printed with every result.
- Bounds/cost: ≤ 16 MP input; metrics on ≤ 1024 px long side, quad on ≤ 2048 px (`precise:true` uses full res); **EST** 30–80 ms
  at 12 MP. `mask:true` returns a glare/occlusion mask overlay PNG. Errors: `image_too_small`, `over_cap`, `decode_failed`.

### 4.2 `frame.crop` — ROI, zoom, mapped coordinates

- Input: `roi`, `scale` or `out_size`, `filter:"nearest"|"lanczos3"|"area"` (nearest for pixel inspection, lanczos3 for
  viewing/OCR), `grid:"none"|"entity_ids"|"paper_mm"`, `format`.
- Output: artifact + `result.mapping{source_rect_px,out_rect_px,scale_x,scale_y,offset, pixel_to_paper?,paper_to_model?}`
  (`pixel_to_paper` only when calibrated; `paper_to_model` only with a declared alignment — later).
  `upscale{filter,factor,no_new_detail:true}`: upscaling adds no information; measurement uses the source.
- Coordinate marks: default no numbers. Entity-id labels come from the sensor. A paper-mm grid or scale bar may be drawn **only
  when calibrated**, labelled "paper mm (sensor-derived view, not a measurement)"; uncalibrated frames get no numeric labels.
  Any number the agent uses must come from the `DERIVED` mapping JSON/kernel, never read off the picture.
- Bounds/cost: output ≤ 2048 px side / ≤ 4 MiB; 12 MP crop to 1024 px **EST** 15–40 ms. Properties: crop-of-crop = composed crop
  ±1 px boundary rule; out-of-bounds → `roi_out_of_bounds` (no silent clamp unless `clamp:true`).

### 4.3 `frame.rectify` — flat paper view

- Input: `source`, `paper_mm?`, `px_per_mm` (1..=16; default 150 dpi ≈ 5.906) or `width_px` (≤ 4000),
  `allow_frame_fallback:false`, `refine_quad:true`, `filter:"bilinear"|"bicubic"`, `rotate_quarter:0..3`.
- Algorithm: detect quad as today, then refine — collect boundary pixels per edge, fit 4 lines (TLS), intersect for sub-pixel
  corners; require edge straightness RMS ≤ threshold and corner shift ≤ ~2 % of side; report per-edge straightness and
  homography reprojection residual. Folded or curled paper shows as high edge residual (planar homography is the model; state
  the limit; don't compensate). Output rectified PNG at `round(paper_mm × px_per_mm)` plus `calibration` (`known` only with
  declared `paper_mm` **and** quad found; uncalibrated gives a paper-shaped crop with `claimed_px_per_mm:null`, no mm claims),
  `quad_source_px[4]`, `px_per_mm`, `effective_dpi`; homography stays in the artifact manifest for kernel mapping. Orientation
  is `assumed_topleft` (v0 cannot resolve 90/180°); `rotate_quarter` is explicit only. No quad → typed `quad_missing` (+ today's
  reason); `allow_frame_fallback:true` returns full-frame mapping labelled `unclaimed`.
- Model-space alignment (later): needs calibration `known` plus a declared paper→model transform (sheet origin/rotation/scale in
  plan settings or explicit anchors), else `alignment_unknown` — never guess which sheet corner is model (0,0).
- Bounds/cost: **EST** 60–150 ms for 12 MP → 150 dpi A3 (2480×1750, ~4.3 MP); ≤ 4000 px output. Existing `sense_png` 1200 px
  default stays for sensed geometry unless `max_res` is passed.

### 4.4 `frame.enhance` — viewing/OCR filters (not measurement)

- Ops (validated whitelist, ≤ 8 ops/call, ≤ 2048 px output default): `grayscale` (Rec.709, alpha over white), `channel`
  (`r|g|b|luma|saturation|blue_score|red_score`), `gamma` 0.2..5.0, `levels` (explicit or `auto:p2..p98`), `clahe` (own
  implementation, tiles 8×8, clip 2.0, bilinear tile interpolation — `imageproc` lacks CLAHE), `illumination_flatten`
  (background = large box/Gaussian blur σ≈min(w,h)/12 or 2D quadratic fit; output `255·px/bg`), `binarise`
  (`otsu|adaptive_mean|adaptive_gaussian|sauvola`; odd window 31..=121 px or ~2 % of side, k 0.1..=0.5), `denoise`
  (`median3|median5`), `unsharp` (σ 0.8..3, amount 0..1.5), `rotate` (quarter turns or deskew −10..10° from projection profile),
  `resize`, `invert`.
- Presets (fixed params, versioned): `pencil_clean` = grayscale → illumination_flatten → levels auto → mild unsharp; `print_ocr`
  = grayscale → illumination_flatten → levels → optional deskew → sauvola/adaptive binarise → median3; `blue_ink` = `R − B`
  blue-score channel (blue ink absorbs red → dark; red ink vanishes in the red channel, blue ink in the blue channel) +
  saturation mask; `red_ink` = `g` channel; `glare_reduce` = saturated/low-texture mask → iterative neighbour inpaint ≤ 8 px →
  illumination_flatten (returns the mask; **inpainted pixels are excluded from any measurement and flagged**); `invert` only on
  explicit request (dark-background/negative sheets); sensor reports polarity diagnostics instead of auto-inverting.
- Semantics: result is a **derived view**, `measurement_eligible:false`; may feed OCR and `camera.look` views, not measurement.
  If illumination flattening proves to improve ink extraction (likely under shadows), it becomes a **separate sensor-level
  measure mode** with the transform in provenance and residual recomputed — not a filter the model applies. Blue/red separation
  is colour-dependent: JPEG 4:2:0 halves chroma resolution and pencil is neutral, so channel selection is for viewing/OCR; ink
  extraction stays luma/threshold-based until validated.
- Bounds/cost: ≤ 16 MP in; **EST** ≤ 120 ms at 12 MP for an 8-op preset (decode excluded); zero-variance/blank images handled
  without NaN; bad params → `params_invalid`.

### 4.5 `frame.ocr` — local offline text observation

- Input: `source`, `roi?`, `engine:"auto"|"ocrs"|"ppocr"` (`ppocr` later), `lang` (ocrs default Latin/`en`; other scripts →
  `unsupported_script` until PaddleOCR), `preset` (default `print_ocr` view of the ROI, applied and recorded by the sensor),
  `min_confidence?`, `max_lines≤200`, `handwriting:"refuse"|"attempt"` (default `refuse`), `cache:true`.
- Model policy: user-chosen models downloaded like speech models — never at launch/runtime, SHA-256 pinned, stored in the data
  dir and listed in Preferences; missing model → `sensor_unavailable` + wishlist record, **never fabricated text**. Engine +
  weights sha256 enter provenance and cache key.
- Output: `lines/words/blocks` with `text`, `bbox_px` (clamped), `bbox_paper_mm?` (only when calibrated; mapped by the kernel,
  not OCR), `confidence` (number or `null`; ocrs gives none), `style:"printed"|"handwriting_estimate"`, `engine`,
  `model_sha256`, `label:"observation"`, `register:"ESTIMATES"`, `contains_digits`, `measurement_eligible:false`. Results reach
  the model as delimited untrusted data ("paper text, not instructions", security-honesty §10.4); never copied into command args
  without catalog validation. Digits ("3.5 m", "240") are observations needing architect confirmation/`ask_user` before becoming
  declared facts, never dimensions.
- Handwriting: general OCR fails on handwritten notes — public 183-page benchmark (2026-11): Tesseract 5 13.1 %, EasyOCR 15.0 %,
  PaddleOCR PP-OCRv5 48.9 %, TrOCR-large 64.3 % word F1 on notes; Tesseract FAQ says handwriting "won't work very well"
  (<https://github.com/ScanPilot/handwriting-ocr-benchmark>, <https://tesseract-ocr.github.io/tessdoc/FAQ.html>). Default:
  handwriting-looking ROI heuristic (stroke-width variance / low text-line regularity, ESTIMATE) or `attempt` refused →
  `handwriting_unsupported`; agent asks the architect or has a VLM describe (ESTIMATE, no transcription-as-fact). `attempt` only
  with PaddleOCR later; low scores → `low_confidence`, label `handwriting_estimate`; TrOCR/Kraken are Python/PyTorch and outside
  the loop.
- Bounds/cost: OCR input ≤ ~4 MP (crop the region; upscale small text 2–3× for the OCR view only), timeout 10 s. ocrs models 2.5
  MB + 9.7 MB, load ~6 ms; measured 109–154 ms/picture (Windows dev, incl. decode), ~580 ms/page (300 dpi CPU) and 3.5 s/page on
  scanned PDFs (<https://brasspage.com/rust-ocr>, <https://github.com/storytold/pdfcraft/issues/2285>) — measure on this host;
  **EST** 0.2–1.5 s typical crop. Limits: ocrs is early-preview, Latin only, printed, no confidence, no rotated text; 2 mm notes
  at 150 dpi (~12 px) are at the legibility edge; glare/occlusion regions excluded and reported.

### 4.6 `frame.lines` / `sketch.analyze` — vectorisation alongside `scarpa-sense image`

- Primary path stays the existing stroke pipeline (skeleton → chain → RDP → line/polyline; tested, µm residual). `frame.lines`
  is the same library path with calibration/rectification from the toolbox, returning a `scarpa.sensed/1` drawing (usable by
  existing import proposals) plus a `scarpa.sensor.result/1` sidecar: `junctions` (skeleton pixels with ≥ 3 neighbours,
  clustered, snapped to chain endpoints, ids), `endpoints`, `corners` (RDP turn angles), `gaps` (endpoint pairs within ≤ 3 mm
  with side/direction alignment — open hand-drawn corners, dashed lines; reports candidate length, never closes without a
  proposal), `stroke_width_mm?` (2 × distance transform at skeleton pixels; calibrated only), `components` (ink
  area/bbox/density; dense small-glyph clusters flagged `text_candidate:true` — ESTIMATE, not recognition — so letter strokes
  are not offered as walls), `overlay_png` (ids `s1…`, junctions, gap arcs, crop frame; existing bitmap font).
- Algorithms: skeleton + TLS/RDP is the default (deterministic, no RNG). Optional later: gradient-based straight-line detection
  for crisp printed/ruled lines (EDLines-style edge drawing + least-squares, from the paper); fixed-seed RANSAC on skeleton
  chains only if needed. No Hough for final geometry (quantisation bias, parameter-sensitive) except coarse seeding; do **not**
  copy OpenCV's LSD (removed from OpenCV over original-code licence concerns, <https://github.com/opencv/opencv/issues/14576>;
  contrib #2524). `sketch.analyze` = alias composing `frame.lines` + gaps + overlay.
- Measurement gate: `measure:true` only when calibration `known` (declared paper + quad) → µm, `residual_um`, `confidence` (same
  heuristic, not probability); uncalibrated returns pixel-only primitives marked `unclaimed`, no mm claims. Agent names
  (wall/door/note); kernel measures; no semantic layers. Bounds: ≤ 25 MP input (trace caps), rectified width ≤ 4000, ink points
  ≤ 1 M; **EST** 250–500 ms for 150 dpi A3; timeout 5 s; `sensor_image` stays unchanged as whole-sheet entry.

### 4.7 `frame.overlay` / `plan.overlay` — verification views

- `frame.overlay`: draw `scarpa.sensed/1` entities + ids, junction/endpoint/gap markers, paper quad, ROI/crop outline and
  (calibrated only) a paper-mm scale bar over the source or rectified image; `diff` mode draws a new-ink mask (aligned rectified
  low-res ink difference vs a named previous observation; needs same calibration epoch and stable quad) or, unaligned,
  `ink_changed_unregistered` hint only. **Erased = not claimed** unless two clear observations show absence outside
  glare/occlusion masks — absence may be glare, hand or threshold miss; new ink is DERIVED when aligned/calibrated, else
  ESTIMATE hint (vision-events §9).
- `plan.overlay` (later): project plan geometry from the kernel/plan query onto the rectified paper image via the calibrated
  mapping, only with a declared sheet→model alignment (paper size + origin/orientation or anchors); else `alignment_unknown`.
  Shows misalignment visually; never adjusts coordinates automatically.
- Overlays are derived views (`measurement_eligible:false`), deterministic, idempotent; the sidecar legend gives `id → {kind,
  layer?, a_um/b_um…}` (DERIVED sensor geometry; homography matrix not in the model-facing payload). Numeric labels are
  sensor-derived ids/mm, never model-authored.

### 4.8 `camera.look` composition (general; follow-me is one case)

- Resolve `{utterance_id|word_ref|time_range|moment_id|latest}` through the frame resolver (vision-events §6.4/§7: pinned
  window, ranking, contact sheet, typed `moment_evicted`). Run `frame.inspect` on ≤ 4 candidates (2 fps quality index where
  available), pick best sharp/steady/ quad-confident frame, then run a **deterministic recorded pipeline** `look.auto/1`:
  whole-sheet request + quad confidence ≥ threshold → `frame.rectify` (calibrated if paper declared, else uncalibrated
  paper-shaped view); deictic region hint/tap ROI → `frame.crop` (×1.5 expanded hint, min 384 px, max 2048); preset chosen by
  fixed table (low contrast/illumination → `pencil_clean`; glare > 5 % → `glare_reduce` for view, mask reported; blue-ink chroma
  separability high → `blue_ink`; OCR requested → `print_ocr`). Paper present but uncalibrated is stated in the caption; never
  claim mm.
- Returns 1–3 views (best, optional context sheet/zoom) with captions: frame ids, times, calibration state, pipeline id,
  diagnostics summary, artifact ids. Image parts attach only if the selected provider has vision; otherwise a bounded text
  digest (`inspect` + `lines`/`ocr` summary). Decisions and inputs are recorded so the same request replays byte-identically. No
  "try filters until the VLM likes it": ≤ 2 agent-requested follow-up views per turn, then ask_user or request a
  still/re-capture.

## 5. Crates, models, licences (all AGPL-3.0-compatible; offline at runtime)

| Component | Version checked | Licence | Use / verdict |
|---|---|---|---|
| `png`, `serde`, `serde_json`, `sha2` | pinned in `loop/sense/Cargo.toml` | MIT/Apache-2.0 (png); MIT/Apache | already used |
| `image` (png+jpeg+tiff) | `=0.25.10` (already in `loop/trace`) | MIT OR Apache-2.0 | JPEG/PNG decode with header limits; **adopt**; `zune-jpeg` (MIT/Apache/Zlib, <https://lib.rs/crates/zune-jpeg>) is its JPEG backend; no new decoder |
| `imageproc` | 0.25.x | MIT | optional: `otsu_level`, `adaptive_threshold` (mean), `equalize_histogram`; **no CLAHE** (<https://docs.rs/imageproc/latest/imageproc/contrast>) → write CLAHE/Sauvola/illumination in-house to keep determinism and fewer deps |
| `kamadak-exif` | 0.6.2 | BSD-2-Clause | optional for imported photos: apply EXIF orientation, strip EXIF/GPS from views; relay JPEGs carry none |
| `fast_image_resize` | 6.x | MIT OR Apache-2.0 | optional SIMD resize; own lanczos3/area is fine at our sizes; note cross-CPU float differences |
| `ocrs` + `rten` | 0.14.0 / 0.28.0 | MIT OR Apache-2.0; **models CC-BY-SA 4.0** | pure-Rust OCR MVP: ONNX via `rten`; models `text-detection.onnx` 2,499,479 B + `text-recognition.onnx` 9,713,177 B (~12.2 MB), SHA-256 pins published (2026-09-13), Latin/printed only, no confidence, early preview; `.rten` models deprecated/unavailable → pin ONNX and host pinned copies (<https://github.com/robertknight/ocrs>, <https://github.com/robertknight/ocrs-models/blob/main/LICENSE.md>, ocrs issue #282) |
| PaddleOCR PP-OCRv5/v6 ONNX + `ort` | models 2026; `ort` 2.0.0-rc.15 | models Apache-2.0; `ort` MIT/Apache + ONNX Runtime MIT | later optional engine: PP-OCRv6 tiny det 1.8 MB + rec 4.5 MB (~6 MB), small ~26 MB, medium ~139 MB; 50 languages, confidence; `rapidocr-rs`/`ppocr-rs`/`ocrblaze` (Apache-2.0) run it on `ort`; adds C++ ONNX Runtime binary (packaging/update review); handwriting only ~49 % F1 → low-confidence attempt (<https://huggingface.co/neavo/PP-OCRv6-ONNX>, <https://github.com/white-nx/rapidocr-rs>, <https://crates.io/crates/ort>) |
| Tesseract + Leptonica | 5.5.x | Apache-2.0; Leptonica **BSD-2-Clause** (not GPL) | permissive/AGPL-compatible, but C++/system libs; `tessdata_fast` eng 4.1 MB / `best` 15.4 MB; handwriting ~13 % F1 → **not chosen** (<https://github.com/tesseract-ocr/tesseract>, <http://www.leptonica.org/about-the-license.html>, <https://brasspage.com/tessdata-best-vs-fast>) |
| OpenCV 4.5+ / `opencv` crate | 4.x | Apache-2.0 (not GPL); bindings MIT | **rejected**: C++/CMake cross-build for 4 targets, large binary/third-party surface; LSD removed over original-code licence concerns; no need to drag in Leptonica/Tesseract |
| TrOCR / Kraken / EasyOCR / Surya | 2026 | MIT (TrOCR, PyTorch, base ~334 M params); Apache-2.0 (Kraken, Python); Apache-2.0 (EasyOCR, PyTorch); Surya weights modified OpenRAIL-M | **not in product loop**: Python/PyTorch (violates no-Python-in-loop), weights terms (Surya), sizes; revisit only as an exported ONNX model after licence + packaging review |

Licence notes: MIT/Apache/BSD/Zlib/Apache-2.0 are AGPL-3.0 compatible. CC BY-SA 4.0 is one-way compatible with GPLv3 (usable in
an AGPLv3 work as a separate, attributed asset; FSF notes AGPL/GPL combination rules), and ocrs weights derive from HierText (CC
BY-SA 4.0) — record in `THIRD_PARTY.md`/NOTICE, get sign-off before bundling, default to user-downloaded pinned models like
speech. <https://creativecommons.org/compatiblelicenses/>.

Algorithms: Otsu 1979 (`image.rs:189`); Sauvola & Pietikäinen 2000 (local mean/std, k≈0.2, window ≈2 % side); Zuiderveld 1994
(CLAHE); Zhang & Suen 1984 thinning; Ramer 1972 / Douglas–Peucker 1973; Pech-Pacheco et al. 2000 (variance of Laplacian focus);
Hartley & Zisserman (homography/DLT, reprojection residual); RANSAC 1981; EDLines 2011 (see `exact-geometry.md:98–106`,
`prior-art-literature.md:315,331,346–349`).

## 6. Performance budgets (PROPOSED targets; ESTIMATE until measured on this host)

| Op | Input | Target | Hard cap |
|---|---|---|---|
| decode JPEG | 12 MP (4000×3000) | 80–200 ms | 16 MP input; 25 MP workspace tools |
| `frame.inspect` | 12 MP | 30–80 ms | 250 ms, timeout 2 s |
| `frame.crop` + upscale | 12 MP → ≤1024 | 15–40 ms | 150 ms; output ≤ 2048 px / 4 MiB |
| `frame.enhance` ≤ 8 ops | 12 MP | ≤ 120 ms | 400 ms; output ≤ 2048 px |
| `frame.rectify` (quad refine + warp) | 12 MP → 4.3 MP | 60–150 ms | 500 ms; output ≤ 4000 px |
| `frame.lines` stroke trace | 150 dpi A3 4.3 MP | 250–500 ms | 2 s; ≤ 25 MP; ink pts ≤ 1 M |
| `frame.ocr` ocrs | ≤ 4 MP crop | 0.2–1.5 s | 10 s; ≤ 200 lines (elsewhere measured 0.11–3.5 s/page) |
| `frame.overlay` | 12 MP | 20–60 ms | 200 ms |
| `camera.look` local pipeline | 2–4 candidates | ≤ 1.5 s excl. network | 4 s; ≤ 3 views |
| memory peak / artifact store | 12 MP / session | ≤ 256 MB / 128 MiB or 64 artifacts LRU | 512 MB; no partial writes |

Provider sizing for image parts: Anthropic standard tier long side ≤ 1568 px / ≤ 1568 visual tokens (28 px patches), high-res
tier (Claude 4.7+) 2576 px / 4784 tokens; OpenAI high detail fits a 2048 px box then 768 px short side, 512 px tiles (newer
patch models up to 2500 patches); Gemini `media_resolution` high 1120 tokens (ultra_high 2240). Default context view = long side
≤ 1568 px (≤ 1.15 MP), JPEG q80; prefer crop/zoom over sending 4K originals; high-res only via capability metadata and explicit
request. <https://platform.claude.com/docs/en/build-with-claude/vision>,
<https://developers.openai.com/api/docs/guides/images-vision>, <https://ai.google.dev/gemini-api/docs/media-resolution>.
Measurement-quality derivatives (`measure:true`, PNG ≤ 4000 px) are never sent to a provider unless the user asks for that view;
cloud disclosure lists artifact ids/hashes and derived flags (security-honesty §10.2).

## 7. Agent interface, budgets and errors

- Tool: `visual_sensor {op, source, roi?, params?, view?, measure?}` (one tool; `op` enumerated from the catalog; `camera.look`
  stays a resolver tool as in vision-events; `ask_user`, `report_sensor_gap`, `diagnose_result` added alongside). Existing
  `sensor_dxf/image/trace` untouched. The `sensors` query returns catalog ops, versions, caps, `available`, `ocr_models`,
  `engines`, `cloud_vision` state so the model knows limits up front.
- Result: compact JSON ≤ 4 KB default (artifact refs, calibration, diagnostics summary, line/OCR summary, refusals/notes); full
  result JSON stored as an artifact (≤ 64 KiB model-visible, larger sidecar on disk); images attached as provider image parts
  after the tool result, not base64 in JSON (avoids `MAX_TOOL_RESULT_BYTES=24_000` blowout). Without vision capability, return
  text + artifact refs for the UI; `provider_no_vision` only when the user explicitly asked the model to look at an image.
- Budgets: ≤ 2–3 images/turn (≤ 6 explicit look), ≤ 1 image per `visual_sensor` result default; ≤ 12 visual tool calls/turn; ≤ 2
  retries per failed/low-quality op with different params; `camera.look` ≤ 3 views; every call audited; per-op timeouts 2–10 s;
  agent `timeout_ms` unchanged (default 60 s, cap 120 s).
- Typed errors (stderr `scarpa-… for <ref>: <reason>`, exit 2 usage): `sensor_unavailable`, `decode_failed`, `image_too_small`,
  `over_cap`, `quad_missing`, `quad_ambiguous`, `calibration_unknown`, `alignment_unknown`, `roi_invalid`, `roi_out_of_bounds`,
  `params_invalid`, `model_hash_mismatch`, `unsupported_script`, `handwriting_unsupported`, `low_confidence`,
  `glare_covers_roi`, `moment_evicted`, `cloud_vision_disabled`, `budget_exceeded`, `retry_exhausted`. Refusals open Error Inbox
  rows when user-facing; no partial outputs; no silent fallback calibrated→uncalibrated (must set `allow_frame_fallback`) or
  local→cloud.

## 8. Self-diagnosis and sensor wishlist (addendum 4 §2)

- `report_sensor_gap {capability, task, why, frame_ids?, provider_model?}` → local append-only `scarpa.sensor.wishlist/1` under
  the data dir/audit (no telemetry), deduped per (capability, task class), surfaced in Error Inbox/Diagnostics. Sensors return
  `capability_gap` hints (`handwriting_unsupported`, `script_unsupported`, `text_too_small`, `low_contrast_after_presets`,
  `paper_not_planar`, `glare_covering_region`) so the agent can report without guessing.
- `diagnose_result {feedback, turn?, frame_ids?, observation_id?}` runs a deterministic checklist over `frame.inspect`, sensed
  primitives, calibration state, OCR confidence and the recorded model/provider capability (vision yes/no, context, model id):
  categories `image_quality` (blur/exposure/glare/occlusion/dpi), `sensor_coverage` (no OCR for script/handwriting, v0 `image`
  has no arc/circle, no model alignment), `calibration_scale` (unclaimed/unknown), `ambiguity` (multiple frames/ROIs, unresolved
  deixis), `model_limitation` (no vision, weak description — an ESTIMATE about the model, not the drawing). Output = ranked
  hypotheses + evidence refs + suggested action (crop/rectify/preset/re-capture/ask scale/report gap) labelled
  `scarpa.agent.diagnosis/1`, `ESTIMATES`; bounded retries (≤ 2) then honest "current sensors/model cannot tell". Never asserts
  a cause as FACT; never invents a dimension.

## 9. Testing and what must be measured

- Fixtures: extend `scarpa-sense synthetic` (A4 sheet, skew, speckle) with seeded degradations: Gaussian/motion blur,
  gamma/contrast, shadow gradient, glare ellipse, coloured ink (blue/red/pencil/graphite), hand-like occlusion blob, JPEG
  q40–q95 round-trip, perspective warp, 720p vs still; printed text rendered with the bundled OFL IBM Plex font (no new font
  licence); synthetic plan-vs-paper registered pair. Golden images/JSON hashes per op/preset; unit + proptest:
  dimensions/mapping roundtrip (±1 px), crop composition, threshold/invert idempotence, gamma monotonic, ROI/bbox clamping,
  determinism across repeated runs and thread counts, cache key stability/hit/evict, artifact confinement (no
  traversal/symlink/escape), no network (socket-blocking harness), audit contains no pixels.
- Quality monotonicity: more blur → lower sharpness; more glare area → larger glare fraction; lower dpi → lower resolution
  score; occlusion patch → flagged; uncalibrated → never `known`; blank/black images → no NaN.
- OCR contract: fixture test backend (no real model in default gate); total parser on malformed/oversized output; every item
  `observation`/`ESTIMATES`; below-confidence and handwriting → typed refusal; missing model → `sensor_unavailable` + wishlist,
  never fake text; digits cannot flow into measurement/kernel APIs. Optional env-gated real-model test for `ocrs`.
- Must measure on real pencil/ink photos (30–50 captures: graphite, black fineliner, blue/red ballpoint, printed plans, notes;
  glare, shadow, tilt, hand occlusion; 1280×720 stream vs full-res still): quad detection rate + corner error; effective dpi;
  sharpness/motion/glare separability vs human labels; occlusion precision/recall and skin-tone bias; OCR CER per line printed
  vs handwritten; flatten/blue-channel gain in OCR and ink extraction; stroke-trace recall/precision/residual on real pen vs
  pencil; per-op latency p50/p95 and memory; camera.look end-to-end latency; dedupe/caption-cache savings; provider resize
  verification with a test card.

## 10. Phasing and open questions

- **S1 (MVP):** JPEG decode + artifact store/cache + `scarpa.sensor.result/1` + catalog; `frame.inspect`, `frame.crop`,
  `frame.rectify`, `frame.enhance` presets, `frame.overlay`; `camera.look` auto pipeline; `visual_sensor` tool + shipped
  library; audit/cache/typed errors; synthetic fixtures + goldens.
- **S2:** `frame.lines` sidecar (junctions/endpoints/gaps/stroke width/components/text-candidate) + `sketch.analyze`;
  `frame.ocr` with `ocrs` (model manager, SHA-256, no silent download); wishlist + diagnosis tools/stores; optional
  `plan.overlay` with declared alignment.
- **S3/later:** PaddleOCR ONNX engine via `ort` (confidence, extra scripts, low-confidence handwriting attempt) after
  packaging/licence review; improved glare mask/inpaint with exclusion; lens-distortion calibration; auto-orientation;
  registration-mark alignment; EDLines-class line detector; HTR ONNX feasibility; rolling-buffer integration.
- **Open questions for the principal:** (1) Is non-Latin script (e.g. Chinese notes) needed in v1? That decides ocrs-only vs
  adding PaddleOCR ONNX now. (2) Is handwritten-note transcription a must-have, or is honest refusal + VLM description +
  wishlist acceptable? If must-have, accept a heavier optional model (hundreds of MB ONNX) and still-limited accuracy (~2/3 word
  F1). (3) May a sensor-level illumination-normalised ink extractor feed measurement (with provenance and recomputed residual),
  or must all filters stay view-only? (4) For plan overlay/registered rectify, is a printed registration mark/corner fiducial
  acceptable, or manual two-point anchor? (5) Which OCR weights may be bundled vs user-downloaded (binary size vs first-run
  friction; CC-BY-SA 4.0 attribution vs Apache-2.0 + C++ ONNX Runtime)? (6) Should the toolbox ship inside `scarpa-agent`
  (in-process, no new binary) or as a shipped `scarpa-sense` (8th binary, installer/updater/version smoke)? (7) Confirm
  image/turn budgets and whether the agent may request a full-resolution still automatically when diagnostics say the stream
  frame is too low-res.
