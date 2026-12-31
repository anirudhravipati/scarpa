# Phase 10 — the embedded viewer (`scarpa view`): Rust/wgpu backend, minimal V0

**Status:** the Rust milestone of the Phase 10 viewer contract (Design
Consultant brief `ac847b40` rev 2, 3D/GPU Engineer brief `6db12046` rev 3) is
built and measured, and the interface is trimmed to the **minimal V0 viewer**
per the principal's direction of 2026-12-29 ("build a minimal viewer first and
verify whether the rendering is happening well"): **the picture, the eye, the
finger, the knife, the register line — five things and nothing else**.
`scarpa view BUILDING.json --capture-png OUT.png --state STATE.json` renders
real frames through `scarpa_viewer.dll` (Rust, wgpu), writes the PNG and its
manifest / layout / picks JSON, and every S1–S13 state has a committed golden
triple under `docs/design-eval/goldens/viewer/`. **The interactive winit
window, the product hover path and the scripted mode are built in the
viewer-window pass (§10; interface contract in
[docs/phase10-window-contract.md](phase10-window-contract.md))**:
`scarpa view BUILDING [VIEW]` opens the real window, `--script FILE --out DIR`
runs the same handler headless. This section's v1b statements that called the
window "not implemented" are kept below as the record of the v1b pass; §10
supersedes them.

- **Initial window fit (RQ-037, RQ-142 — survey pin 1, branch `fix/viewer-window-size`, this PR):** the viewer no longer opens larger than the display. On this laptop (1920x1080 at 125 %, work area 1920x1020, frame 18x47) `scarpa view examples\ordinary-house.scarpa` used to open a 2000x1250 client window (outer 2018x1297 at (160, 160): 258 px past the right edge and 437 px past the bottom of the 1920x1020 work area) with the legend cut at the screen edge and the whole status bar below the screen. `viewer/src/window.rs::create` now creates the window hidden at the requested logical size (1600x1000 default or `--size WxH`), measures the frame (outer minus inner) and the monitor work area (`GetMonitorInfoW` `rcWork` of the monitor the OS placed it on, via the winit Win32 handle), places the window with the pure `fit_window(requested_logical, scale, frame_px, work_area_px)` — wanted physical inner size = logical × scale snapped down to the integer dpr grid; ceiling = work area less the frame; floor = 320x200 logical × dpr; centred in the work area when there is slack, pinned to its origin when it fills or overhangs it — applies it synchronously (`SetWindowPos`, outer rectangle, `SWP_NOZORDER | SWP_NOACTIVATE`) before the surface is configured, and shows the window only after the GPU setup succeeded. The fit is applied once, at open: a later drag to another monitor, or a taskbar that appears or moves, is not re-fitted. On a work area smaller than the 320x200 minimum the window keeps the minimum and overhangs, pinned to the work-area origin. `--size` in window mode is a **requested** inner size and is clamped the same way; scripted mode never fits (`--size` there is the scripted window, unchanged); `--window-smoke` opens the real window and applies the fit. On this laptop the default now opens at 1902x973 inner / 1920x1020 outer at (0, 0) — `fit_clamped: true` — with the legend whole and the status bar `units: m · cursor: not claimed · selection: none` visible above the taskbar; `--size 640x400` opens at 800x500 inner / 818x547 outer at (551, 236), `fit_clamped: false`. `scarpa_viewer_window_info` (the smoke's `host` object) gains `requested_logical`, `frame_px`, `work_area_px`, `window_outer_px` and `fit_clamped` (existing keys unchanged). Rules and host keys: [docs/phase10-window-contract.md](phase10-window-contract.md) §2 "Initial window fit". The harness check is the NEW **P10-19** (a pure addition to `scripts/design-eval.py`; P10-16 unchanged; oracle-guard CLEAN): the smoke runs twice — `--size 640x400` and no `--size` (the default) — and the pure `window_fit_problems(host)` predicate asserts the fit from the host JSON with the pre-fix numbers and an uncentred window as positive controls; it closes the survived mutation M05. Gate at the code head (on main `4814d26`; the committed report header names the code head commit): **61 checks — 61 PASS, 0 FAIL, 0 NOT IMPLEMENTED** (P9-14 145/145, regen [], goldens changed 0; P10-19 PASS; P10-16 PASS; gpu_use quiet before and after), native suite **374 listed / 374 executed / 374 passed / 0 failed**, `blood check --all-errors` ok, `blood lint src tests` 0 findings, committed report `docs/design-eval/phase10/report.{md,json}` header commit = the code head. 10 new Rust unit tests (`cargo test --lib`: 16 passed) cover the fit — the 125 % laptop, a large display keeping 1600x1000 centred, 100 % 1080p, a fitting `--size`, an oversized `--size`, dpr 2 on the render grid, the 320x200 floor on a tiny work area, a secondary monitor's work area, and a sweep over scales 1.0–2.0 × 7 work areas × 3 frames × 4 requests.
- **Packaging: option A** — `view` lives in `scarpa.cli.main`; `scarpa.exe`
  imports `scarpa_viewer.dll` statically, so the DLL must sit **beside the
  exe** for every command (an OS loader error otherwise, not typed).
  `scripts/build-viewer.ps1` builds the crate and installs
  `build/scarpa_viewer.dll` and the package-internal import library
  `viewer/lib/scarpa_viewer.lib` (committed).
- **Zoom range (RQ-037, RQ-181, this PR, branch `fix/viewer-zoom-limit`, base `a4b36fcc`):** with perspective projection (key P) the cursor-anchored wheel zoom walked the target down and the eye through the walls/floor — on `examples/ordinary-house.scarpa` axonometric 640×400 the eye entered the house's Scene bounds at notch 10 and the frame went empty (saturated pixels 25–38 % at notches 3–18 → 0.42 % at 36 notches). **The rule:** the wheel zooms through `viewer_camera.zoom_at_bounded`; the effective eye distance D is the perspective `distance_m` or, in ortho, `ortho_height_m / (2 tan 22.5°)` (the distance the P toggle assigns, so both projections stop at the same D); on a wheel step the eye walks the line from the cursor anchor to the current effective eye and stops on the face of the bounding box of the Scene's evaluated solid geometry (the Scene bounds, the same box fit-all frames) grown by 1 % of its diagonal (at least 1 mm). A notch that would cross the face stops there (`zoom` detail `(stopped at the zoom limit)`); a further notch inward is absorbed (`zoom_at_bound`, camera unchanged). **The zoom-out limit** (added after the tester found main shrinks the house to a dot: ortho height 19.3 m → 2095 m after wheel-out): the effective eye distance may not exceed 10 × the fit-all distance of the current view (`zoom_fit_distance`: the ortho fit height of the Scene bounds at the camera's yaw/pitch and viewport over 2 tan 22.5° — on ordinary-house 640×296, yaw 45°, pitch 35.26439°: D_fit 23.324253 m, outer **233.242528 m** = `ortho_height_m` 193.224437 m = 10 × 19.322444; the canonical 6-dp state echo at u13 is 193.224436) — a wheel-out that would pass it stops there (`zoom` detail `(stopped at the zoom-out limit)`) and a further notch outward is absorbed (`zoom_at_outer_limit`); a pose beyond the outer limit is pulled back to it by the next zoom-out notch. Steps below both limits are the unchanged `0.9^n` anchored step; fit, reset and P are unchanged; no bounds keeps the old floors and ceiling. On ordinary-house at the cursor (400, 244) the stop is **D = 8.690777 m** (perspective) = `ortho_height_m` 7.199675 m, target (12.603946, 3.911668, −0.435227), eye (17.621568, −1.105954, 4.582395) on the −y grown face and outside the bare bounds. **Gate numbers measured at the final head of this branch:** the harness is **60 checks — 60 PASS, 0 FAIL, 0 NOT IMPLEMENTED, overall PASS** (P9-14 145/145, regen [], P10-02 13/13 camera/session unit tests, P10-16 PASS with the new `persp_zoom_*` interaction keys, P10-17 PASS with both zoom limits; gpu_use quiet before and after) and the native suite is **371 listed, 371 executed, 371 passed** (4 new tests: perspective inner limit, ortho same-D inner limit, session inner limit, zoom-out at 10 × fit in both projections). The real-window smoke's step 7 wheels in to the limit in perspective (16 posted `WM_MOUSEWHEEL(120)` messages, each preceded by a posted pointer move at the same point, one posted message arriving as three wheel lines — about 48 notches; the limit at that pose, 5.422972 m, is reached by the 11th notch — posted message 4 of 16 — against 17.00338 m before the wheel-in, the pose after P and the one earlier wheel message) and asserts one more posted message leaves the camera unchanged (the canonical state hash may change if real OS pointer moves change the hover point); `persp_zoom_converged` compares the stopped distance with `zoom_in_bound` computed at the stop camera (a consistency check; the independent Python recomputation of the limit is harness check P10-17). **Evidence:** `docs/design-eval/phase10/zoom/` — `zoom-bound.png` (the offscreen frame at the stop: the house still drawn), `zoom-bound.png.shot.json` (`kind: offscreen`, `presented: false`), `zoom-outer.png` + `zoom-outer.png.shot.json` (the pose at the outer limit: a record, the house is out of frame there) and `zoom-bound-evidence.json` (bounds, diagonal 20.595423 m, margin 0.205954 m, inner bound recomputed independently in Python 8.690777 m, eye face distance 1.9e-7 m, outer limit recomputed 233.242528 m from the fit height 19.322444 m, u11 233.242527, u13 ortho height 193.224436, u15 173.901993, u16 209.918275, PNG 1910 distinct colours / 44.82 % majority / 25.57 % saturated, controls flagged); the pinned scenario is `examples/design-eval/viewer/scripts/zoom-in-bound.scenario.json`; the rule text is `docs/phase10-window-contract.md` §3 Zoom. The outer limit and the ortho effective distance use the 45° toggle convention, so a perspective state loaded with a different `fov_deg` is compared against the 45°-equivalent scale; the inner bound is exact at any fov because it uses the camera's own focal. The limit is a bound on the eye and only on the wheel, not a collision check; its cost on the orthographic range is stated in §10.3.
- **Tests / harness (zoom-range pass, at the final code head of this branch):** native suite **371/371** (4 new tests: perspective inner limit, ortho same-D inner limit, session inner limit, zoom-out at 10 × fit in both projections), harness **60 checks — 60 PASS, 0 FAIL, 0 NOT IMPLEMENTED** (P10-17 new; P10-16 with step 7; P10-02 13/13; P9-14 145/145), `blood check --all-errors` ok, `blood lint src tests` 0 findings; the committed report `docs/design-eval/phase10/report.{md,json}` names the commit its header was recorded at.
- **Window display-handle fix (RQ-037, this PR, branch `feature/window-display-handle`):** at code head `194d04d` the harness is **59 checks — 59 passed, 0 failed, 0 NOT IMPLEMENTED, 0 waived — PASS** (60 with `-SensitivityProbe`; report `docs/design-eval/phase10/report.{md,json}`, regen 145/145, 15 sheet goldens 0.0 % differing, 17 viewer goldens unchanged, gpu_use quiet before and after) and the native suite is **349 listed, 349 executed, 349 passed, 0 failed**. PR #26's window path built its wgpu Instance with `InstanceDescriptor::new_without_display_handle()` and then called `create_surface_unsafe`, which wgpu 31 refuses with `CreateSurfaceError::MissingDisplayHandle` (`cannot open window: No `DisplayHandle` is available to create this surface with. …`). `GpuDevice::new_with_display_handle` now builds the window path's Instance from the winit event loop's `owned_display_handle()` (`InstanceDescriptor::new_with_display_handle`); the headless capture, scripted and bench paths keep the display-handle-free Instance (`GpuDevice::new`) and their pixels are unchanged. The first real launch also exposed a second bug in the winit translator: the resize event carried float `width`/`height` values, Blood's poll parser reads them as `u64` (0), and the handler clamped the layout to 320 × 200 against a 2000 × 1250 surface (`wgpu error: Validation Error … Attachments have differing sizes … depth … (320, 200, 1) … color … (2000, 1250, 1)`); `window.rs::translate` and the first-frame resize announcement now emit integer resize fields. New: `scarpa view BUILDING [VIEW] --window-smoke [N] [--capture-png OUT.png]` and harness check **P10-16** (a real window opened on this desktop, N frames presented, then real Win32 input posted through the window: first left-drag orbit, wheel zoom, keys P and L, a click — asserted to change the view and the state; the presented swapchain frame read back as PNG + `scarpa.view.shot/1` `kind: presented`, non-blank, model drawn, with blank, chrome-only and truncated PNG positive controls). The window host is hardened: no `unwrap`/`expect` on the paint or shot paths (missing context, surface or texture is a typed failure), and a caught panic at any window FFI entry prints `scarpa view: internal error in <entry>: <message>` before the typed error code — a window launched without a console no longer disappears without explanation. Committed evidence under `docs/design-eval/phase10/window/`: `window-evidence.png` is a desktop capture of `scarpa view examples/ordinary-house.scarpa` (window alive with empty stderr, the house drawn, status bar `units: m · cursor: not claimed · selection: none`); `presented-smoke.png` + `presented-smoke.png.shot.json` are the smoke's presented swapchain frame after its interaction phase (perspective, legend collapsed to `Materials (9)`, `slab-upper` selected, hover tooltip) and its `scarpa.view.shot/1` sidecar (`app_build_sha256` == the built exe, `state_hash` 912a9a8a…).
- **Tests (viewer-window pass, PR #26, head `23effb7`):** **349 native Blood tests**, 19 of them `tests/viewer_contract_tests.blood`; `blood check` ok, `blood lint` 0 findings; `cargo test --lib` 6 passed. The window pass touches Blood sources (`src/viewer_window.blood` new, `src/viewer_layout.blood`, `src/viewer_host.blood`, `src/viewer.blood`, `src/main.blood`) and adds `winit 0.31.0-beta.5` (a pre-release, pinned in `viewer/Cargo.lock`) to `viewer/Cargo.toml`; the import library is now 4 464 B, sha256 `f30986a2...09d7`.
- **Tests (v1b record):** 322 native tests pass (`BLOOD_TEST_COHORT=0`, `build/` on
  `PATH` — §2; `tests/viewer_contract_tests.blood` is 18 of them); `blood
  check` ok, `blood lint` 0 findings. Blood sources are unchanged in v1b
  (all v1b work is in `viewer/src/`, the harness and docs;
  `viewer/Cargo.toml` and `viewer/Cargo.lock` are unchanged against
  `69ee523` — winit was added and dropped within the branch).
- **Harness (viewer-window pass, final code commit `1147d48`, review fixes included):** 58 checks — **58
  passed, 0 failed, 0 NOT IMPLEMENTED — PASS** (59 with `-SensitivityProbe`):
  the 42 Phase 9/9b checks + P10-CLI + P10-01..P10-15. The window pass adds
  **P10-15 (scripted viewer mode, §10.2)**: two byte-identical scripted smoke
  runs, observers complete (state, measured layout, pick, event log, offscreen
  shot + `scarpa.view.shot/1` sidecar saying `presented: false`), the ten
  focused scenarios pass, a tampered expect fails closed (exit 1, no
  artefacts), `sync_waits` 0 with `fence_waits` counted. P10-13 stays PASS
  (its wording now names the window loop as the product hover path). The 15
  sheet goldens, the 17 viewer goldens, the legend crops and P9-14 145/145
  are unchanged. Committed report: `docs/design-eval/phase10/report.{md,json}`.
- **Harness (v1b record, branch head):** 57 checks — **57 passed, 0 failed, 0
  NOT IMPLEMENTED — PASS** (`docs/design-eval/phase10/report.{md,json}`):
  42 Phase 9/9b checks unchanged + P10-CLI + P10-01..P10-14. v1b adds
  **P10-14 (linework card, RQ-172)**; **P10-06 (legend)** is PASS at base
  `69ee523` and at this head — it failed only on the intermediate §6 branch
  run, and the row-pitch assert now expects 36 px for S14's two-line rows,
  with positive controls on both pitches; **P10-09** re-pins the 17 golden
  manifests for the instanced renderer's counts (the 17 golden PNGs are
  unchanged, 0 px; 7 of them draw instanced types — S1, S5, S6, S7, both S13
  states, E1; the other 10 have `instanced_types: 0` — and the instanced
  path is pixel-identical to the merged reference on every state that uses
  it). **P10-13 (hover pick latency, RQ-142)** stays PASS — **bench
  mechanism only**: the
  DLL's development entry `scarpa_viewer_bench` resolves an async pick in one
  frame; the product `scarpa view` capture path still reads picks
  synchronously. **RQ-171 targets** are recorded as measured in
  `viewer.artefacts.RQ-171`, not a check: 1M triangles p95 5.9 ms (≤ 16.7
  met), 5M triangles p95 21.0 ms in the committed evidence JSON / 21.05 ms in
  the harness re-run (≤ 33 met; the 5M row is vertex-bound and fill-light —
  each 1 m box is ~0.67 px across, so it measures vertex throughput, not
  fill), 100k instances 3 draw calls (≤ 50 met; one type — draw calls are 2
  per instanced type + 4, office-archetype 34 with 15 types, 930
  instances), 10k model→first frame 1.05 s committed JSON / 1.08 s harness
  re-run (≤ 1 s: **not met** — ~1.0 s of it is DX12 device creation + font
  loading).
  **RQ-037 (the interactive window), the product RQ-142 hover path and
  RQ-181's scripted mode are built in the viewer-window pass** — see §10.
- **Design digests unchanged**, every committed SVG/PDF/schedule/golden
  byte-identical (`P9-14`, `AD-E1`), recorded on schema v6 — **schema 7 since
  the M-spine rebuild** (`feature/scarpa-spine`, merged with main `a824eda`).
- **On `feature/scarpa-spine` (PR #25)** the committed harness report is the
  merged-tree recording at merge commit `38c7543`: **57 checks — 57 passed, 0
  failed, 0 NOT IMPLEMENTED — PASS** (58 with `-SensitivityProbe`). The 15
  Phase 9 sheet goldens were re-pinned there for the schema 7 titleblock: the
  titleblock now prints `schema v7` where the old goldens printed `schema v6`,
  so each golden differs from its predecessor in that one line of text only —
  **35 px each** (0.001–0.002 % of the sheet, against the 0.10 % budget),
  checked box by box; nothing else in the pictures changed.

## 1. Spike 0 results (toolchain, FFI, adapter, offscreen readback)

| Item | Result |
| --- | --- |
| Rust toolchain | `rustc 1.101.0 (4fe83d837 2026-12-22)`, `cargo 1.101.0 (6b5fa4792 2026-12-16)`, stable-x86_64-pc-windows-msvc; `rustup.exe` is not in `%USERPROFILE%\.cargo\bin` (only `cargo`/`rustc` binaries); `viewer/rust-toolchain.toml` pins 1.101.0 |
| Rust cdylib → Blood | **verified**: `#[no_mangle] pub extern "C" fn scarpa_viewer_run(request: *const u8, request_len: usize, scene: *const u8, scene_len: usize) -> i32` (+ `scarpa_viewer_probe`) linked from a Blood package with `ffi: .Some { value: Ffi { symbols: ["scarpa_viewer_*"], windows: Link { lib_dirs: ["viewer/lib"], libs: ["scarpa_viewer"] } } }` and `extern service ViewerHost { fn run(…) = "scarpa_viewer_run" }` |
| Import library | `cargo build --release` emits `scarpa_viewer.dll.lib`; copied to `viewer/lib/scarpa_viewer.lib` (package-internal, committed): v1b 2,348 bytes sha256 `fb80db9a…b6d6`; viewer-window pass 4,464 bytes sha256 `f30986a273a294a48bdeaf2e95cf626c5c9fe812cc69807b9bd20648755909d7` |
| wgpu adapter list (`scarpa view --adapter-probe`) | **3 DX12 adapters**: `AMD Radeon 780M Graphics` (integrated, driver 32.0.31033.3) · `NVIDIA GeForce RTX 4050 Laptop GPU` (discrete, 32.0.16.1719) · `Microsoft Basic Render Driver` (cpu = WARP, 10.0.26100.10248). `auto`/`gpu` prefer discrete → integrated; `cpu` picks WARP |
| wgpu offscreen | **verified**: DX12 instance (`wgpu 31.0.1`, `default-features = false`, features `dx12`, `wgsl`, `std`), offscreen texture at `--size × --dpr`, `copy_texture_to_buffer` readback, `png` encode. WARP and RTX 4050 both render the canonical captures |
| winit window | **built in the viewer-window pass** (§10): `winit 0.31.0-beta.5` in `viewer/Cargo.toml`, `viewer/src/window.rs`, `src/viewer_window.blood`; in v1b it was not built |
| `blood test` linking | **verified**: with `viewer/lib/scarpa_viewer.lib` present, tests link; running a test binary that imports the DLL needs `build/scarpa_viewer.dll` on `PATH`. `BLOOD_TEST_COHORT=0` avoids the cohort runner's pure/host mix-up (§2) |

## 2. Architecture as built

```
Building (scarpa.model)
  │ build_scene() → Scene — unchanged
  ▼
scarpa.viewer.prepare(...)  — pure-Blood contract (state validator, camera, layout, CPU picks)
  │ + SCN1 pack: scarpa.scene_pack.pack_view(prepared.draw, origin_um)
  ▼
scarpa.cli.main  `scarpa view …`  → provide { scarpa.viewer_host.ViewerHost } { ViewerHost.run(request_bytes, scene_bytes) }
  ▼
scarpa_viewer.dll  (Rust: wgpu + fontdue + png + serde; cdylib)  → renders offscreen, reads back PNG + id buffer, writes the 4 artefacts
```

- **`src/scene_pack.blood`** — **SCN1 v1**: magic `SCN1`, version 1, header
  160 bytes (counts, `origin_um` i64 ×3, section offsets, `total_bytes`,
  FNV-1a 64 checksum of the payload), then vertices (i64 micrometres relative
  to `origin_um`: the Scene bounds minimum, zero for an empty draw), triangles
  (u32 vertex indices + u32 item index, CCW from outside; quad → 2 triangles,
  convex polygon → fan n−2), edges (u32 a, b, item; kind 0 hard outline / 1
  smooth seam with the neighbour normal in milli-units; only the quad sides on
  the original face outline are stroked — interior BSP/material split edges
  are not feature edges), items (item/entity string indices, material index
  `0xFFFFFFFF` = not claimed, colour index, triangle/edge ranges, layer index
  (`-1` none), face group, role, is-polygon, owner normal), material id
  string indices, UTF-8 string table, RGBA colours. Packed from the **per-view
  `ViewDraw`** (quads then polygons — the geometry this view actually draws
  after its cut/clip selection), not the whole Scene. `tests/scene_pack_tests.blood`
  covers header/offsets/counts, byte-identical repeat, checksum, quad CCW
  winding (including the y-axis sign flip), polygon fan, seam normals, edge
  bound filtering, `NO_MATERIAL` and that the design digest is untouched.
- **`viewer/`** (Rust crate, `scarpa_viewer`):
  - `src/scn1.rs` — strict SCN1 parser: magic/version/flags/header size,
    canonical contiguous section offsets, every count/index in range, UTF-8
    strings exactly reaching the colours section, FNV-1a 64 checksum;
  - `src/camera.rs` — the Blood camera math in f64 (same `eye_offset_direction`,
    `basis`, ortho/perspective projection); a column-major projection matrix
    for positions relative to the pack origin; near/far from the vertex depth
    range. Unit tests assert the matrix agrees with the pinhole formula;
  - `src/render.rs` — wgpu: DX12 instance, adapter selection by `--adapter
    {auto,cpu,gpu}` (discrete → integrated → WARP; requested kind unavailable
    → typed exit 1), one paint function (`PreparedRender::encode_frame`) for
    the id pass, the colour pass and the UI pass; the colour pass draws the
    merged mesh and, for repeated geometry, the per-type instanced draws
    (edge draws stay in the merged buffer when the model has merged edges so
    the instanced frame is pixel-identical to the merged reference on every
    state that uses the instanced path — 7 of the 17 goldens: S1, S5, S6,
    S7, both S13 states, E1; the other 10 have `instanced_types: 0`; the 17
    golden PNGs are unchanged); colour
    pass (flat material colours by item, depth `Less`
    — exact ties resolve like the CPU scan — back faces discarded in the
    fragment shader against `to_eye` per pixel, exact for ortho and
    perspective), feature edges as instanced screen-space quads with
    **analytic coverage anti-aliasing** (the quad is widened by 1 device px
    each side; the fragment shader computes the distance from the pixel
    centre — the framebuffer position, viewport-origin corrected — to the
    stroke's centre segment and outputs `clamp(half + 0.5 − d, 0, 1)`
    coverage; no MSAA, no temporal accumulation), smooth seams stroked only
    when the neighbour normal faces away, lineweight by role 1.2 / 0.9 / 0.5
    logical px · DPR, cut-cap edges get the clip indicator colour; selected /
    hover items get a fill tint (`#8E2A1E` / `#2F7FD1` at 0.30 alpha) and an
    outline (3.0 / 2.0 logical px — hover differs from selected in width,
    luminance and text, not hue only); an id pass renders the same triangles
    into an `R32Uint` viewport target (`item index + 1`, 0 = nothing); a 2D
    overlay pass draws the chrome (panels, keylines, the hover label, glyphs)
    from one RGBA8 coverage atlas;
  - `src/text.rs` — **measured** text boxes: fontdue 0.9.5 rasterises the
    system Segoe UI faces (`segoeui.ttf` 400, `seguisb.ttf` 600,
    `segoeuib.ttf` 700 — `SCARPA_VIEWER_FONT_DIR` overrides the directory) with
    a **per-glyph fallback chain**: a code point with no glyph in the primary
    face is looked up one glyph at a time in `msyh.ttc` (Microsoft YaHei,
    CJK), `seguisym.ttf` (Segoe UI Symbol) and `seguiemj.ttf` (Segoe UI Emoji,
    monochrome outline) — same measured advance table and layout, only the
    face differs; invisible formatting code points (variation selectors, ZWJ)
    take zero advance and draw nothing. The layout carries `glyph_missing`
    (code points no face resolved — `.notdef` boxes; 0 in every committed
    state) and `glyph_faces` (the chain in use). Each run's `rect_px` becomes
    the **measured glyph ink box** at the capture DPR converted back to
    logical px (advance widths accumulate at `font_px × dpr`, no kerning). The
    same placed glyphs paint the overlay;
  - `src/instancing.rs` — **RQ-171** (v1b): a *type* is a group of items whose
    geometry is identical up to a translation; types shared by fewer than 32
    items stay in the merged mesh, as do hovered / selected / cut items (a
    model with no repeated type renders exactly as before instancing). Each
    type carries 1–2 pre-tessellated LOD shells — 1 for a box item (≤ 12
    triangles: the exact shell alone), 2 for a larger item (the exact shell
    plus an axis-aligned bounding-box shell — coarse: a 32-sided cylinder
    becomes its box below a 48 px projected diameter); the bench's synthetic
    cylinder type is the only 3-shell type (32 / 12 / 6 sides), at declared
    **projected-pixel thresholds** 48 px / 12 px, `LOD_MIN_PX`, and
    a bounding sphere; `classify`
    culls instances outside the clip volume and instances with projected area
    < 1 px² (`CULL_MAX_AREA_PX2`; nothing ≥ 4 px² is ever culled) and picks the
    shell by the projected diameter. **The coarse shell is a bounding box:** a
    non-box item of an instanced type whose projected sphere diameter is
    below 48 px is drawn as its axis-aligned bounding box (`box_shell`, 12
    triangles) — an approximation; the 17 goldens and the `compare` bench
    contain no such draw. The 12 px threshold cannot change the choice for a
    2-shell type (the shell index clamps to 1). Instances are 32-byte records
    with a
    double-float origin so the instanced vertex position reproduces the
    merged-mesh position bit for bit. `GPU_CULL_THRESHOLD = 3 000 000`
    instances is the **measured** switch to the GPU cull path (bench mode
    `gpucull`, `docs/design-eval/phase10/v1b/bench-gpucull-{gpu,cpu}.json`:
    CPU frustum cull p50 crosses the 16.7 ms frame budget at 3 000 000
    instances; largest within budget 2 500 000); below it the CPU cull + direct
    instanced draw stays in use;
  - `src/gpucull.rs` — **RQ-171** GPU compute cull + indirect draws for types
    at or above the threshold: compute shaders classify each instance with
    the same clip test, sub-pixel floor and LOD choice as the CPU culler,
    compact visible indices per shell in ascending instance order (so the draw
    list is identical to the CPU cull's) and write `DrawIndirect` arguments
    consumed by `draw_indirect`;
  - `src/hover.rs` — **RQ-142** async hover picker: a 4-slot `MAP_READ` ring
    over the viewport id texture; each pick copies only a 5 × 5 texel tile
    (1 280-byte staging buffer, not the 6.4 MB id texture) and maps it
    asynchronously (read on a later frame; `sync_waits` counts any blocking
    drain). Used by the DLL development bench (mode `pick`, P10-13); the
    interactive window calls it (RQ-142 product path, §10) — in v1b it was not built;
  - `src/linework.rs` — **RQ-172** linework card v1: the synthetic card, the
    single-pass analytic-coverage shader, the f64 CPU supersampled reference
    and the two controls (§9);
  - `src/lib.rs` — `scarpa_viewer_run(request, scene)` parses the request
    JSON, validates it against the SCN1 pack, renders `--frames N` frames (10
    warm-up frames excluded when N ≥ 20, never time-based), reads back colour
    + ids, compares the GPU id buffer at `floor(x_px·dpr), floor(y_px·dpr)`
    with the Blood CPU pick for all 640 grid samples, writes PNG → layout →
    picks → manifest with the partial-file rule (any failure removes what was
    written and returns 1 with `scarpa view for <path>: <reason>`), and
    computes `binary_sha256` from the running executable (SHA-256 of the
    `scarpa` binary that made the capture) plus the `toolchain` string. It
    also exports the development entries `scarpa_viewer_probe` and
    `scarpa_viewer_bench` (frame / pick / compare / cull / gpucull / linework
    modes — called in-process by the harness; the product CLI never calls
    them).
- **`src/viewer_host.blood`** — the `extern service ViewerHost { run, probe }`
  and the request JSON builder (`scarpa.view.request/1`). `--adapter-probe`
  (added to `scarpa view`) calls `ViewerHost.probe()` and prints each DX12
  adapter (`name`, `backend`, `device_type`, `kind`, `driver`, vendor/device).
- **`package.blood`** — the only package change: the `ffi` + `windows: Link`
  block (`lib_dirs: ["viewer/lib"]`, `libs: ["scarpa_viewer"]`), package-
  internal.
- **`scripts/build-viewer.ps1`** — `cargo build --release --manifest-path
  viewer/Cargo.toml --lib`, then the crate's unit tests (`cargo test
  --manifest-path viewer/Cargo.toml --lib` — 6 tests: camera 2 + instancing
  4); copies the DLL to `build/scarpa_viewer.dll` and
  the import library to `viewer/lib/scarpa_viewer.lib`; prints rustc/cargo
  versions and sha256s. `scripts/design-eval.ps1` runs it before building the
  CLI.

### Crate versions (`viewer/Cargo.lock` committed; `viewer/rust-toolchain.toml` pins 1.101.0)

`wgpu 31.0.1` (wgpu-core/hal/types/naga 31.0.1; features `dx12`, `wgsl`, `std`
only) · `png 0.18.1` · `serde 1.0.230` · `serde_json 1.0.157`
(`preserve_order`) · `fontdue 0.9.5` · `bytemuck 1.25.2` · `pollster 0.4.0` ·
`sha2 0.10.9`. In v1b `winit` was **not** a dependency (no window was built;
winit was added and dropped within that branch); the viewer-window pass adds
`winit 0.31.0-beta.5` (pre-release, pinned in `viewer/Cargo.lock`) — §10.

### The `blood test` caveat (cohort runner + DLL)

`blood test --engine native` groups tests into one cohort process. With the
`ffi` + `windows: Link` block, a cohort that mixes a DLL-importing
`HostEffectful` test with a `Pure` test fails the pure test with exit 53
(the cohort exe statically imports `scarpa_viewer.dll` and the pure test lane
does not inherit the search path). The same tests run alone, or run with
`BLOOD_TEST_COHORT=0`, pass. The native gate therefore runs
`BLOOD_TEST_COHORT=0 blood test --all-reaching --engine native --timeout 600`
with `build/` on `PATH`; a plain `blood test --all-reaching` without the DLL
on `PATH` runs the DLL-free tests and fails the DLL-importing view tests —
the honest coupling of packaging A.

## 3. CLI surface

```
scarpa view --adapter-probe                       list DX12 adapters (name, backend, device type)
scarpa view BUILDING.json --capture-png OUT.png --state STATE.json
              [--capture-manifest PATH] [--capture-layout PATH] [--capture-picks PATH]
              [--size WxH] [--dpr N] [--adapter auto|cpu|gpu] [--frames N]
scarpa view BUILDING.json [VIEW]                  interactive window — still refuses typed (exit 1)
```

Exit codes: 0 = PNG + the three sidecars written; 1 = typed failure
`scarpa view for <path>: <reason>` with no files left (the backend removes any
partial output); 2 = usage/state error, nothing written. `--adapter cpu`
without WARP / `--adapter gpu` without a hardware adapter → exit 1
`scarpa view for <path>: adapter <kind> unavailable` (no PNG). `--frames N`
draws N recorded frames (plus 10 warm-up frames when N ≥ 20), captures the
last, records every frame time; never time-based. `--capture-*` sidecar
defaults `<png>.{manifest,layout,picks}.json`.

## 4. The V0 interface (what the picture shows and nothing else)

Per the principal's direction of 2026-12-29 the chrome is cut to **five
things**:

| Thing | V0 implementation |
| --- | --- |
| **The picture** | the evaluated Scene's per-view `ViewDraw` (the same truth the sheets draw from): flat material colours + feature edges, depth-tested; field `#F1EEE7`, edge ink `#20262C` |
| **The eye** | orbit / pan / zoom / ortho↔perspective / fit / reset — the camera math and input map (`src/viewer_camera.blood`, `src/viewer_session.blood`) are implemented and unit-tested; a capture state sets the pose |
| **The finger** | the 4-line label — `<prefix>: <entity_id>` / `face: <FaceGroup>` / `material: <material_id or not claimed>` / `level: <declared level or not claimed>` — anchored at the cursor (+16 px, snapped to 8 px, never off-screen and never over another piece of chrome: a position the window clamp lands inside the viewport is kept, one that would land on the top strip or the status bar is re-clamped inside the viewport inset (8 px), and the label is hidden when the viewport cannot hold it). The prefix names its source: **`hover:`** only when the state hovers (`hover` set), **`selected:`** when the label is the selection pin (no hover, a selected item): the same 4 lines are then pinned at the first selected item's face centre. Inspection only |
| **The knife** | one clip plane (the state's `clip`, or a `section:`/`plan:` view token); the cut cap is drawn from the Scene's cut data with the clip indicator outline `#7C3AED`; `clip: x = 6.000 m, keep negative` in the status bar; beyond-cut geometry keeps the Scene's 55 % fade role colour |
| **The register line** | top strip line 2, 11 px muted, never truncated: `<register clause verbatim> · a view, not the issued drawing` — e.g. `nominal — not a surveyed building · a view, not the issued drawing`; the long documented-reconstruction clause wraps inside the strip |

Chrome (V0): **one 56 px top strip** — line 1 `axonometric · ortho ·
office-archetype · design 5fe6c2ea5e38` (view token · projection · model id ·
design 12-hex prefix; 13 px 600 ink, wraps if the window is too narrow), line 2
the register line; **one 32 px status bar** — `units: m` · `cursor: x, y, z m`
(3 dp, the pick's world point; `cursor: not claimed` without a hover) ·
`selection: none` / `selection: N — id, id, […]`; the clip text when active;
the hover/pinned label; full-bleed viewport between them. Empty (S10):
`<id> — <name>` + `Empty scene: the model declares no geometry, spaces or
materials — nothing to draw.` Error (S11): the CLI wording family verbatim.
Loading: `Loading model… 40 %`. Error (S11): the model is **not drawn** on `phase: "error"` — the field plus the message on a solid panel band (`error-band`, panel `#FFFFFF` + keyline `#857F72`, the same inset as the tooltip), so the message never sits on geometry it says is invalid.

**Returned in V1 (P10-06)**: the Materials legend. Open: an overlay panel at
the viewport's right edge (264 px wide, 8 px from the right edge, top 64),
sized to its **content** — header + one row per shown material + 8 px bottom
pad, snapped up to the 8 px grid and clamped to the viewport inset (max
896 px): 7 materials → 264×192 (S1), 18 → 264×408 (S8), 18 with a wrapped
label → 264×696 (S14). It never draws over the status bar or the top strip: the
clamped height holds as many rows as fit (`legend.more` names the rest, one
row reserved for it), and the panel is drawn only when it can hold its header
block (title + toggle, 40 px at `ui_scale` 1) plus at least one row; otherwise
it is not drawn at all — no `legend` region, no `legend.*` text, no
`legend-toggle` hit target (e.g. 320×200: the clamp is `floor8(64 − 16) = 48 px`
idle and <= 32 px with a wrapped selection (16 px for a three-line wrap such as
an office-archetype id at 320 px), below the 40 px header + 20 px row —
the collapsed chip is the compact form and `L` toggles).
It no longer blankets the full 896 px column: at the
previous head the panel was 896 tall on every open state, hiding 47,042 model
pixels of the V0 S1 golden (2.9 % of the frame) behind empty panel. White
panel + keyline `#857F72`, header `legend.title` `Materials (18)`, a
`Hide (L)` toggle (`legend-toggle` hit target, 72×24), one 14×14 swatch per
Scene material in canonical `Scene.palette` order at a **20 px row pitch**
— `row_h = max(swatch 14, line_height(12 px) = 16) + 4` = 20 px logical
(40 device px at DPR 2; measured swatch keyline tops in the S8 capture:
panel-relative y 43, 63, 83 …; S13-dpr2: 86, 126, 166 …) — and when any
label wraps (S14) every row is `2 × 16 + 4 = 36` px tall (swatch tops
panel-relative 51, 87, 123 …). Fill == palette, declared hatch signature,
ink keyline 1 px `#1B222A`; the material id verbatim (`legend.name.<id>`)
wrapped at the 222 px label width (S14's 60-char id wraps to 2 lines and
joins back to the id). Collapsed: a chip in the top strip at the right —
the `legend` region is the chip rect (104×24), text `legend.chip`
`Materials (18)`, the `legend-toggle` hit target, no `legend.toggle` text
and 0 swatches. **A state with no loaded materials shows no legend at all**
(S10 empty, S11 error, L1 loading, E2 empty — no `legend` region, no chip,
no `legend.*` text, 0 swatches). The viewport region stays the full content
rect (the legend overlays it); the legend rect is masked in the V0 golden
compare and pinned separately as
`docs/design-eval/goldens/viewer/legend/<state>.legend.png`.
Still **cut from V1**: the search palette, property strip, tabs, view presets,
settings, any editing/tools/tree/forms/sheets/save. Tokens kept:
ink `#1B222A`, muted `#4B5560`, field `#F1EEE7`, panel `#FFFFFF`, keyline
`#857F72`, hover `#2F7FD1`, selected `#8E2A1E`, clip `#7C3AED` (≥ 3:1, hover
≠ selected in luminance 0.204 / 0.075, outline width 2 vs 3 px and text),
8 px grid, 12–13 px primary / 11 px secondary type, weights 400/600, no
gradients/shadows/glass/ambient motion.


### Artefacts as built (manifest, layout, picks)

- **Manifest** (`scarpa.view.manifest/1`): `binary_sha256` (SHA-256 of the `scarpa` executable that made the capture — recorded, not part of the golden comparison: manifest goldens are compared with `binary_sha256` and `measured` excluded), `blood_version` (the declared `blood 0.0.23` — Blood exposes no build-hash intrinsic to a program; the exact build string `blood 0.0.23 (#5451f8f8, store vintage …)` is recorded by the harness in report.json's header), `toolchain` (`rustc 1.101.0 …; cargo 1.101.0 …`, baked in by `build.rs`), `scene {design_hash, design_prefix, register, register_clause, bounds_m}`, `viewport {logical, dpr, pixels}`, `state` (canonical echo), `effective_camera`, `adapter {kind, name, backend, driver}`, `reproducibility` (`byte-identical`) with `reproducibility_basis` (a recorded-host declaration: measured true on this host for both WARP and the RTX 4050; on another adapter or driver the declared rule is `pixel-identical<=2`, per-channel diff ≤ 1 for ≥ 99.9 % of pixels and ≤ 2 for all — the harness enforces the declared value), `pick` (the hover hit with `world_m`), `counts {visible_items, triangles, draw_calls, instanced_types, instanced_visible_instances, instanced_draws}` (S1 2 323 items / 4 646 triangles / 34 draw calls: 15 instanced types, 930 visible instances, 30 instanced draws — per-type instanced draws replace most of the merged per-item/batch draws; S4 ordinary-house has no repeated type ≥ 32 items → 4 draw calls, 0 instanced; S6 36 calls with selection outlines; S11 error state 1 call: UI only), and `measured {frame_times_ms, frame_time_p50_ms, frame_time_p95_ms, frame_time_p99_ms, capture_ms, load_to_first_frame_ms, warmup_frames}` (never byte-compared).
- **Layout** (`scarpa.view.layout/1`): the Blood layout's regions (incl. the `legend` region when the legend is shown — the panel rect, or the chip rect when collapsed), swatches (`legend.swatch.<material>` rects + hatch signature), hit targets (`legend-toggle`), focus and state, with `texts[*].rect_px` replaced by the **measured glyph ink box** (fontdue, capture DPR → logical px) and `text_metrics` set to the font note (`fontdue 0.9.5 Segoe UI … no kerning`). Every non-empty text run shows rendered ink inside its box.
- **Picks** (`scarpa.view.picks/1`): 32×20 grid over the viewport content region; each sample `{x_px, y_px, edge, gpu, cpu}`; `gpu` is the id-buffer readback (`item_id, entity_id, face_group, material_id`), `cpu` the Blood ray cast (`+ world_m`); `agree` / `total` / `non_edge` / `edge_samples`. `edge: true` when the sample is within 1 logical px of **any drawn face boundary** (whether or not the ray hits — the GPU reads pixel `floor(x·dpr)`, which can land across a shared boundary). Non-edge samples agree 100 % in every capture.

## 5. Render-quality pass (the pictures, honestly)

Captures: `docs/design-eval/goldens/viewer/S*.png` (WARP, `--adapter cpu`) —
S1 default (legend open), S2 perspective, S3 top zoom, S4 clip, S5 hover, S6 selected
(pinned label), S7 multi-select, S8 legend open (18 swatches), S9 legend
collapsed (chip), S10 empty, S11 error, S12 long names, S13 DPR 2 ×2, S14
long material name (60-char id, legend open). GPU parity captures in the harness
output; frame numbers in §6.

| Item | Finding | Verdict / fix |
| --- | --- | --- |
| Line quality (the Graphics Researcher's counsel) | Before the V0 pass the feature edges were **dotted/dark-pixel stair-steps** on shallow diagonals: the old edge quad was exactly the stroke width, so the rasteriser only drew pixels whose centres fell inside it, and a 0.9 px stroke had almost none; no anti-aliasing | **Fixed**: the edge quad is widened by 1 device px each side and the fragment shader computes the analytic box-filter coverage from the pixel centre to the stroke's centre segment (after fixing a 56 px viewport-origin offset between framebuffer and viewport-space coordinates). Edges are a continuous, soft-antialiased line; the edge quad is also extended by `quad_half` past both endpoints so the rounded caps are not clipped (depth clamped to the endpoint, so two caps at a vertex overlap at equal depth and resolve identically on WARP and the GPU: parity 0.038 % S1 / 0.029 % S2 / 0.000 % S4 / 0.038 % S6 / 0.000 % E1); no MSAA, no temporal AA |
| Seams / hairlines at abutting faces | I first suspected vertical dotted seams on the layered bands (old screenshot `build/rq/corner2x.png`), but the 8× probe showed the dark stair pixels were the edge AA defect above — not missing faces or cracks between abutting slabs | **Resolved by the AA fix** (isolated field-colour pixel probe: 0 in S1; 2 in S2, 13 in S4 — those are the genuine thin-gap slivers of the BSP-visible geometry, not cracks) |
| Silhouettes vs creases | The SCN1 pack strokes only quad sides on the original face outline (interior split seams are not edges); polygon outline uses `edge_outline` and smooth seams only when the neighbour faces away; verified on S4/S8/S12 | Pass — matches the SVG semantic rule |
| Z-fighting / flicker | **Manual probe** (no P10 check names z-fighting): depth is `Less` in both triangles and edges with an edge depth bias (0.0005 ortho / 0.0015 perspective of the depth range); no speckle seen in the S4 clip view or the coplanar slab stack; the automated check that bounds depth/edge errors is P10-04 (nearest-face colour ±2 on every non-edge sample, WARP↔GPU parity ≤ 0.5 % — 0.038 % worst) | Pass (manual probe + P10-04) |
| Roof top colour (the note on the first S1 image) | The big blue top face is **`concrete`** (`#5B8FC7`) — the thickest/dominant layer of the `slab-roof` stack (`concrete 180 / insulation-wool 100 / waterproofing 20 mm`), which is the Scene's `ProjectedField` colour rule (`dominant_material_index`, the same rule the drawings use). `waterproofing` (`#4E79A7`) appears only as a narrow band (1,341 px ±2 in S1, the committed golden count). Right per the Scene data | **Confirmed, no change**: the colour is the Scene's palette assignment for the dominant layer; the viewer never invents or re-colours Scene data |
| Colour accuracy vs palette | 361 non-edge grid samples over S1/S2/S4 equal the nearest face's Scene colour ±2/channel (2 same-colour edge AA blends; 0 wrong face — a `Less`-depth stack renders the nearest face); every drawn material has ≥ 20 interior palette pixels ±2 (11 drawn materials across S1/S2/S4/S8, min 456 px) | Pass |
| Text legibility | Chrome text is Segoe UI at 13/12/11 px on the white/field panels, contrast 15.6:1 (ink) / 7.4:1 (muted); measured glyph boxes. **Non-Latin glyphs resolve through a per-glyph fallback chain** (Segoe UI → Microsoft YaHei for CJK → Segoe UI Symbol / Segoe UI Emoji for symbols and emoji; [P10-V0-6]): the **E2 empty state with long names** renders `长名称用于测试换行` and 🏠🏗 as real glyphs (not `.notdef` boxes) — `glyph_missing = 0`, asserted by P10-01 and P10-07, with a control that a tampered `glyph_missing > 0` is flagged (the ink test alone cannot tell tofu from glyphs). V0's top strip shows only the id/prefix; the long name is exercised in E2 where V0 does show it (`viewport.empty-title` = `<id> — <227-char name>`, wrapped to 2 lines inside the field, never truncated, asserted by P10-07) | Pass |
| Clip cap look | S4 (`clip x = 6.0 m, keep negative`): cut faces are drawn from the Scene cut data as layer bands (concrete, insulation, screed colours), cap neutral share 0 %, beyond-cut geometry fades 55 % toward white; clip edges are outlined `#7C3AED` | Pass |
| Background / calm | Full-bleed field `#F1EEE7`, two thin panel strips, no shadow/glass/gradient; the model is the only object | Pass |
| Hover / selected distinction | Hover = `#2F7FD1` 2 px outline + 30 % fill; selected = `#8E2A1E` 3 px outline + 30 % fill + pinned label + `selection:` text; both ≥ 3:1; distinguishable in greyscale (luminance 0.204 vs 0.075) | Pass |
| What is **not yet good enough** | (1) v1b: no window / orbit / click yet; **the viewer-window pass adds them (§10)** — orbit/pan/zoom/fit/reset/projection, click-select, legend hit targets, the scripted mode (the V1 legend is drawn into the capture and pinned in the legend-crop goldens). (2) **No shadows/AO/lighting** — flat colours by design (DC §4). (3) The S4/S12 thin faces show hairline slivers where BSP keeps a sub-pixel face — inherent to the axis-aligned Scene, not a renderer defect. (4) **RQ-171 performance targets — measured on the RTX 4050, three of four met**: the instanced renderer is built and matches the merged path on the 7 golden states that draw instanced types (17 goldens unchanged, 0 px; LOD shells are an approximation, not golden-covered); 1M triangles p95 5.86 ms (target ≤ 16.7 ms, met), 5M triangles p95 21.03 ms (target ≤ 33 ms, met), 100k instances 3 draw calls (target ≤ 50, met), **10k-element model→first frame 1.05 s (target ≤ 1 s, not met — ~1.0 s of it is DX12 device creation + font loading)**; streamed SCN1 chunks are not built (§8). **RQ-037**: the interactive window is built in the viewer-window pass (§10; v1b had none). RQ-172 linework card v1 is built (§9) with hatch faces hard-edged | Stated |

Extra captures beside S1–S14 (goldens committed too): **E1** `elevation:-x` on office-archetype — exercises the **reversed-quad** SCN1 path (the −X face winding is reversed; 853 items, 1706 triangles, 639/639 non-edge pick agreement, included in P10-04 depth/palette and parity); **E2** empty state with the long-names fixture (the 227-char CJK/emoji building name wraps to ≤ 2 lines inside the field, asserted by P10-07).

## 6. Harness — what each check measures now

`scripts/design-eval.py` viewer section runs every capture as a real
`scarpa view --capture-png … --state …` invocation through the built binary
with `--adapter cpu` (goldens, two runs) and `--adapter gpu` (performance and
parity). Committed report: `docs/design-eval/phase10/report.{md,json}`.

| Check | Result | What it measures (all with positive controls) |
| --- | --- | --- |
| P10-CLI | PASS | 17 CLI cases: exit codes 0/1/2, stderr wording, files written/absent, `--adapter-probe`, typed missing-building failure with nothing written |
| P10-01 | PASS | 20 layouts: texts inside regions (0 px overrun on measured boxes), no overlaps, font floors/weights, contrast, rendered glyph ink inside every measured rect, `glyph_missing == 0` on every run (fallback chain); controls: text pushed out of region flagged, text rect moved off its ink flagged, `glyph_missing > 0` flagged |
| P10-02 | PASS | 9 camera/session unit tests present with controls; independent Python projection cross-check of the S5 hover pick (0.01 px), S12 motion midpoint, fit-all margins, ×10 zoom; controls: 1° yaw nudge and 0.9× fit flagged. The scripted-input *window* path is not built (§8) |
| P10-03 | PASS | GPU (`--adapter gpu`) `--frames 120` captures on S1/S4/S6: p95 ≤ 16.7 ms (p95 0.519–0.860 ms, p50 0.230–0.458 ms on the committed report run; B1 p50 0.370 / p95 0.681 ms — see `viewer.perf.rows` for the exact run), 10 warm-up frames excluded, 120 frame times recorded, adapter recorded, big fixture B1 p50/p95 reported; control: synthetic p95 list rejected |
| P10-04 | PASS | 361 non-edge grid samples over S1/S2/S4 equal the nearest face's Scene colour ±2/channel (2 same-colour edge blends, 0 under chrome; beyond-cut fade included); ≥ 20 interior palette pixels per drawn material (±2; 11 drawn materials across S1/S2/S4/S8, min 456 px); WARP↔GPU parity ≤ 0.5 % (0.038 % worst: S1 0.038, S2 0.029, S4 0.000, S6 0.038, E1 0.000); controls: ±2 tolerance, tampered wrong-face colour flagged |
| P10-05 | PASS | 20 captures × 640 samples (20 states): every non-edge sample gpu == cpu (11,263 non-edge samples, all agreed between the GPU id buffer and the Blood ray cast), ids exist, manifest pick == tooltip == status cursor, the label's first-line prefix names its source (`hover:` only when `hover` is set, `selected:` for the selection pin — S6/S7/S13-dpr2-s6), S5 highlight all within the picked element mask + 2 px (outline half-width 1 px + AA; 1,574 of 1,596 differing pixels within mask + 1 px), hover ≠ selected (luminance, 2 vs 3 px outline, text), multi-select count; control: camera panned 2 px — shifted id buffer disagrees on 9 of 640 samples |
| P10-06 | PASS | legend geometry + content on every captured state: open overlay on the right edge (264 px wide, content height: header + shown rows × row pitch + 8 px pad, grid-snapped and clamped to the viewport inset — S1 264×192, S8 264×408, S14 264×696), 18 swatches for 18 materials at a **20 px row pitch** (`row_h = max(14, lh 16) + 4`; S14's two-line rows → 36 px; 40 device px at DPR 2), fill == Scene palette, hatch signature, ink keyline ≥ 3:1, label verbatim (S14's 60-char id over 2 wrapped lines, joined == id), collapsed chip (`legend.chip` `Materials (18)`, 1 `legend-toggle` hit target, 0 swatches, no `legend.toggle` text), **hidden on the states with no loaded materials — S10 empty, S11 error, L1 loading, E2 empty** (no region, no chip, no `legend.*` text, 0 swatches); S2–S5, S7, S12, S13, S14, E1 are loaded ready states with the open legend (7 or 9 swatches), S9 is the collapsed chip; legend-region goldens `docs/design-eval/goldens/viewer/legend/<state>.legend.png` (16 crops, 0 changed px allowed; tolerance 2); the V0 full-frame goldens are compared with the legend rect masked (changed pixels 0 on every state); positive controls: swatch fill / hatch / keyline contrast / label / collapsed-chip / missing-swatch / legend-crop tampering all flagged |
| P10-07 | PASS | 15 S states (S1–S13 incl. both DPR-2 states, plus S14) + E1/E2 captured (PNG + goldens); S10 empty shows identity + why-empty text and non-background pixels; S11 error: text lies inside its `error-band` backing region, is rendered pixels, and the capture has **0 model-coloured pixels** (the error state draws no model — field + panel band message only); E2 long name wraps ≤ 2 lines, not truncated; L1 loading shows progress; controls: empty state with viewport texts stripped flagged, a model drawn under the error message flagged |
| P10-08 | PASS | V0 top strip line 1 = view · projection · model id · design prefix; register line = clause verbatim + ` · a view, not the issued drawing`; status units m, cursor 3 dp == CPU pick `world_m`; selection summary; controls: register removed and view token tampered flagged |
| P10-09 | PASS | two runs byte-identical (stable manifest, layout, picks, PNG on WARP); 17 golden triples (S1–S13 incl. both DPR-2 states + S14 + E1 + E2) within 0.10 % / ±2; control: flipped byte; 1° yaw control exceeds the budget (10.62 %). **v1b**: the 17 golden manifests were re-pinned when the instanced renderer landed (draw calls 34 for S1, S6 36, the `instanced_*` count fields); the committed golden PNGs are unchanged — all 17 goldens, 0 changed px; 7 of them draw instanced types (S1, S5, S6, S7, both S13 states, E1; the other 10 have `instanced_types: 0`) — the golden clause of RQ-171 is met for the exact instanced shell; LOD shells are an approximation, not golden-covered, and no golden state selects a coarser shell (see §8) |
| P10-10 | PASS | greyscale PNGs of S4/S5/S6 saved; indicator pixels present; hover/selected/clip ≥ 3:1; hover vs selected differ in luminance, outline width and text; pairwise greyscale luminance ≥ 0.05 apart; control flagged |
| P10-11 | PASS | S4 cut-cap pixels equal Scene cut material colours ±2 (neutral share 0 %), clip_active + plane text, no picks beyond x = 6 m, no clip elsewhere, empty-clip typed message rendered; control: clip text removed flagged |
| P10-12 | PASS | big fixture B1 fit-all and ×10 zoom B2: gpu == cpu on every non-edge sample; fit margins, ×10 ratio, cull threshold 1 px² declared / 0 culled; **two B1 timings recorded and labelled**: steady state (`--frames 120`, 10 warm-up frames excluded, RTX 4050) p50/p95 sub-millisecond (reported from `viewer.perf.rows`), and the single-frame golden run's **cold first frame** (~1 s, includes first-frame pipeline work) — never quoted as the steady-state number; controls: 0.9× fit and 10 % dropped agreement flagged |
| P10-13 | PASS | **bench mechanism only** — hover pick latency (RQ-142) through the viewer DLL's development entry `scarpa_viewer_bench` (`viewer/src/bench.rs`, called in-process by the harness; the product CLI never calls it): 1 000 008 triangles (83 334 boxes), 1600×1000 DPR 1, GPU NVIDIA GeForce RTX 4050 (dx12), 120 frames after 10 warm-up: pick latency p50 4.511 / p95 5.669 ms (max 6.730 ms) over 119 resolved picks, latency **1 frame** max (`pick_latency_frames_max` — the max of `wait_frames`, not a p95), **0 blocking readback waits** (`sync_readback_count` 0 on the async path; the loop does block once per frame on the previous frame's fence — the headless analogue of present/vsync, pacing, not a readback wait); async readback from the previous frame (4-slot map ring); control: the same bench with `sync_readback: true` blocks on this frame's own map, 130 waits → flagged. **Scope (v1b record): the DLL bench only** — in v1b the product `scarpa view` capture path read picks synchronously and there was no window / hover path (RQ-037). The viewer-window pass runs the same picker on the product window path (one-frame latency, `sync_waits` 0 readback waits, `fence_waits` counted, P10-15); the capture path still reads picks synchronously. CPU pick agreement is P10-05, goldens P10-09 |
| P10-16 | PASS | **real window opens, presents AND interacts (RQ-037, RQ-181)** — `scarpa view examples/ordinary-house.scarpa --window-smoke 8 --capture-png OUT.png --size 640x400` on this desktop: real winit window + wgpu DX12 surface + swapchain created (Instance built with the event loop's display handle), 8 frames painted through the same `frame_once` / `encode_frame` path as the interactive window; then posted real Win32 input messages through the window's HWND (winit wndproc → translator → `handle_event`): the first left-drag orbit (WM_LBUTTONDOWN, six WM_MOUSEMOVEs, WM_LBUTTONUP), a WM_MOUSEWHEEL notch, keys P and L (WM_KEYDOWN/WM_CHAR/WM_KEYUP), a left click — observed interaction: posted 15, post_errors 0, events 17, painted 7, yaw 45 → 63 deg, ortho 19.322444 → 14.086061 m, ortho → perspective, legend open → collapsed, selected 1, state hash 9500552e… → 912a9a8a…; the PRESENTED swapchain frame read back (COPY_SRC, key-S path) after the interaction: PNG 800×500 (OS scale 1.25) decodes, 1 934 distinct colours, majority colour 60.4 % (not blank), 20.8 % saturated material pixels, == sidecar `window_rect_px` == host `size_px`; sidecar `kind: presented`, `presented: true`, `app_build_sha256` == the built exe hash, RFC 3339 `captured_at`; host `created: true`, `format: rgba8unorm`, `presented_copy: true`, `frames_presented` 16 (15 paints + the shot) ≥ 8, `readback_ok: true`; exit 0, stderr empty, one `scarpa.view.window-smoke/1` JSON line; positive controls: a flat PNG of the same size flagged (`1 distinct colour(s)`, `100.00 % one colour`), a chrome-only PNG (no model — 0 % saturated) flagged, a truncated PNG flagged (`does not decode`). Runs inline in the viewer section (~4.8–6.3 s). This is the check PR #26 lacked: every earlier viewer test was headless (`--capture-png`, `--script`) and never created a window, a surface or an input event. (That observation is the PR #28 window pass; the smoke later gained step 7 — the zoom-in limit — P10-17 and a posted pointer move before each posted wheel message, so the current `posted` count is 50 = 16 wheel messages + 16 pointer moves in step 7, one pointer move before the step-3 wheel and one before the step-8 wheel, beside the 15 earlier posts — the values above are the historical pass, the current ones are in the committed report.) |
| P10-17 | PASS | **zoom range (RQ-037, RQ-181)** — the committed scenario `examples/design-eval/viewer/scripts/zoom-in-bound.scenario.json` on ordinary-house 640×400 WARP, the human actions of both defects: inner zoom-in limit D 8.690777 m (target (12.603946, 3.911668, −0.435227)), steps below the limit the unchanged 0.9^n ones (g1..g3 17.00338 / 12.395464 / 9.036293; r01 20.991827 round trip), the stop logged `zoom` `(stopped at the zoom limit)` (g4, o5) and further notches `zoom_at_bound` (g5, g6, o2), ortho at the same D (`ortho_height_m` 7.199675) and P round trips (7.999639, 9.656419); outer zoom-out limit recomputed independently in Python from the manifest bounds 233.242528 m (fit height 19.322444 m, fit distance 23.324253 m), u1..u10 = 8.690777 / 0.9^(3k) (11.921505 … 205.013907), u11 clamped at 233.242527 (target (−47.577816, −7.008932, 48.825935)), u12 unchanged logged `zoom_at_outer_limit`, u13 ortho `ortho_height_m` 193.224436 (10 × 19.322444 = 193.224437; 6-dp echo), u14 unchanged, u15 173.901993, u16 209.918275; the eye at the inner stop on the grown box face (1.9e-7 m, allowed 2e-3 m) and outside the bare bounds; `s-bound.png` 1 910 distinct colours, majority 44.82 %, saturated 25.57 % (≥ 8 / < 98 % / ≥ 1 %), sidecar `kind: offscreen`, `presented: false`; `s-outer.png` a pose record only (the house is out of frame at 10 × fit) with its sidecar checked; positive controls: blank, chrome-only and truncated PNGs flagged by the same predicate |
| P10-19 | PASS | **initial window fit (RQ-037, RQ-142 — viewer survey pin 1)** — `--window-smoke 8` run twice on this desktop: with `--size 640x400` (the requested size fits) and with NO `--size` (the documented 1600x1000 default: on a 1920x1080 display at 125 % it used to open 2000x1250 client px, outer 2018x1297 at (160, 160), legend cut and the status bar below the 1920x1020 work area). The pure `window_fit_problems(host)` predicate reads the host JSON the host reports: outer rectangle (window_outer_px) inside work_area_px, size_px + frame_px == outer, never below the 320x200 logical minimum, on the integer dpr render grid, the fit of requested_logical x dpi_scale clamped to the work area less the frame and floored at the minimum, fit_clamped exact, centred in the work area (pinned to its origin when it fills or overhangs it, including on a work area smaller than the 320x200 minimum where the window keeps the minimum and overhangs). Observed: sized exit 0, size 800x500, outer [551, 236, 818, 547], work [0, 0, 1920, 1020], frame [18, 47], requested [640, 400], clamped False, PNG 800x500, 1537 distinct colours, majority 47.99 %, 79.25 % saturated material pixels; default (no --size) exit 0, size 1902x973, outer [0, 0, 1920, 1020], work [0, 0, 1920, 1020], frame [18, 47], requested [1600, 1000], clamped True, PNG 1902x973, 1928 distinct colours, majority 40.99 %, 89.67 % saturated material pixels; positive controls: the pre-fix numbers (2018x1297 at (160, 160) on 1920x1020) and an uncentred window both flagged; problems []. Closes mutation M05 (default window size never asserted). P10-16 is unchanged. Runs inline in the viewer section |
| P10-14 | PASS | **RQ-172 `linework-card-v1`** (DLL bench mode `linework`, WARP): the synthetic linework card (720×480, DPR 1, 96 dpi → 3.779528 px/paper mm at 1:100; four ISO pen weights 0.13/0.18/0.25/0.35 mm = 0.491/0.680/0.945/1.323 px; 16 straight strokes at horizontal/vertical/45°/135°, 8 circular arcs at radii 44 and 22 px, two hatched regions at 6 px spacing — the hatch face stays hard-edged, stated limit) rendered with single-pass analytic fragment-shader coverage (`sample_count 1`, one draw call, no history) versus the Rust f64 CPU supersampled reference at N = 128 (16 384 samples/px): per weight coverage error ≤ 0.0075 px over **all** compared pixels (AA edge pixels included, limit 0.5 px) and channel error ≤ 1/255 with ±1 px around hatch polygon boundaries excluded (limit 2); positive controls 4× hardware MSAA (`msaa_only`, flat alpha 1) and 1-bit quantised coverage (`defect`) both **flagged**; WARP golden `linework-card-v1.png` within 0.10 % / tol 2; two WARP runs byte-identical. See §9 |

At the PR #23 base (69ee523): **56 checks — 56 passed, 0 failed, 0 NOT IMPLEMENTED — PASS**.
The 42 Phase 9 / 9b checks (22 P9/EV/TY/CO + 20 AD) are unchanged and green.

**v1b result (branch head ec86f62; on `feature/scarpa-spine`, after merging
main `a824eda`, the committed report `docs/design-eval/phase10/report.{md,json}`
is the merged-tree recording at merge commit `38c7543`): 57 checks — 57 passed,
0 failed, 0 NOT IMPLEMENTED — PASS** (58 with `-SensitivityProbe`). The 42
Phase 9 / 9b checks are unchanged and green.
P10-06 and P10-09, which failed on the intermediate RQ-172 branch (5972f7b:
the S14 row-pitch assert expected 20 px where two-line rows are 36 px, and
the 17 golden manifests still recorded `draw_calls 4` without the
`instanced_*` fields), are fixed on this branch: P10-06 uses the 36 px pitch
when a two-line legend row exists (positive controls on both 20 px and 36 px
tampering), and the 17 golden manifests were re-pinned for the instanced
counts (the 17 golden PNGs are byte-identical to main, 0 px; 7 of them
draw instanced types — S1, S5, S6, S7, both S13 states, E1 — and the other
10 have `instanced_types: 0`). The RQ-171 target
numbers are recorded in `viewer.artefacts.RQ-171.measured` (measured, not
asserted as a check) — see §8.

## 7. Adapters and measured numbers (one host, not a benchmark)

**Host:** Windows 11 laptop, NVIDIA GeForce RTX 4050 Laptop GPU (discrete,
driver 32.0.16.1719), AMD Radeon 780M Graphics (integrated, 32.0.31033.3) and
WARP (Microsoft Basic Render Driver, 10.0.26100.10248). Goldens: **WARP**
(`--adapter cpu`). Performance: **RTX 4050** (`--adapter gpu`).

**Built DLL:** `build/scarpa_viewer.dll` — the **sha256 recorded for this build is not a reproducible identity**: the Rust cdylib is not byte-reproducible (each rebuild gives a new hash), so the DLL is identified by its **source commit**; the goldens are enforced by the pixel comparison in P10-09 and the manifest records the `scarpa` executable's `binary_sha256`. The committed `viewer/lib/scarpa_viewer.lib` (v1b: 2,348 bytes, sha256 `fb80db9a…b6d6`; viewer-window pass: 4,464 bytes, sha256 `f30986a2…09d7`) is the Blood link dependency.

**Which run the table below is.** It is the **v1b recording on a quiet host** (RTX 4050). The committed harness report at the viewer-window-pass final code commit `1147d48` (`docs/design-eval/phase10/report.{md,json}`, GPU quiet per `gpu_use.ps1` before and after) records S1 **p50 0.501 ms / p95 0.947 ms** (S4 0.259/0.396, S6 0.510/0.856, B1 0.407/0.587) with `load_to_first_frame_ms` **1797.6 ms** — the same capture path; an earlier report at `05851b0` on a loaded shared host recorded S1 8.985/12.642 ms and 2733.4 ms load (host load, not a code change).

| `--frames 120`, 10 warm-up excluded, 1600×1000 DPR 1, `--adapter gpu` | p50 ms | p95 ms | p99 ms | `load_to_first_frame_ms` | `capture_ms` | draw calls | triangles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| S1 idle ortho (office-archetype) | 0.439 | 0.860 | 1.109 | 1741 | 1846 | 34 | 4646 |
| S4 section clip x = 6 m (ordinary-house) | 0.230 | 0.714 | 0.997 | 1720 | 1797 | 4 | 196 |
| S6 selected single (office-archetype) | 0.458 | 0.519 | 0.667 | 1673 | 1772 | 36 | 4646 |
| B1 fit-all (office-archetype-families) | 0.370 | 0.681 | 0.917 | 1700 | 1793 | 26 | 4548 |

`load_to_first_frame_ms` is DX12 device creation plus loading the font faces at startup — ~1.7 s cold on this run (S1 1741 ms; it was 0.75–0.83 s before the fallback faces of [P10-V0-6] were loaded up front).
**Cross-adapter parity** (WARP vs GPU, channel diff > 8; budget 0.5 % of
1 600 000 px): S1 0.038 %, S2 0.029 %, S4 0.000 %, S6 0.038 %, E1 0.000 % (worst 0.038 %). **Determinism:**
two WARP runs byte-identical for every state's PNG, stable manifest, layout
and picks. **Peak working set:** ~294 MB GPU / ~175 MB WARP (measured at the
first milestone). **Pack (`SCN1`)** (`scarpa.viewer_bench`, 5 repeats):
office-archetype 4.6 min / 5.5 mean ms, 916 659 B (2323 items) ·
ordinary-house 1.0 / 1.2 ms, 189 262 B (644) · many-materials and long-names
same geometry · office-archetype-families 5.2 / 5.4 ms, 908 396 B (2274).
Full D7 table: `docs/performance.md`. **Not measured:** window frame time on a
hardware adapter (no window frame-time recording was taken); the WARP scripted
frame numbers are in §10.3 and `docs/performance.md` (Window and scripted mode).

## 8. Honest limits and what is NOT IMPLEMENTED

- **Not implemented (v1b):** the interactive winit window — **built in the
  viewer-window pass (§10)**: the window (`scarpa view BUILDING [VIEW]`),
  orbit/pan/zoom, fit/reset/projection/legend keys, click-select by Scene item
  id, the async hover pick on the product path, legend hit targets, the
  scripted `--script` mode (RQ-181), key S presented shots. Still out of
  scope: the generic E2E scenario runner, accessibility-tree goldens, the
  `scarpa shot` native-capture tool, 10k first-frame ≤ 1 s, streamed SCN1
  chunks (§10.3); v1 chrome still cut (palette, property strip, tabs, presets);
  `--adapter` name-substring override (only `auto|cpu|gpu`); **streamed SCN1
  chunks** (RQ-171) — the pack is loaded whole. **Built in v1b:** the RQ-171
  instanced renderer (instanced draws per type, CPU frustum cull, 1–2
  pre-tessellated LOD shells per Scene type — 1 for a box item (≤ 12
  triangles), 2 for a larger item: exact shell + AABB box; the bench's
  synthetic cylinder type has 3 — at declared
  projected-pixel thresholds 48 px / 12 px, compute compaction + indirect
  draws above the measured 3 000 000-instance threshold; 17 goldens
  unchanged (0 px), 7 of them draw instanced types: S1, S5, S6, S7, both S13
  states, E1; the golden clause is met for the exact instanced shell, LOD
  shells are an approximation and not golden-covered, and no golden state
  selects a coarser shell) and the RQ-172
  `linework-card-v1` reference card (§9).
- **RQ-171 performance targets: measured on this host; 3 of 4 met, 1 not
  met (10k first frame).** Through the DLL bench `mode frame` on the final
  build (RTX 4050, 1600×1000 DPR 1, one frame = encode + submit + wait on
  the device; 40 frames after 10 warm-up on the instanced path, 20 after 5
  on the merged path), committed in
  `docs/design-eval/phase10/v1b/bench-frame-{instanced,merged}.json`:

  | instances (triangles) | instanced p50 / p95 ms | merged p50 / p95 ms | draw calls | first frame ms (instanced / merged) |
  | --- | ---: | ---: | ---: | ---: |
  | 10 000 (120 000) | 0.940 / 1.126 | 0.858 / 0.909 | 3 | 1049.8 / 992.8 |
  | 83 334 (1 000 008) | 5.532 / 5.860 | 5.152 / 5.712 | 3 | 1319.2 / 1159.3 |
  | 100 000 (1 200 000) | 4.990 / 5.199 | 5.775 / 6.299 | 3 | 1364.2 / 1209.5 |
  | 416 667 (5 000 004) | 20.639 / 21.031 | 21.766 / 25.119 | 3 | 3420.8 / 3586.4 |

  Targets as measured in the committed evidence JSON table above: 1M
  triangles p95 ≤ 16.7 ms — **met** (5.86); 5M triangles p95 ≤ 33 ms —
  **met** (21.03); 100k instances ≤ 50 draw calls — **met** (3); 10k-element
  model→first frame ≤ 1 s — **not met** (1.05 s; the harness report's own
  re-run measures 1.080 s — same verdict).
  `first_frame_ms` runs from the synthetic model's creation through
  `prepare_render` (DX12 device creation, font atlas, buffer uploads) to
  the first submitted frame waited on; `load_to_first_frame_ms` 1025.2 ms
  of that is `prepare_render` and the steady frame is 0.94 ms. The merged
  path is close to the instanced path in this bench because the edge pass
  stays in the merged buffer on both paths (the pixel-parity rule: instanced
  draws cover the fills only); the instanced path saves the fill draws (5M:
  21.0 vs 25.1 ms p95) and replaces per-item draws on models with repeated
  types (S1: 34 draw calls = 30 instanced + 4; the synthetic grid is one
  type → 3 draw calls). Draw calls are 2 per instanced type (colour + id
  fill draws; edges stay in the merged buffer) plus the shared passes — S1:
  30 + 4 (merged mesh colour and id fills, merged edges, UI) = 34, and a
  hover/selection state draws 2 more (tint + edge) → 36. The frame bench's 3
  draws are one type's 2 instanced fills plus the merged edge pass. The 5M
  row is vertex-bound and fill-light (each 1 m box is ~0.67 px across), so it
  measures vertex throughput, not fill. `mesh_build_ms` is larger on the instanced path
  (types + padded instances; 5M: 1610 vs 556 ms) — it is part of
  `first_frame_ms`. The harness report re-measures the instanced path on its
  own run (`viewer.artefacts.RQ-171.measured`, 60 frames after 10 warm-up;
  a few percent run-to-run variation: 1M p95 5.859 ms, 5M p95 21.054 ms,
  3 draw calls, 10k first frame 1.080 s). The `measured[*].met` booleans are
  host-load sensitive: the 5M row in the committed `report.json` is 21.054 ms
  p95 (≤ 33 ms, met); a review run on a contended host recorded 45.9 ms p95
  (not met) — a caution noted in review, not a run recorded in the repo. The
  committed numbers are recorded as measured, not as a check. GPU cull
  threshold sweep:
  `bench-gpucull-{gpu,cpu}.json`.
- **RQ-171 limits, stated:** a non-box item of an instanced type whose
  projected sphere diameter is below 48 px is drawn as its axis-aligned
  bounding box — an approximation; the 17 goldens and the `compare` bench
  contain no such draw. The golden clause is met for the exact instanced
  shell — the 17 golden states only ever draw shell 0 (every instanced type
  in office-archetype is a 2-triangle quad with a single shell; the AABB
  shell exists only for types above 12 triangles and the 3-shell cylinder
  only in the bench's synthetic cylinder type), so **LOD shells are an
  approximation and not golden-covered**. The AABB shell is coarse (a
  32-sided cylinder becomes its box below a 48 px diameter) and the 12 px
  threshold cannot change a 2-shell type's choice (the index clamps to 1);
  no golden state selects a coarser shell. A `compare` bench mode exists in
  `viewer/src/bench.rs` (`run_compare_bench`, dispatched as `mode:
  "compare"` by `scarpa_viewer_bench`), but no harness step calls it and no
  record is committed; it renders `synth_boxes` — a 12-triangle box type
  with one exact shell — so it draws no AABB shell either. Draw-order ties between merged and instanced items
  resolve differently; no fixture shows it (0 px). The 5M frame row is
  vertex-bound and fill-light — it measures vertex throughput, not fill.
- **The camera math + session input map** (`src/viewer_camera.blood`,
  `src/viewer_session.blood`) are implemented and unit-tested; a capture state
  sets the pose. In v1b nothing drove them from a window (no window was built);
  the viewer-window pass drives them from the real window and the scripted
  mode through `viewer_window.handle_event` → `viewer_session.apply_input` (§10.1).
- **Geometry:** only the evaluated Scene (prisms, flat height cells, profile
  polygons, cut bands); no curved tessellation beyond existing arc-chord
  polygons; `Unsupported` geometry fails typed.
- **Shading:** flat material colours + feature edges only — no lighting,
  shadows, AO, transparency, textures. Feature edges are anti-aliased
  analytically; faces are not.
- **Chrome text:** the system Segoe UI faces are required
  (`C:\Windows\Fonts`; `SCARPA_VIEWER_FONT_DIR` overrides); no glyphs are
  bundled. A **per-glyph fallback chain** covers non-Latin text: Segoe UI
  (400/600/700 primary) → `msyh.ttc` Microsoft YaHei (CJK) → `seguisym.ttf`
  Segoe UI Symbol → `seguiemj.ttf` Segoe UI Emoji (monochrome outline; colour
  emoji are out of scope). A code point no face has renders as the primary
  face's `.notdef` box and is counted in the layout's `glyph_missing` (0 in
  every committed state; a missing fallback file is skipped and named in
  `text_metrics`). Measured glyph-ink boxes, no kerning; emoji sequences are
  drawn as their individual monochrome code points, not as colour clusters.
- **Picking:** id buffer at `floor(x·dpr), floor(y·dpr)`; no sub-pixel
  accuracy claim. The instanced path culls instances whose projected area is
  < 1 px² (`CULL_MAX_AREA_PX2`) and instances outside the clip volume; it
  never culls anything ≥ 4 px² (bench mode `gpucull` records
  `omits_nothing_ge_4px2` and flags a control that omits a 571.5 px² item)
  and the canonical states culled 0 sub-pixel instances (`culled_subpixel
  0`). The product capture path reads picks **synchronously**; the async
  readback (`pick_latency_frames_max` ≤ 1 frame, 0 blocking readback waits)
  exists in the DLL development entry `scarpa_viewer_bench` (P10-13) and,
  since the viewer-window pass, in the product window loop (§10.1): the
  scripted smoke reports `sync_waits` 0 with one-frame pick latency. The
  capture path keeps its synchronous picks.
- **Determinism:** goldens are pinned to WARP; a different GPU/driver
  re-baselines or runs the pixel tolerance. Pixels are never in a design hash.
- **Packaging A coupling:** `scarpa.exe` statically imports
  `scarpa_viewer.dll`; keep it beside the exe for every command.
- **`blood test` cohorting:** run with `BLOOD_TEST_COHORT=0` and `build/` on
  `PATH` (§2).
- **Not a drawing:** the viewer never claims scale/dimensions; register
  wording is core-owned.

### Status of the v1b requirements (RQ-171, RQ-172, RQ-142, RQ-037)

| Requirement | Status in this pass | Evidence |
| --- | --- | --- |
| **RQ-171** instanced renderer | **Built**: instanced draws per type, CPU AABB frustum cull first, 1–3 pre-tessellated LOD shells per type (product types: 1 for box items, 2 for larger items — exact + bounding box, coarse: a 32-sided cylinder becomes its box below a 48 px diameter; the bench's synthetic cylinder type has 3) at declared projected-pixel thresholds (48 px / 12 px), compute compaction + indirect draws above the measured 3 000 000-instance threshold. **Golden clause**: 17 goldens unchanged (0 px); 7 of them draw instanced types (S1, S5, S6, S7, both S13 states, E1; the other 10 have `instanced_types: 0`); met for the exact instanced shell — LOD shells are an approximation, not golden-covered, and no golden state selects a coarser shell. Targets: 3 of 4 met — the 5M row is vertex-bound, fill-light (0.67 px per box) and measures vertex throughput, not fill; the 100k 3 draw calls are for one type (2 per instanced type + 4; office-archetype 4 → 34 with 15 types, 930 instances); 10k first frame 1.05 s (1.080 s in the harness re-run) vs ≤ 1 s not met. Limit: draw-order ties between merged and instanced items resolve differently (no fixture shows it, 0 px). **Not built**: streamed SCN1 chunks. | P10-09; `viewer.artefacts.RQ-171`; `docs/design-eval/phase10/v1b/bench-{frame-instanced,frame-merged,gpucull-gpu,gpucull-cpu}.json` |
| **RQ-172** linework card | **Built**: synthetic 720×480 card, single-pass analytic coverage shader (`sample_count 1`, no history), f64 CPU supersampled reference (N = 128), both positive controls flagged, WARP golden `linework-card-v1.png`; hatch faces stay hard-edged (declared limit). | P10-14; §9 |
| **RQ-142** hover pick | **(v1b status; the viewer-window pass calls the picker on the product hover path — §10.1)** **Partly built (v1b)**: the async `HoverPicker` ring (5 × 5 texel tile copy into a 1 280-byte staging buffer, 4 slots, 0 blocking reads, one-frame latency) is built in the DLL and measured on the bench path; selection is state-driven in the capture path (item ids in the state JSON, validated against the Scene's visible item set; status bar text rendered from the state). **Not built**: a visible read-only interactive window — nothing calls the picker in a product path, there is no pointer hover or click-to-select, hover/first-frame behaviour is not observable in a window, and the "controls flagged" wiring exists only as the bench's own controls. The capture path still reads picks synchronously. | P10-13 (bench mechanism only); §8 limits |
| **RQ-037** interactive read-only window | **(v1b status; built in the viewer-window pass — §10)** **Not built in v1b.** `scarpa view BUILDING [VIEW]` still exits 1 with `interactive viewer window not implemented yet (the capture path is available: …)`; there is no winit dependency in the viewer crate. The camera math (`src/viewer_camera.blood`: orbit 0.25°/px with no roll, pitch clamp ±89°, fit 10 % margin) and the session input map (`src/viewer_session.blood` `apply_input`) exist Blood-side and are **unit-tested only** — no event loop drives them. `viewer_layout.blood` has a focus ring driven by `focus_id`, but no caller sets it (always `""`), so the Hover focus state is never active; layout, hover label, status text and pick semantics are tested through the capture path only. **What remains**: a read-only window (event loop + surface, input events mapped to `viewer_session.apply_input`, one paint function for window and capture, legend/UI hit targets claiming before viewport hover, click selects by Scene item id, status bar, hover label with `not claimed` where absent), the async hover picker called from that window with zero sync waits, scripted-input window tests, and a window frame-time measurement. | `src/viewer.blood` `backend_unavailable_reason`; `tests/viewer_contract_tests.blood`; P10-CLI |

---

## 9. Linework card v1 (RQ-172)

**What it is.** RQ-172 asks for a CPU-supersampled reference card for
linework: a synthetic test card rendered offscreen through the viewer DLL's
development entry `scarpa_viewer_bench` (mode `linework`, `viewer/src/linework.rs`,
`viewer/src/bench.rs` dispatch) and compared pixel by pixel against a CPU
supersampled reference computed in Rust from the same distance functions. It
answers "does a 0.13 mm pen read as 0.13 mm, and does it land on the right
pixels?" — it is not a picture of a building. The harness check is **P10-14**.
The raw bench record is committed under
`docs/design-eval/phase10/v1b/linework/`.

**The card** (`720 × 480` device px, DPR 1; every choice is declared in the
bench JSON under `card`):

- **Declared paper-to-pixel mapping:** 96 dpi at DPR 1 → **3.779528 px per
  paper mm**; the card is drawn at **1:100** (1 mm on paper = 100 mm in the
  model). A 0.25 mm pen draws a 25 mm wide line in the model.
- **The four ISO pen weights**, paper mm → px → model mm at 1:100:
  0.13 → 0.491339 px → 13 mm · 0.18 → 0.680315 px → 18 mm · 0.25 → 0.944882 px
  → 25 mm · 0.35 → 1.322835 px → 35 mm. Three of the four are **thinner than
  one pixel** at DPR 1.
- **Geometry — 26 primitives, compared regions pairwise disjoint with a 2 px
  margin:** 16 straight strokes (each weight at horizontal, vertical, 45° and
  135°); 8 circular arcs (radii 44 px and 22 px × the four weights — the
  0.13 mm arcs are sub-pixel too); 2 hatched fill regions — `hatch-45` (one
  family at 45°) and `hatch-cross-90` (two families at 45° and 135°), hatch
  spacing **6 px**, hatch pen 0.13 mm = 0.491339 px.
- **Colours:** field `#F7F5EF` (247, 245, 239) · ink `#1B2126` (27, 33, 38) ·
  hatch face `#E4DED0` (228, 222, 208). Coverage is recovered from the
  rendered image on the **R channel**: `cov = (base − pixel) / (base − ink)`
  with base = field for strokes and arcs, base = hatch face inside a hatch
  region (R carries the largest contrast: 220 levels on strokes, 201 on hatch).
- **Stated limit — faces stay hard-edged.** A hatch region's face is filled by
  a point-in-polygon test at the pixel centre, coverage 0 or 1, **no
  anti-aliasing on the polygon boundary**. Only strokes, arcs and the hatch
  lines are analytically covered.

**GPU path (the good path).** One render pass, `sample_count 1`, one draw
call (`metrics.good.draw_calls` 1; `draw_calls_with_controls` 3 counts the
good render plus the two control renders). Thin-line, arc and hatch coverage is computed analytically in the
fragment shader from exact geometry: strokes and hatch lines from the distance
to the centreline, arcs from the distance to the true circular arc (radial
distance inside the angular span, distance to the nearest endpoint outside
it — not a tessellated polyline), hatch fills from the exact distance to the
nearest line of the repeating lattice clipped by the polygon. This is
**single-pass analytic coverage only**: no temporal accumulation, no TAA, no
feedback between frames, no MSAA reliance, no textures of previous frames
("fixed-function fragment shader no history"). MSAA is never enabled on the
good path.

**Scope — the coverage technique, not the product edge pass end to end.**
The card renders its own analytic shader (`CARD_SHADER` in
`viewer/src/linework.rs`) against a CPU reference computed in the same
crate, using the same coverage formula as the product edge pass
(`clamp(half_px + 0.5 − d, 0, 1)`; the product pass is
`viewer/src/render.rs`). It is evidence for the coverage technique, not for
the product edge pass end to end.

**CPU reference.** Computed in Rust in f64 at **N = 128 samples per axis →
16 384 samples per pixel** from the same geometric definitions (the same
distance functions), yielding per-pixel coverage for strokes, arcs and
hatches; faces are hard-edged (point-in-polygon at the sample, coverage 0 or
1 per sample). The reference is rendered to the same colours so channel
errors can be measured. The measured channel residual of the card against
this grid shrinks with N: 8/255 at N = 16, 2/255 at N = 64, 1/255 at N = 128
— so at the declared N = 128 the 2/255 criterion is decided by the renderer, not
by the reference grid.

**The two metrics, with their exact pixel inclusion rules.** A pixel belongs
to a weight when its centre lies in the 2 px-expanded geometry bounding box of
that weight's primitives; the boxes are pairwise disjoint, so no pixel is
counted twice (64 080 compared pixels in total). The card has 345 600 px
(720 × 480): the pixels outside those boxes are not compared and no
assertion covers them (the compared-pixel rule is the bench's own
`compared_px_rule`).

1. **Coverage error (headline, limit ≤ 0.5 px):** per pixel
   `|cov_gpu − cov_ref| × line_width_px` of that weight; the **maximum over
   ALL compared pixels — AA edge pixels and hatch polygon-boundary pixels
   included; no edge exclusion of any kind**. JSON key
   `coverage_err_all_px` (the same value with polygon-boundary pixels excluded
   is reported as `coverage_err_polygon_edge_excluded_px`; it is equal here
   because hatch faces are hard-edged in both the shader and the reference).
2. **Channel error (limit ≤ 2/255):** max per-channel `|gpu − cpu_rendered|`
   in 0..255 units, the rendered image versus the CPU reference rendered to
   the same colours. **Pixels whose centre is within 1.0 px of a hard-edged
   polygon (hatch face) boundary are excluded** — the same ±1 px edge band as
   P10-04; 2 880 compared pixels are excluded and declared
   (`excluded_polygon_edge_px`). JSON key
   `channel_err_polygon_edge_excluded`; the all-pixel value without that
   exclusion is reported as `channel_err_all`.

**Measured on WARP** (Microsoft Basic Render Driver, dx12, adapter `cpu`,
driver 10.0.26100.10248; in-process through `scarpa_viewer_bench`; 720×480,
DPR 1, N = 128; one bench is reference 4 555 ms + GPU 16 395 ms = 21 035 ms
in `linework-bench-run1.json` (the RQ-172 branch record; the committed
report's re-run on the final build measured reference 4 507.0 + GPU
13 487.5 = 17 994.5 ms (bench call 18 057.9 ms) with the same result and
golden sha256) for the card plus both controls —
software rasterisation, not a performance claim):

| Weight (paper mm) | Width px | Coverage err, all px (px) | Channel err, all px | Channel err, polygon edges excluded |
| ---: | ---: | ---: | ---: | ---: |
| 0.13 | 0.491339 | 0.0034 | 1 | 1 |
| 0.18 | 0.680315 | 0.0037 | 1 | 1 |
| 0.25 | 0.944882 | 0.0051 | 1 | 1 |
| 0.35 | 1.322835 | 0.0075 | 1 | 1 |

Overall: coverage error **0.007537 px** (worst, weight 0.35 at pixel 639, 222;
limit 0.5 px) · channel error **1/255** (limit 2) · 64 080 compared pixels,
2 880 excluded (polygon-edge band) · predicate **PASS**. The worst channel
difference of 1/255 matches the coverage residual: 0.0075 px ÷ 1.323 px × 220
levels ≈ 1.25/255, rounded to 1 in 8-bit RGB.

**Controls** (real code paths in the same bench, same metrics, same
reference; both must be flagged by the same predicate):

| Control | What it is | Coverage err, all px (px) | Channel err (polygon edges excluded) | Flagged |
| --- | --- | ---: | ---: | :---: |
| `msaa_only` | the same card geometry tessellated into triangles, 4× hardware MSAA (`sample_count: 4`, resolved to a 1-sample target), flat alpha 1 inside the geometry — no analytic coverage in the fragment shader | 0.319647 (per weight 0.1965 / 0.1954 / 0.2707 / 0.3196) | 80 (per weight 80 / 63 / 63 / 53) | **yes** |
| `defect` | analytic coverage quantised to 1 bit (`cov >= 0.5 → 1`, else 0), `sample_count 1` | 0.662144 (per weight 0.2459 / 0.3322 / 0.4733 / 0.6621) | 110 (per weight 110 / 107 / 110 / 110) | **yes** |

MSAA-only misses because 4× hardware coverage cannot place a 0.491 px line on
the right fraction of each pixel (0.32 px coverage error, 80/255 channel),
and 1-bit coverage misses by construction (0.66 px, 110/255). Only the
analytic single-pass shader passes both thresholds at every weight.

**Golden.** `docs/design-eval/goldens/viewer/linework-card-v1.png` — the good
path card rendered on WARP: 40 351 bytes, sha256
`09904a0c0215238dcc2c51be3d89dff2a714dd141dfdd5926bdf0ba855db84bf`. Compared by
P10-14 with the same **≤ 0.10 % differing pixels at per-channel tolerance 2**
as the P10-09 state goldens. Two WARP bench runs in the same harness run are
byte-identical (`linework-bench-run1.json` vs `linework-bench-run2.json`:
same PNG sha256, 40 351 bytes). **No existing golden PNG was changed**: the 17
state PNG goldens and the 16 legend crops are unchanged; the linework PNG is a
new file. (At the v1b head the 17 state golden manifests were re-pinned for
the instanced count fields — draw calls and `instanced_*`, the only compared
change; `binary_sha256` and `measured` also differ and are excluded from the
comparison — and the PNGs are byte-identical, see §6 and §8.)

**Intermediate RQ-172-branch record (base 5972f7b + RQ-172) — superseded by
the v1b head result (§6, 57/57 PASS).** The harness run on that intermediate
branch reports 57 checks — 55 passed, 2 failed: **P10-14 PASS** (0 problems; golden changed
0 px, `deterministic_png` true), and the two failures are the base's, not
RQ-172's. **P10-06** (16 problems): the S14 row-pitch assert added at
5972f7b expects a 20 px single-line pitch; the committed S14 golden layout
and the layout the binary emits are both 36 px for every row. **P10-09**
(18 problems): the 17 state golden manifests still record `draw_calls 4`
without the `instanced_*` count fields the renderer from 365fdb3 emits, and
E1's PNG differs by 4 997 px (0.3123 %). A baseline run at 5972f7b **without**
the RQ-172 change gives the identical two failures (56 checks, 54 passed,
P10-06 16 problems, P10-09 18 problems), so RQ-172 adds P10-14 and regresses
nothing. Fixing those belongs to the v1b legend / golden work on
`feature/scarpa-viewer-v1b`, not to this card. **At the v1b head both are
fixed** — `c49b55f` fixed both base failures: P10-06 with the wrap-aware
row-pitch assert (36 px for S14's wrapped rows, controls on both pitches,
40 device px at DPR 2) and P10-09 with the instanced/merged parity work
(edges stay in the merged buffer) and the 17 golden manifests re-pinned for
the instanced counts (the only compared change; the PNGs unchanged); the
final harness run on `ec86f62` is **57/57 PASS**.

**What is not claimed.** No window, no interactive path, no performance
claim (WARP software rasterisation, ~21 s per bench on this host); the card is
one fixed 720×480 DPR 1 composition at 96 dpi, 1:100 — other scales, DPRs and
weights are outside this card (the four ISO weights are the same distance
functions for any width, but only these four are measured). Faces stay
hard-edged (stated limit). The scope is stated at the top of §9: the card
renders its own shader (`CARD_SHADER`) against a reference in the same
crate — evidence for the coverage technique, not for the product edge pass
end to end.

---

## 10. The interactive window and the scripted mode (RQ-037, RQ-142, RQ-181)

**Interface contract:** [docs/phase10-window-contract.md](phase10-window-contract.md)
(CLI surface §2, raw event vocabulary §3, the `ViewerWindow` extern service
§4, the async picker pacing §5, the per-frame request §6, canonical state
dump/inject §7, the `scarpa.view.scenario/1` format §8, the
`scarpa.view.shot/1` sidecar §9, what the scripted mode does not claim §10).
This section is the as-built summary.

### 10.1 Shape

- **Blood drives, Rust pumps and paints.** `src/viewer_window.blood` owns
the handler and every camera decision: raw window events become
`viewer_session.Input` through `apply_input` (orbit 0.25°/px with pitch
clamped ±89°, pan 1:1, cursor-anchored zoom 0.9ⁿ through the zoom-in limit
below, F fit through the declared
180 ms transition, R reset through the transition to the home pose, P toggle
projection, L / hit-target click / Enter on focus toggle the legend, Tab
moves keyboard focus to `legend-toggle` (the layout shows its focus ring and
the button's `role`/`name`), Esc clears a non-empty selection first and
closes only when nothing is selected (`close`, the window's close button,
always closes), resize recomputes the viewport and the home fit, pointer
events update hover). The hit targets and the open legend panel shield the
viewport: a pointer over them clears the hover (no pick, no tooltip) and the
wheel there is ignored; the hover tooltip is never drawn over the open
legend (it moves left of the panel, or is hidden when no room is left). The
status bar's height does not depend on the hover text (the selection wrap
reserves the widest cursor readout), so the viewport rect is constant for a
given window size and selection and the CPU pick uses the same viewport the
frame is drawn in.
`viewer/src/window.rs` creates the winit 0.31 event loop, the window and the
wgpu surface (created on the first pumped callback —
`ApplicationHandler::can_create_surfaces`), translates window events into the
contract's raw event JSON, paces frames, runs the async `HoverPicker`, and
paints every frame through the one `encode_frame(target_view)` — the
acquired surface view in window mode, the offscreen `colour_view` in scripted
mode. The window path builds its wgpu `Instance` with the event loop's
display handle (`event_loop.owned_display_handle()` →
`InstanceDescriptor::new_with_display_handle` via
`GpuDevice::new_with_display_handle`): wgpu 31 refuses `create_surface` with
`MissingDisplayHandle` when neither the Instance nor the surface target
carries a display handle. The headless capture, scripted and bench paths
build the display-handle-free Instance (`GpuDevice::new`) and never create a
surface — their pixels are unchanged. The winit resize translator (and the
first-frame size announcement) emits integer `width`/`height`/`dpr` values:
the raw event vocabulary's resize fields are `u64` on the Blood side, and a
float `width` read as 0 clamped the layout to 320 × 200 against a real
2000 × 1250 surface on the first real-window run. The pipelines are compiled for `Rgba8Unorm`; a surface whose
capabilities list `Rgba8Unorm` is configured with it (DX12 does), otherwise
the context is built for `Bgra8Unorm` when listed, otherwise the window
refuses typed (`cannot open window: surface formats ...`). The capture and
scripted paths stay `Rgba8Unorm`.
- **Zoom range (RQ-037, harness check P10-17; `src/viewer_camera.blood`
`zoom_at_bounded`).** The wheel zooms at the cursor through
`zoom_at_bounded` within two limits of the effective eye distance D. D is the
perspective `distance_m` and, in ortho, `ortho_height_m / (2 tan 22.5°)` — the
distance the P toggle assigns, so `toggle_projection` preserves D exactly and
both projections share the same limits.
  - **Inner (zoom-in) limit.** The eye travels along the line from the cursor
  anchor A (the world point on the target plane under the cursor, with the
  camera's own target-depth pixel scale) to the current effective eye E — the
  eye at effective distance t is `A + (t / D)(E − A)`, the same line in both
  projections — and on a wheel step it stops on the face of the bounding box
  that encloses the
  Scene's evaluated solid geometry (the Scene bounds, the same box fit-all
  frames) grown by 1 % of its diagonal (at least 1 mm). A notch that would
  cross the face is applied only as far as the face (the `zoom` detail says
  `(stopped at the zoom limit)`); a further notch inward changes nothing and
  is logged `zoom_at_bound` (detail `notches=<n> at <vx>, <vy> absorbed at the
  zoom limit`; the camera is unchanged).
  - **Outer (zoom-out) limit.** D may not exceed 10 times the fit-all distance
  of the current view — 10 times the distance at which the whole model just
  fits the window (the fit-all distance for the current view direction and
  window size; `zoom_out_limit_fraction` = 10 × `zoom_fit_distance`:
  the orthographic fit height of the Scene bounds at the camera's yaw, pitch
  and the viewport, divided by 2 tan 22.5° — the same D in both projections).
  A notch outward that would exceed it is applied only as far as the limit
  (detail `(stopped at the zoom-out limit)`); a further notch outward changes
  nothing and is logged `zoom_at_outer_limit` (detail `notches=<n> at <vx>,
  <vy> absorbed at the zoom-out limit`; the camera is unchanged). A pose
  already beyond the outer limit is pulled back to it by the next zoom-out
  notch. The 10 is a declared viewing cushion, not a measurement of the
  building and with no code or safety meaning. On ordinary-house at 640×296,
  yaw 45°, pitch 35.26439°: D_fit 23.324253 m, outer 233.242528 m
  (`ortho_height_m` 193.224437 m).
  - **Inside the range.** Steps below both limits are the unchanged
  `0.9^notches` anchored step (`zoom_at`), bit-for-bit, so an in-then-out
  round trip below either limit returns to the starting camera the way the
  unbounded step itself does (distance exact, target within 1 ulp, the
  canonical 6-decimal echo identical); a step stopped at either face is not
  undone by one notch the other way. Fit and reset set the fit distance,
  inside the range; the P toggle is unchanged; with no bounds (empty model)
  the old absolute floors (0.001 m perspective, 0.0001 m ortho) and ceiling
  (1 000 000 m) apply.
  In orthographic projection the eye does
not enter anything: the inner limit is carried as `ortho_height_m`, which may not
shrink below the height a 45° perspective view would frame from that eye
distance — and on ordinary-house that is a real cost (§10.3: ≈ 7.20 m at the
probe cursor and ≈ 4.49 m at the viewport centre, against the 19.32 m fit).
This is a bound on the camera, not a collision check: the bounding box is not
a declared property of the building, annotation lines (grid lines are drawn
3 % beyond it; level marks, dimensions, leaders) may sit outside it, and
inside it there may be air (a courtyard, an L-plan, a low wing), so the wheel
may stop in open air short of the walls. It bounds the eye, and only the
wheel: an injected `--state` pose, a pan, an orbit or a distance already
outside the range can put the eye inside the box or beyond the outer limit;
the wheel then does not move deeper at once and zoom-out still works (a pose
beyond the outer limit is pulled back to it by the first zoom-out notch; an
eye inside the box is not pushed out). Every camera motion through
the handler (`camera_moved`) marks the window dirty, so a real window repaints
a wheel notch, fit, reset or P immediately instead of waiting for the pointer
to move.
- **The window is `scarpa view BUILDING [VIEW]` (or `--window`).** A host
that cannot create a window or a surface fails typed
(`scarpa view for <path>: cannot open window: <reason>`, exit 1, nothing left
behind); `--script` never touches winit and always works headless.
- **The real-window smoke is `scarpa view BUILDING [VIEW] --window-smoke [N]
  [--capture-png OUT.png]` (RQ-037 / RQ-181, harness check P10-16).** It opens
the real winit window, wgpu surface and swapchain on this desktop, pumps the
OS event queue (the winit translator feeding `handle_event`) and paints N
frames (default 8) through the same `frame_once` → `frame_begin` / `layout` /
`paint(surface)` path the interactive window runs, reads the **presented**
swapchain frame back through the key-`S` path (the acquired surface texture
is copied to a readback buffer before `present()`; the surface is configured
with `COPY_SRC`), writes the PNG (default `window-smoke.png`) and its
`scarpa.view.shot/1` sidecar (`kind: presented`, `presented: true`, RFC 3339
`captured_at`, app build hash) and prints one line of JSON
(`scarpa.view.window-smoke/1`: frames requested/painted, shot, and a `host`
object with `created`, surface `format`, `presented_copy`, swapchain
`size_px`, `dpi_scale`, `frames_presented`, `present_skips`, `readback_ok`)
on stdout before exiting 0. Any winit/wgpu/surface failure exits 1 with the
typed `cannot open window: <reason>` message and claims nothing presented.
This is the check that would have caught the display-handle defect: the
scripted mode and the capture path never created a window or a surface.
**It also interacts (the principal's rule: E2E must simulate human use).**
After the N opening frames the smoke posts real Win32 input messages to the
window's own HWND (`viewer/src/window.rs::scarpa_viewer_window_input` →
`PostMessageW` → winit's wndproc → the translator → `handle_event`): the
**first interaction is a left-drag orbit** (`WM_LBUTTONDOWN`, six
`WM_MOUSEMOVE`s of 12 px = 18° yaw, `WM_LBUTTONUP` — the drag the principal's
crash was reported on), then a `WM_MOUSEWHEEL` zoom notch, key `P`
(`WM_KEYDOWN` + `WM_CHAR` + `WM_KEYUP`, what `TranslateMessage` produces for
a real keystroke), key `L`, and a left click that selects an item — pumping
the loop and painting real frames between them. **Step 7 wheels in to the
zoom-in limit in perspective** (the principal's exact action: P, then the
wheel in at a point): 16 posted `WM_MOUSEWHEEL(120)` messages at the viewport
centre, each preceded by a posted pointer move at the same point (a
`WM_MOUSEWHEEL` carries no position; the translator builds the wheel event
from its tracked cursor, which real OS pointer moves overwrite while the
mouse sits in the window, so the pointer move pins the anchor
deterministically — a harness robustness change only), (one posted message
arrives at the handler as three wheel lines, about
48 notches; at this pose the limit computed at runtime by `zoom_in_bound` is
5.422972 m against 17.00338 m before the wheel-in — the pose after P and the
one earlier wheel message — reached by the 11th notch, posted message 4 of
the 16), then one more posted message that must leave the canonical state
unchanged. The smoke exits 1 typed unless the interaction changed the view and
the state (yaw moved ≥ 5°, ortho height shrank after the wheel, projection
became `perspective`, the legend toggled, a selection exists, the canonical
state hash changed, `post_errors` 0) and unless the wheel-in stopped within
1e-3 m of `zoom_in_bound` computed at runtime at the same local point, the
effective eye is not inside the Scene bounds, the distance is smaller than
before the wheel-in and the extra message left the camera unchanged (the
canonical state hash may change if real OS pointer moves change the hover
point);
`persp_zoom_converged` compares the stopped distance with `zoom_in_bound`
computed at the stop camera — a consistency check inside the smoke (the
independent Python recomputation of the limit from the manifest bounds is
harness check P10-17); it
prints the observed values in the summary line's `interaction` object
(`persp_zoom_before_m`, `persp_zoom_after_m`, `persp_zoom_bound_m`,
`persp_zoom_converged`, `persp_zoom_at_bound`, `persp_zoom_eye_inside`,
`persp_zoom_extra_notch_noop` beside the earlier keys). This
exercises the winit pointer button/move, wheel, key and window pump branches
(not only the event handler the scripted scenarios drive). What still has no
automated driver: a real OS cursor with mouse capture outside the window, DPI
changes between monitors and compositor-level input. **Needs an interactive
desktop session** (the one the harness runs in): on a locked or headless
session the window cannot be created and the smoke exits 1 typed (`cannot
open window: <reason>`), never faking a presented frame; P10-16 then fails
with that message. A frame the host skipped for one frame (surface texture and
frame size disagreed after a resize, or the window was occluded) does not
count toward N — the smoke paints a bounded number of extra frames until the
host reports N presented frames (`frames_presented >= N`).
- **Hover is the async product path (RQ-142).** Each painted frame whose
request asks for a pick copies a 5 × 5 texel tile of the viewport id texture
around the hover point into a `MAP_READ` staging buffer and registers
`map_async` in the same submission. The next `frame_begin` drains it: in
window mode the host polls non-blockingly when nothing is in flight and
waits (bounded, 2000 ms) on the previous submission's fence only while the
tile copy is in flight (the Fifo swapchain paces the loop otherwise); in
scripted mode the bounded fence wait runs on every frame after the first.
One frame of latency on any frame time, and both waits are fence waits
(pacing, counted in `fence_waits`): `sync_waits` — synchronous readback
waits — stays 0, the answer arrives through the map callback's channel, and
should a copy still be in flight after the wait expired the session keeps
painting for up to three more frames to drain it (never stalling on the next
input event). The hovered item's identity is the GPU pick's face
(SCN1 item index); the world point in the status bar (`cursor: x, y, z m`,
3 dp) is the CPU analytic ray hit at the same pixel, and the two agree on
non-edge pixels (the same agreement rule the capture grid uses). A click
requests a fresh pick at the click point; when the answer arrives (next
frame) the item it names becomes the selection (empty clears it). The
capture path keeps its synchronous id-buffer readback unchanged.
- **One request, one layout, one paint per frame.** Blood builds the
`scarpa.view.request/1` document (`viewer_host.window_request_json`: the
capture request plus a `window` object `{mode, title, pick}` and empty pick
samples) from a per-frame `PreparedCapture`: stored Scene facts (draw list,
palette, identity, provenance, bounds, SCN1 bytes packed once) plus the
frame's `ViewState`, camera, layout (`viewer_layout.build_layout` with the
hover pick / tooltip / focus ring) and hover hit. Rust re-measures the
layout with the renderer's font metrics, rebuilds the glyph atlas, mesh and
UI vertices, builds a `PreparedRender` on the session's `GpuContext`
(`GpuDevice::new` + `GpuDevice::context` once; `PreparedRender::build` per
frame) and encodes the frame.
- **Status bar:** `units: m`, `cursor: <x>, <y>, <z> m` at 3 dp equal to
the CPU pick's `world_m` (or `cursor: not claimed` when no item is picked),
the selection summary, the clip text when a cut view is active: the window's
canonical state carries the cut view token's plane in `clip` (a `section:`
cut by its look side, a `plan:` cut as axis z keeping the negative side), so
opening `section:x:6000:-x` shows `clip: x = 6.000 m, keep negative` and
`plan:ground:1200` shows `clip: z = 1.200 m, keep negative`, with
`clip_active: true` and the `clip-control` region in the measured layout —
the same clip description the capture path gives a state `clip`. The
capture layout is unchanged; in the window and scripted modes the bar's
shape depends on the window width and whether the view shows a clip (a cut
view token; contract §3: two rows at narrow
widths, so the viewport rect is constant for a given window size and view
whatever is selected, and the session viewport is refreshed from the frame's layout
before any pick is cast). With a clip the `clip-control` region takes the right
of the bar and its width is reserved out of the single-row selection slot (at
800 px wide a cut view is two rows `[0, 192, 800, 48]` where an uncut view is one
row `[0, 208, 800, 32]`); at and below 320 px wide the clip text overprints the
cursor readout — a known narrow-window limit (§10.3).

### 10.2 Scripted mode (`--script FILE --out DIR`)

`scarpa view BUILDING [VIEW] --script FILE.scenario.json --out DIR [--size
WxH] [--dpr 1|2] [--adapter auto|cpu|gpu]` runs the same `handle_event`, the
same `frame_begin`, the same `paint(offscreen)` and the same request path as
the window, with raw events pulled from the scenario, a virtual clock
(`t_ms = frame × frame_ms`, never a wall clock) and a frame budget. The
first scenarios live in `examples/design-eval/viewer/scripts/`:
`smoke.scenario.json` (open, hover, click-select, orbit, zoom, toggle
projection, legend, fit, reset, resize, Esc clears the selection, Esc
closes) and one focused scenario per
behaviour (`orbit-drag`, `zoom-at-cursor`, `fit-reset`, `toggle-projection`,
`hover-pick`, `click-select`, `legend-toggle`, `focus`, `resize`, `close`), plus
`zoom-in-bound.scenario.json` (ordinary-house, run by harness check P10-17 —
not one of P10-15's ten focused scenarios): open in ortho, P to perspective,
one notch in then out below the limit (exact round trip, distance 23.324253
→ 20.991827 → 23.324253), 3-notch groups (17.00338, 12.395464, 9.036293 — the
old `0.9^n` values, all below the limit), the 4th group clamping at the limit
(8.690777, target (12.603946, 3.911668, −0.435227)) with two offscreen shots
of the stopped frame, the 5th group and one more notch absorbed at the same
camera, P to ortho at the stop (`ortho_height_m` 7.199675, `distance_m`
8.690777), an ortho 3-notch in absorbed, one ortho notch out (7.999639), P
back to perspective (9.656419) and one notch in landing at 8.690777 and the
same target again. Then the zoom-out half from the inner stop: 3-notch
outward wheel groups u1..u10 — the old `0.9^n` steps (11.921505, 16.35323,
22.432414, 30.771488, 42.210545, 57.901983, 79.426588, 108.952796,
149.455138, 205.013907 = 8.690777 / 0.9^(3k)) — u11 clamping at the outer
limit (233.242527, target (−47.577816, −7.008932, 48.825935)) with an
offscreen shot `s-outer.png` of that pose (a pose record, not a content
claim), u12 absorbed at the same camera; P to ortho (`ortho_height_m`
193.224436, `distance_m` 233.242527), an ortho 3-notch out absorbed at the
outer limit, one ortho notch in (173.901993) and P back to perspective
(209.918275). The harness recomputes both limits independently in Python
from the manifest Scene bounds (the inner from the pre-stop camera and the
cursor, the outer from the bounds box at the observed yaw/pitch and
viewport). `cut-section-clip.scenario.json` and `cut-plan-clip.scenario.json`
pin the status bar's clip text for the cut view tokens (run with
`section:x:6000:-x` and `plan:ground:1200` on `examples/ordinary-house.scarpa`);
§8 of the
contract documents every `op` (`tick`, `event`, `semantic`, `state`,
`shot`), every `expect` key and every observer file. Artefacts written to
`DIR`: `event-log.json` (one record per step: id, op, action, detail, event,
frame, `t_ms`, canonical state hash), `state.json` (the final canonical
state — the same document `--state` takes and `viewer_state.parse_state`
validates), `layout.json` (the measured layout of the last painted frame),
`summary.json`, and per observed step `<id>.state.json`, `<id>.layout.json`,
`<id>.pick.json`; a `shot` step writes `<id>.png` + `<id>.png.shot.json`.
Two runs of the same command are byte-identical in every artefact.

- **The layout observer** is the measured layout document (renderer font
metrics, `rect_px` of every text run, regions, swatches, `hit_targets`,
`focus`, `viewport.logical`/`dpr`) — the same document `--capture-layout`
writes, read back from the host after the last paint. Regions carry their
`role` (`chrome` / `content`), texts their `role` (`title`, `body`, `label`,
`status`, `tooltip`, `error`), and each hit target its accessibility shape:
`role: "button"` and `name` (`"Hide legend"` when the panel is open,
`"Show materials (n)"` on the collapsed chip) beside `id` and `rect_px`.
That is accessibility-shaped data in the observer, not a platform
accessibility tree (out of scope).
- **`expect`** is fail-closed: an unknown key is a script error (exit 2); a
mismatch exits 1 with `scarpa view for <path>: script step <n> (<id>):
<field> expected <want> got <got>` and writes no artefacts (PNGs written by
earlier `shot` steps are removed); a frame-budget overrun exits 1; a bad
injected state exits 2 with the `--state` wording.
- **`state` inject** reads a canonical state file, validates it with
`viewer_state.parse_state` (unknown key / type / range rejected), checks
`hover` inside the viewport and every `selected` id in the visible item set,
and applies camera, projection, hover point, selection and legend; `motion`
must be null and `phase` must be `ready` (a window session is a pose, not a
playback); the injected `clip` must equal the session's (the clip is fixed
by the view token: null for an uncut view, the token's cut plane for a
`section:`/`plan:` view) or the inject is refused exit 2.
- **The shot sidecar** (`scarpa.view.shot/1`) is written beside every shot
PNG. Scripted shots say `"kind": "offscreen"`, `"presented": false`,
`"captured_at": "virtual-frame:<n>"` and a note saying the pixels are the
offscreen colour target, not a presented swapchain frame. A real window
session's shot (key `S`; the proper `scarpa shot` tool is the next E2E
worker's) paints into the acquired swapchain texture (the surface is
configured with `COPY_SRC` when the capabilities list it), copies that
texture to a readback buffer in the same submission before `present()`, and
writes `"kind": "presented"`, `"presented": true` with an RFC 3339 UTC
`captured_at`; when the surface cannot be copied the shot refuses typed and
never substitutes an offscreen frame. **What `presented` claims:** the pixels
were copied from the acquired swapchain texture just before `present()` was
issued — the frame handed to the compositor. It does not claim what the
compositor or the display then showed (no screen capture is taken, no
compositing is observed); that limit stays with the GPU/OS, not with the
viewer.

### 10.3 What the scripted mode does not claim — no hidden state

- **The zoom-in limit is a rule about the wheel, not a collision model
  (RQ-037).** The bounding box is the evaluated Scene's solid geometry (the
  Scene bounds — the same box fit-all frames), grown by 1 % of its diagonal
  (at least 1 mm). It is conservative: inside it there may be air (a
  courtyard, an L-plan, a low wing), so the wheel may stop in open air short
  of the walls. Annotation lines (grid lines are drawn 3 % beyond the box;
  level marks, dimensions, leaders) can sit outside it. It bounds the eye, and
  only the wheel: orbit swings the eye around the target at the same distance,
  pan carries target and eye together, and fit, reset, the P toggle, an
  injected `--state` pose, a `--script` semantic zoom/orbit/pan or a small
  distance already present in a loaded state can put the eye inside the box;
  the wheel then does not move deeper at once, and the interface does not push
  out an eye that is already inside (zoom-out still works). The zoom-out
  limit is one more limit of the wheel: an injected state or loaded pose
  beyond 10 × the fit distance is pulled back to the outer limit by the next
  zoom-out notch, and a pose inside the box is not pushed out. With the cursor
  over empty ground or sky the target can still walk away and the house can
  leave the frame — the limit does not keep the building in view; the P10-17
  content claim is only that for this scenario, with the cursor over the
  building, the stopped frame still draws building pixels (≥ 1 % saturated
  material colour, ≥ 8 distinct colours, majority < 98 %). The 1 % is a
  declared viewing cushion (so the stop sits just outside the outermost wall
  and the near plane does not touch the geometry), not a measurement of the
  building and no code or safety meaning; the box is of the whole evaluated
  Scene as drawn and is not shrunk by a section clip. **Cost, stated plainly:**
  with the uniform rule the orthographic zoom-in range shrinks — on
  ordinary-house the ortho height stops at ≈ 7.20 m at the probe cursor
  (400, 244) and ≈ 4.49 m at the viewport centre, against the 19.32 m fit
  (about 2.7× and 4.3×), so deep orthographic detail zoom is not available.
  The next lever, if the principal wants it, is to bound only the perspective
  eye and stop or clamp at the P toggle — flagged, not built. The renderer's
  near plane (`viewer/src/camera.rs`: `near = max(0.005, t_min − 5 % span −
  0.05)`) is unchanged; at the stop on ordinary-house the depth resolution at
  the far wall is ≈ 4 mm (fine). A `near = max(0.005, 0.1 · m)` refinement for
  very large models is a possible later change, not built here. **The outer
  zoom-out limit** (10 × the fit-all distance — 10 times the distance at which
  the whole model just fits the window, for the current view direction and
  window size; on ordinary-house at 640×296, yaw 45°, pitch 35.26439°,
  233.242528 m — ortho height 193.224437 m = 10 × 19.322444, state echo
  193.224436 — against the 19.32 m fit) is a declared viewing
  cushion too, not a measurement; it bounds the wheel only (an injected state
  further out is pulled back to it by the next zoom-out notch), and with no
  bounds the old absolute ceiling stays. The outer limit and the ortho
  effective distance use the 45° toggle convention, so a perspective state
  loaded with a different `fov_deg` is compared against the 45°-equivalent
  scale; the inner bound is exact at any fov because it uses the camera's own
  focal.
- **No committed golden observers or golden PNGs from the scenario runs.**
Each `--script` run writes its observers (state, layout, pick, event log,
shot PNG) to `--out DIR`; they are produced per run, not committed. What
is committed is the scenario files with their `expect` values
(`examples/design-eval/viewer/scripts/*.scenario.json`) and the harness
check P10-15, which runs every scenario and asserts two runs are
byte-identical in every artefact. RQ-181's "committed golden JSON and
golden PNG at every step" is therefore **not made in this pass**; the
committed goldens remain the capture goldens (`docs/design-eval/goldens/viewer/`).
- **The presented-frame shot (key `S`) exists only in a real window and
cannot be scripted.** It needs a swapchain to copy from; `run_script`
handles only the offscreen `shot` op. A scripted `key` event with `S` is
logged as `shot_window_only` and takes no shot.
- **Esc is two-step in the product.** Esc with a selection clears the
selection (`escape_clear_selection`); a second Esc (with nothing selected)
closes. The window's close button (`close`) always closes. A scripted
scenario can therefore drive the clear-then-close sequence with two `key`
steps, as the smoke scenario does.
- **The status bar's shape depends on the window width and on whether the view
shows a clip** (a cut view token, fixed at session open) — never on the pointer. A wide window
single row `units | cursor | selection`; a narrow window (the single-row
selection slot under 400 × ui_scale px, with the `clip-control` width reserved
when the view has a clip) always uses at least two rows — row 1
units and cursor, row 2 the selection summary across the window. A summary
that fits row 2 keeps the bar two lines tall and the viewport rect constant
for a given window size (and view). The 1600 × 1000 goldens keep the single-row layout
(unchanged). A summary that wraps adds a line per wrapped row — the declared
escape hatch: at 320 px wide a single office-archetype item id already takes
three rows (status 80 px, viewport 32 px, against 64 px idle), so a selection
can shorten the viewport. Before any pick ray is cast the
session's viewport is refreshed from the frame's layout, so the CPU ray, the
hover sampling and the cursor readout use the viewport the frame is drawn
in (the window's `hover_agree` holds after a selection changes the layout,
P10-15). Known limit: below about 640 px wide the layout does not reserve the
clip cell's width when placing the other status texts, so a cut view's clip
text overprints them on both rows — row 1, the cursor readout: at 320 × 240
cursor `[76, 203, 93, 10]` against clip `[128, 203, 153, 12]` (41 px), 5 px
with a live hover readout at 400 × 300 (`cursor: 6.000, 4.092, 5.450 m`
`[76, 264, 137, 10]` against `clip.plane` `[208, 263, 153, 12]`; the overlap
begins below about 412 px wide with a real hover readout); row 2, the
selection summary: at 400 × 300 with one item selected `status.selection`
`[16, 278, 299, 12]` against `clip-control` `[200, 252, 192, 48]` (115 × 12
px, the clip text printing across the selected id). Clear at 640 × 400
(cursor ends at 213, selection at 360, clip starts at 448). It is a
pre-existing status-bar layout behaviour, also seen in the capture path's S4
state at 320 × 240 and 400 × 300 on main `a4b36fcc`; the layout does not
reserve the clip region for either row. Not fixed in this pass — follow-up in
`viewer_layout.blood` (reserve the clip cell's width for both rows: wrap the
selection at `w - 2*p16 - clip_w` when a clip is active and cap the cursor
slot before the clip cell; or give the clip line its own row).
- **Not a presented frame.** The scripted pixels are the offscreen target;
the sidecar says so. No swapchain, no window manager, no OS input queue:
a scripted `resize` event is a size the window was never asked to have, and
`window_focused` is scripted, not observed from the OS.
- **The OS input path is exercised by P10-16, with one limit.** `--script`
never touches winit. The real-window smoke (P10-16) exercises the winit event
pump, window creation, surface creation and configuration, resize/focus
translation, pointer move / button / wheel / key translation (posted Win32
messages through the window's wndproc), paint and the presented shot on a
real desktop — including the first left-drag orbit. What remains without an
automated driver: a real OS cursor with mouse capture leaving the window
(the smoke posts client-area coordinates), DPI changes across monitors, and
abrupt process death (no check can assert a crash did not happen except by
the run exiting 0). The window host no longer uses `unwrap`/`expect` on the
paint or shot paths: a missing context, surface or texture is a typed
`scarpa view for <path>: …` failure (exit 1); a panic caught at an FFI entry
prints `scarpa view: internal error in <entry>: <message>` before the typed
error code (see `panicked()` in `window.rs`). DPI in the real window is
`round(scale_factor)` to 1 or 2 (`>= 1.5` is 2); the UI is drawn at that dpr
(on a 1.25 display the UI is smaller than the OS scale — the sidecar records
the true `dpi_scale`).
- **Not the canonical state's full vocabulary.** The canonical state
document is exactly `--state`'s (id `window`, the view token, camera,
projection, `clip`, hover point, selected, legend, phase, ui_scale). `clip`
is the view token's resolved cut plane for a `section:`/`plan:` view (the
same schema `--state` takes: axis, position_m, keep) and null for an uncut
view; motion, error, loading are null/default. Window-only facts — window focus, the
keyboard focus target, the hover item, the frame counter — live in the
layout observer (`focus`), the pick observer and the event log; they are
not added to the state document (which would break `--state`'s fail-closed
validation).
- **The layout observer is the last painted frame.** An `event` step changes
the state immediately and the layout only on the next painted frame; end a
scenario on a `tick` when the final `state.json` / `layout.json` pair must
be one frame's.
- **No reduced-motion query.** Transitions use the declared 180 ms / 16 ms
virtual clock in scripted mode; the window uses the frame dt reported by the
host. `viewer_session`'s reduced-motion policy is not wired to an OS setting.
- **No multi-window, no tabs, no pan/zoom inertia, no clip editing in the
window.** One session per process; selection is single-item (Shift+click is
reserved for pan and is not a click); the clip is fixed by the view token.
- **Frame time.** Scripted and window frames rebuild the mesh, atlas and
buffers per frame. On WARP a 640 × 400 frame's GPU work is ~0.17–0.25 s (the
trace-measured wait at the next frame start; the CPU build is 6–17 ms on top),
and a whole 36-frame smoke run takes ~28–37 s of wall time in the harness runs
(10.7 s in one quieter traced run) — the wall figure also carries process
start, font load and device creation. No 60 fps claim is made for WARP; the
hardware-adapter window frame time is not measured here.
- **Out of scope (not built):** the generic E2E scenario runner,
accessibility-tree goldens, the `scarpa shot` native-capture tool with its
agreement check and native goldens, the 10k first-frame ≤ 1 s target, and
streamed SCN1 chunks.

---

# Appendix — the pre-Rust contract text (historical, rev 18 PR)

> Historical record of the pre-Rust half. Statements here that the interactive
> window, the product hover path or the Rust backend "are not built" describe
> the pre-Rust pass only; §10 (and the v1b notes above) supersede them. The
> `scarpa.viewer.open_interactive` helper named in the old contract was
> retired when the window host took over (`viewer_window.open_session`).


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
  and the chip is the hit target. The open panel is clamped to the viewport
  inset and never draws over the status bar or the top strip: when the clamped
  height cannot hold every row it holds as many rows as fit and an explicit
  `legend.more` run inside the panel counts the omitted rows (never triggered
  at 1600×1000; the 18-material fixture shows all 18); when it cannot hold the
  header block (title + toggle, 40 px at `ui_scale` 1) plus at least one row
  (20 px at `ui_scale` 1, or 36 px when a label wraps) the panel is not drawn
  at all — no `legend` region, no `legend.*` text, no `legend-toggle` hit
  target (e.g. 320×200, clamp 48 px idle / 32 px with a wrapped selection;
  `L` still toggles and the collapsed chip is the compact form).
- **tooltip** (only when the hover hit exists): `tooltip.entity` (`hover:
  <entity_id>`), `tooltip.face` (`face: Datum|Opposite|Cut|Top|Bottom|End`),
  `tooltip.material` (`material: <id>` or `material: not claimed`),
  `tooltip.level` (`level: <declared level>` from the model's declared
  level references or `level: not claimed`). Anchored 16 px right/below the
  cursor, flipped left/above when it would leave the window and snapped to
  the 8 px grid — never off-screen, and never over another piece of chrome:
  a position the window clamp lands inside the viewport is kept; one that
  would land on the top strip or the status bar is re-clamped inside the
  viewport inset (8 px); when the viewport is too short to hold the 4-line
  label plus that inset the label is hidden (no `tooltip` region, no
  `tooltip.*` text). The `L` key (the collapsed `Materials (n)` chip is the
  compact form) still toggles the legend at such sizes.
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
- **layout invariants** (`tests/viewer_contract_tests.blood`, the two `layout
  (chrome overlap)` tests): no tooltip region overlaps the top strip, the
  status bar, the open legend or the clip control; the open legend never
  overlaps the status bar; no two text runs overlap; every text lies inside
  its own region. The recorded scenario
  `examples/design-eval/viewer/scripts/min-window-chrome.scenario.json`
  (640×400 → 320×200 → 640×200) replays the same states with the layout
  observers; it is evidence and a recorded scenario in this pass — the
  harness focused-check entry is a follow-up in `scripts/design-eval.py`.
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
  target plane under the cursor stays pixel-exact; `zoom_at` is the unbounded
  single-step math); the session and the window apply the bounded step
  `zoom_at_bounded` (RQ-037): the effective eye distance D (perspective
  `distance_m`; ortho `ortho_height_m / (2 tan 22.5°)`, the distance the P
  toggle assigns) has two limits — an inner zoom-in limit on the face of the
  Scene bounds grown by 1 % of the diagonal (at least 1 mm) along the line
  from the cursor anchor to the effective eye (`A + (t/D)(E − A)`), where a
  notch that would cross the face stops and a further notch inward is
  absorbed (camera unchanged, logged `zoom_at_bound`), and an outer zoom-out
  limit at 10 × the fit-all effective distance of the current view
  (`zoom_out_limit`, `zoom_fit_distance`: the orthographic fit height at the
  camera's yaw/pitch and the viewport over 2 tan 22.5°), where a notch that
  would pass it stops there (detail `(stopped at the zoom-out limit)`) and a
  further notch outward is absorbed (logged `zoom_at_outer_limit`); a pose
  beyond the outer limit is pulled back to it by the next zoom-out notch; no
  bounds keeps the old absolute floors and ceiling; below both limits the
  step is `zoom_at` exactly; fit-all leaves a 10 %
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
- **Headless captures only** — historical (pre-Rust text): the capture path
  never opens a window and the capture goldens stay headless; the one check
  that opens a real window is **P10-16** (`--window-smoke`, added with the
  display-handle fix — §10.1), which asserts the real window opened and
  presented a non-blank presented-frame shot. DPI scaling and compositor
  compositing are outside the capture contract (size is explicit).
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
| `S12-motion-mid-long-names` | S12 | long-names | `motion` progress 0.5 (V0's top strip shows the id/prefix only — the long name is exercised in E2) |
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

